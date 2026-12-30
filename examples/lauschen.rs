//! Prüft das Mithören für die Echo-Unterdrückung am echten Gerät: `cargo run --release --example lauschen`
//! Vorher `MICTOOL_DIR` auf einen Testordner setzen. Spielt selbst nichts ab.
use mictool::core::Core;
use mictool::model::{DevRef, FxKind, FxSlot};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

fn main() {
    let dir = std::path::PathBuf::from(std::env::var_os("MICTOOL_DIR").expect("MICTOOL_DIR fehlt"));
    let core = Core::start(dir);
    std::thread::sleep(Duration::from_millis(1500));
    core.edit(|c| {
        c.main_out = Some(DevRef { id: "keins".into(), name: "keins".into() });
        for i in 0..c.mics.len() {
            c.mics[i].enabled = i == 0;
            c.mics[i].monitor = false;
            let id = c.new_id();
            c.mics[i].chain = vec![FxSlot { id, ..FxSlot::new(FxKind::Echo) }];
        }
    });
    core.ui_open.store(true, Relaxed);
    for _ in 0..5 {
        std::thread::sleep(Duration::from_secs(1));
        let v = core.view.lock().unwrap().monitor.clone().unwrap_or_default();
        for s in core.strips.lock().unwrap().values().filter(|s| s.status.load(Relaxed) == 1) {
            println!("Mikro {:.3}, Verzögerung {} Samples, CPU {:.2} %, Lautsprecher offen {} {}", s.out_peak.take(), s.latency.load(Relaxed), s.cpu.get() * 100.0, v.status == 1, v.error);
        }
        let e = core.view.lock().unwrap().echo.clone().unwrap_or_default();
        println!("Mithören: läuft {}, Pegel {:.3} {}", e.status == 1, e.peak, e.error);
    }
    core.quit();
}
