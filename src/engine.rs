use sha2::{Digest, Sha256};
use std::{path::Path, time::Instant};
use tinyasr::{Event, Files, Models, Options, Session};

use crate::commands::{Transcript, Word};
pub struct Tiny(Models, tinyasr::Vad);
fn asset(dir: &Path, name: &str, hash: &str) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
    if format!("{:x}", Sha256::digest(&bytes)) != hash {
        return Err(format!("Wrong or damaged model: {name}"));
    }
    Ok(bytes)
}
impl Tiny {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let asr = asset(
            dir,
            "en-ru-uk.tzf",
            "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
        )?;
        let vad = asset(
            dir,
            "silero_vad.onnx",
            "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
        )?;
        let mut models = Models::load(Files {
            asr: &asr,
            vad: &vad,
        })?;
        if !models.langs().contains(&"en") {
            return Err("English unavailable".into());
        }
        models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
        Ok(Self(models, tinyasr::Vad::from_onnx(&vad)?))
    }
}
fn apply(words: &mut Vec<tinyasr::Word>, events: Vec<Event>) {
    for e in events {
        match e {
            Event::Commit(w) => words.extend(w),
            Event::Replace(w) => *words = w,
            Event::Partial { .. } | Event::Eou { .. } => {}
        }
    }
}
pub trait SpeechEngine {
    fn start(&self, hints: &[&str]) -> Result<Box<dyn Decoder + '_>, String>;
}
pub trait Decoder {
    #[cfg(test)]
    fn configure_baseline(&mut self, baseline: bool, hints: &[&str]);
    fn preview(&self) -> String;
    fn feed(&mut self, pcm: &[f32]);
    fn finish(self: Box<Self>) -> Transcript;
}

#[path = "level.rs"]
mod level;
struct Live<'a> {
    session: Session<'a>,
    words: Vec<tinyasr::Word>,
    pending: Vec<tinyasr::Word>,
    vad: &'a tinyasr::Vad,
    state: tinyasr::VadState,
    buf: Vec<f32>,
    speech: Vec<bool>,
    level: level::Level,
    #[cfg(test)]
    baseline: bool,
}
impl SpeechEngine for Tiny {
    fn start(&self, hints: &[&str]) -> Result<Box<dyn Decoder + '_>, String> {
        let start = Instant::now();
        let mut session = Session::new(
            &self.0,
            "en",
            Options {
                beam: 4,
                clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
                ..Default::default()
            },
        )?;
        // Prefer pronounceable, split forms for mixed-case names. Keep
        // common English homophones out of the bias graph.
        let forms: Vec<_> = hints
            .iter()
            .take(32)
            .filter_map(|name| crate::dictionary::name_rules::spoken(name))
            .collect();
        let phrases: Vec<_> = hints
            .iter()
            .copied()
            .chain(forms.iter().map(String::as_str))
            .take(64)
            .collect();
        session.set_context_phrases(&phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
        Ok(Box::new(Live {
            session,
            words: vec![],
            pending: vec![],
            vad: &self.1,
            state: tinyasr::VadState::new(),
            buf: vec![],
            speech: vec![],
            level: level::Level::default(),
            #[cfg(test)]
            baseline: false,
        }))
    }
}
impl Decoder for Live<'_> {
    #[cfg(test)]
    fn configure_baseline(&mut self, baseline: bool, hints: &[&str]) {
        self.baseline = baseline;
        if baseline {
            self.session
                .set_context_phrases(hints, tinyasr::DEFAULT_CONTEXT_SCORE);
        }
    }
    fn preview(&self) -> String {
        let mut s = String::new();
        for w in self.words.iter().chain(&self.pending) {
            if !s.is_empty() && !w.join {
                s.push(' ')
            }
            s.push_str(&w.text);
            if s.len() > 3500 {
                return String::new();
            }
        }
        s
    }
    fn feed(&mut self, pcm: &[f32]) {
        self.buf.extend_from_slice(pcm);
        while self.buf.len() >= 512 {
            self.speech
                .push(self.vad.chunk(&mut self.state, &self.buf[..512]) >= 0.30);
            self.buf.drain(..512);
        }
        let mut boosted = [0f32; 320];
        for frame in pcm.chunks(320) {
            let samples = &mut boosted[..frame.len()];
            #[cfg(test)]
            if self.baseline {
                samples.copy_from_slice(frame)
            } else {
                self.level.process(frame, samples)
            }
            #[cfg(not(test))]
            self.level.process(frame, samples);
            for event in self.session.push(samples) {
                match event {
                    Event::Commit(w) => {
                        self.pending.clear();
                        self.words.extend(w)
                    }
                    Event::Replace(w) => {
                        self.pending.clear();
                        self.words = w
                    }
                    Event::Partial { mut open, tail } => {
                        open.extend(tail);
                        self.pending = open
                    }
                    Event::Eou { .. } => {}
                }
            }
        }
    }
    fn finish(mut self: Box<Self>) -> Transcript {
        apply(&mut self.words, self.session.finish());
        Transcript {
            speech: self.speech,
            words: self
                .words
                .into_iter()
                .map(|w| Word {
                    text: w.text,
                    start: w.start,
                    end: w.end,
                    join: w.join,
                })
                .collect(),
        }
    }
}

