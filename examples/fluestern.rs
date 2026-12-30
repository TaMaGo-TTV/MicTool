//! Misst, was die Rauschunterdrückung mit Geflüstertem macht: `cargo run --release --example fluestern -- sprache.wav`
use mictool::model::{FxKind, FxSlot};
use mictool::setup::render;
use mictool::sound::Clip;
#[path = "gemeinsam/mod.rs"]
mod gemeinsam;
use gemeinsam::*;

fn act_level(x: &[f32], act: &[bool]) -> f32 {
    let (s, n) = x.chunks_exact(480).zip(act).filter(|p| *p.1).fold((0.0, 0), |(s, n), (c, _)| (s + c.iter().map(|v| v * v).sum::<f32>() / 480.0, n + 1));
    10.0 * (s / n.max(1) as f32).max(1e-12).log10()
}
fn active(x: &[f32]) -> Vec<bool> {
    let f: Vec<f32> = x.chunks_exact(480).map(|c| 10.0 * (c.iter().map(|v| v * v).sum::<f32>() / 480.0).max(1e-12).log10()).collect();
    let mut s = f.clone();
    s.sort_by(f32::total_cmp);
    let top = s[s.len() * 95 / 100];
    f.iter().map(|v| *v > top - 20.0).collect()
}

fn main() {
    let clip = Clip::load(std::path::Path::new(&std::env::args().nth(1).unwrap())).unwrap();
    let s: Vec<f32> = (0..(14 * 48000).min(clip.frames())).map(|i| clip.frame(i).0 * 0.5).collect();
    let w = whisper(&s, 0.9);
    let mut r = Rng(77);
    let keys = r.noise(6 * 48000, 0.0003, 0.0, 0.03, 7000);
    let room = r.noise(s.len(), 0.0003, 0.0, 0.0, 1);
    let mix = |x: &[f32]| x.iter().zip(&room).map(|(a, b)| a + b).collect::<Vec<f32>>();
    let (s, w) = (mix(&s), mix(&w));
    let (sa, wa) = (active(&s), active(&w));
    let top = |x: &[f32]| {
        let mut f: Vec<f32> = x.chunks_exact(480).map(|c| 10.0 * (c.iter().map(|v| v * v).sum::<f32>() / 480.0).max(1e-12).log10()).collect();
        f.sort_by(f32::total_cmp);
        f[f.len() * 97 / 100]
    };
    println!("roh: Stimme {:.1}  Flüstern {:.1}  Tasten {:.1}", act_level(&s, &sa), act_level(&w, &wa), top(&keys));
    for p in [[100.0, 0.0, 0.0], [100.0, 35.0, 0.0], [100.0, 35.0, 30.0], [100.0, 35.0, 50.0], [100.0, 35.0, 80.0], [100.0, 80.0, 50.0]] {
        let c = [FxSlot::with(FxKind::LowCut, &[60.0]), FxSlot::with(FxKind::Denoise, &p)];
        let (a, b, k) = (render(&c, &s), render(&c, &w), render(&c, &keys));
        println!("{p:?}: Stimme {:+.1}  Flüstern {:+.1}  Tasten {:+.1}", act_level(&a, &sa) - act_level(&s, &sa), act_level(&b, &wa) - act_level(&w, &wa), top(&k) - top(&keys));
    }
}
