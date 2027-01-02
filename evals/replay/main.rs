#![allow(dead_code, unused_imports)]
mod audio;
#[path = "../../src/commands.rs"]
mod commands;
mod compare;
#[path = "../../src/dictionary.rs"]
mod dictionary;
#[path = "../../src/engine.rs"]
mod engine;
#[path = "../../src/personal.rs"]
mod personal;
mod report;
mod score;
#[path = "../../src/smart.rs"]
mod smart;
mod windows_lab;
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
    #[serde(default)]
    wav: Option<String>,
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
    duration_ms: Option<u64>,
    finish_us: Option<u64>,
    decode_us: Option<u64>,
    id: String,
    group: String,
    raw: Score,
    output: Score,
    exact: bool,
    action_ok: bool,
    unexpected_enter: bool,
    terminal_mark_or_case_only: bool,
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
        duration_ms: None,
        finish_us: None,
        decode_us: None,
        id: c.id,
        group: c.group,
        raw,
        output: score(&c.expected, &p.text),
        exact: p.text == c.expected,
        terminal_mark_or_case_only: p.text != c.expected
            && p.text
                .trim_end_matches(['.', '?', '!'])
                .eq_ignore_ascii_case(c.expected.trim_end_matches(['.', '?', '!'])),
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
    if args.len() == 2 && args[0] == "bench-pipe" {
        return audio::worker(Path::new(&args[1]));
    }
    if args.len() == 1 && args[0] == "notepad" {
        return windows_lab::notepad();
    }
    if args.len() == 1 && args[0] == "windows" {
        return windows_lab::run();
    }
    if args.first().is_some_and(|a| a == "compare") {
        if args.len() != 3 {
            return Err("usage: TinyWispr-Eval compare BEFORE.json AFTER.json".into());
        }
        let d = compare::compare(
            &compare::read(Path::new(&args[1]))?,
            &compare::read(Path::new(&args[2]))?,
        )?;
        println!("{}", serde_json::to_string_pretty(&d).unwrap());
        return Ok(d.clean());
    }
    if !(1..=2).contains(&args.len()) {
        return Err("usage: TinyWispr-Eval SUITE.json [MODEL_DIR]".into());
    }
    let path = Path::new(&args[0]);
    use sha2::{Digest, Sha256};
    if fs::metadata(path).map_err(|_| "missing suite")?.len() > 16_000_000 {
        return Err("suite too large".into());
    }
    let bytes = fs::read(path).map_err(|_| "cannot read suite")?;
    let mut digest = Sha256::new();
    digest.update(&bytes);
    let cases: Vec<Case> = serde_json::from_slice(&bytes)
        .map_err(|e| format!("invalid suite at line {}", e.line()))?;
    if cases.len() > 10000 {
        return Err("too many cases".into());
    }
    if cases.is_empty() {
        return Err("empty suite".into());
    }
    let model = if cases.iter().any(|c| c.wav.is_some()) {
        Some(engine::Tiny::load(Path::new(
            args.get(1).ok_or("provide a local model directory")?,
        ))?)
    } else {
        None
    };
    let mut ids = HashSet::new();
    let mut rows = vec![];
    for c in cases {
        if c.expected.len() > 8192
            || c.spoken.len() > 8192
            || c.names.len() > 128
            || c.names.iter().any(|s| s.len() > 256 || mentions(s, s) == 0)
            || c.names.iter().collect::<HashSet<_>>().len() != c.names.len()
        {
            return Err("invalid reference or names".into());
        }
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
        if let Some(file) = &c.wav {
            if !c.segments.is_empty() {
                return Err("WAV and segments cannot be combined".into());
            }
            let sample = audio::decode(
                model.as_ref().unwrap(),
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
                file,
            )?;
            digest.update(sample.digest.as_bytes());
            let mut row = evaluate(c, sample.transcript);
            row.duration_ms = Some(sample.duration_ms);
            row.finish_us = Some(sample.finish_us);
            row.decode_us = Some(sample.decode_us);
            rows.push(row);
        } else {
            let t = fixture(&c)?;
            rows.push(evaluate(c, t));
        }
    }
    let pass = rows.iter().all(|r| r.exact && r.action_ok);
    let report = report::report(rows, format!("{:x}", digest.finalize()))?;
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(pass)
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
