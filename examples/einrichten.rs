//! Prüft die Auto-Einrichtung ohne Mikro: `cargo run --release --example einrichten -- <Sprachdatei> [leise|normal|dumpf|laut]...`
//! Mischt der Sprache Raumrauschen, Netzbrummen und künstliche Tasten- und Mausgeräusche bei, das Flüstern wird aus ihr errechnet.
use mictool::dsp::Biquad;
use mictool::model::BandKind;
use mictool::setup::{Takes, analyse};
use mictool::sound::Clip;
use std::path::Path;
#[path = "gemeinsam/mod.rs"]
mod gemeinsam;
use gemeinsam::*;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let clip = Clip::load(Path::new(&a[1])).unwrap();
    for case in if a.len() > 2 { a[2..].to_vec() } else { vec!["normal".to_string()] } {
        run(&clip, &case);
    }
}

fn run(clip: &Clip, case: &str) {
    // Raumrauschen, Brummen, Tasten, Pegel der Stimme, dumpfes Mikro
    let (room, hum, key, gain, dull) = match case {
        "leise" => (0.00005, 0.0, 0.004, 1.0, false),
        "dumpf" => (0.0006, 0.0, 0.05, 1.0, true),
        "laut" => (0.006, 0.0, 0.5, 6.0, false),
        _ => (0.001, 0.002, 0.08, 1.0, false),
    };
    let mut r = Rng(0x1234_5678);
    let mut noise = |n: usize, clicks: f32, every: usize| r.noise(n, room, hum, clicks, every);
    let speech: Vec<f32> = (0..(14 * 48000).min(clip.frames())).map(|i| clip.frame(i).0 * gain).collect();
    let hush = whisper(&speech[..6 * 48000], 0.9);
    let mut t = Takes {
        quiet: noise(5 * 48000, 0.0, 1),
        keys: noise(6 * 48000, key, 7000),
        mouse: noise(5 * 48000, key * 0.6, 12000),
        read: noise(speech.len(), 0.0, 1),
        whisper: noise(6 * 48000, 0.0, 1),
        loud: noise(5 * 48000, 0.0, 1),
    };
    t.read.iter_mut().zip(&speech).for_each(|(a, b)| *a += b);
    t.whisper.iter_mut().zip(&hush).for_each(|(a, b)| *a += b);
    t.loud.iter_mut().zip(&speech).for_each(|(a, b)| *a += b * 3.0);
    let mut shelf = Biquad::design(BandKind::HighShelf, 3500.0, -12.0, 0.7);
    for x in [&mut t.quiet, &mut t.keys, &mut t.mouse, &mut t.read, &mut t.whisper, &mut t.loud] {
        x.iter_mut().for_each(|v| {
            *v = if dull { shelf.tick(*v) } else { *v }.clamp(-1.0, 1.0);
        });
    }
    let start = std::time::Instant::now();
    match analyse(&t) {
        Err(e) => println!("{case}: Fehler: {e}"),
        Ok(o) => {
            println!("{case}: berechnet in {:.1} s\nvorher  {:.1?}\nnachher {:.1?}", start.elapsed().as_secs_f32(), o.before, o.after);
            for s in &o.chain {
                println!("  {:<20} {:?} {}", s.kind.name(), s.p, s.bands.iter().map(|b| format!("{:.0}Hz {:+.1}", b.freq, b.gain)).collect::<Vec<_>>().join(", "));
            }
            o.notes.iter().for_each(|n| println!("  - {n}"));
            o.tips.iter().for_each(|n| println!("  ! {n}"));
        }
    }
}
