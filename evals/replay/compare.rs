use super::*;
use report::Report;
use std::collections::BTreeMap;
#[derive(Serialize)]
pub struct Delta {
    pub pairs: usize,
    pub fixed: Vec<String>,
    pub regressed: Vec<String>,
    pub fewer_word_errors: usize,
    pub more_word_errors: usize,
    pub new_action_failures: Vec<String>,
    pub name_regressions: Vec<String>,
    pub paired_finish_delta_us: Option<f64>,
}
impl Delta {
    pub fn clean(&self) -> bool {
        self.regressed.is_empty()
            && self.more_word_errors == 0
            && self.new_action_failures.is_empty()
            && self.name_regressions.is_empty()
    }
}
fn index(r: &Report) -> Result<BTreeMap<&str, &ResultRow>, String> {
    let mut m = BTreeMap::new();
    for c in &r.cases {
        if m.insert(c.id.as_str(), c).is_some() {
            return Err("duplicate result".into());
        }
    }
    if m.is_empty()
        || m.len() > 10000
        || r.schema != 1
        || r.suite_sha256.len() != 64
        || !r.suite_sha256.bytes().all(|v| v.is_ascii_hexdigit())
    {
        return Err("invalid report".into());
    }
    Ok(m)
}
pub fn compare(a: &Report, b: &Report) -> Result<Delta, String> {
    if a.suite_sha256 != b.suite_sha256 {
        return Err("suite or audio mismatch".into());
    }
    let left = index(a)?;
    let right = index(b)?;
    if left.keys().ne(right.keys()) {
        return Err("case mismatch".into());
    }
    let mut d = Delta {
        pairs: left.len(),
        fixed: vec![],
        regressed: vec![],
        fewer_word_errors: 0,
        more_word_errors: 0,
        new_action_failures: vec![],
        name_regressions: vec![],
        paired_finish_delta_us: None,
    };
    let mut times = vec![];
    for (id, x) in left {
        let y = right[id];
        if (
            x.raw.words,
            x.output.words,
            x.group.as_str(),
            x.names,
            x.duration_ms,
        ) != (
            y.raw.words,
            y.output.words,
            y.group.as_str(),
            y.names,
            y.duration_ms,
        ) {
            return Err("reference mismatch".into());
        }
        let pass = |c: &ResultRow| c.exact && c.action_ok;
        if pass(x) && !pass(y) {
            d.regressed.push(id.to_owned())
        }
        if !pass(x) && pass(y) {
            d.fixed.push(id.to_owned())
        }
        if x.action_ok && !y.action_ok || !x.unexpected_enter && y.unexpected_enter {
            d.new_action_failures.push(id.to_owned())
        }
        if y.missed > x.missed || y.extra > x.extra {
            d.name_regressions.push(id.to_owned())
        }
        d.fewer_word_errors += usize::from(y.output.errors() < x.output.errors());
        d.more_word_errors += usize::from(y.output.errors() > x.output.errors());
        match (x.finish_us, y.finish_us) {
            (Some(a), Some(b)) => times.push(b as f64 - a as f64),
            (None, None) => (),
            _ => return Err("unpaired timing".into()),
        }
    }
    times.sort_by(f64::total_cmp);
    let n = times.len();
    if n > 0 {
        d.paired_finish_delta_us = Some((times[(n - 1) / 2] + times[n / 2]) / 2.)
    }
    Ok(d)
}
pub fn read(path: &Path) -> Result<Report, String> {
    let bytes = fs::read(path).map_err(|_| "cannot open report")?;
    serde_json::from_slice(&bytes).map_err(|_| "invalid report".into())
}
