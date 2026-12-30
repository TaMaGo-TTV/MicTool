//! Künstliche Testsignale für die Beispiele
#![allow(dead_code)]
use mictool::dsp::Biquad;
use mictool::model::BandKind;
use rustfft::{FftPlanner, num_complex::Complex32};

pub struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Raumrauschen, Netzbrummen und Tastenanschläge
    pub fn noise(&mut self, n: usize, room: f32, hum: f32, clicks: f32, every: usize) -> Vec<f32> {
        let mut lp = Biquad::design(BandKind::LowPass, 900.0, 0.0, 0.5);
        let mut res = [(420.0, 3.0), (2300.0, 4.0), (4200.0, 5.0)].map(|(f, q)| Biquad::design(BandKind::Peak, f, 18.0, q));
        let (mut env, mut next) = (0.0f32, 9000);
        (0..n)
            .map(|i| {
                if clicks > 0.0 && i == next {
                    env = clicks * (0.6 + 0.4 * self.next().abs());
                    next += every + (self.next() * every as f32 * 0.4) as usize;
                }
                env *= 0.9985;
                let c = self.next() * env * 0.3;
                let w = std::f32::consts::TAU * 50.0 * i as f32 / 48000.0;
                let room = room * (lp.tick(self.next()) * 6.0 + self.next()) + hum * (w.sin() + 0.5 * (3.0 * w).sin() + 0.3 * (5.0 * w).sin());
                room + if env > 1e-5 { res.iter_mut().fold(c, |x, f| f.tick(x)) } else { 0.0 }
            })
            .collect()
    }
}

/// Macht aus Sprache Geflüstertes: gleiche Formanten und Silben, aber Rauschen statt Stimmton
pub fn whisper(x: &[f32], gain: f32) -> Vec<f32> {
    const N: usize = 1024;
    let mut pl = FftPlanner::new();
    let (fwd, inv) = (pl.plan_fft_forward(N), pl.plan_fft_inverse(N));
    let win: Vec<f32> = (0..N).map(|i| (std::f32::consts::PI * (i as f32 + 0.5) / N as f32).sin()).collect();
    let mut r = Rng(0x5eed_1234);
    let mut y = vec![0.0; x.len() + N];
    let mut b = vec![Complex32::default(); N];
    for s in (0..x.len().saturating_sub(N)).step_by(N / 4) {
        (0..N).for_each(|i| b[i] = Complex32::new(x[s + i] * win[i], 0.0));
        fwd.process(&mut b);
        let m: Vec<f32> = b[..N / 2].iter().map(|c| c.norm_sqr()).collect();
        for k in 0..=N / 2 {
            let (a, e) = (k.saturating_sub(4), (k + 5).min(N / 2));
            let hz = k as f32 * 48000.0 / N as f32;
            // Beim Flüstern fehlen die Tiefen, die Höhen sind im Verhältnis stärker
            let tilt = (hz / (hz + 700.0)).powi(2) * (1.0 + hz / 2500.0).min(3.5);
            let g = (m[a.min(N / 2 - 1)..e].iter().sum::<f32>() / (e - a.min(N / 2 - 1)) as f32).sqrt() * tilt;
            let c = Complex32::from_polar(g, r.next() * std::f32::consts::PI);
            b[k] = c;
            if k > 0 && k < N / 2 {
                b[N - k] = c.conj();
            }
        }
        inv.process(&mut b);
        (0..N).for_each(|i| y[s + i] += b[i].re * win[i] * gain / N as f32 / 2.0);
    }
    y.truncate(x.len());
    y
}
