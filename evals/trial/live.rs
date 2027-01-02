use super::*;
use std::sync::OnceLock;
#[derive(serde::Deserialize)]
struct Prompt<'a> {
    id: &'a str,
    group: &'a str,
    spoken: &'a str,
    #[serde(default, borrow)]
    names: Vec<&'a str>,
}
struct Bank {
    ids: Vec<String>,
    lines: Vec<(&'static str, &'static str)>,
    names: Vec<&'static str>,
}
static LIVE: OnceLock<Bank> = OnceLock::new();
pub fn init() {
    let prompts: Vec<Prompt<'static>> =
        serde_json::from_str(include_str!("../replay/speech.template.json"))
            .expect("embedded live bank");
    use sha2::{Digest, Sha256};
    let revision = format!(
        "{:x}",
        Sha256::digest(include_bytes!("../replay/speech.template.json"))
    );
    let mut ids = Vec::new();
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
        let key = format!("{revision}/{}", p.id);
        assert!(!ids.contains(&key));
        ids.push(key);
        lines.push((label, p.spoken));
        names.extend(p.names);
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(lines.len(), 60);
    assert!(LIVE.set(Bank { lines, names, ids }).is_ok());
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
    for (i, (_, line)) in lines().iter().enumerate() {
        assert_eq!(review(i, line), None);
        assert!(key(i).is_some());
    }
    assert_ne!(key(0), key(1));
    assert!(review(30, lines()[31].1).is_some());
    assert!(review(34, lines()[33].1).is_some());
    assert!(review(31, "completely unrelated phrase").is_some());
    assert!(review(0, "").is_none());
    assert!(review(1, lines()[0].1).is_none());
    let dir = std::env::temp_dir().join(format!("live60-verify-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut rows = Vec::new();
    for (i, (g, s)) in lines().iter().enumerate() {
        rows.push(Row {
            prompt_id: key(i),
            reviewed: false,
            group: g.to_string(),
            raw: score(s, s),
            final_: score(s, s),
            delay: Some(125),
            held: 1000,
            empty: false,
            failed: false,
            command: false,
        });
        save_progress(&dir, &rows, 0).unwrap();
        assert_eq!(resume(&dir).unwrap().0.len(), i + 1);
    }
    rows[0].prompt_id = key(1);
    save_progress(&dir, &rows, 0).unwrap();
    assert!(resume(&dir).is_err());
    rows[0].prompt_id = None;
    save_progress(&dir, &rows, 0).unwrap();
    assert!(resume(&dir).is_err());
    for name in ["trial-current.json", "Voice-trial-current-results.txt"] {
        std::fs::remove_file(dir.join(name)).unwrap()
    }
    std::fs::remove_dir(dir).unwrap();
}

pub fn key(index: usize) -> Option<String> {
    LIVE.get().map(|bank| bank.ids[index].clone())
}
/// Use only pre-cleanup words. A different speaking mode can have the same
/// text. Never remap answers automatically or drop bad recognitions.
pub fn review(index: usize, raw: &str) -> Option<String> {
    if !active() || raw.trim().is_empty() {
        return None;
    }
    let reference = lines()[index].1;
    let current = score(reference, raw);
    if current.errors() * 2 < current.n {
        return None;
    }
    let best = lines()
        .iter()
        .enumerate()
        .filter(|(_, (_, line))| *line != reference)
        .map(|(i, (_, line))| (i, score(line, raw)))
        .min_by_key(|(i, s)| (s.errors(), i.abs_diff(index)));
    if let Some((other, s)) = best {
        if s.errors() * 3 <= s.n && s.errors() + 2 <= current.errors() {
            return Some(format!(
                "Sounds closer to line {}. Check line {} before saving.",
                other + 1,
                index + 1
            ));
        }
    }
    (current.errors() * 4 >= current.n * 3)
        .then(|| format!("Low match. Did you read line {}?", index + 1))
}
