//! Spielt einen Windows-Sound sehr leise über das echte Abhörgerät und prüft, dass der Ausgang danach wieder zugeht.
use mictool::core::{Cmd, Core};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

fn main() {
    let core = Core::start(std::env::var_os("MICTOOL_DIR").expect("MICTOOL_DIR setzen").into());
    core.ui_open.store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(500));
    core.edit(|c| {
        c.sounds.clear();
        c.mics.iter_mut().for_each(|m| m.enabled = false);
        (c.sounds_mon_db, c.sounds_out_db) = (-40.0, -40.0);
    });
    core.send(Cmd::AddSounds(vec!["C:\\Windows\\Media\\tada.wav".into(), "C:\\gibtsnicht.wav".into()]));
    std::thread::sleep(Duration::from_millis(200));
    let ids: Vec<u32> = core.cfg.lock().unwrap().sounds.iter().map(|s| s.id).collect();
    ids.iter().for_each(|id| core.send(Cmd::Play(*id)));
    let (mut heard, mut done, mut closed) = (false, false, false);
    for _ in 0..110 {
        std::thread::sleep(Duration::from_millis(100));
        let v = core.view.lock().unwrap().clone();
        match &v.monitor {
            Some(s) => {
                heard |= s.playing.iter().any(|p| p.0 == ids[0]) && s.peak > 0.0;
                done |= heard && s.playing.is_empty();
            }
            None => closed |= done,
        }
    }
    let err = core.view.lock().unwrap().sound_errors.get(&ids[1]).cloned();
    println!("gehört={heard} zu Ende={done} Ausgang wieder zu={closed} Fehlermeldung={err:?}");
    core.quit();
    assert!(heard && done && closed && err.is_some());
}
