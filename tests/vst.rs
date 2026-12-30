//! Prüft den VST-Host gegen ein echtes Plugin.
//! Braucht MICTOOL_TEST_VST = Pfad zu einem Gain-Plugin, dessen Parameter 0 die Lautstärke ist (0..1).
//! Ohne die Variable wird nur die Fehlerbehandlung geprüft.

use mictool::model::{FxKind, FxSlot, VstCfg};
use mictool::vst::VstHost;
use std::sync::mpsc;
use std::time::Duration;

fn slot(id: u32, path: &str, params: Vec<f32>) -> FxSlot {
    let mut s = FxSlot::new(FxKind::Vst);
    s.id = id;
    s.vst = Some(VstCfg { path: path.into(), chunk: vec![], params });
    s
}

#[test]
fn loads_processes_and_restores_state() {
    let dir = std::env::temp_dir().join(format!("mictool-vst-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (tx, rx) = mpsc::channel();
    let host = VstHost::new(dir.clone(), Box::new(move |id, cfg| tx.send((id, cfg)).unwrap()));

    // Fehlerfälle dürfen nicht abstürzen und müssen eine Meldung liefern
    let text = dir.join("keine.dll");
    std::fs::write(&text, "das ist kein Plugin").unwrap();
    for bad in [text.to_str().unwrap(), "C:\\gibtsnicht.dll", "C:\\Windows\\System32\\version.dll"] {
        assert!(host.load(&slot(1, bad, vec![])).is_none());
        assert!(!host.info.lock().unwrap()[&1].error.is_empty(), "{bad}");
    }
    assert!(host.crashed_plugin().is_none(), "Marker muss nach dem Laden weg sein");

    if let Ok(path) = std::env::var("MICTOOL_TEST_VST") {
        let mut fx = host.load(&slot(2, &path, vec![])).expect("Plugin lädt");
        let info = host.info.lock().unwrap()[&2].clone();
        println!("Plugin: {} mit {} Parametern", info.name, info.params.len());
        assert!(info.error.is_empty() && !info.name.is_empty());

        host.set_param(2, 0, 0.25);
        let (id, state) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!((id, state.params[0]), (2, 0.25));
        let mut buf = vec![0.8; 1300]; // größer als ein interner Block
        fx.process(&mut buf);
        assert!(buf.iter().all(|v| (v - 0.2).abs() < 1e-6), "{:?}", &buf[..4]);

        // Zwei Instanzen gleichzeitig, die zweite mit gespeichertem Zustand
        let mut fx2 = host.load(&slot(3, &path, vec![0.5])).unwrap();
        let mut b = vec![0.8; 64];
        fx2.process(&mut b);
        assert!((b[63] - 0.4).abs() < 1e-6);
        drop(fx);
        std::thread::sleep(Duration::from_millis(400));
        assert!(!host.info.lock().unwrap().contains_key(&2), "Entladen räumt auf");
        fx2.process(&mut b);
        assert!((b[63] - 0.2).abs() < 1e-6);
    } else {
        println!("MICTOOL_TEST_VST nicht gesetzt: Plugin-Teil übersprungen");
    }
    drop(host);
    std::fs::remove_dir_all(dir).unwrap();
}
