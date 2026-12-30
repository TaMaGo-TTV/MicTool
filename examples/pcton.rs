//! Prüft die Quelle "PC-Ton" an echten Geräten, mit einem sehr leisen 15-kHz-Ton.
//! Erst in einem anderen Fenster `pcton ton 20` starten, das spielt ihn wie ein fremdes Programm ab,
//! dann `pcton`. Der PC-Ton bleibt dabei stumm, im virtuellen Mikrofon ist also nichts zu hören.
//! `pcton ton 20 1` nimmt den Lautsprecher Nummer 1 statt des üblichen, `pcton geraete` misst danach jeden
//! Lautsprecher einzeln und sucht Lücken in der Aufnahme.
//! `pcton ohne <Prozess>` misst, was ankommt, wenn dieser Prozess samt Kindern fehlt.
use mictool::{apps, devices, engine::{Engine, ST_RUN, TEST_GRAB, TEST_LIVE}, model::{Config, DevRef}, sound::{Clip, Cut}, vst::VstHost};
use std::{f32::consts::TAU, sync::{Arc, atomic::Ordering::Relaxed}, thread::sleep, time::{Duration, Instant}};
use wasapi::*;

const HZ: f32 = 15_000.0;

fn main() {
    windows_core::init_mta().unwrap();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut devs = devices::scan();
    let clip = Arc::new(Clip::from_f32(&(0..96_000).map(|i| 0.001 * (TAU * HZ * (i / 2 % 48_000) as f32 / 48_000.0).sin()).collect::<Vec<_>>()));
    let mon = match args.get(2) {
        Some(n) => devs.outputs[n.parse::<usize>().unwrap()].clone(),
        None => devs.monitor_out(&None).expect("keine Abhöre").clone(),
    };
    let mut cfg = Config { mics: vec![], monitor_out: Some(DevRef { id: mon.id, name: mon.name }), ..Default::default() };
    let mut e = Engine::new(Arc::new(VstHost::new(std::env::temp_dir(), Box::new(|_, _| {}))));
    let play = |e: &mut Engine, cfg: &Config, devs: &devices::DevList| {
        e.apply(cfg, devs);
        if e.play(1, &clip, Cut::whole(&clip), 1.0, true, true) {
            e.apply(cfg, devs);
            e.play(1, &clip, Cut::whole(&clip), 1.0, true, true);
        }
    };
    match args.first().map(String::as_str) {
        Some("ton") => {
            // Ohne erkanntes Kabel versteckt sich die Engine nicht
            devs.outputs.iter_mut().for_each(|d| d.cable = false);
            play(&mut e, &cfg, &devs);
            sleep(Duration::from_secs(args[1].parse().unwrap()));
            println!("Prüfton gespielt, Pegel {:.4}", e.monitor_info().unwrap_or_default().peak);
        }
        Some("geraete") => {
            let id = cfg.add_pc();
            cfg.mics[0].muted = true;
            let sh = e.shared(id);
            for (k, d) in devs.outputs.iter().enumerate() {
                cfg.mics[0].speaker = Some(d.to_ref());
                e.apply(&cfg, &devs);
                sleep(Duration::from_millis(1200));
                *sh.grab.lock().unwrap() = Vec::with_capacity(48_000 * 2);
                sh.test.store(TEST_GRAB, Relaxed);
                sleep(Duration::from_millis(2300));
                sh.test.store(TEST_LIVE, Relaxed);
                let x = std::mem::take(&mut *sh.grab.lock().unwrap());
                let parts: Vec<f32> = x.chunks_exact(480).map(level).collect();
                let (lo, hi) = parts.iter().fold((0f32, -200f32), |(a, b), v| (a.min(*v), b.max(*v)));
                println!("{k} {:<46} {:.0} dB, je 10 ms {lo:.0} bis {hi:.0}, {} Samples, Last {:.2} %", d.name, level(&x), x.len(), sh.cpu.get() * 100.0);
            }
        }
        Some("ohne") => {
            let x = record(args[1].parse().unwrap()).unwrap();
            println!("ohne Prozess {}: {:.0} dB, {} Samples je Sekunde", args[1], level(&x), x.len());
        }
        _ => {
            println!("Sprachchat läuft als Prozess {:?}", apps::voice_chat());
            let id = cfg.add_pc();
            cfg.mics[0].muted = true;
            let sh = e.shared(id);
            sh.tap_on.store(true, Relaxed);
            for own in [false, true] {
                if own {
                    play(&mut e, &cfg, &devs);
                }
                for skip in [true, false] {
                    cfg.mics[0].skip_chat = skip;
                    e.apply(&cfg, &devs);
                    sleep(Duration::from_millis(1500));
                    let on = sh.status.load(Relaxed) == ST_RUN;
                    println!("MicTool spielt selbst {own:<5} ohne Chat {skip:<5}: läuft {on}, Ton {:.0} dB, Last {:.2} %", level(&sh.pre.read()), sh.cpu.get() * 100.0);
                }
            }
        }
    }
}

fn level(x: &[f32]) -> f32 {
    let (mut a, mut b) = (0f64, 0f64);
    for (i, v) in x.iter().enumerate() {
        let w = std::f64::consts::TAU * HZ as f64 / 48_000.0 * i as f64;
        a += *v as f64 * w.cos();
        b += *v as f64 * w.sin();
    }
    20.0 * ((a.hypot(b) * 2.0 / x.len().max(1) as f64) as f32 + 1e-9).log10()
}

fn record(pid: u32) -> Result<Vec<f32>, WasapiError> {
    let mut c = AudioClient::new_application_loopback_client(pid, false).join()?;
    c.initialize_client(&WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None), Direction::Capture, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 400_000 }, None)?;
    let (event, cap) = (c.set_get_eventhandle()?, c.get_audiocaptureclient()?);
    c.start_stream()?;
    let (mut x, mut buf, start) = (vec![], vec![0u8; 48_000 * 8], Instant::now());
    while start.elapsed() < Duration::from_secs(1) {
        let _ = event.wait_for_event(100);
        loop {
            let (n, _) = cap.read_from_device(&mut buf)?;
            if n == 0 {
                break;
            }
            x.extend(buf[..n as usize * 8].chunks_exact(8).map(|f| f32::from_le_bytes([f[0], f[1], f[2], f[3]])));
        }
    }
    Ok(x)
}
