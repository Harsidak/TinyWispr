use crate::history::protect;
use std::{
    collections::HashMap,
    path::Path,
    sync::{OnceLock, RwLock},
};
pub const DEFAULT: &str = r#"TinyWispr | tiny whisper | tiny wispr
OrbitDesk | orbit desk
Northwind | north wind
Juniper
flabbergasted
articulation
negotiation

review my code => Review this code for bugs, edge cases, and performance issues. Suggest the smallest safe fix.
explain simply => Explain this in plain English with one concrete example."#;
pub struct Rules {
    pub source: String,
    pub words: Vec<String>,
    aliases: HashMap<String, usize>,
    snippets: HashMap<String, String>,
}
static CURRENT: OnceLock<RwLock<Rules>> = OnceLock::new();
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleanup() {
        let r = Rules::parse(DEFAULT).unwrap();
        for (s, e) in [
            ("um, please send the, the report", "Please send the report."),
            ("i, uh, need to go", "I need to go."),
            ("I think, I think it works.", "I think it works."),
            ("Meet me at five, no, at six.", "Meet me at 6."),
            ("at 5, no, at 6", "At 6"),
            ("Call on Tuesday, no, on Wednesday.", "Call on Wednesday."),
            (
                "There is no reason to cancel.",
                "There is no reason to cancel.",
            ),
            ("It was very, very quiet.", "It was very, very quiet."),
            ("We had had enough.", "We had had enough."),
            ("Would you, would you check this?", "Would you check this?"),
            ("Send your your notes.", "Send your notes."),
            (
                "That that happened is clear.",
                "That that happened is clear.",
            ),
            (
                "We can park near the entrance.",
                "We can park near the entrance.",
            ),
            (
                "The negotiations were successful.",
                "The negotiations were successful.",
            ),
            (
                "Their articulation is clear.",
                "Their articulation is clear.",
            ),
            ("They negotiated at length.", "They negotiated at length."),
            ("I think, um, we should wait.", "I think we should wait."),
            ("Open orbit desk.", "Open OrbitDesk."),
            ("Start tiny whisper.", "Start TinyWispr."),
            ("Please open north wind.", "Please open Northwind."),
            (
                "I need a new line of credit.",
                "I need a new line of credit.",
            ),
            ("Uh, um.", ""),
            ("Can you review my code?", "Can you review my code?"),
            (
                "Review my code.",
                "Review this code for bugs, edge cases, and performance issues. Suggest the smallest safe fix.",
            ),
            (
                "Click https://example.com/path?test=1.",
                "Click https://example.com/path?test=1.",
            ),
        ] {
            assert_eq!(r.clean(s), e, "{s}")
        }
    }
    #[test]
    fn snippets() {
        let r =
            Rules::parse("my greeting => Hi!\\npress enter\nhello there => my greeting").unwrap();
        assert_eq!(r.clean("My greeting."), "Hi!\r\npress enter");
        assert_eq!(r.clean("Hello there!"), "my greeting");
        assert!(Rules::parse("press enter => no").is_err());
        assert!(Rules::parse("My Alias\nmy alias => no").is_err());
        assert!(Rules::parse("one => Hello\nOne => Hi").is_err());
    }
    #[test]
    fn encrypted_edits() {
        let file =
            std::env::temp_dir().join(format!("tinywispr-test-{}.dpapi", std::process::id()));
        load(&file).unwrap();
        save(&file, "Sequoia | se quoia\r\nmy test => Hello").unwrap();
        save(&file, "Sequoia | se quoia\r\nmy test => Updated").unwrap();
        let bytes = std::fs::read(&file).unwrap();
        assert!(!bytes.windows(7).any(|x| x == b"Updated"));
        let saved = String::from_utf8(protect(&bytes, false).unwrap()).unwrap();
        assert_eq!(Rules::parse(&saved).unwrap().clean("My test."), "Updated");
        assert_eq!(rules().clean("Se quoia."), "Sequoia.");
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn bias_comparison() {
        let fixtures = std::env::var_os("TINYFLOW_FIXTURES").unwrap_or_else(|| ".".into());
        let root = std::path::Path::new(&fixtures);
        if !root.join("case0.wav").exists() {
            return;
        }
        use crate::engine::{SpeechEngine, Tiny};
        let engine = Tiny::load(
            &std::env::var_os("TINYFLOW_MODELS")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| root.join("models")),
        )
        .unwrap();
        let rules = Rules::parse(DEFAULT).unwrap();
        let hints: Vec<_> = rules.words.iter().map(String::as_str).collect();
        for i in 0..10 {
            let mut f = hound::WavReader::open(root.join(format!("case{i}.wav"))).unwrap();
            let mut session = engine.start(&hints).unwrap();
            let pcm: Vec<_> = f
                .samples::<i16>()
                .map(|s| s.unwrap() as f32 / 32768.)
                .collect();
            for part in pcm.chunks(320) {
                session.feed(part)
            }
            let raw = session.finish().raw();
            println!("{}  {}  ->  {}", i, raw, rules.clean(&raw));
        }
    }
}
pub fn rules() -> std::sync::RwLockReadGuard<'static, Rules> {
    CURRENT
        .get_or_init(|| RwLock::new(Rules::parse(DEFAULT).unwrap()))
        .read()
        .unwrap()
}
pub fn load(path: &Path) -> Result<(), String> {
    let text = if path.exists() {
        let bytes = std::fs::read(path).map_err(|_| "Cannot read personal vocabulary")?;
        String::from_utf8(protect(&bytes, false).ok_or("Cannot unlock personal vocabulary")?)
            .map_err(|_| "Invalid personal vocabulary")?
    } else {
        DEFAULT.into()
    };
    let r = Rules::parse(&text)?;
    let _ = CURRENT.set(RwLock::new(r));
    Ok(())
}
pub fn save(path: &Path, s: &str) -> Result<(), String> {
    let next = Rules::parse(s)?;
    let bytes = protect(next.source.as_bytes(), true).ok_or("Encryption failed")?;
    let tmp = path.with_extension("partial");
    std::fs::write(&tmp, bytes)
        .and_then(|_| std::fs::rename(&tmp, path))
        .map_err(|_| "Could not save vocabulary")?;
    *CURRENT.get().unwrap().write().unwrap() = next;
    Ok(())
}
fn norm(s: &str) -> String {
    s.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}
