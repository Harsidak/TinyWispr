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
    use sha2::{Digest, Sha256};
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
