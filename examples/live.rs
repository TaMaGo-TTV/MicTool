//! Hardware-Test ohne Oberfläche: öffnet alle echten Mikros und zeigt Zustand, Pegel, Last und Aussetzer.
//! Die Abhöre läuft dabei nur mit -40 dB mit. Mit einer Sprachdatei als zweitem Argument läuft diese
//! statt des Mikros in Schleife durch die Effektkette, um die Last beim Sprechen zu messen.
use mictool::core::Core;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(8);
    let speech = std::env::args().nth(2).map(|f| {
        let c = mictool::sound::Clip::load(std::path::Path::new(&f)).unwrap();
        (0..c.frames().min(12 * 48000)).map(|i| c.frame(i).0).collect::<Vec<f32>>()
    });
    let core = Core::start(std::env::var_os("MICTOOL_DIR").expect("MICTOOL_DIR setzen").into());
    core.ui_open.store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(600));
    core.edit(|c| {
        // Mit Sprachdatei reicht ein Mikro, sonst alle
        let n = if speech.is_some() { 1 } else { c.mics.len() };
        for m in c.mics.iter_mut().take(n) {
            (m.enabled, m.monitor, m.monitor_db) = (true, true, -40.0);
        }
    });
    if let Some(x) = &speech {
        std::thread::sleep(Duration::from_millis(1500));
        for m in &core.cfg.lock().unwrap().mics {
            if let Some(s) = core.strip(m.id) {
                let mut v = Vec::with_capacity((mictool::engine::TEST_SECS * 48000.0) as usize + 4800);
                v.extend_from_slice(x);
                *s.inject.lock().unwrap() = Some(v);
                s.test.store(mictool::engine::TEST_PLAY, Relaxed);
            }
        }
        core.touch();
    }
    for d in &core.view.lock().unwrap().devs.outputs {
        println!("Ausgang: {} standard={} kabel={}", d.name, d.default, d.cable);
    }
    for _ in 0..secs {
        std::thread::sleep(Duration::from_secs(1));
        for m in &core.cfg.lock().unwrap().mics {
            if let Some(s) = core.strip(m.id) {
                println!(
                    "{:<34} status={} ein={:6.1} dB aus={:6.1} dB cpu={:.2}% latenz={} {}",
                    mictool::core::short_name(&m.device.name),
                    s.status.load(Relaxed),
                    mictool::dsp::lin_to_db(s.in_peak.take()),
                    mictool::dsp::lin_to_db(s.out_peak.take()),
                    s.cpu.get() * 100.0,
                    s.latency.load(Relaxed),
                    s.error.lock().unwrap()
                );
            }
        }
        if let Some(i) = &core.view.lock().unwrap().monitor {
            println!("   Abhöre: status={} spitze={:.4} aussetzer={} {}", i.status, i.peak, i.underruns, i.error);
        }
    }
    core.quit();
}
