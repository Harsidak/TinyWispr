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
pub fn learn(path: &Path, x: &str, y: &str) -> Result<(), String> {
    let s = std::fs::read_to_string(path).map_err(|_| "Cannot read dictionary")?;
    let mut json: Value = serde_json::from_str(s.trim_start_matches('\u{feff}'))
        .map_err(|_| "Check dictionary.json")?;
    json["corrections"]
        .as_array_mut()
        .ok_or("Missing corrections")?
        .push(serde_json::json!({"write":y,"mode":"always","seen":[x],"guess":[]}));
    let updated = serde_json::to_string_pretty(&json).map_err(|_| "Cannot serialize")?;
    Dictionary::parse(&updated)?;
    let tmp = path.with_extension("new");
    std::fs::write(&tmp, updated)
        .and_then(|_| std::fs::rename(&tmp, path))
        .map_err(|_| "Cannot save dictionary")?;
    load(path)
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
