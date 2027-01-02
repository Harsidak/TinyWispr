use super::*;
use engine::{SpeechEngine, Tiny};
use std::path::Component;

pub struct Replay {
    pub transcript: Transcript,
    pub duration_ms: u64,
    pub finish_us: u64,
    pub decode_us: u64,
    pub digest: String,
}
pub fn decode(model: &Tiny, dir: &Path, file: &str) -> Result<Replay, String> {
    let rel = Path::new(file);
    if !rel.components().all(|p| matches!(p, Component::Normal(_)))
        || rel.extension().and_then(|v| v.to_str()) != Some("wav")
    {
        return Err("expected relative .wav path".into());
    }
    let base = dir.canonicalize().map_err(|_| "invalid suite directory")?;
    let path = base.join(rel).canonicalize().map_err(|_| "WAV missing")?;
    if !path.starts_with(base)
        || !path.is_file()
        || fs::metadata(&path).map_err(|_| "WAV metadata")?.len() > 8_000_000
    {
        return Err("invalid WAV location or size".into());
    }
    let bytes = fs::read(path).map_err(|_| "cannot read WAV")?;
    decode_buffer(model, bytes)
}
fn decode_buffer(model: &Tiny, bytes: Vec<u8>) -> Result<Replay, String> {
    use sha2::{Digest, Sha256};
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let mut reader =
        hound::WavReader::new(std::io::Cursor::new(bytes)).map_err(|_| "invalid WAV")?;
    let spec = reader.spec();
    if spec.sample_rate != 16000
        || spec.channels != 1
        || spec.bits_per_sample != 16
        || spec.sample_format != hound::SampleFormat::Int
        || reader.duration() == 0
        || reader.duration() > 16000 * 180
    {
        return Err("expected 16 kHz mono PCM16, up to 180 seconds".into());
    }
    let pcm = reader
        .samples::<i16>()
        .map(|v| v.map(|n| n as f32 / 32768.))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "corrupt PCM")?;
    let start = Instant::now();
    let mut decoder = model.start(
        &personal::rules()
            .words
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )?;
    for part in pcm.chunks(320) {
        decoder.feed(part)
    }
    let end = Instant::now();
    let transcript = decoder.finish();
    Ok(Replay {
        transcript,
        duration_ms: pcm.len() as u64 / 16,
        finish_us: end.elapsed().as_micros() as u64,
        decode_us: start.elapsed().as_micros() as u64,
        digest,
    })
}
/// Only invoked by the offline benchmark. Protocol is little-endian length
/// followed by a single WAV buffer. Standard output is a private pipe.
pub fn worker(model_dir: &Path) -> Result<bool, String> {
    use std::io::{Read, Write};
    let model = Tiny::load(model_dir)?;
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    writeln!(output, "ready").map_err(|_| "pipe closed")?;
    output.flush().map_err(|_| "pipe closed")?;
    loop {
        let mut count = [0u8; 4];
        input
            .read_exact(&mut count)
            .map_err(|_| "truncated header")?;
        let n = u32::from_le_bytes(count) as usize;
        if n == 0 {
            return Ok(true);
        }
        if n > 1_100_000 {
            return Err("clip exceeds benchmark limit".into());
        }
        let mut bytes = vec![0; n];
        input
            .read_exact(&mut bytes)
            .map_err(|_| "truncated audio")?;
        let r = decode_buffer(&model, bytes)?;
        let raw = r.transcript.raw();
        let mut plan = commands::with_preview(r.transcript, None);
        plan.resolve();
        let row = serde_json::json!({"raw":raw,"text":plan.text,"sha":r.digest,"finish_us":r.finish_us,
            "action":plan.enter||plan.edited||plan.blocked||plan.undo_previous});
        writeln!(output, "{row}").map_err(|_| "pipe closed")?;
        output.flush().map_err(|_| "pipe closed")?;
    }
}
