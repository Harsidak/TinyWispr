/// Produce a pronounceable form for a compound name without adding generic homophones.
pub(crate) fn spoken(name: &str) -> Option<String> {
    let mut out = String::new();
    let mut lower = false;
    for ch in name.chars() {
        if ch == '-' || ch == '_' || (lower && ch.is_uppercase()) {
            out.push(' ')
        }
        if ch != '-' && ch != '_' {
            out.push(ch)
        }
        lower = ch.is_lowercase();
    }
    let words = out.split_whitespace().collect::<Vec<_>>().join(" ");
    (words != name && !words.is_empty()).then_some(words)
}
pub(super) fn variants(name: &str) -> Vec<String> {
    let Some(words) = spoken(name) else {
        return vec![];
    };
    vec![words.replace(' ', "-"), words.replace(' ', ""), words]
}
pub(super) fn nearby(near: &[String], raw: &[&str], words: &[String], i: usize, n: usize) -> bool {
    let boundary = |s: &str| s.ends_with(['.', '!', '?', ';', ':']);
    for k in (i.saturating_sub(8)..i).rev() {
        if boundary(raw[k]) {
            break;
        }
        if near.contains(&words[k]) {
            return true;
        }
    }
    for k in n..(n + 8).min(words.len()) {
        if boundary(raw[k - 1]) {
            break;
        }
        if near.contains(&words[k]) {
            return true;
        }
    }
    false
}
#[test]
fn compounds() {
    assert_eq!(spoken("OrbitDesk").as_deref(), Some("Orbit Desk"));
    assert_eq!(spoken("Sky-Blue").as_deref(), Some("Sky Blue"));
    assert!(spoken("ordinary").is_none());
}
