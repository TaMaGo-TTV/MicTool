//! Zeigt, wie das Rohsignal eines Mikros bei Stille aussieht (nur Pegel, kein Ton wird gespeichert):
//! `MICTOOL_DIR=<Testordner> cargo run --release --example pegel -- "NT-USB"`
use mictool::core::Core;
use mictool::engine::{TEST_GRAB, TEST_LIVE};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

fn main() {
    let name = std::env::args().nth(1).expect("Teil des Mikronamens angeben");
    let core = Core::start(std::env::var_os("MICTOOL_DIR").expect("MICTOOL_DIR setzen").into());
    core.ui_open.store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(800));
    let mut id = 0;
    core.edit(|c| {
        c.mute_all = true;
        for m in &mut c.mics {
            m.enabled = m.device.name.contains(&name);
            if m.enabled {
                id = m.id;
            }
        }
    });
    std::thread::sleep(Duration::from_millis(1500));
    let s = core.strip(id).expect("Mikro nicht gefunden");
    for _ in 0..3 {
        *s.grab.lock().unwrap() = Vec::with_capacity(5 * 48000);
        s.test.store(TEST_GRAB, Relaxed);
        std::thread::sleep(Duration::from_millis(5200));
        s.test.store(TEST_LIVE, Relaxed);
        let x = std::mem::take(&mut *s.grab.lock().unwrap());
        let mut f: Vec<f32> = x.chunks_exact(480).map(|c| 10.0 * (c.iter().map(|v| v * v).sum::<f32>() / 480.0).max(1e-12).log10()).collect();
        f.sort_by(f32::total_cmp);
        let p = |k: usize| f.get(f.len().saturating_sub(1) * k / 100).copied().unwrap_or(-120.0);
        let zero = x.iter().filter(|v| **v == 0.0).count() * 100 / x.len().max(1);
        println!("status={} {} Samples, Pegel dB min {:.0} | 10% {:.0} | 50% {:.0} | 90% {:.0} | 97% {:.0} | max {:.0}, exakt null: {zero} %", s.status.load(Relaxed), x.len(), p(0), p(10), p(50), p(90), p(97), p(100));
    }
    core.quit();
}
