/// A causal level rider for the 16 kHz recognizer. No new audio queue.
/// Keep the command pause detector on the original, unamplified audio.
pub struct Level {
    gain: f32,
    peak: f32,
    floor: f32,
    dc: f32,
    speech: f32,
}
impl Default for Level {
    fn default() -> Self {
        Self {
            gain: 1.,
            peak: 0.,
            floor: 0.00008,
            dc: 0.,
            speech: 0.,
        }
    }
}
impl Level {
    pub fn process(&mut self, x: &[f32], out: &mut [f32]) {
        if x.is_empty() {
            return;
        }
        debug_assert_eq!(x.len(), out.len());
        let (mut energy, mut peak) = (0f32, 0f32);
        for (&v, y) in x.iter().zip(out.iter_mut()) {
            // Remove DC and low frequency rumble on the amplified path.
            self.dc += 0.024 * (v - self.dc);
            *y = v - self.dc;
            energy += (*y) * (*y);
            peak = peak.max(y.abs());
        }
        let rms = (energy / x.len() as f32).sqrt();
        self.floor += (rms - self.floor) * if rms < self.floor { 0.15 } else { 0.009 };
        self.peak = peak.max(self.peak * 0.92);
        self.speech = rms.max(self.speech * 0.95);
        // Avoid lifting silence, sustained noise and loud speech. Use the recent
        // envelope instead of independently normalizing consonants and vowels.
        let signal = (rms / self.floor.max(0.00008) - 1.3).clamp(0., 1.);
        let boost = (0.022 / self.speech.max(0.0001))
            .min(0.31 / self.peak.max(0.0001))
            .clamp(1., 12.);
        let target = 1. + (boost - 1.) * signal;
        let cap = if peak > 0.31 {
            1.
        } else {
            (0.75 / peak.max(0.0001)).max(1.)
        };
        let start = self.gain.min(cap);
        self.gain = (start + (target - start) * if target < start { 0.75 } else { 0.42 }).min(cap);
        let slope = (self.gain - start) / x.len() as f32;
        for (i, (y, &v)) in out.iter_mut().zip(x).enumerate() {
            let g = start + slope * (i + 1) as f32;
            *y = (v + *y * (g - 1.)).clamp(-1., 1.);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn levels() {
        let mut l = Level::default();
        let mut y = [0.; 320];
        let quiet = std::array::from_fn::<_, 320, _>(|i| (i as f32 * 0.4).sin() * 0.002);
        for _ in 0..6 {
            l.process(&quiet, &mut y);
        }
        assert!(y.iter().any(|v| v.abs() > 0.012));
        l.process(&[0.98; 320], &mut y);
        assert!(y.iter().all(|s| s.is_finite() && s.abs() <= 1.));
        let mut l = Level::default();
        for _ in 0..50 {
            l.process(&[0.; 320], &mut y);
            assert_eq!(y, [0.; 320]);
        }
        let loud = quiet.map(|v| v * 70.);
        l.process(&loud, &mut y);
        assert_eq!(loud, y);
        l.process(&quiet[..3], &mut y[..3]);
    }
}
