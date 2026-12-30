//! Prüft an echten Geräten, dass Zuschauer eines Streams nicht alles doppelt hören:
//! `cargo run --release --example stream`. Spielt über die Engine einen sehr leisen 15-kHz-Ton ins
//! virtuelle Mikrofon und in die Abhöre und misst, wo er ankommt. Mikros bleiben zu.
use mictool::{devices, engine::Engine, model::{Config, DevRef}, sound::{Clip, Cut}, vst::VstHost};
use std::{f32::consts::TAU, sync::Arc, thread, time::{Duration, Instant}};
use wasapi::*;

const HZ: f32 = 15_000.0;

fn main() -> Result<(), WasapiError> {
    windows_core::init_mta().unwrap();
    let mut devs = devices::scan();
    let clip = Arc::new(Clip::from_f32(&(0..96_000).map(|i| 0.001 * (TAU * HZ * (i / 2 % 48_000) as f32 / 48_000.0).sin()).collect::<Vec<_>>()));
    let (main, mon) = (devs.main_out(&None).expect("kein Kabel").clone(), devs.monitor_out(&None).expect("keine Abhöre").clone());
    let r = |d: &devices::DevInfo| Some(DevRef { id: d.id.clone(), name: d.name.clone() });
    let cfg = Config { mics: vec![], main_out: r(&main), monitor_out: r(&mon), ..Default::default() };
    // Das andere Ende des Kabels, also was Discord als Mikro bekommt
    let mic = devs.inputs.iter().find(|d| d.cable).expect("kein Kabel").id.clone();
    let mut e = Engine::new(Arc::new(VstHost::new(std::env::temp_dir(), Box::new(|_, _| {}))));
    // Zum Vergleich erst ohne erkanntes Kabel, dann bleibt alles sichtbar wie früher
    for hidden in [false, true, false, true] {
        devs.outputs.iter_mut().for_each(|d| d.cable = hidden && d.id == main.id);
        e.apply(&cfg, &devs);
        if e.play(1, &clip, Cut::whole(&clip), 1.0, true, false) {
            e.apply(&cfg, &devs);
            e.play(1, &clip, Cut::whole(&clip), 1.0, true, false);
        }
        thread::sleep(Duration::from_millis(700));
        let v = thread::scope(|s| {
            let jobs = [s.spawn(|| level(app()?)), s.spawn(|| level(dev(&mic)?)), s.spawn(|| level(dev(&mon.id)?))];
            jobs.map(|j| j.join().unwrap())
        });
        let [stream, mic, echo] = v.map(|v| v.unwrap_or_else(|e| panic!("{e}")));
        println!("versteckt {hidden:<5}: Stream {stream:.0} dB, Mikro {mic:.0} dB, Mithören an der Abhöre {echo:.0} dB");
        assert_eq!(stream < -100.0, hidden, "Stream");
        assert!(mic > -75.0, "im Mikro muss der Ton ankommen");
    }
    println!("in Ordnung");
    Ok(())
}

/// Mitschnitt aller Töne dieses Programms, so wie Discord ihn macht
fn app() -> Result<AudioClient, WasapiError> {
    let _ = windows_core::init_mta();
    AudioClient::new_application_loopback_client(std::process::id(), true).join()
}

fn dev(id: &str) -> Result<AudioClient, WasapiError> {
    let _ = windows_core::init_mta();
    DeviceEnumerator::new()?.get_device(id)?.get_iaudioclient()
}

/// Pegel des Tons in einer Aufnahme von einer Sekunde
fn level(mut c: AudioClient) -> Result<f32, WasapiError> {
    let _ = windows_core::init_mta();
    let fmt = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
    c.initialize_client(&fmt, Direction::Capture, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 400_000 }, None)?;
    let (event, cap) = (c.set_get_eventhandle()?, c.get_audiocaptureclient()?);
    c.start_stream()?;
    let (mut x, mut buf, start) = (vec![], vec![0u8; 48_000 * 8], Instant::now());
    while start.elapsed() < Duration::from_millis(1200) {
        let _ = event.wait_for_event(100);
        loop {
            let (n, _) = cap.read_from_device(&mut buf)?;
            if n == 0 {
                break;
            }
            x.extend(buf[..n as usize * 8].chunks_exact(8).map(|f| f32::from_le_bytes([f[0], f[1], f[2], f[3]])));
        }
    }
    let x = &x[x.len() / 4..];
    let (mut a, mut b) = (0f64, 0f64);
    for (i, v) in x.iter().enumerate() {
        let w = std::f64::consts::TAU * HZ as f64 / 48_000.0 * i as f64;
        a += *v as f64 * w.cos();
        b += *v as f64 * w.sin();
    }
    Ok(20.0 * ((a.hypot(b) * 2.0 / x.len().max(1) as f64) as f32 + 1e-9).log10())
}
