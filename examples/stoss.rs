//! Prüft den Tischstoß-Filter an echter Sprache: `cargo run --release --example stoss -- <Sprachdatei>`
//! Gibt aus, wie stark Schläge leiser werden und wie viel Bass die Stimme verliert.
use mictool::dsp::{Biquad, build};
use mictool::model::{BandKind, FxKind, FxSlot};
use mictool::sound::Clip;
use std::path::Path;

fn db(v: &[f32]) -> f32 {
    10.0 * (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).max(1e-12).log10()
}
fn low(v: &[f32]) -> Vec<f32> {
    let mut f = [Biquad::design(BandKind::LowPass, 200.0, 0.0, 0.7071); 2];
    v.iter().map(|x| f.iter_mut().fold(*x, |s, b| b.tick(s))).collect()
}

fn main() {
    let clip = Clip::load(Path::new(&std::env::args().nth(1).expect("Sprachdatei fehlt"))).unwrap();
    let voice: Vec<f32> = (0..clip.frames().min(48_000 * 20)).map(|i| clip.frame(i).0).collect();
    // Schläge: 55 bis 110 Hz mit etwas Klopfgeräusch, alle 1,3 s
    let mut hits = vec![0.0; voice.len()];
    let mut seed = 7u32;
    for (k, at) in (24_000..voice.len() - 24_000).step_by(62_400).enumerate() {
        let f = [55.0, 80.0, 110.0][k % 3];
        for i in 0..14_400 {
            let t = i as f32 / 48_000.0;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let knock = (seed as f32 / u32::MAX as f32 - 0.5) * 0.03 * (-t / 0.006).exp();
            hits[at + i] = 0.35 * (-t / 0.05).exp() * (1.0 - (-t / 0.002).exp()) * (std::f32::consts::TAU * f * t).sin() + knock;
        }
    }
    for sens in [25.0, 50.0, 75.0, 100.0] {
        let slot = FxSlot::with(FxKind::Thump, &[sens, -30.0, 200.0]);
        let run = |x: &[f32]| {
            let mut fx = build(&slot).unwrap();
            fx.set(&slot);
            let d = fx.latency();
            let mut y = x.to_vec();
            y.extend(vec![0.0; d]);
            y.chunks_mut(480).for_each(|c| {
                fx.process(c);
            });
            y.split_off(d)
        };
        let v = run(&voice);
        let (a, b) = (low(&voice), low(&v));
        // Je 50 ms: wie oft fehlt der Stimme mehr als 3 dB Bass, nur wo überhaupt Bass ist
        let loud: Vec<f32> = a.chunks(2400).zip(b.chunks(2400)).filter(|(x, _)| db(x) > db(&a) - 10.0).map(|(x, y)| db(y) - db(x)).collect();
        let hurt = loud.iter().filter(|d| **d < -3.0).count() as f32 / loud.len() as f32 * 100.0;
        println!("Empfindlichkeit {sens:3}: Schlag {:+.1} dB, Bass der Stimme {:+.2} dB, davon stark betroffen {hurt:.1} %", db(&run(&hits)) - db(&hits), db(&b) - db(&a));
    }
}
