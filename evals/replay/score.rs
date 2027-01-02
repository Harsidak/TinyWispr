use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub words: usize,
    pub substitutions: usize,
    pub deletions: usize,
    pub insertions: usize,
}
impl Score {
    pub fn errors(self) -> usize {
        self.substitutions + self.deletions + self.insertions
    }
    pub fn add(&mut self, b: Self) {
        self.words += b.words;
        self.substitutions += b.substitutions;
        self.deletions += b.deletions;
        self.insertions += b.insertions;
    }
    pub fn wer(self) -> Option<f64> {
        (self.words > 0).then(|| 100.0 * self.errors() as f64 / self.words as f64)
    }
}
fn tokens(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_alphanumeric() && c != '-')
        .map(|x| x.trim_matches('-'))
        .filter(|x| !x.is_empty())
        .collect()
}
pub fn score(reference: &str, actual: &str) -> Score {
    let a = tokens(reference);
    let b = tokens(actual);
    let mut row: Vec<_> = (0..=b.len())
        .map(|i| Score {
            insertions: i,
            ..Default::default()
        })
        .collect();
    for x in &a {
        let mut prev = row[0];
        row[0].deletions += 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            let mut sub = prev;
            sub.substitutions += usize::from(!x.eq_ignore_ascii_case(y));
            let mut del = above;
            del.deletions += 1;
            let mut ins = row[j];
            ins.insertions += 1;
            row[j + 1] = [sub, del, ins]
                .into_iter()
                .min_by_key(|v| v.errors())
                .unwrap();
            prev = above;
        }
    }
    Score {
        words: a.len(),
        ..row[b.len()]
    }
}
// Count exact, case-sensitive named spans. Strict document matching catches role swaps.
pub fn mentions(text: &str, term: &str) -> usize {
    let t = tokens(term);
    if t.is_empty() {
        return 0;
    }
    tokens(text)
        .windows(t.len())
        .filter(|v| *v == t.as_slice())
        .count()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoring() {
        assert_eq!(score("Hello, WORLD", "hello world.").errors(), 0);
        assert_eq!(score("a b", "a c").substitutions, 1);
        assert_eq!(score("a b", "").deletions, 2);
        assert_eq!(score("", "a").wer(), None);
        assert_eq!(score("a", "a b c").wer(), Some(200.));
        assert_eq!(mentions("Mira Lee Mira Lee mira lee", "Mira Lee"), 2);
        assert_eq!(mentions("Mira-Lee", "Mira"), 0);
    }

    // #19 audit: pin the policy differences from evals/bench/bench.py.
    // bench.py: "a--b" is two words and "Élan" equals "élan".
    #[test]
    fn differs_from_python_scorer_on_double_hyphen_and_non_ascii_case() {
        assert_eq!(tokens("a--b"), vec!["a--b"]);
        assert_eq!(score("a--b", "a b").errors(), 2);
        assert_eq!(score("\u{c9}lan", "\u{e9}lan").errors(), 1);
        // Shared policy: hyphen compounds stay whole, apostrophes split.
        assert_eq!(score("well-known", "well known").errors(), 2);
        assert_eq!(score("don't", "dont").errors(), 2);
    }
}
