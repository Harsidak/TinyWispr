use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::OnceLock,
};
use windows::{
    Win32::{Globalization::*, System::Com::*},
    core::{PCWSTR, w},
};
struct Rule {
    write: String,
    near: Vec<String>,
}
pub struct Dictionary {
    rules: HashMap<String, Rule>,
    known: Vec<String>,
    max: usize,
}
static ACTIVE: OnceLock<std::sync::RwLock<Dictionary>> = OnceLock::new();
pub fn load(path: &Path) -> Result<(), String> {
    let source = std::fs::read_to_string(path).map_err(|_| "Cannot read dictionary.json")?;
    let d = Dictionary::parse(&source)?;
    if let Some(active) = ACTIVE.get() {
        *active.write().unwrap() = d
    } else {
        let _ = ACTIVE.set(std::sync::RwLock::new(d));
    }
    Ok(())
}
pub fn active() -> Option<std::sync::RwLockReadGuard<'static, Dictionary>> {
    ACTIVE.get().map(|d| d.read().unwrap())
}
pub fn changed(old: &str, new: &str) -> Option<(String, String)> {
    let a: Vec<_> = old.split_whitespace().collect();
    let b: Vec<_> = new.split_whitespace().collect();
    let i = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let j = a[i..]
        .iter()
        .rev()
        .zip(b[i..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let x = bare(&a[i..a.len() - j].join(" ")).to_owned();
    let y = bare(&b[i..b.len() - j].join(" ")).to_owned();
    if x == y
        || x.is_empty()
        || y.is_empty()
        || x.split_whitespace().count() > 5
        || y.split_whitespace().count() > 5
        || x.len() > 80
        || y.len() > 80
    {
        None
    } else {
        Some((x, y))
    }
}
pub struct Undo {
    before: String,
    after: String,
}

fn safe_phrase(s: &str) -> bool {
    s.chars().any(char::is_alphabetic)
        && s.chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'))
        && !matches!(
            key(s).as_str(),
            "press enter"
                | "new line"
                | "new paragraph"
                | "scratch that"
                | "undo that"
                | "bullet point"
        )
}

fn allowed(d: &Dictionary, x: &str, y: &str) -> bool {
    safe_phrase(x)
        && safe_phrase(y)
        && !d.rules.contains_key(&key(x))
        && !d.rules.contains_key(&key(y))
}

pub fn suggest(old: &str, new: &str) -> Option<(String, String)> {
    let (x, y) = changed(old, new)?;
    let dictionary = active()?;
    if !allowed(&dictionary, &x, &y) || crate::personal::rules().conflicts(&x, &y) {
        return None;
    }
    Some((x, y))
}

fn replace_if_current(
    path: &Path,
    expected: &str,
    replacement: &str,
) -> Result<Dictionary, String> {
    use std::io::Write;
    let parsed = Dictionary::parse(replacement)?;
    let tmp = path.with_extension(format!("learn-{}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|_| "Cannot prepare dictionary update")?;
    let written = file
        .write_all(replacement.as_bytes())
        .and_then(|_| file.sync_all());
    drop(file);
    let result = (|| {
        written.map_err(|_| "Cannot write dictionary update")?;
        if std::fs::read_to_string(path).map_err(|_| "Cannot verify dictionary")? != expected {
            return Err("Dictionary changed. Reload it before making another change.".to_string());
        }
        std::fs::rename(&tmp, path).map_err(|_| "Cannot replace dictionary")?;
        Ok(parsed)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

fn prepare(before: String, x: &str, y: &str) -> Result<Undo, String> {
    let d = Dictionary::parse(&before)?;
    if !allowed(&d, x, y) {
        return Err("This correction conflicts with an existing rule or protected phrase.".into());
    }
    let mut json: Value = serde_json::from_str(before.trim_start_matches('\u{feff}'))
        .map_err(|_| "Check dictionary.json")?;
    json["corrections"]
        .as_array_mut()
        .ok_or("Missing corrections")?
        .push(serde_json::json!({"write":y,"mode":"always","seen":[x],"guess":[]}));
    let after = serde_json::to_string_pretty(&json).map_err(|_| "Cannot serialize")?;
    let new = Dictionary::parse(&after)?;
    if d.rules.iter().any(|(k, v)| {
        new.rules
            .get(k)
            .is_none_or(|r| r.write != v.write || r.near != v.near)
    }) {
        return Err("This correction would overwrite another dictionary entry.".into());
    }
    Ok(Undo { before, after })
}

pub fn learn(path: &Path, x: &str, y: &str) -> Result<Undo, String> {
    let before = std::fs::read_to_string(path).map_err(|_| "Cannot read dictionary")?;
    let undo = prepare(before, x, y)?;
    let active = ACTIVE.get().ok_or("Reload the dictionary first")?;
    *active.write().unwrap() = replace_if_current(path, &undo.before, &undo.after)?;
    Ok(undo)
}

impl Undo {
    pub fn restore(&self, path: &Path) -> Result<(), String> {
        let active = ACTIVE.get().ok_or("Reload the dictionary first")?;
        *active.write().unwrap() = replace_if_current(path, &self.after, &self.before)?;
        Ok(())
    }
}

#[test]
fn learning_guards_and_rollback() {
    let original = include_str!("../evals/dictionary.example.json");
    for bad in [
        "press enter",
        "New line",
        "bullet point",
        "scratch that",
        "undo that",
        "new paragraph",
        "code 42",
        "orbit desk",
        "a@host",
        "https://example.org",
    ] {
        assert!(
            prepare(original.into(), bad, "ExampleName").is_err(),
            "{bad}"
        );
    }
    let edit = prepare(original.into(), "lunar dock", "LunarDock").unwrap();
    let root = std::env::temp_dir().join(format!("tinywispr-review-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let file = root.join("dictionary.json");
    std::fs::write(&file, original).unwrap();
    let d = replace_if_current(&file, &edit.before, &edit.after).unwrap();
    assert_eq!(d.rules["lunar dock"].write, "LunarDock");
    replace_if_current(&file, &edit.after, &edit.before).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    let external = format!("{original}\n");
    std::fs::write(&file, &external).unwrap();
    assert!(replace_if_current(&file, &edit.after, &edit.before).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), external);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(root).unwrap();
}
fn bare(s: &str) -> &str {
    s.trim_matches(|c: char| !c.is_alphanumeric())
}
fn key(s: &str) -> String {
    s.split_whitespace()
        .map(|w| bare(w).to_lowercase())
        .collect::<Vec<_>>()
        .join(" ")
}
fn strings(v: &Value) -> Result<Vec<String>, String> {
    v.as_array()
        .ok_or("Expected dictionary word list")?
        .iter()
        .map(|s| {
            s.as_str()
                .filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
                .map(str::to_owned)
                .ok_or("Invalid dictionary entry".into())
        })
        .collect()
}
#[path = "name_rules.rs"]
pub(crate) mod name_rules;
impl Dictionary {
    fn parse(data: &str) -> Result<Self, String> {
        let json: Value = serde_json::from_str(data.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("dictionary.json: {e}"))?;
        let mut d = Dictionary {
            rules: HashMap::new(),
            known: vec![],
            max: 1,
        };
        let mut reserved = HashSet::new();
        for row in json["corrections"]
            .as_array()
            .ok_or("Expected corrections")?
        {
            let write = row["write"]
                .as_str()
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
                .ok_or("Invalid write field")?
                .to_owned();
            let near = match row["mode"].as_str() {
                Some("always") => vec![],
                Some("context") => {
                    let list = strings(&row["near"])?;
                    if list.is_empty() {
                        return Err("Missing context words".into());
                    }
                    list.iter().map(|s| key(s)).collect()
                }
                _ => return Err("Unknown dictionary mode".into()),
            };
            let mut aliases = strings(&row["seen"])?;
            aliases.extend(strings(&row["guess"])?);
            aliases.push(write.clone());
            for s in aliases {
                let k = key(&s);
                if k.is_empty() {
                    return Err("Empty correction".into());
                }
                let context = if k == key(&write)
                    && !strings(&row["guess"])?
                        .iter()
                        .chain(strings(&row["seen"])?.iter())
                        .any(|a| key(a) == k)
                {
                    vec![]
                } else {
                    near.clone()
                };
                if !context.is_empty() {
                    reserved.insert(k.clone());
                }
                d.rules.insert(
                    k,
                    Rule {
                        write: write.clone(),
                        near: context,
                    },
                );
            }
        }
        // Supplemental variants may never displace an explicit mapping.
        for row in json["corrections"].as_array().unwrap() {
            let write = row["write"].as_str().unwrap();
            for alias in name_rules::variants(write) {
                let k = key(&alias);
                let near = if row["mode"] == "context" {
                    strings(&row["near"])?.iter().map(|v| key(v)).collect()
                } else {
                    vec![]
                };
                d.rules.entry(k).or_insert_with(|| Rule {
                    write: write.to_owned(),
                    near,
                });
            }
        }
        for group in json["known_words"]
            .as_object()
            .ok_or("Expected known_words")?
            .values()
        {
            for word in strings(group)? {
                let k = key(&word);
                if !reserved.contains(&k) {
                    d.rules.entry(k).or_insert_with(|| Rule {
                        write: word.clone(),
                        near: vec![],
                    });
                    if word.chars().count() >= 6 && word.chars().all(char::is_alphabetic) {
                        d.known.push(word)
                    }
                }
            }
        }
        d.max = d
            .rules
            .keys()
            .map(|s| s.split_whitespace().count())
            .max()
            .unwrap_or(1);
        Ok(d)
    }
    // Protect exact spelling through the subsequent cleanup pass. Failed
    // contextual matches are protected too, so legacy aliases cannot override them.
    pub fn replace(&self, raw: &str) -> (String, Vec<(String, String)>) {
        let ts: Vec<_> = raw.split_whitespace().collect();
        let lower: Vec<_> = ts.iter().map(|s| key(s)).collect();
        let mut out = vec![];
        let mut locks = vec![];
        let mut i = 0;
        let mut tag = "qx9tf".to_owned();
        while raw.contains(&tag) {
            tag.push('x')
        }
        while i < ts.len() {
            let mut replacement = None;
            for count in (1..=self.max.min(ts.len() - i)).rev() {
                let n = i + count;
                if ts[i..n - 1].iter().any(|s| {
                    s.ends_with([',', '?', '!', ';', ':'])
                        || (s.ends_with('.') && !s.eq_ignore_ascii_case("dr."))
                }) {
                    continue;
                }
                let alias = lower[i..n].join(" ");
                if let Some(rule) = self.rules.get(&alias) {
                    let allowed =
                        rule.near.is_empty() || name_rules::nearby(&rule.near, &ts, &lower, i, n);

                    let value = if allowed {
                        rule.write.clone()
                    } else {
                        ts[i..n]
                            .join(" ")
                            .trim_matches(|c: char| !c.is_alphanumeric())
                            .to_owned()
                    };
                    replacement = Some((value, n));
                    break;
                }
            }
            if replacement.is_none() {
                let token = &lower[i];
                let len = token.chars().count();
                if (6..=36).contains(&len) && token.chars().all(char::is_alphabetic) {
                    let mut candidates = self.known.iter().filter(|w| {
                        let k = w.to_lowercase();
                        k.chars().next() == token.chars().next()
                            && k.chars().count().abs_diff(len) <= 1
                            && crate::personal::dist(&k, token) == 1
                    });
                    if let Some(v) = candidates.next() {
                        if candidates.next().is_none() && misspelled(token) {
                            replacement = Some((v.clone(), i + 1))
                        }
                    }
                }
            }
            if let Some((value, n)) = replacement {
                let prefix = &ts[i][..ts[i].find(char::is_alphanumeric).unwrap_or(0)];
                let last = ts[n - 1];
                let end = &last[last.trim_end_matches(|c: char| !c.is_alphanumeric()).len()..];
                let suffix = if value.ends_with('.') {
                    end.strip_prefix('.').unwrap_or(end)
                } else {
                    end
                };
                let lock = format!("{tag}{}z", locks.len());
                out.push(format!("{prefix}{lock}{suffix}"));
                locks.push((lock, value));
                i = n;
            } else {
                out.push(ts[i].to_owned());
                i += 1
            }
        }
        (out.join(" "), locks)
    }
}
thread_local! {
 static CHECKERS:Vec<ISpellChecker>=unsafe{
 let _=CoInitializeEx(None,COINIT_MULTITHREADED);
 let factory:windows::core::Result<ISpellCheckerFactory>=CoCreateInstance(&SpellCheckerFactory,None,CLSCTX_INPROC_SERVER);
 factory.map(|factory|[w!("en-US"),w!("en-GB"),w!("en-IN")].into_iter().filter_map(|lang|factory.CreateSpellChecker(lang).ok()).collect()).unwrap_or_default()
 };
}
pub fn misspelled(word: &str) -> bool {
    if word.chars().count() <= 4 {
        return false;
    }
    let utf = crate::wide(word);
    CHECKERS.with(|checkers| {
        !checkers.is_empty()
            && checkers.iter().all(|checker| unsafe {
                let Ok(errors) = checker.Check(PCWSTR(utf.as_ptr())) else {
                    return false;
                };
                let mut error = None;
                errors.Next(&mut error).is_ok() && error.is_some()
            })
    })
}
#[test]
fn dictionary_test() {
    assert_eq!(
        changed("Open the orbit desk.", "Open the OrbitDesk."),
        Some(("orbit desk".into(), "OrbitDesk".into()))
    );
    let d = Dictionary::parse(include_str!("../evals/dictionary.example.json")).unwrap();
    for (input, expected) in [
        ("open orbit desk", "open OrbitDesk"),
        ("open orbit-desk", "open OrbitDesk"),
        ("the red wood project", "the Redwood project"),
        ("the red wood table", "the red wood table"),
        ("red wood. project", "red wood. project"),
        (
            "red wood a b c d e f g project",
            "Redwood a b c d e f g project",
        ),
        (
            "red wood a b c d e f g h project",
            "red wood a b c d e f g h project",
        ),
        ("pine tree", "pine tree"),
        ("run tiny wispr!", "run TinyWispr!"),
        ("the red wood floor", "the red wood floor"),
    ] {
        let (mut t, locks) = d.replace(input);
        for (k, v) in locks {
            t = t.replace(&k, &v)
        }
        assert_eq!(t, expected, "{input}");
    }
}
