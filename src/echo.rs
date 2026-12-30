//! Echo-Unterdrückung (AEC3 aus WebRTC, dieselbe Technik wie in Browsern und Chatprogrammen).
//! Sie bekommt den Ton der Lautsprecher und rechnet ihn aus dem Mikrofonsignal heraus.

use crate::dsp::Fx;
use crate::engine::Source;
use crate::model::FxSlot;
use rtrb::Consumer;
use sonora::config::{EchoCanceller, MaxProcessingRate, Pipeline};
use sonora::{AudioProcessing, Config, StreamConfig};

const N: usize = 480;

pub struct Echo {
    apm: AudioProcessing,
    speakers: Source,
    inp: [f32; N],
    /// Ein Block Verzögerung, damit der Lautsprecherton sicher vor seinem Echo ankommt
    wait: [f32; N],
    out: [f32; N],
    n: usize,
}

impl Echo {
    pub fn new(speakers: Consumer<f32>) -> Self {
        let pipeline = Pipeline { maximum_internal_processing_rate: MaxProcessingRate::Rate48kHz, ..Default::default() };
        let cfg = Config { pipeline, echo_canceller: Some(EchoCanceller::default()), ..Default::default() };
        let mono = || StreamConfig::new(48_000, 1);
        let apm = AudioProcessing::builder().config(cfg).capture_config(mono()).render_config(mono()).build();
        Echo { apm, speakers: Source::new(0, speakers, 5.0), inp: [0.0; N], wait: [0.0; N], out: [0.0; N], n: 0 }
    }
}

impl Fx for Echo {
    fn set(&mut self, _: &FxSlot) {}
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            self.inp[self.n] = if x.is_finite() { *x } else { 0.0 };
            *x = self.out[self.n];
            self.n += 1;
            if self.n == N {
                self.n = 0;
                let (mut r, mut unused) = ([0.0; N], [0.0; N]);
                self.speakers.mix_into(&mut r, 1.0);
                let ok = self.apm.process_render_f32(&[&r[..]], &mut [&mut unused[..]]).is_ok()
                    && self.apm.process_capture_f32(&[&self.wait[..]], &mut [&mut self.out[..]]).is_ok();
                if !ok {
                    self.out = self.wait;
                }
                self.wait = self.inp;
            }
        }
        0.0
    }
    fn latency(&self) -> usize {
        N * 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::tests::{noise, rms_db};

    #[test]
    fn echo_goes_and_own_voice_stays() {
        let n = 48_000 * 14;
        // Lautsprecher: Rauschen in Silben. Das Echo kommt 40 ms später, leiser und dumpfer an.
        let play: Vec<f32> = noise(n, 0.3).iter().enumerate().map(|(i, v)| if i / 9_600 % 3 < 2 { *v } else { 0.0 }).collect();
        let mut lp = 0.0;
        let echo: Vec<f32> = (0..n)
            .map(|i| {
                lp += (if i > 1920 { play[i - 1920] } else { 0.0 } - lp) * 0.4;
                lp * 0.3
            })
            .collect();
        let voice: Vec<f32> = (0..n)
            .map(|i| {
                // Erst nur Echo, ab Sekunde 10 spricht jemand, während die Lautsprecher schweigen
                let t = i as f32 / 48_000.0;
                if t < 10.0 { 0.0 } else { (1..12).map(|h| (std::f32::consts::TAU * 130.0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 0.1 * (1.0 + (t * 25.0).sin()) }
            })
            .collect();
        let (mut p, c) = rtrb::RingBuffer::new(24_000);
        let mut fx = Echo::new(c);
        let mut y = vec![];
        for k in 0..n / N {
            let r = k * N..(k + 1) * N;
            let quiet = k * N >= 480_000;
            play[r.clone()].iter().for_each(|v| p.push(if quiet { 0.0 } else { *v }).unwrap());
            let mut b: Vec<f32> = r.map(|i| if quiet { voice[i] } else { echo[i] }).collect();
            fx.process(&mut b);
            y.extend(b);
        }
        let gone = rms_db(&y[240_000..470_000]) - rms_db(&echo[240_000..470_000]);
        assert!(gone < -25.0, "Echo nur {gone} dB leiser");
        let kept = rms_db(&y[576_000..n]) - rms_db(&voice[576_000..n]);
        assert!(kept.abs() < 1.5, "Stimme {kept} dB");
    }
}