// Use the same audio and TinyASR weights for each side of a paired test.
// These are attenuated fixtures, not human whispers.
#[cfg(test)]
#[test]
fn paired_levels() {
    use crate::personal::{DEFAULT, Rules};
    let Some(path) = std::env::var_os("TINYFLOW_FIXTURES") else {
        return;
    };
    let dir = Path::new(&path);
    let models = std::env::var_os("TINYFLOW_MODELS").unwrap();
    let tiny = Tiny::load(Path::new(&models)).unwrap();
    let rules = Rules::parse(DEFAULT).unwrap();
    let hints = rules.words.iter().map(String::as_str).collect::<Vec<_>>();
    fn tokens(s: &str) -> Vec<String> {
        s.split_whitespace()
            .map(|v| {
                v.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_ascii_lowercase()
            })
            .filter(|x| !x.is_empty())
            .collect()
    }
    fn distance(a: &[String], b: &[String]) -> usize {
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, w) in a.iter().enumerate() {
            let mut prev = row[0];
            row[0] = i + 1;
            for (j, x) in b.iter().enumerate() {
                let old = row[j + 1];
                row[j + 1] = (prev + usize::from(w != x)).min(1 + old.min(row[j]));
                prev = old;
            }
        }
        row[b.len()]
    }
    let mut timings = [vec![], vec![]];
    for scale in [1.0f32, 0.015625] {
        let mut errors = [0, 0];
        let mut words = 0;
        for (idx, line) in [
            "new line",
            "new paragraph",
            "bullet point",
            "scratch that",
            "undo that",
            "press enter",
            "please press enter to continue",
            "I need a new line of credit",
            "First item",
            "Second item",
        ]
        .iter()
        .enumerate()
        {
            let mut file = hound::WavReader::open(dir.join(format!("{line}.wav"))).unwrap();
            assert_eq!(file.spec().sample_rate, 16000);
            let audio = file
                .samples::<i16>()
                .map(|x| x.unwrap() as f32 / 32768.0 * scale)
                .collect::<Vec<_>>();
            let expected = tokens(line);
            words += expected.len();
            for version in [idx % 2, 1 - idx % 2] {
                let mut session = tiny.start(&hints).unwrap();
                session.configure_baseline(version == 0, &hints);
                for frame in audio.chunks(320) {
                    session.feed(frame)
                }
                let start = Instant::now();
                let t = session.finish();
                timings[version].push(start.elapsed().as_micros());
                errors[version] += distance(&expected, &tokens(&t.raw()));
            }
        }
        println!(
            "scale {scale} reference words {words} step6 errors {} step7 errors {}",
            errors[0], errors[1]
        );
        assert!(errors[1] <= errors[0], "{scale}: {errors:?}");
    }
    for (i, mut v) in timings.into_iter().enumerate() {
        v.sort();
        println!(
            "Step {} decoder finish median {} us, p95 {} us",
            6 + i,
            (v[9] + v[10]) / 2,
            v[18]
        );
    }
    let mut live = tiny.start(&hints).unwrap();
    for _ in 0..150 {
        live.feed(&[0.; 320])
    }
    assert!(live.finish().raw().is_empty());
}
