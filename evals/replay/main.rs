#![allow(dead_code, unused_imports)]
#[path = "../../src/commands.rs"]
mod commands;
#[path = "../../src/dictionary.rs"]
mod dictionary;
#[path = "../../src/engine.rs"]
mod engine;
#[path = "../../src/personal.rs"]
mod personal;
mod score;
#[path = "../../src/smart.rs"]
mod smart;
// No access to the user's encrypted vocabulary or history in the harness.
mod history {
    pub fn protect(_: &[u8], _: bool) -> Option<Vec<u8>> {
        None
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

use commands::{Transcript, Word};
use score::{Score, mentions, score};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, path::Path, time::Instant};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    group: String,
    spoken: String,
    expected: String,
    #[serde(default)]
    segments: Vec<(usize, String)>,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    enter: bool,
    #[serde(default)]
    edited: bool,
    #[serde(default)]
    undo_previous: bool,
    #[serde(default)]
    blocked: bool,
}
#[derive(Serialize, Deserialize)]
struct ResultRow {
    id: String,
    group: String,
    raw: Score,
    output: Score,
    exact: bool,
    action_ok: bool,
    unexpected_enter: bool,
    names: usize,
    missed: usize,
    extra: usize,
}
fn fixture(case: &Case) -> Result<Transcript, String> {
    let mut t = Transcript {
        words: vec![],
        speech: vec![],
    };
    if case.segments.is_empty() {
        if !case.spoken.is_empty() {
            t.words.push(Word {
                text: case.spoken.clone(),
                start: 0.,
                end: 0.64,
                join: false,
            })
        }
    } else {
        if case.segments.len() > 100
            || case
                .segments
                .iter()
                .map(|(_, s)| s.as_str())
                .collect::<Vec<_>>()
                .join(" ")
                != case.spoken
        {
            return Err("invalid segment transcript".into());
        }
        for (pause, text) in &case.segments {
            if *pause > 1000 || text.trim().is_empty() {
                return Err("invalid segment".into());
            }
            t.speech.extend(std::iter::repeat_n(false, *pause));
            let start = t.speech.len() as f32 * 0.032;
            t.speech.extend([true; 20]);
            t.words.push(Word {
                text: text.clone(),
                start,
                end: start + 0.64,
                join: false,
            });
        }
    }
    Ok(t)
}
fn evaluate(c: Case, t: Transcript) -> ResultRow {
    let raw = score(&c.spoken, &t.raw());
    let mut p = commands::with_preview(t, None);
    p.resolve();
    let mut row = ResultRow {
        id: c.id,
        group: c.group,
        raw,
        output: score(&c.expected, &p.text),
        exact: p.text == c.expected,
        action_ok: (p.enter, p.edited, p.undo_previous, p.blocked)
            == (c.enter, c.edited, c.undo_previous, c.blocked),
        unexpected_enter: p.enter && !c.enter,
        names: 0,
        missed: 0,
        extra: 0,
    };
    for name in c.names {
        let n = mentions(&c.expected, &name);
        let m = mentions(&p.text, &name);
        row.names += n;
        row.missed += n.saturating_sub(m);
        row.extra += m.saturating_sub(n);
    }
    row
}
fn run() -> Result<bool, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 1 {
        return Err("usage: TinyWispr-Eval SUITE.json".into());
    }
    let path = Path::new(&args[0]);
    let cases: Vec<Case> =
        serde_json::from_slice(&fs::read(path).map_err(|_| "cannot read suite")?)
            .map_err(|e| format!("invalid suite at line {}", e.line()))?;
    if cases.is_empty() {
        return Err("empty suite".into());
    }
    let mut ids = HashSet::new();
    let mut rows = vec![];
    for c in cases {
        if [&c.id, &c.group].iter().any(|s| {
            s.is_empty()
                || s.len() > 64
                || !s
                    .bytes()
                    .all(|v| v.is_ascii_alphanumeric() || b"_-".contains(&v))
        }) || !ids.insert(c.id.clone())
        {
            return Err("invalid ID, group or duplicate case".into());
        }
        let t = fixture(&c)?;
        rows.push(evaluate(c, t));
    }
    println!("{}", serde_json::to_string_pretty(&rows).unwrap());
    Ok(rows.iter().all(|r| r.exact && r.action_ok))
}
fn main() {
    match run() {
        Ok(true) => (),
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2)
        }
    }
}