fn key(s: &str) -> String {
    s.split_whitespace().map(norm).collect::<Vec<_>>().join(" ")
}
fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
pub fn dist(a: &str, b: &str) -> usize {
    let mut row: Vec<usize> = (0..=b.chars().count()).collect();
    for (i, c) in a.chars().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, d) in b.chars().enumerate() {
            let prev = row[j + 1];
            row[j + 1] = (row[j] + 1).min(prev + 1).min(diag + usize::from(c != d));
            diag = prev
        }
    }
    *row.last().unwrap()
}
fn number(s: &str) -> Option<String> {
    let names = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    if let Some(i) = names.iter().position(|&x| x == s) {
        return Some(i.to_string());
    }
    if s.parse::<u16>().is_ok() {
        return Some(s.into());
    }
    let (h, m) = s.split_once(':')?;
    (m.len() == 2 && h.parse::<u8>().ok()? < 24 && m.parse::<u8>().ok()? < 60).then(|| s.to_owned())
}
fn day(s: &str) -> bool {
    matches!(
        s,
        "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
    )
}
fn cap(s: &str) -> String {
    let mut t = s.chars();
    match t.next() {
        Some(c) => c.to_uppercase().to_string() + t.as_str(),
        None => String::new(),
    }
}
fn border(s: &str) -> bool {
    s.ends_with(['.', '?', '!', ';', ':'])
}
fn split_word(s: &str) -> (&str, &str, &str) {
    let start = s.find(char::is_alphanumeric).unwrap_or(s.len());
    let end = s
        .trim_end_matches(|c: char| !c.is_alphanumeric())
        .len()
        .max(start);
    (&s[..start], &s[start..end], &s[end..])
}
impl Rules {
    pub fn conflicts(&self, x: &str, y: &str) -> bool {
        [key(x), key(y)]
            .iter()
            .any(|k| self.aliases.contains_key(k) || self.snippets.contains_key(k))
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut r = Self {
            source: s.replace("\r\n", "\n"),
            words: vec![],
            aliases: HashMap::new(),
            snippets: HashMap::new(),
        };
        if s.len() > 64000 {
            return Err("Vocabulary too large".into());
        }
        for (i, row) in s.lines().enumerate() {
            let row = row.trim();
            if row.is_empty() {
                continue;
            }
            let bad = || format!("Line {}: duplicate or invalid phrase", i + 1);
            if let Some((trigger, body)) = row.split_once("=>") {
                let k = key(trigger);
                if k.is_empty()
                    || k.len() > 100
                    || body.trim().is_empty()
                    || body.len() > 8000
                    || r.aliases.contains_key(&k)
                    || r.snippets.contains_key(&k)
                    || matches!(
                        &*k,
                        "press enter"
                            | "new line"
                            | "new paragraph"
                            | "scratch that"
                            | "undo that"
                            | "bullet point"
                    )
                {
                    return Err(bad());
                }
                r.snippets.insert(k, body.trim().replace("\\n", "\r\n"));
            } else {
                let mut parts = row.split('|').map(str::trim);
                let canonical = parts.next().unwrap();
                if r.words.len() >= 128 {
                    return Err("Maximum 128 dictionary entries".into());
                }
                let index = r.words.len();
                for alias in std::iter::once(canonical).chain(parts) {
                    let k = key(alias);
                    if k.is_empty()
                        || k.len() > 80
                        || k.split_whitespace().count() > 5
                        || alias.contains(['=', '\t'])
                        || r.snippets.contains_key(&k)
                        || r.aliases.insert(k, index).is_some()
                    {
                        return Err(bad());
                    }
                }
                r.words.push(canonical.to_owned());
            }
        }
        Ok(r)
    }
    // Never guess a short name or break ties. Exact aliases may include spaces.
    fn fuzzy(&self, token: &str) -> Option<usize> {
        if !token.chars().all(char::is_alphabetic) || !(6..=32).contains(&token.len()) {
            return None;
        }
        let mut best = None;
        let mut score = 999;
        let mut next = 999;
        for (id, word) in self.words.iter().enumerate() {
            let w = compact(word);
            if token.strip_suffix('s') == Some(&w) || w.strip_suffix('s') == Some(token) {
                continue;
            }
            if word.chars().all(char::is_lowercase) && token.ends_with('s') {
                continue;
            }
            if w.len() < 6
                || w.as_bytes().first() != token.as_bytes().first()
                || w.len().abs_diff(token.len()) > 2
            {
                continue;
            }
            let d = dist(token, &w);
            if d < score {
                next = score;
                score = d;
                best = Some(id)
            } else {
                next = next.min(d)
            }
        }
        if score <= if token.len() >= 11 { 2 } else { 1 }
            && next >= score + 2
            && crate::dictionary::misspelled(token)
        {
            best
        } else {
            None
        }
    }
    pub fn is_expansion(&self, s: &str) -> bool {
        self.snippets.values().any(|v| v == s)
    }
    pub fn clean(&self, input: &str) -> String {
        if let Some(saved) = self.snippets.get(&key(input)) {
            return saved.clone();
        }
        let Some(d) = crate::dictionary::active() else {
            return self.cleanup(input);
        };
        let (line, protected) = d.replace(input);
        let mut result = self.cleanup(&line);
        for (k, v) in protected {
            result = result.replace(&k, &v);
        }
        result
    }
    fn cleanup(&self, input: &str) -> String {
        let mut tokens: Vec<String> = Vec::new();
        let raw: Vec<_> = input.split_whitespace().collect();
        for (i, &s) in raw.iter().enumerate() {
            let k = norm(s);
            if matches!(&*k, "um" | "uh") && !s.starts_with(['"', '“']) && !(s == "UM" || s == "UH")
            {
                if border(s) && tokens.last().is_some_and(|x| !border(x)) {
                    let last = tokens.last_mut().unwrap();
                    if last.ends_with(',') {
                        last.pop();
                    }
                    last.push(s.chars().last().unwrap());
                    continue;
                }
                if i > 0 && tokens.last().is_some_and(|x| x.ends_with(',')) {
                    tokens.last_mut().unwrap().pop();
                }
                continue;
            }
            if let Some(prev) = tokens.last() {
                if !border(prev)
                    && norm(prev) == k
                    && matches!(
                        &*k,
                        "i" | "the"
                            | "a"
                            | "an"
                            | "my"
                            | "we"
                            | "you"
                            | "they"
                            | "please"
                            | "to"
                            | "and"
                            | "can"
                            | "let's"
                            | "it"
                            | "of"
                            | "for"
                            | "our"
                            | "their"
                            | "your"
                            | "from"
                            | "with"
                            | "should"
                            | "could"
                            | "would"
                    )
                {
                    tokens.pop();
                }
            }
            tokens.push(s.into());
            for size in (2..=4).rev() {
                let n = tokens.len();
                if n < size * 2 {
                    continue;
                }
                let a = n - size * 2;
                let left = &tokens[a..a + size];
                let right = &tokens[a + size..];
                if !left.iter().any(|s| border(s))
                    && matches!(
                        &*norm(&left[0]),
                        "i" | "we"
                            | "please"
                            | "can"
                            | "let's"
                            | "could"
                            | "the"
                            | "send"
                            | "open"
                            | "give"
                            | "would"
                            | "should"
                            | "do"
                            | "did"
                            | "is"
                            | "are"
                            | "will"
                            | "what"
                            | "when"
                            | "where"
                    )
                    && left.iter().zip(right).all(|(l, r)| norm(l) == norm(r))
                {
                    tokens.drain(a..a + size);
                    break;
                }
            }
            // Collapse explicit repeated-slot repairs, preserving genuine negation.
            let n = tokens.len();
            if n >= 5 {
                let a = n - 5;
                let p = norm(&tokens[a]);
                let old = norm(&tokens[a + 1]);
                let new = norm(&tokens[a + 4]);
                if p == norm(&tokens[a + 3])
                    && norm(&tokens[a + 2]) == "no"
                    && !tokens[a..a + 4].iter().any(|s| border(s))
                    && ((p == "at" && number(&old).is_some() && number(&new).is_some())
                        || (p == "on" && day(&old) && day(&new)))
                {
                    let (_, _, suffix) = split_word(&tokens[a + 4]);
                    let val = if p == "at" {
                        number(&new).unwrap()
                    } else {
                        cap(&new)
                    };
                    let final_word = val + suffix;
                    tokens.truncate(a + 1);
                    tokens.push(final_word);
                }
            }
        }
        let phrase = tokens.join(" ");
        if let Some(saved) = self.snippets.get(&key(&phrase)) {
            return saved.clone();
        }
        let mut out: Vec<String> = vec![];
        let mut i = 0;
        let mut start = true;
        while i < tokens.len() {
            let original = &tokens[i];
            let (prefix, core, _) = split_word(original);
            let mut matched = None;
            for count in (1..=(tokens.len() - i).min(5)).rev() {
                let group = &tokens[i..i + count];
                if group[..count - 1]
                    .iter()
                    .any(|s| s.ends_with(|c: char| !c.is_alphanumeric()))
                {
                    continue;
                }
                if let Some(&id) = self.aliases.get(&key(&group.join(" "))) {
                    matched = Some((id, count));
                    break;
                }
            }
            if matched.is_none() {
                matched = self.fuzzy(&core.to_lowercase()).map(|id| (id, 1))
            }
            let word = if let Some((id, count)) = matched {
                i += count;
                let (_, _, end) = split_word(&tokens[i - 1]);
                let value = &self.words[id];
                let value = if start && value.to_lowercase() == *value {
                    cap(value)
                } else {
                    value.clone()
                };
                format!("{prefix}{value}{end}")
            } else {
                i += 1;
                if (start || core == "i") && core.chars().all(char::is_alphabetic) {
                    format!("{prefix}{}{}", cap(core), split_word(original).2)
                } else {
                    original.clone()
                }
            };
            start = word.ends_with(['.', '?', '!']);
            out.push(word)
        }
        let mut result = out.join(" ");
        if out.len() >= 3 && result.ends_with(char::is_alphanumeric) {
            result.push('.')
        }
        result
    }
}
