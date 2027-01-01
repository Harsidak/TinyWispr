#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
mod actions;
mod audio;
mod commands;
mod delivery;
mod desktop;
mod dictionary;
mod engine;
mod history;
mod personal;
mod resample;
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
                let result = actions::perform(self.target, text);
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
unsafe fn run(
    rx_control: mpsc::Receiver<desktop::Request>,
    app_handle: Option<tauri::AppHandle>,
) -> Result<(), String> {
    let test = cfg!(feature = "selftest") && std::env::args().any(|v| v == "--self-test");
    let root = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .unwrap()
        .to_owned();
    let mut ui = Ui::new(test);
    if ui.main.0 == 0 || ui.popup.0 == 0 {
        return Err("Could not create windows".into());
    }
    if test && std::env::args().any(|v| v == "--commands") {
        return editor_check(&ui);
    }
    let mut state = desktop::State::open(&root, ui.main, test);
    let personal_path = root.join("personal.dpapi");
    let dict_path = root.join("dictionary.json");
    dictionary::load(&dict_path)?;
    if !test {
        smart::init(&root.join("formatter"));
    }

    if !test {
        personal::load(&personal_path)?;
    }

    let engine = engine::Tiny::load(&root.join("models"))?;
    let mut hist = history::History::load((!test).then(|| root.join("recent.dpapi")));
    ui.refresh(&hist.items);
    let (audio, rx) = mpsc::channel();
    let (guard, checks) = mpsc::channel();
    thread::spawn(move || audio::worker(engine, rx, root));
    thread::spawn(move || delivery::inspector(checks));
    let services = Services { audio, guard, test };
    let mut session: Option<Session> = None;
    let mut id = 0;
    if state.binding == 0 {
        ui.flash("Shortcut unavailable · open settings", true);
        if let Some(a) = &app_handle {
            desktop::reveal(a)
        }
    }
    if test {
        let _ = SetForegroundWindow(ui.main);
        SetFocus(ui.editor);
    }
    let mut test_step = 0;
    let mut test_at = Instant::now();
    let initial = windows::Win32::System::DataExchange::GetClipboardSequenceNumber();
    let mut msg = MSG::default();
    SetTimer(ui.main, 1, 15, None);
    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
        let hot = msg.message == WM_HOTKEY;
        if !hot {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if desktop::shutting_down() {
            break;
        }
        if msg.message == WM_APP + 42 {
            if let Some(a) = &app_handle {
                desktop::reveal(a)
            }
            continue;
        }
        let press = hot && state.binding != 0 && msg.wParam.0 == state.binding as usize;
        let locked = ui::LOCK.swap(0, Relaxed) != 0;
        if locked {
            actions::forget()
        }
        let cancel = hot && msg.wParam.0 == 2 || locked || desktop::cancelled();
        if !hot && !cancel && msg.message != WM_TIMER {
            continue;
        }
        let now = Instant::now();
        actions::expire();
        if ui.until.is_some_and(|t| now >= t) {
            ui.hide()
        }
        desktop::ACTIVE.store(session.is_some(), Relaxed);
        if let Ok(request) = rx_control.try_recv() {
            state.handle(request, &ui, &mut hist, session.is_some());
        }
        if let Some(s) = session.as_mut() {
            let cancelled = cancel || down(27);
            let outcome = if cancelled {
                Some(("Cancelled", false))
            } else {
                s.advance(&mut ui, &services, &mut hist, press)
            };
            if let Some((label, bad)) = outcome {
                if let Some(t) = &s.take {
                    t.cancel()
                }
                if !cancelled && label != "Cancelled" {
                    if let Some(mut draft) = s.draft.take() {
                        draft.resolve();
                        if !draft.text.trim().is_empty() {
                            hist.add(&draft.text);
                            ui.refresh(&hist.items)
                        }
                    }
                }
                let _ = UnregisterHotKey(ui.main, 2);
                ui.flash(
                    if hist.durable {
                        label
                    } else {
                        "History in memory only"
                    },
                    bad || !hist.durable,
                );
                session = None;
            }
        } else if press && !cancel {
            if ui.editing {
                ui.flash("Save or cancel your edits first", true);
                continue;
            }
            if let Some(target) = Target::read() {
                if RegisterHotKey(ui.main, 2, MOD_NOREPEAT, 27).is_err() {
                    ui.flash("Esc unavailable · try again", true);
                    continue;
                }
                id += 1;
                ui.show("Starting microphone…", 1, 0);
                session = Some(Session {
                    id,
                    start: now,
                    target,
                    gesture: Gesture {
                        mode: if down(desktop::KEY.load(Relaxed) as i32) {
                            Mode::Held
                        } else {
                            Mode::Gap
                        },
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
            } else {
                ui.flash("Click a text field first", true)
            }
        }
        if test {
            if test_at.elapsed() > Duration::from_secs(if test_step == 0 { 90 } else { 10 }) {
                return Err(format!("timeout {test_step} {}", ui.shown));
            }
            let ready = session
                .as_ref()
                .and_then(|s| s.take.as_ref())
                .is_some_and(|t| t.state.frames.load(Relaxed) > 0);
            if GetForegroundWindow() != ui.main {
                if test_step == 0 && test_at.elapsed().as_secs() < 85 {
                    continue;
                }
                let mut class = [0u16; 128];
                let n = GetClassNameW(GetForegroundWindow(), &mut class);
                return Err(format!(
                    "test lost foreground at {test_step}: {} visible={}",
                    String::from_utf16_lossy(&class[..n as usize]),
                    IsWindowVisible(ui.main).as_bool()
                ));
            }
            let key = |code: u16, up: bool| {
                let ev = INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(code),
                            dwFlags: if up {
                                KEYEVENTF_KEYUP
                            } else {
                                KEYBD_EVENT_FLAGS(0)
                            },
                            ..Default::default()
                        },
                    },
                };
                SendInput(&[ev], size_of::<INPUT>() as i32);
            };
            let elapsed = test_at.elapsed().as_millis();
            match test_step {
                0 if elapsed > 300 => {
                    SetFocus(ui.editor);
                    key(119, false);
                    test_step = 1;
                    test_at = now
                }
                1 if (ready && elapsed > 400) || elapsed > 3000 => {
                    let visible = IsWindowVisible(ui.popup).as_bool();
                    key(119, true);
                    if !visible {
                        return Err(format!("overlay hidden {}", ui.shown));
                    }
                    test_step = 2;
                    test_at = now
                }
                2 if session.is_none() => {
                    let mut buf = [0u16; 512];
                    let n = GetWindowTextW(ui.editor, &mut buf);
                    if String::from_utf16_lossy(&buf[..n as usize])
                        != "Please send me the notes before lunch. We can review the report tomorrow morning."
                    {
                        return Err(format!("insertion failed {} length {n}", ui.shown));
                    }
                    if hist.items.len() != 1
                        || initial
                            != windows::Win32::System::DataExchange::GetClipboardSequenceNumber()
                    {
                        return Err("history or clipboard changed unexpectedly".into());
                    }
                    key(119, false);
                    key(119, true);
                    test_step = 3;
                    test_at = now
                }
                3 if elapsed >= 105 => {
                    key(119, false);
                    key(119, true);
                    test_step = 4;
                    test_at = now
                }
                4 if ready && session.as_ref().unwrap().gesture.mode == Mode::HandsFree => {
                    key(27, false);
                    key(27, true);
                    test_step = 5;
                    test_at = now
                }
                5 if session.is_none() => {
                    if hist.items.len() != 1 || ui.shown != "Cancelled" {
                        return Err("escape failed".into());
                    }
                    key(119, false);
                    key(119, true);
                    test_step = 6;
                    test_at = now
                }
                6 if elapsed >= 105 => {
                    key(119, false);
                    key(119, true);
                    test_step = 7;
                    test_at = now
                }
                7 if ready && session.as_ref().unwrap().gesture.mode == Mode::HandsFree => {
                    SetFocus(ui.list);
                    test_step = 8;
                    test_at = now
                }
                8 if elapsed >= 120 => {
                    SetFocus(ui.editor);
                    key(119, false);
                    key(119, true);
                    test_step = 9;
                    test_at = now
                }
                9 if session.is_none() => {
                    if hist.items.len() != 2
                        || !ui.shown.contains("Target changed")
                        || GetWindowTextLengthW(ui.editor) as usize
                            != hist.items[0].encode_utf16().count()
                    {
                        return Err(format!("target guard failed: {}", ui.shown));
                    }
                    if initial != windows::Win32::System::DataExchange::GetClipboardSequenceNumber()
                    {
                        return Err("clipboard changed".into());
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
    }
    if let Some(take) = session.and_then(|s| s.take) {
        take.cancel()
    }
    if state.binding != 0 {
        let _ = UnregisterHotKey(ui.main, state.binding);
    }
    if test {
        Err("test interrupted".into())
    } else {
        Ok(())
    }
}
fn main() {
    unsafe {
        if !cfg!(feature = "selftest") || !std::env::args().any(|v| v == "--self-test") {
            use windows::Win32::System::Threading::CreateMutexW;
            let mutex = CreateMutexW(None, false, w!("Local\\TinyWisprDesktopV6"));
            if mutex.is_err() {
                error("Cannot start TinyWispr.");
                return;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                for _ in 0..40 {
                    let hwnd = FindWindowW(w!("TinyWisprEngineV6"), None);
                    if hwnd.0 != 0 {
                        let _ = PostMessageW(hwnd, WM_APP + 42, WPARAM(0), LPARAM(0));
                        break;
                    }
                    thread::sleep(Duration::from_millis(80));
                }
                return;
            }
            desktop::launch();
            return;
        }
        let result = run(mpsc::channel().1, None);
        if cfg!(feature = "selftest") && std::env::args().any(|v| v == "--self-test") {
            std::fs::write(
                std::env::temp_dir()
                    .join("TinyWisprBuild927")
                    .join("test-result.txt"),
                format!("{result:?}"),
            )
            .unwrap();
            if result.is_err() {
                std::process::exit(1)
            }
        } else if let Err(e) = result {
            error(&e)
        }
    }
}
unsafe fn editor_check(ui: &Ui) -> Result<(), String> {
    let _ = ShowWindow(ui.main, SW_SHOW);
    let _ = SetForegroundWindow(ui.main);
    let clock = Instant::now();
    let pump = || {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    };
    while GetForegroundWindow() != ui.main && clock.elapsed().as_secs() < 60 {
        pump();
        thread::sleep(Duration::from_millis(30))
    }
    SetFocus(ui.editor);
    pump();
    let target = || {
        Target::read()
            .filter(|t| t.focus == ui.editor && t.window == ui.main)
            .ok_or("Test editor does not have focus".to_string())
    };
    let read = || {
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(ui.editor, &mut buf);
        String::from_utf16_lossy(&buf[..n as usize])
    };
    let edit = commands::Plan {
        text: "First\r\nSecond\r\n\r\n• Third".to_string(),
        ..Default::default()
    };
    let undo = commands::Plan {
        undo_previous: true,
        ..Default::default()
    };
    actions::perform(target()?, &edit);
    if read() != edit.text {
        return Err("Formatting failed".into());
    }
    if actions::perform(target()?, &undo).1 || !read().is_empty() {
        return Err("Verified undo failed".into());
    }
    actions::perform(target()?, &edit);
    let _ = SetWindowTextW(ui.editor, w!("Manual edit"));
    if !actions::perform(target()?, &undo).1 || read() != "Manual edit" {
        return Err("Unsafe undo".into());
    }
    let _ = SetWindowTextW(ui.editor, w!(""));
    pump();
    if actions::perform(
        target()?,
        &commands::Plan {
            enter: true,
            ..Default::default()
        },
    )
    .1
    {
        return Err("Enter blocked".into());
    }
    for _ in 0..40 {
        pump();
        if read() == "\r\n" {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(15))
    }
    Err("Enter missing".into())
}
#[test]
fn gestures() {
    let start = Instant::now();
    let mut g = Gesture {
        mode: Mode::Held,
        since: start,
    };
    for (ms, press, held, want) in [
        (60, false, false, Mode::Gap),
        (160, true, true, Mode::Second),
        (200, false, false, Mode::HandsFree),
        (450, true, true, Mode::Finish),
    ] {
        g.tick(press, held, start + Duration::from_millis(ms));
        assert_eq!(g.mode, want)
    }
    let mut g = Gesture {
        mode: Mode::Held,
        since: start,
    };
    g.tick(false, false, start + Duration::from_millis(180));
    assert_eq!(g.mode, Mode::Finish);
}
