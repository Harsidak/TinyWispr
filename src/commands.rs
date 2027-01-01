use crate::personal;
#[derive(Default, Debug)]
pub struct Plan {
    pub text: String,
    pub enter: bool,
    pub blocked: bool,
    pub edited: bool,
    pub undo_previous: bool,
    pub choice: Option<crate::smart::Choice>,
}
impl Plan {
    pub fn resolve(&mut self) {
        if let Some(c) = self.choice.take() {
            self.text = c.pick();
        }
    }
}
pub struct Word {
    pub text: String,
    pub start: f32,
    pub end: f32,
    pub join: bool,
}
pub struct Transcript {
    pub words: Vec<Word>,
    pub speech: Vec<bool>,
}
impl Transcript {
    pub fn raw(&self) -> String {
        render(&self.words)
    }
}
fn render(words: &[Word]) -> String {
    let mut line = String::new();
    for w in words {
        if !line.is_empty() && !w.join {
            line.push(' ')
        }
        line.push_str(&w.text)
    }
    line
}
#[derive(PartialEq, Debug, Copy, Clone)]
enum Cmd {
    Line,
    Paragraph,
    Bullet,
    Scratch,
    Undo,
    Enter,
}
fn command(text: &str) -> Option<Cmd> {
    let key = text
        .trim()
        .trim_end_matches(['.', ',', '!', '?'])
        .to_ascii_lowercase();
    match key.as_str() {
        "new line" => Some(Cmd::Line),
        "new paragraph" => Some(Cmd::Paragraph),
        "bullet point" => Some(Cmd::Bullet),
        "scratch that" => Some(Cmd::Scratch),
        "undo that" => Some(Cmd::Undo),
        "press enter" => Some(Cmd::Enter),
        _ => None,
    }
}
// 15 complete 32 ms Silero frames. Group words using the middle of observed
// silence, never a comma or an ASR sentence boundary. Ignore empty regions.
const QUIET: usize = 15;
fn phrases(t: &Transcript) -> Vec<(String, Option<Cmd>)> {
    if t.words.is_empty() {
        return vec![];
    }
    let mut spans: Vec<(usize, usize)> = vec![];
    for (i, &voice) in t.speech.iter().enumerate() {
        if !voice {
            continue;
        }
        if let Some((_, end)) = spans.last_mut() {
            if i - *end < QUIET {
                *end = i + 1;
                continue;
            }
        }
        spans.push((i, i + 1))
    }
    if spans.is_empty()
        || t.words
            .iter()
            .any(|w| !w.start.is_finite() || !w.end.is_finite() || w.start < 0. || w.end < w.start)
        || t.words.windows(2).any(|w| w[1].start < w[0].start)
    {
        return vec![(t.raw(), None)];
    }
    let mut first = 0;
    let mut output = vec![];
    for (i, &(a, b)) in spans.iter().enumerate() {
        let edge = spans
            .get(i + 1)
            .map_or(f32::INFINITY, |(c, _)| (b + c) as f32 * 0.016);
        let mut last = first;
        while last < t.words.len() && (t.words[last].start + t.words[last].end) * 0.5 < edge {
            last += 1
        }
        if last > first {
            let group = &t.words[first..last];
            let text = render(group);
            let front = group[0].start;
            let tail = group.last().unwrap().end;
            let start = a as f32 * 0.032;
            let end = b as f32 * 0.032;
            let aligned = (front - start).abs() <= 0.40
                && (tail - end).abs() <= 0.55
                && front >= 0.45
                && end - start >= 0.16;
            let action = if a >= QUIET && aligned {
                command(&text)
            } else {
                None
            };
            output.push((text, action));
            first = last;
        }
    }
    output
}
#[derive(Clone)]
enum Part {
    Prose(String),
    Break(&'static str),
}
#[cfg(test)]
pub fn plan(t: Transcript) -> Plan {
    with_preview(t, None)
}
pub fn with_preview(t: Transcript, mut early: Option<crate::smart::Choice>) -> Plan {
    let groups = phrases(&t);
    let auto = groups.iter().all(|(_, cmd)| cmd.is_none());
    let mut p = Plan::default();
    let mut parts = Vec::<Part>::new();
    let mut removed: Vec<(usize, Vec<Part>)> = vec![];
    let mut last_op_was_scratch = false;
    for (i, (s, c)) in groups.iter().enumerate() {
        match c {
            None => parts.push(Part::Prose(s.clone())),
            Some(Cmd::Line) => parts.push(Part::Break("\r\n")),
            Some(Cmd::Paragraph) => parts.push(Part::Break("\r\n\r\n")),
            Some(Cmd::Bullet) => parts.push(Part::Break("• ")),
            Some(Cmd::Scratch) => {
                p.edited = true;
                if let Some(mut at) = parts.iter().rposition(|x| matches!(x, Part::Prose(_))) {
                    while at > 0 && matches!(parts[at - 1], Part::Break(_)) {
                        at -= 1
                    }
                    removed.push((at, parts.split_off(at)));
                    last_op_was_scratch = true;
                    continue;
                }
            }
            Some(Cmd::Undo) => {
                p.edited = true;
                if last_op_was_scratch && !removed.is_empty() {
                    let (_, v) = removed.pop().unwrap();
                    parts.extend(v)
                } else if parts.pop().is_none() && groups.len() == 1 {
                    p.undo_previous = true
                }
            }
            Some(Cmd::Enter) => {
                if i + 1 != groups.len() || p.enter || p.blocked {
                    p.blocked = true;
                    p.enter = false
                } else {
                    p.enter = true
                }
            }
        }
        last_op_was_scratch = false;
    }
    let rules = personal::rules();
    let mut run = vec![];
    for item in parts.into_iter().chain([Part::Break("")]) {
        match item {
            Part::Prose(s) => run.push(s),
            Part::Break(b) => {
                if !run.is_empty() {
                    p.text.push_str(&rules.clean(&run.join(" ")));
                    if auto && !rules.is_expansion(&p.text) {
                        p.choice = crate::smart::choose(&p.text, early.take());
                    }
                    run.clear()
                }
                if b == "• " && !p.text.is_empty() && !p.text.ends_with('\n') {
                    p.text.push_str("\r\n")
                }
                p.text.push_str(b)
            }
        }
    }
    p
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fake(groups: &[&str], pause: usize) -> Transcript {
        let mut t = Transcript {
            words: vec![],
            speech: vec![],
        };
        for s in groups {
            t.speech.extend(vec![false; pause]);
            let start = t.speech.len() as f32 * 0.032;
            t.speech.extend([true; 20]);
            t.words.push(Word {
                text: s.to_string(),
                start,
                end: start + 0.64,
                join: false,
            });
        }
        t
    }
    #[test]
    fn gate() {
        for cmd in [
            "new line",
            "new paragraph",
            "bullet point",
            "scratch that",
            "undo that",
            "press enter",
        ] {
            for pause in [0, 9, 14] {
                let p = plan(fake(&[cmd], pause));
                assert!(!p.enter && !p.edited && p.text.to_lowercase() == cmd)
            }
            assert!(phrases(&fake(&[cmd], 15))[0].1.is_some());
            for s in [
                format!("please {cmd}"),
                format!("{cmd} now"),
                format!("um {cmd}"),
            ] {
                assert!(phrases(&fake(&[&s], 24))[0].1.is_none())
            }
        }
        assert!(!plan(fake(&["press enter", "more"], 20)).enter);
        assert!(!plan(fake(&["press enter", "press enter"], 20)).enter);
        assert!(!plan(fake(&["please", "press enter"], 6)).enter);
        assert!(plan(fake(&["okay", "press enter"], 20)).enter);
        assert_eq!(
            plan(fake(
                &[
                    "alpha",
                    "new line",
                    "beta",
                    "new paragraph",
                    "bullet point",
                    "gamma"
                ],
                20
            ))
            .text,
            "Alpha\r\nBeta\r\n\r\n• Gamma"
        );
        assert_eq!(
            plan(fake(&["alpha", "beta", "scratch that"], 20)).text,
            "Alpha"
        );
        assert_eq!(
            plan(fake(
                &["alpha", "new line", "beta", "scratch that", "undo that"],
                20
            ))
            .text,
            "Alpha\r\nBeta"
        );
        assert!(plan(fake(&["undo that"], 20)).undo_previous);
    }
    #[test]
    fn speech_fixtures() {
        use crate::engine::{SpeechEngine, Tiny};
        let fixtures = std::env::var_os("TINYFLOW_FIXTURES").unwrap_or_else(|| ".".into());
        let root = std::path::Path::new(&fixtures);
        if !root.join("new line.wav").exists() {
            return;
        }
        let model = Tiny::load(
            &std::env::var_os("TINYFLOW_MODELS")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| root.join("models")),
        )
        .unwrap();
        let mut missed = vec![];
        for s in [
            "new line",
            "new paragraph",
            "bullet point",
            "scratch that",
            "undo that",
            "press enter",
            "please press enter to continue",
            "I need a new line of credit",
            "combo",
        ] {
            let mut asr = model
                .start(
                    &personal::rules()
                        .words
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>(),
                )
                .unwrap();
            let combo = [
                "First item",
                "new line",
                "Second item",
                "scratch that",
                "undo that",
            ];
            for name in if s == "combo" {
                &combo[..]
            } else {
                std::slice::from_ref(&s)
            } {
                let mut f = hound::WavReader::open(root.join(format!("{name}.wav"))).unwrap();
                let samples = f
                    .samples::<i16>()
                    .map(|v| v.unwrap() as f32 / 32768.)
                    .collect::<Vec<_>>();
                for _ in 0..45 {
                    asr.feed(&[0.; 320])
                }
                for part in samples.chunks(320) {
                    asr.feed(part)
                }
            }
            let t = asr.finish();
            let ph = phrases(&t);
            let p = plan(t);
            println!("{s}: {ph:?} -> {p:?}");
            if s == "combo" {
                if ph.iter().filter(|x| x.1.is_some()).count() != 3 || !p.text.contains("\r\n") {
                    missed.push(s)
                }
            } else if ph.first().and_then(|x| x.1) != command(s) {
                missed.push(s)
            }
        }
        assert!(missed.is_empty(), "{missed:?}")
    }
}
