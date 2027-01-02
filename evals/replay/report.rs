use super::*;
use std::collections::BTreeMap;
#[derive(Serialize, Deserialize)]
pub struct Report {
    pub schema: u32,
    pub suite_sha256: String,
    pub executable_sha256: String,
    pub overall: Summary,
    pub groups: BTreeMap<String, Summary>,
    pub cases: Vec<ResultRow>,
}
#[derive(Serialize, Deserialize)]
pub struct Summary {
    attempts: usize,
    passed: usize,
    action_errors: usize,
    unexpected_enters: usize,
    raw: Score,
    raw_wer_percent: Option<f64>,
    output: Score,
    output_wer_percent: Option<f64>,
    names: usize,
    missed: usize,
    extra: usize,
    empty_reference_insertions: usize,
    wav_count: usize,
    finish_p50_us: Option<f64>,
    finish_p95_us: Option<u64>,
    decode_rtf: Option<f64>,
}
pub fn summarize(rows: &[&ResultRow]) -> Summary {
    let mut raw = Score::default();
    let mut output = Score::default();
    let mut times = Vec::new();
    let mut audio = 0u64;
    let mut decode = 0u64;
    for r in rows {
        if r.duration_ms.is_some() && r.raw.words > 0 {
            raw.add(r.raw)
        }
        if r.output.words > 0 {
            output.add(r.output)
        }
        if let Some(t) = r.finish_us {
            times.push(t);
            audio += r.duration_ms.unwrap_or_default();
            decode += r.decode_us.unwrap_or_default()
        }
    }
    times.sort_unstable();
    let n = times.len();
    Summary {
        attempts: rows.len(),
        passed: rows.iter().filter(|r| r.exact && r.action_ok).count(),
        action_errors: rows.iter().filter(|r| !r.action_ok).count(),
        unexpected_enters: rows.iter().filter(|r| r.unexpected_enter).count(),
        raw,
        raw_wer_percent: raw.wer(),
        output,
        output_wer_percent: output.wer(),
        names: rows.iter().map(|r| r.names).sum(),
        missed: rows.iter().map(|r| r.missed).sum(),
        extra: rows.iter().map(|r| r.extra).sum(),
        empty_reference_insertions: rows
            .iter()
            .filter(|r| r.output.words == 0)
            .map(|r| r.output.insertions)
            .sum(),
        wav_count: n,
        finish_p50_us: (n > 0).then(|| (times[(n - 1) / 2] as f64 + times[n / 2] as f64) / 2.),
        finish_p95_us: (n > 0).then(|| times[(95 * n).div_ceil(100) - 1]),
        decode_rtf: (audio > 0).then(|| decode as f64 / (1000. * audio as f64)),
    }
}
pub fn report(rows: Vec<ResultRow>, digest: String) -> Result<Report, String> {
    use sha2::{Digest, Sha256};
    let exe = std::env::current_exe()
        .and_then(fs::read)
        .map_err(|_| "cannot fingerprint evaluator")?;
    let mut groups = BTreeMap::<String, Vec<&ResultRow>>::new();
    for row in &rows {
        groups.entry(row.group.clone()).or_default().push(row)
    }
    Ok(Report {
        schema: 1,
        suite_sha256: digest,
        executable_sha256: format!("{:x}", Sha256::digest(exe)),
        overall: summarize(&rows.iter().collect::<Vec<_>>()),
        groups: groups
            .into_iter()
            .map(|(k, v)| (k, summarize(&v)))
            .collect(),
        cases: rows,
    })
}
