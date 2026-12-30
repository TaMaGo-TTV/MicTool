//! Prüft die Auto-Einrichtung ohne Mikro: `cargo run --release --example einrichten -- <Sprachdatei> [leise|normal|dumpf|laut]`
//! Mischt der Sprache Raumrauschen, Netzbrummen und künstliche Tasten- und Mausgeräusche bei.
use mictool::dsp::Biquad;
use mictool::model::BandKind;
use mictool::setup::{Takes, analyse};
use mictool::sound::Clip;
use std::path::Path;

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    // Raumrauschen, Brummen, Tasten, Pegel der Stimme, dumpfes Mikro
    let (room, hum, key, gain, dull) = match a.get(2).map(|s| s.as_str()) {
        Some("leise") => (0.00005, 0.0, 0.004, 1.0, false),
        Some("dumpf") => (0.0006, 0.0, 0.05, 1.0, true),
        Some("laut") => (0.006, 0.0, 0.5, 6.0, false),
        _ => (0.001, 0.002, 0.08, 1.0, false),
    };
    let clip = Clip::load(Path::new(&a[1])).unwrap();
    let mut r = Rng(0x1234_5678);
    let mut noise = |n: usize, clicks: f32, every: usize| -> Vec<f32> {
        let mut lp = Biquad::design(BandKind::LowPass, 900.0, 0.0, 0.5);
        let mut res = [(420.0, 3.0), (2300.0, 4.0), (4200.0, 5.0)].map(|(f, q)| Biquad::design(BandKind::Peak, f, 18.0, q));
        let (mut env, mut next) = (0.0f32, 9000);
        (0..n)
            .map(|i| {
                if clicks > 0.0 && i == next {
                    env = clicks * (0.6 + 0.4 * r.next().abs());
                    next += every + (r.next() * every as f32 * 0.4) as usize;
                }
                env *= 0.9985;
                let c = r.next() * env * 0.3;
                let w = std::f32::consts::TAU * 50.0 * i as f32 / 48000.0;
                let room = room * (lp.tick(r.next()) * 6.0 + r.next()) + hum * (w.sin() + 0.5 * (3.0 * w).sin() + 0.3 * (5.0 * w).sin());
                room + if env > 1e-5 { res.iter_mut().fold(c, |x, f| f.tick(x)) } else { 0.0 }
            })
            .collect()
    };
    let speech: Vec<f32> = (0..(14 * 48000).min(clip.frames())).map(|i| clip.frame(i).0 * gain).collect();
    let mut t = Takes { quiet: noise(5 * 48000, 0.0, 1), keys: noise(6 * 48000, key, 7000), mouse: noise(5 * 48000, key * 0.6, 12000), read: noise(speech.len(), 0.0, 1), loud: noise(5 * 48000, 0.0, 1) };
    t.read.iter_mut().zip(&speech).for_each(|(a, b)| *a += b);
    t.loud.iter_mut().zip(&speech).for_each(|(a, b)| *a += b * 3.0);
    let mut shelf = Biquad::design(BandKind::HighShelf, 3500.0, -12.0, 0.7);
    for x in [&mut t.quiet, &mut t.keys, &mut t.mouse, &mut t.read, &mut t.loud] {
        x.iter_mut().for_each(|v| {
            *v = if dull { shelf.tick(*v) } else { *v }.clamp(-1.0, 1.0);
        });
    }
    let start = std::time::Instant::now();
    match analyse(&t) {
        Err(e) => println!("Fehler: {e}"),
        Ok(o) => {
            println!("berechnet in {:.1} s\nvorher  {:.1?}\nnachher {:.1?}", start.elapsed().as_secs_f32(), o.before, o.after);
            for s in &o.chain {
                println!("  {:<20} {:?} {}", s.kind.name(), s.p, s.bands.iter().map(|b| format!("{:.0}Hz {:+.1}", b.freq, b.gain)).collect::<Vec<_>>().join(", "));
            }
            o.notes.iter().for_each(|n| println!("  - {n}"));
            o.tips.iter().for_each(|n| println!("  ! {n}"));
        }
    }
}
