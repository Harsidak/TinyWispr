use crate::engine::{SpeechEngine, Tiny};
use crate::resample::Converter;
use cpal::{
    Device, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, StreamTrait},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
type R<T> = Result<T, String>;
#[derive(Default)]
pub struct State {
    pub frames: AtomicUsize,
    pub peak: AtomicUsize,
    bad: AtomicUsize,
    abort: AtomicUsize,
}
struct Pipe {
    free: Receiver<Vec<f32>>,
    ready: SyncSender<Vec<f32>>,
    state: Arc<State>,
}
fn stream<T: SizedSample + Copy>(dev: &Device, cfg: &StreamConfig, p: Pipe) -> R<Stream>
where
    f32: cpal::FromSample<T>,
{
    let channels = cfg.channels as usize;
    let error = p.state.clone();
    dev.build_input_stream(
        cfg,
        move |data: &[T], _| {
            if p.state.bad.load(Relaxed) != 0 {
                return;
            }
            for block in data.chunks(2048 * channels) {
                let Ok(mut buf) = p.free.try_recv() else {
                    p.state.bad.store(1, Relaxed);
                    return;
                };
                buf.clear();
                let mut max = 0f32;
                for frame in block.chunks_exact(channels) {
                    let v =
                        frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / channels as f32;
                    if !v.is_finite() {
                        p.state.bad.store(2, Relaxed);
                        return;
                    }
                    max = max.max(v.abs());
                    buf.push(v.clamp(-1., 1.));
                }
                let len = buf.len();
                if p.ready.try_send(buf).is_err() {
                    p.state.bad.store(1, Relaxed);
                    return;
                }
                p.state.peak.fetch_max((max * 100000.) as usize, Relaxed);
                p.state.frames.fetch_add(len, Relaxed);
            }
        },
        move |_| error.bad.store(2, Relaxed),
        None,
    )
    .map_err(|e| {
        format!("Cannot open microphone: {e}. Check Windows microphone access for desktop apps.")
    })
}
fn decode(
    engine: &dyn SpeechEngine,
    rate: usize,
    rx: Receiver<Vec<f32>>,
    free: SyncSender<Vec<f32>>,
    state: &State,
) -> R<crate::commands::Plan> {
    let mut asr = engine.start(
        &crate::personal::rules()
            .words
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )?;
    let mut conv = Converter::new(rate);
    let mut pending = Vec::new();
    for packet in rx {
        if state.abort.load(Relaxed) != 0 {
            return Ok(Default::default());
        }
        pending.extend(conv.push(&packet, false));
        let _ = free.try_send(packet);
        let complete = pending.len() / 320 * 320;
        for x in pending[..complete].chunks(320) {
            asr.feed(x)
        }
        pending.drain(..complete);
    }
    if state.abort.load(Relaxed) != 0 {
        return Ok(Default::default());
    }
    pending.extend(conv.push(&[], true));
    if !pending.is_empty() {
        asr.feed(&pending)
    }
    let early = crate::smart::prepare(&asr.preview());
    let transcript = asr.finish();
    *crate::RAW.lock().unwrap() = transcript.raw();
    Ok(crate::commands::with_preview(transcript, early))
}
pub struct Job {
    pub state: Arc<State>,
    pub stop: Arc<AtomicUsize>,
    pub reply: mpsc::Sender<R<crate::commands::Plan>>,
    pub sample: bool,
}
pub struct Take {
    pub state: Arc<State>,
    pub stop: Arc<AtomicUsize>,
    pub result: Receiver<R<crate::commands::Plan>>,
}
impl Take {
    pub fn new(send: &mpsc::Sender<Job>, sample: bool) -> Self {
        let state = Arc::new(State::default());
        let stop = Arc::new(AtomicUsize::new(0));
        let (reply, result) = mpsc::channel();
        let _ = send.send(Job {
            state: state.clone(),
            stop: stop.clone(),
            reply,
            sample,
        });
        Self {
            state,
            stop,
            result,
        }
    }
    pub fn cancel(&self) {
        self.state.abort.store(1, Relaxed);
        self.stop.store(1, Relaxed)
    }
}
pub fn worker(engine: Tiny, jobs: Receiver<Job>, root: std::path::PathBuf) {
    for job in jobs {
        let result = if job.state.abort.load(Relaxed) != 0 {
            Err("Cancelled".into())
        } else if job.sample {
            fixture(&engine, &job, &root)
        } else {
            capture(&engine, &job)
        };
        let _ = job.reply.send(result);
    }
}
fn fixture(engine: &Tiny, job: &Job, root: &std::path::Path) -> R<crate::commands::Plan> {
    let mut r = hound::WavReader::open(root.join("sample.wav")).map_err(|e| e.to_string())?;
    let mut asr = engine.start(
        &crate::personal::rules()
            .words
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )?;
    let samples = r
        .samples::<i16>()
        .map(|v| v.unwrap() as f32 / 32768.)
        .collect::<Vec<_>>();
    job.state.frames.store(samples.len(), Relaxed);
    for x in samples.chunks(320) {
        if job.state.abort.load(Relaxed) != 0 {
            return Err("Cancelled".into());
        }
        asr.feed(x)
    }
    while job.stop.load(Relaxed) == 0 {
        thread::sleep(Duration::from_millis(5))
    }
    let early = crate::smart::prepare(&asr.preview());
    let transcript = asr.finish();
    *crate::RAW.lock().unwrap() = transcript.raw();
    Ok(crate::commands::with_preview(transcript, early))
}
fn capture(engine: &Tiny, job: &Job) -> R<crate::commands::Plan> {
    let dev = crate::desktop::device().ok_or("Microphone unavailable")?;
    let format = dev
        .default_input_config()
        .map_err(|_| "Microphone unavailable")?;
    let cfg = format.config();
    let rate = cfg.sample_rate.0 as usize;
    if !(8000..=192000).contains(&rate) || cfg.channels == 0 {
        return Err("Unsupported microphone".into());
    }
    let state = job.state.clone();
    let (free, spare) = mpsc::sync_channel(256);
    let (ready, rx) = mpsc::sync_channel(256);
    for _ in 0..256 {
        free.send(Vec::with_capacity(2048)).unwrap()
    }
    let p = Pipe {
        free: spare,
        ready,
        state: state.clone(),
    };
    let mic = match format.sample_format() {
        SampleFormat::F32 => stream::<f32>(&dev, &cfg, p),
        SampleFormat::I16 => stream::<i16>(&dev, &cfg, p),
        SampleFormat::I32 => stream::<i32>(&dev, &cfg, p),
        SampleFormat::U16 => stream::<u16>(&dev, &cfg, p),
        _ => Err("Unsupported microphone".into()),
    }
    .map_err(|_| "Check microphone access")?;
    if job.stop.load(Relaxed) != 0 {
        return Err("Wait for Listening".into());
    }
    mic.play().map_err(|_| "Cannot start microphone")?;
    thread::scope(move |scope| {
        let shared = state.clone();
        let worker = scope.spawn(move || decode(engine, rate, rx, free, &shared));
        let mut last = Instant::now();
        let mut prev = 0;
        let error = loop {
            let n = state.frames.load(Relaxed);
            if n != prev {
                prev = n;
                last = Instant::now()
            }
            if state.bad.load(Relaxed) != 0 || worker.is_finished() {
                break Some("Audio interrupted");
            }
            if last.elapsed().as_secs() >= 4 {
                break Some("Microphone stopped");
            }
            if job.stop.load(Relaxed) != 0 {
                break None;
            }
            thread::sleep(Duration::from_millis(5))
        };
        if error.is_some() {
            state.abort.store(1, Relaxed)
        }
        let drain = Instant::now();
        while state.abort.load(Relaxed) == 0
            && state.frames.load(Relaxed) == prev
            && drain.elapsed() < Duration::from_millis(30)
        {
            thread::sleep(Duration::from_millis(1))
        }
        drop(mic);
        let text = worker.join().map_err(|_| "Decoder error")??;
        if let Some(e) = error {
            return Err(e.into());
        }
        if state.bad.load(Relaxed) != 0 {
            return Err("Audio interrupted".into());
        }
        if state.frames.load(Relaxed) == 0 {
            return Err("Wait for Listening".into());
        }
        Ok(text)
    })
}
