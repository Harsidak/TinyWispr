#![windows_subsystem = "windows"]
#![allow(dead_code, unused_imports)]
#![allow(unsafe_op_in_unsafe_fn)]
#[path = "../../src/actions.rs"]
mod actions;
mod audio;
#[path = "../../src/commands.rs"]
mod commands;
#[path = "../../src/delivery.rs"]
mod delivery;
mod desktop;
#[path = "../../src/dictionary.rs"]
mod dictionary;
#[path = "../../src/engine.rs"]
mod engine;
#[path = "../../src/history.rs"]
mod history;
mod live;
#[path = "../../src/personal.rs"]
mod personal;
#[path = "../../src/resample.rs"]
mod resample;
#[path = "../../src/smart.rs"]
mod smart;
mod ui;
use delivery::{Outcome, Target};
use std::{
    sync::{atomic::Ordering::Relaxed, mpsc},
    thread,
    time::{Duration, Instant},
};
use ui::Ui;
use windows::{
    Win32::{
        Foundation::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn down(key: i32) -> bool {
    GetAsyncKeyState(key) < 0
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Held,
    Gap,
    Second,
    HandsFree,
    Finish,
}
struct Gesture {
    mode: Mode,
    since: Instant,
}
impl Gesture {
    fn tick(&mut self, press: bool, held: bool, now: Instant) {
        let dt = now.duration_since(self.since).as_millis();
        let next = match self.mode {
            Mode::Held if !held => {
                if dt < 180 {
                    Mode::Gap
                } else {
                    Mode::Finish
                }
            }
            Mode::Gap if press && dt <= 300 => {
                if held {
                    Mode::Second
                } else {
                    Mode::HandsFree
                }
            }
            Mode::Gap if dt > 300 => Mode::Finish,
            Mode::Second if !held => {
                if dt < 180 {
                    Mode::HandsFree
                } else {
                    Mode::Finish
                }
            }
            Mode::HandsFree if press => Mode::Finish,
            other => other,
        };
        if next != self.mode {
            self.since = now;
            self.mode = next
        }
    }
}
struct Session {
    id: u64,
    start: Instant,
    target: Target,
    gesture: Gesture,
    changed: bool,
    check: mpsc::Receiver<bool>,
    take: Option<audio::Take>,
    draft: Option<commands::Plan>,
    checking: Instant,
    level: usize,
    last_meter: Instant,
    verified: bool,
}
impl Session {
    unsafe fn advance(
        &mut self,
        ui: &mut Ui,
        services: &Services,
        hist: &mut history::History,
        press: bool,
    ) -> Option<(&'static str, bool)> {
        let now = Instant::now();
        self.gesture
            .tick(press, down(desktop::KEY.load(Relaxed) as i32), now);
        if now.duration_since(self.start) > Duration::from_secs(600) {
            return Some(("Time limit · cancelled", true));
        }
        if Target::read() != Some(self.target)
            || down(1)
            || down(2)
            || down(9)
            || [35, 36, 37, 38, 39, 40].iter().any(|k| down(*k))
        {
            self.changed = true
        }
        if self.take.is_none() || self.draft.is_some() {
            if !self.verified {
                let valid = match self.check.try_recv() {
                    Ok(v) => v,
                    Err(mpsc::TryRecvError::Empty)
                        if self.checking.elapsed() < Duration::from_millis(1600) =>
                    {
                        return None;
                    }
                    _ => false,
                };
                if self.draft.is_some() {
                    if !valid || self.changed {
                        return Some(("Target changed · see history", true));
                    }
                    self.verified = true;
                } else {
                    if self.changed {
                        return Some(("Focus changed · retry", true));
                    }
                    if !valid {
                        return Some(("Click an editable text field", true));
                    }
                    if self.gesture.mode == Mode::Finish {
                        return Some(("Hold until Listening", true));
                    }
                    self.take = Some(audio::Take::new(&services.audio, services.test));
                }
            }
            if let Some(text) = &mut self.draft {
                if self.changed {
                    return Some(("Target changed · see history", true));
                }
                if delivery::modifiers() && self.checking.elapsed() < Duration::from_millis(450) {
                    return None;
                }
                if down(27) {
                    return Some(("Cancelled", false));
                }
                text.resolve();
                if !text.text.trim().is_empty() {
                    hist.add(&text.text);
                }
                let result = if text.enter || text.undo_previous || text.blocked || text.edited {
                    ("Command detected", true)
                } else {
                    actions::perform(self.target, text)
                };
                self.draft = None;
                ui.refresh(&hist.items);
                return Some(result);
            }
        }
        let take = self.take.as_ref().unwrap();
        if self.gesture.mode == Mode::Finish {
            take.stop.store(1, Relaxed);
            ui.show("Processing…", 1, 0);
            if self.gesture.since.elapsed() > Duration::from_secs(20) {
                return Some(("Decoder timed out", true));
            }
        } else if take.state.frames.load(Relaxed) > 0 {
            if self.last_meter.elapsed().as_millis() > 65 {
                self.level = ((take.state.peak.swap(0, Relaxed) as f32 / 100000.).sqrt() * 14.)
                    .min(12.) as usize;
                self.last_meter = now
            }
            ui.show(
                if self.gesture.mode == Mode::HandsFree {
                    "Listening · tap to finish"
                } else {
                    "Listening · release to finish"
                },
                0,
                self.level,
            );
        }
        match take.result.try_recv() {
            Ok(Ok(text)) => {
                if text.text.is_empty() && !text.enter && !text.blocked && !text.edited {
                    return Some(("No speech detected", true));
                }
                if self.gesture.mode != Mode::Finish {
                    return Some(("Capture interrupted", true));
                }
                self.checking = now;
                self.check = delivery::check(&services.guard, self.id, false, self.target);
                self.draft = Some(text);
            }
            Ok(Err(e)) => {
                return Some((
                    match e.as_str() {
                        "Wait for Listening" => "Wait for Listening",
                        "No default microphone" => "No default microphone",
                        "Audio interrupted" => "Audio interrupted · retry",
                        _ => "Check microphone access",
                    },
                    true,
                ));
            }
            Err(mpsc::TryRecvError::Disconnected) => return Some(("Restart TinyWispr", true)),
            _ => {}
        }
        None
    }
}
struct Services {
    audio: mpsc::Sender<audio::Job>,
    guard: mpsc::Sender<delivery::Check>,
    test: bool,
}
unsafe fn error(s: &str) {
    MessageBoxW(
        None,
        PCWSTR(wide(s).as_ptr()),
        w!("TinyWispr"),
        MB_OK | MB_ICONERROR,
    );
}

static RAW: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
const LINES: [(&str, &str); 30] = [
    ("Everyday", "Please send me the notes before lunch."),
    ("Everyday", "Is the meeting still on for tomorrow morning?"),
    ("Everyday", "We can park by the entrance after lunch."),
    ("Everyday", "Clark asked the agent to call back."),
    ("Everyday", "The instructions say press enter to continue."),
    ("Everyday", "Each bullet point should start on a new line."),
    ("Names", "Please ask Mira to review the Redwood project."),
    ("Names", "Move the Northwind notes into Juniper."),
    ("Names", "Can OrbitDesk summarize the report for Sienna?"),
    ("Names", "Rowan sent me the revised plan."),
    ("Names", "Please open the Redwood folder."),
    ("Names", "I saved the receipt in Juniper."),
    (
        "Difficult words",
        "I was flabbergasted by the unexpected result.",
    ),
    (
        "Difficult words",
        "Clear articulation makes a difficult explanation easier to follow.",
    ),
    (
        "Difficult words",
        "The negotiation ended with a reasonable compromise.",
    ),
    (
        "Difficult words",
        "Check the compatibility of the asynchronous implementation.",
    ),
    (
        "Difficult words",
        "The entrepreneur questioned the feasibility of the proposal.",
    ),
    (
        "Difficult words",
        "We need a comprehensive evaluation of the infrastructure.",
    ),
    (
        "Fast",
        "Please ask Mira to send the updated report before the next meeting.",
    ),
    (
        "Fast",
        "Run OrbitDesk on the sample project and check every single result.",
    ),
    (
        "Fast",
        "I was flabbergasted by the speed of the negotiation.",
    ),
    (
        "Fast",
        "Can you check whether the payment went through and send me the receipt?",
    ),
    (
        "Fast",
        "Review the changes and create a short summary for the team.",
    ),
    (
        "Fast",
        "Good articulation matters when you explain a complicated technical decision.",
    ),
    ("Whisper", "Please send the draft to Rowan."),
    ("Whisper", "Check the Northwind project for Sienna."),
    ("Whisper", "The news left me flabbergasted."),
    ("Whisper", "The negotiation starts tomorrow morning."),
    ("Whisper", "Listen closely to my articulation."),
    ("Whisper", "Please leave the blue folder near the door."),
];
const NAMES: [&str; 7] = [
    "Mira",
    "Redwood",
    "Northwind",
    "Juniper",
    "OrbitDesk",
    "Rowan",
    "Sienna",
];
fn tokens(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric() && c != '-')
        .map(|x| x.trim_matches('-'))
        .filter(|x| !x.is_empty())
        .collect()
}
#[derive(Default, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
struct Score {
    n: usize,
    s: usize,
    d: usize,
    i: usize,
    names: usize,
    miss: usize,
    extra: usize,
}
impl Score {
    fn errors(self) -> usize {
        self.s + self.d + self.i
    }
    fn add(&mut self, a: Self) {
        self.n += a.n;
        self.s += a.s;
        self.d += a.d;
        self.i += a.i;
        self.names += a.names;
        self.miss += a.miss;
        self.extra += a.extra
    }
    fn label(self) -> String {
        format!(
            "{}/{} ({:.1}%, {}S {}D {}I) | names {}/{} wrong, {} extra",
            self.errors(),
            self.n,
            100. * self.errors() as f64 / self.n.max(1) as f64,
            self.s,
            self.d,
            self.i,
            self.miss,
            self.names,
            self.extra
        )
    }
}
fn score(reference: &str, actual: &str) -> Score {
    let a = tokens(reference);
    let b = tokens(actual);
    let mut row: Vec<Score> = (0..=b.len())
        .map(|i| Score {
            i,
            ..Default::default()
        })
        .collect();
    for x in &a {
        let mut prev = row[0];
        row[0].d += 1;
        for (j, y) in b.iter().enumerate() {
            let old = row[j + 1];
            let mut sub = prev;
            sub.s += usize::from(!x.eq_ignore_ascii_case(y));
            let mut del = old;
            del.d += 1;
            let mut ins = row[j];
            ins.i += 1;
            row[j + 1] = [sub, del, ins]
                .into_iter()
                .min_by_key(|v| v.errors())
                .unwrap();
            prev = old;
        }
    }
    let mut v = *row.last().unwrap();
    v.n = a.len();
    for &name in live::names() {
        let n = a.iter().filter(|&&w| w == name).count();
        let k = b.iter().filter(|&&w| w == name).count();
        v.names += n;
        v.miss += n.saturating_sub(k);
        v.extra += k.saturating_sub(n)
    }
    v
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Row {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prompt_id: Option<String>,
    #[serde(default)]
    reviewed: bool,
    group: String,
    raw: Score,
    final_: Score,
    delay: Option<u32>,
    held: u32,
    empty: bool,
    failed: bool,
    command: bool,
}
fn delay(v: &mut Vec<u32>) -> String {
    v.sort();
    let n = v.len();
    if n == 0 {
        return "No verified timings".into();
    }
    format!(
        "{} ms median / {} ms p95 / {} ms worst (n={})",
        (v[(n - 1) / 2] + v[n / 2]).div_ceil(2),
        v[(95 * n).div_ceil(100) - 1],
        v[n - 1],
        n
    )
}
fn report(rows: &[Row], misread: usize) -> String {
    let mut out = format!(
        "TinyWispr  |  {} of {} scored  |  {} discarded misreads\nRaw = before cleanup. Final = editor. S/D/I = substitutions/deletions/insertions.\nNames require exact spelling. Delay = key up to editor repaint in milliseconds.\n",
        rows.len(),
        live::lines().len(),
        misread
    );
    for g in [
        "All",
        "Everyday",
        "Names",
        "Difficult words",
        "Fast",
        "Whisper",
        "Literal",
        "Held 2-10 seconds",
    ] {
        let mut a = Score::default();
        let mut b = a;
        let mut times = vec![];
        let (mut n, mut empty, mut failed, mut commands) = (0, 0, 0, 0);
        for r in rows.iter().filter(|r| {
            g == "All"
                || r.group == g
                || g == "Held 2-10 seconds" && (2000..=10000).contains(&r.held)
        }) {
            n += 1;
            a.add(r.raw);
            b.add(r.final_);
            empty += r.empty as usize;
            failed += r.failed as usize;
            commands += r.command as usize;
            if let Some(t) = r.delay {
                times.push(t)
            }
        }
        if n > 0 {
            out += &format!(
                "\n{g} ({n}) | {} empty raw, {} without insertion, {} commands\nRaw   {}\nFinal {}\n{}\n",
                empty,
                failed,
                commands,
                a.label(),
                b.label(),
                delay(&mut times)
            )
        }
    }
    out
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTickCount() -> u32;
}
unsafe fn set(h: HWND, s: &str) {
    let _ = SetWindowTextW(h, PCWSTR(wide(s).as_ptr()));
}
unsafe fn read(h: HWND) -> String {
    let mut b = vec![0u16; GetWindowTextLengthW(h) as usize + 1];
    let n = GetWindowTextW(h, &mut b);
    String::from_utf16_lossy(&b[..n as usize])
}
unsafe fn paint(h: HWND) {
    use windows::Win32::Graphics::Gdi::*;
    let _ = RedrawWindow(h, None, None, RDW_INVALIDATE | RDW_UPDATENOW);
}
fn main() {
    if std::env::args_os().nth(1).is_some_and(|s| s == "--live60") {
        live::init();
    }
    if std::env::args().any(|a| a == "--verify") {
        if live::active() {
            live::verify();
            return;
        }
        test_trial();
        let n: usize = LINES
            .iter()
            .map(|(_, s)| {
                assert_eq!(score(s, s).errors(), 0);
                score(s, s).names
            })
            .sum();
        assert_eq!(n, 14);
        assert_eq!(score("Please ask Mira", "please ask mira").miss, 1);
        assert_eq!(score("Please ask Mira", "").d, 3);
        assert_eq!(score("one two", "one three two").i, 1);
        assert_eq!(score("ask Mira", "ask Paul").s, 1);
        assert!(delay(&mut (1..=30).collect()).contains("29 ms p95"));
        return;
    }
    unsafe {
        if let Err(e) = run() {
            error(&e)
        }
    }
}

fn comparison(old: &[Row], new: &[Row]) -> Option<String> {
    if old.len() != LINES.len() || new.len() != LINES.len() {
        return None;
    }
    for ((a, b), (group, s)) in old.iter().zip(new).zip(LINES) {
        let expected = score(s, s);
        if [a, b].iter().any(|r| {
            r.group != group || r.final_.n != expected.n || r.final_.names != expected.names
        }) {
            return None;
        }
    }
    let mut summary = String::from("\nBaseline → Retest   /   Same prompts, separate readings\n");
    for group in [
        "All",
        "Everyday",
        "Names",
        "Difficult words",
        "Fast",
        "Whisper",
    ] {
        let mut scores = [Score::default(); 2];
        let mut times = [vec![], vec![]];
        let mut missing = [0usize; 2];
        for (i, set) in [old, new].iter().enumerate() {
            for row in set.iter().filter(|r| group == "All" || r.group == group) {
                scores[i].add(row.final_);
                if row.failed {
                    missing[i] += 1;
                }
                if let Some(ms) = row.delay {
                    times[i].push(ms);
                }
            }
        }
        let [a, b] = scores;
        summary.push_str(&format!(
            "{group}   word errors {} → {} of {} ({:.1}% → {:.1}%)",
            a.errors(),
            b.errors(),
            a.n,
            100. * a.errors() as f64 / a.n as f64,
            100. * b.errors() as f64 / b.n as f64
        ));
        if a.names > 0 {
            summary.push_str(&format!(
                "   name errors {} → {} of {}",
                a.miss, b.miss, a.names
            ));
        }
        summary.push_str(&format!(
            "   no insertion {} → {}\n",
            missing[0], missing[1]
        ));
        if group == "All" {
            summary.push_str(&format!(
                "Previous delay   {}\nCurrent delay    {}\n",
                delay(&mut times[0]),
                delay(&mut times[1])
            ));
        }
    }
    Some(summary)
}

fn save_progress(dir: &std::path::Path, rows: &[Row], misread: usize) -> std::io::Result<()> {
    let tmp = dir.join("trial-current.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&(rows, misread))?)?;
    std::fs::rename(&tmp, dir.join("trial-current.json"))?;
    let mut summary = report(rows, misread);
    if !live::active() && rows.len() == LINES.len() {
        if let Some((old, _)) = std::fs::read(dir.join("trial-baseline.json"))
            .ok()
            .and_then(|v| serde_json::from_slice::<(Vec<Row>, usize)>(&v).ok())
        {
            if let Some(delta) = comparison(&old, rows) {
                summary.push_str(&delta)
            }
        }
    }
    std::fs::write(&tmp, summary)?;
    std::fs::rename(&tmp, dir.join("Voice-trial-current-results.txt"))
}
fn resume(dir: &std::path::Path) -> Result<(Vec<Row>, usize), String> {
    let p = dir.join("trial-current.json");
    if !p.exists() {
        return Ok((vec![], 0));
    }
    let (rows, m): (Vec<Row>, usize) =
        serde_json::from_slice(&std::fs::read(&p).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if rows.len() > live::lines().len()
        || rows
            .iter()
            .zip(live::lines())
            .enumerate()
            .any(|(i, (a, b))| {
                a.prompt_id != live::key(i)
                    || a.raw.n != a.final_.n
                    || a.group != b.0
                    || a.final_.n != tokens(b.1).len()
                    || a.final_.names != score(b.1, b.1).names
            })
    {
        return Err("This score file has missing or mismatched prompt IDs. Use a new score directory. The old run is preserved.".into());
    }
    Ok((rows, m))
}
fn reason(esc: bool, lock: bool, focus: bool, seconds: u64) -> Option<&'static str> {
    if esc {
        Some("Esc pressed")
    } else if lock {
        Some("Windows locked or went to sleep")
    } else if !focus {
        Some("Trial lost focus")
    } else if seconds >= 45 {
        Some("45 seconds reached. Read just one line")
    } else {
        None
    }
}
fn test_trial() {
    assert_eq!(reason(false, false, true, 44), None);
    assert_eq!(
        reason(false, false, true, 45),
        Some("45 seconds reached. Read just one line")
    );
    assert_eq!(reason(false, false, false, 2), Some("Trial lost focus"));
    assert_eq!(reason(true, false, true, 1), Some("Esc pressed"));
    assert!(reason(false, true, true, 0).is_some());
    let dir = std::env::temp_dir().join(format!("trial-check-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    for (i, (g, s)) in LINES.iter().enumerate() {
        let (mut rows, _) = resume(&dir).unwrap();
        assert_eq!(rows.len(), i);
        rows.push(Row {
            prompt_id: None,
            reviewed: false,
            group: g.to_string(),
            raw: score(s, s),
            final_: score(s, s),
            delay: Some(250),
            held: 4000,
            empty: false,
            failed: false,
            command: false,
        });
        if i == 29 {
            let mut baseline = rows.clone();
            baseline[0].final_.s = 1;
            assert!(
                comparison(&baseline, &rows)
                    .unwrap()
                    .contains("word errors 1 → 0 of 231")
            );
        }
        save_progress(&dir, &rows, 1).unwrap();
        let (restored, n) = resume(&dir).unwrap();
        assert_eq!(restored.len(), i + 1);
        assert_eq!(n, 1);
        assert_eq!(report(&restored, n), report(&rows, 1));
    }
    for name in ["trial-current.json", "Voice-trial-current-results.txt"] {
        std::fs::remove_file(dir.join(name)).unwrap()
    }
    std::fs::remove_dir(dir).unwrap();
}

unsafe fn run() -> Result<(), String> {
    let root = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let (root, save_dir) = if live::active() {
        let mut args = std::env::args_os().skip(2).map(std::path::PathBuf::from);
        let assets = args.next().unwrap_or_else(|| root.clone());
        let dir = args.next().unwrap_or_else(|| root.join("live60"));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if dir.canonicalize().ok() == assets.canonicalize().ok() {
            return Err("Use a separate score directory".into());
        }
        (assets, dir)
    } else {
        (root.clone(), root)
    };
    let (mut rows, mut misread) = resume(&save_dir)?;
    let report_path = save_dir.join("Voice-trial-current-results.txt");
    let key = desktop::config(&root);
    let f = key - 111;
    let mut ui = Ui::new(true);
    let h = ui.main;
    let ed = ui.editor;
    if h.0 == 0 || ed.0 == 0 {
        return Err("Could not open the trial editor".into());
    }
    let make = |id: i32, x, y, w, hgt, size, weight| {
        let control = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            if id == 0 { w!("STATIC") } else { w!("BUTTON") },
            w!(""),
            WS_CHILD | WS_VISIBLE,
            x,
            y,
            w,
            hgt,
            h,
            HMENU(id as isize),
            None,
            None,
        );
        SendMessageW(
            control,
            WM_SETFONT,
            WPARAM(ui::font(size, weight).0 as usize),
            LPARAM(1),
        );
        control
    };
    let header = make(0, 32, 22, 735, 34, 22, 650);
    let instructions = make(0, 32, 63, 745, 52, 18, 400);
    let prompt = make(0, 32, 125, 735, 105, 29, 600);
    let status = make(0, 32, 233, 740, 32, 18, 600);
    let _ = MoveWindow(ed, 32, 271, 735, 78, true);
    SendMessageW(
        ed,
        WM_SETFONT,
        WPARAM(ui::font(21, 400).0 as usize),
        LPARAM(1),
    );
    let raw = make(0, 32, 364, 735, 62, 17, 400);
    let next = make(1, 32, 438, 352, 47, 18, 600);
    let redo = make(2, 400, 438, 367, 47, 18, 400);
    let footer = make(0, 32, 499, 745, 44, 16, 400);
    set(
        footer,
        "Offline   /   No audio or transcripts saved   /   Esc cancels a take   /   Only scores are saved",
    );
    set(
        header,
        "TinyWispr     /     Loading the offline speech model...",
    );
    set(next, "Accept and continue    [Enter]");
    set(redo, "I misread it   /   Retry");
    let _ = ShowWindow(h, SW_SHOW);
    let _ = SetForegroundWindow(h);
    SetFocus(ed);
    paint(h);
    dictionary::load(&root.join("dictionary.json"))?;
    personal::load(&root.join("personal.dpapi"))?;
    smart::init(&root.join("formatter"));
    let engine = engine::Tiny::load(&root.join("models"))?;
    let mut hist = history::History::load(None);
    let (audio, rx) = mpsc::channel();
    let (guard, checks) = mpsc::channel();
    thread::spawn(move || audio::worker(engine, rx, root));
    thread::spawn(move || delivery::inspector(checks));
    let services = Services {
        audio,
        guard,
        test: false,
    };
    let mut pending: Option<Row> = None;
    let mut session: Option<Session> = None;
    let mut msg = MSG::default();
    let mut refresh = true;
    let mut up = None;
    let mut started = 0;
    let mut id = 0;
    let mut done = false;
    SetTimer(h, 1, 15, None);
    loop {
        let (group, line) = if rows.len() < live::lines().len() {
            live::lines()[rows.len()]
        } else {
            ("Complete", "")
        };
        if refresh {
            refresh = false;
            set(ed, "");
            set(raw, "");
            SetFocus(ed);
            if rows.len() == live::lines().len() {
                let _ = EnableWindow(next, true);
                let _ = EnableWindow(redo, true);
                done = true;
                let summary = report(&rows, misread);
                set(
                    header,
                    &format!(
                        "TinyWispr     /     All {} sentences complete",
                        live::lines().len()
                    ),
                );
                set(
                    instructions,
                    "Your scores are saved. Open full results to review them.",
                );
                set(
                    prompt,
                    &summary
                        .lines()
                        .skip(5)
                        .take(2)
                        .collect::<Vec<_>>()
                        .join("\r\n"),
                );
                set(status, summary.lines().nth(7).unwrap_or(""));
                set(next, "Open full results");
                set(redo, "Close");
                let _ = ShowWindow(ed, SW_HIDE);
                set(raw, &report_path.display().to_string());
            } else {
                let style = match group {
                    "Literal" => "Read naturally without pausing around command words.",
                    "Fast" => "Speak faster than usual, keeping each word.",
                    "Whisper" => "Whisper the whole line at your usual mic distance.",
                    _ => "Use your normal speaking voice.",
                };
                let count = { format!("{:02}   /   {}", rows.len() + 1, live::lines().len()) };
                set(
                    header,
                    &format!("Retest     /     {count}     /     {group}"),
                );
                set(
                    instructions,
                    &format!(
                        "Hold F{f} for ONE line. Release, then Enter. Check warnings before saving.\r\n{style}"
                    ),
                );
                set(prompt, line);
                set(next, "Accept and continue    [Enter]");
                set(redo, "I misread it   /   Retry");
                set(
                    status,
                    &format!("Ready    /    Hold F{f} and wait for Listening"),
                );
                set(
                    raw,
                    "Read only the sentence above. Keep this window active. Your progress saves after each Enter.",
                );
                let _ = EnableWindow(next, false);
                let _ = EnableWindow(redo, false);
            }
        }
        if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
            break;
        }
        let m = msg.message;
        let k = msg.wParam.0 as u32;
        let first = msg.lParam.0 & (1 << 30) == 0;
        let press = m == WM_KEYDOWN && k == key && first;
        if m == WM_KEYUP && k == key && session.is_some() && up.is_none() {
            up = Some(msg.time)
        }
        let enter = m == WM_KEYDOWN && k == 13 && first;
        if m != WM_KEYDOWN && m != WM_KEYUP && m != WM_CHAR || msg.hwnd != ed && !enter && !press {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let act = ui::ACTION.swap(0, Relaxed);
        if done {
            if act == 1 {
                let _ = std::process::Command::new("notepad.exe")
                    .arg(&report_path)
                    .spawn();
            }
            if act == 2 {
                break;
            }
            continue;
        }
        if pending.is_some() {
            if press {
                set(
                    status,
                    "Press Enter to save this line before holding the key again.",
                );
            }
            if enter && pending.as_ref().is_some_and(|row| row.reviewed) {
                set(
                    status,
                    "Check the prompt. Click the left button to count a genuine error.",
                );
                continue;
            }
            if enter || act == 1 || act == 2 {
                let row = pending.take().unwrap();
                if act == 2 {
                    misread += 1
                } else {
                    rows.push(row);
                    if let Err(e) = save_progress(&save_dir, &rows, misread) {
                        pending = rows.pop();
                        error(&format!(
                            "Could not finish saving. Retry before continuing: {e}"
                        ));
                        continue;
                    }
                }
                refresh = true;
            }
            continue;
        }
        let now = Instant::now();
        if ui.until.is_some_and(|t| now >= t) {
            ui.hide()
        }
        if let Some(s) = session.as_mut() {
            let cause = reason(
                down(27) || m == WM_KEYDOWN && k == 27,
                ui::LOCK.swap(0, Relaxed) != 0,
                GetForegroundWindow() == h && GetFocus() == ed,
                s.start.elapsed().as_secs(),
            );
            let cancel = cause.is_some();
            if !cancel && m != WM_TIMER && m != WM_KEYUP {
                continue;
            }
            let outcome = if let Some(why) = cause {
                Some((why, true))
            } else {
                s.advance(&mut ui, &services, &mut hist, false)
            };
            if let Some((label, _)) = outcome {
                if let Some(t) = &s.take {
                    t.cancel()
                }
                ui.hide();
                session = None;
                let text = read(ed);
                paint(ed);
                let end = GetTickCount();
                let recognized = RAW.lock().unwrap().clone();
                if up.is_none() && !cancel {
                    set(status, "Key release was not received. Retry this line.");
                    continue;
                }
                if cancel
                    || up.is_none()
                    || text.is_empty()
                        && !matches!(label, "No speech detected" | "Command detected")
                        && recognized.is_empty()
                {
                    set(
                        status,
                        &format!("{label}    /    Retry this line with F{f}"),
                    );
                    set(
                        raw,
                        "This take was not scored. All previously accepted sentences are saved.",
                    );
                    continue;
                }
                let released = up.unwrap();
                let latency = if text.is_empty() {
                    None
                } else {
                    Some(end.wrapping_sub(released))
                };
                let final_ = score(line, &text);
                let raw_score = score(line, &recognized);
                set(
                    raw,
                    &format!(
                        "Raw    /    {}",
                        if recognized.is_empty() {
                            "No speech detected"
                        } else {
                            &recognized
                        }
                    ),
                );
                let timing = latency
                    .map(|ms| format!("{ms} ms"))
                    .unwrap_or("No insertion".into());
                set(
                    status,
                    &format!(
                        "{}   /   {} word errors   /   {} name errors   /   Enter to accept",
                        timing,
                        final_.errors(),
                        final_.miss
                    ),
                );
                let warning = live::review(rows.len(), &recognized);
                if let Some(note) = &warning {
                    set(status, note);
                    set(next, "I read this line · count the error");
                    set(redo, "Wrong line · retry");
                }
                pending = Some(Row {
                    prompt_id: live::key(rows.len()),
                    reviewed: warning.is_some(),
                    group: group.to_owned(),
                    raw: raw_score,
                    final_,
                    delay: latency,
                    held: released.wrapping_sub(started),
                    empty: recognized.is_empty(),
                    failed: text.is_empty(),
                    command: label == "Command detected",
                });
                let _ = EnableWindow(next, true);
                let _ = EnableWindow(redo, true);
            } else if ui.shown.starts_with("Listening") {
                let sec = s.start.elapsed().as_secs();
                if sec >= 10 {
                    set(
                        status,
                        &format!(
                            "Release F{f} now. One line per hold.   /   {} seconds left",
                            45u64.saturating_sub(sec)
                        ),
                    )
                } else {
                    set(
                        status,
                        &format!("Listening    /    Release F{f} after this sentence"),
                    )
                }
            } else if up.is_some() {
                set(status, "Processing...")
            }
        } else if press && GetForegroundWindow() == h {
            ui::LOCK.store(0, Relaxed);
            set(ed, "");
            set(raw, "");
            set(status, "Starting microphone...");
            SetFocus(ed);
            if let Some(target) = Target::read().filter(|t| t.window == h && t.focus == ed) {
                id += 1;
                *RAW.lock().unwrap() = String::new();
                up = None;
                started = msg.time;
                session = Some(Session {
                    id,
                    start: now,
                    target,
                    gesture: Gesture {
                        mode: Mode::Held,
                        since: now,
                    },
                    changed: false,
                    check: delivery::check(&services.guard, id, true, target),
                    take: None,
                    draft: None,
                    checking: now,
                    level: 0,
                    last_meter: now,
                    verified: false,
                });
            }
        }
    }
    Ok(())
}
