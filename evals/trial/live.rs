use super::*;
use std::sync::OnceLock;
#[derive(serde::Deserialize)]
struct Prompt<'a> {
    group: &'a str,
    spoken: &'a str,
    #[serde(default, borrow)]
    names: Vec<&'a str>,
}
struct Bank {
    lines: Vec<(&'static str, &'static str)>,
    names: Vec<&'static str>,
}
static LIVE: OnceLock<Bank> = OnceLock::new();
pub fn init() {
    let prompts: Vec<Prompt<'static>> =
        serde_json::from_str(include_str!("../replay/speech.template.json"))
            .expect("embedded live bank");
    let mut lines = Vec::new();
    let mut names = Vec::new();
    for p in prompts {
        let label = match p.group {
            "normal" => "Everyday",
            "fast" => "Fast",
            "whisper" => "Whisper",
            "technical" => "Difficult words",
            "names" => "Names",
            "literal" => "Literal",
            _ => panic!("unknown prompt group"),
        };
        lines.push((label, p.spoken));
        names.extend(p.names);
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(lines.len(), 60);
    assert!(LIVE.set(Bank { lines, names }).is_ok());
}
pub fn active() -> bool {
    LIVE.get().is_some()
}
pub fn lines() -> &'static [(&'static str, &'static str)] {
    LIVE.get().map_or(&LINES[..], |b| &b.lines)
}
pub fn names() -> &'static [&'static str] {
    LIVE.get().map_or(&NAMES[..], |b| &b.names)
}
pub fn verify() {
    assert_eq!(
        lines()
            .iter()
            .map(|(_, s)| score(s, s).names)
            .sum::<usize>(),
        17
    );
    for triple in lines()[..30].chunks_exact(3) {
        assert_eq!(triple[0].1, triple[1].1);
        assert_eq!(triple[1].1, triple[2].1);
    }
    assert_eq!(score(lines()[0].1, "").errors(), tokens(lines()[0].1).len());
}
