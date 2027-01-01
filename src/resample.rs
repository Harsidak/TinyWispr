// Preserve the filter history and exact rational phase across device packets.
pub struct Converter {
    rate: usize,
    buffer: Vec<f32>,
    base: usize,
    next: usize,
    kernels: Vec<Vec<f32>>,
    radius: usize,
    step: usize,
}
impl Converter {
    pub fn new(rate: usize) -> Self {
        let (mut a, mut b) = (rate, 16000);
        while b != 0 {
            (a, b) = (b, a % b)
        }
        let scale = (16000. / rate as f64).min(1.) * 0.94;
        let radius = (16. / scale).ceil() as usize;
        let kernels = (0..16000)
            .step_by(a)
            .map(|phase| {
                let mut weights: Vec<f32> = (0..2 * radius)
                    .map(|i| {
                        let d = std::f64::consts::PI
                            * (i as f64 + 1. - radius as f64 - phase as f64 / 16000.);
                        let s = d * scale;
                        let sinc = if s == 0. { 1. } else { s.sin() / s };
                        (sinc * (1. + (d / radius as f64).cos())) as f32
                    })
                    .collect();
                let sum = weights.iter().sum::<f32>();
                for w in &mut weights {
                    *w /= sum
                }
                weights
            })
            .collect();
        Self {
            rate,
            buffer: vec![],
            base: 0,
            next: 0,
            kernels,
            radius,
            step: a,
        }
    }
    pub fn push(&mut self, x: &[f32], end: bool) -> Vec<f32> {
        if self.rate == 16000 {
            return x.to_vec();
        }
        self.buffer.extend_from_slice(x);
        let n = self.base + self.buffer.len();
        let mut out = Vec::new();
        while self.next / 16000 + if end { 0 } else { self.radius } < n {
            let center = self.next / 16000 - self.base;
            let k = &self.kernels[(self.next % 16000) / self.step];
            let value = k
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    self.buffer[(center + 1 + i)
                        .saturating_sub(self.radius)
                        .min(self.buffer.len() - 1)]
                        * w
                })
                .sum();
            out.push(value);
            self.next += self.rate;
        }
        let drop = (self.next / 16000)
            .saturating_sub(self.radius + self.base)
            .min(self.buffer.len());
        self.buffer.drain(..drop);
        self.base += drop;
        out
    }
}
#[test]
fn boundaries() {
    for rate in [8000, 16000, 44100, 48000, 96000] {
        let x: Vec<f32> = (0..rate + 1).map(|i| (i as f32 * 0.05).sin()).collect();
        let expected = Converter::new(rate).push(&x, true);
        let mut c = Converter::new(rate);
        let mut y = vec![];
        for chunk in x.chunks(137) {
            y.extend(c.push(chunk, false))
        }
        y.extend(c.push(&[], true));
        assert_eq!(expected, y);
        assert_eq!(y.len(), (x.len() * 16000).div_ceil(rate));
    }
}
