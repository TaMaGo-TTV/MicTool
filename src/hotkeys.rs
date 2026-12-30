//! Globale Tastenkürzel. Es werden nur die belegten Tasten abgefragt, und sie bleiben
//! für andere Programme nutzbar (wichtig für Push-to-Talk im Spiel). Maustasten gehen auch.

use crate::core::{Cmd, Core};
use crate::model::{Config, Hotkey, TalkMode};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyNameTextW, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW};

const MODS: [u8; 3] = [0x10, 0x11, 0x12]; // Umschalt, Strg, Alt
const ESC: u8 = 0x1B;

fn down(vk: u8) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    MuteAll,
    Mute(u32),
    Sound(u32),
    StopSounds,
    Overlay,
}

struct Bindings {
    press: Vec<(Hotkey, Action, bool)>,
    talk: Vec<(u32, TalkMode, Hotkey, Option<Instant>)>,
}

fn collect(cfg: &Config) -> Bindings {
    let mut press = vec![(cfg.mute_all_key.clone(), Action::MuteAll), (cfg.stop_sounds_key.clone(), Action::StopSounds), (cfg.overlay.key.clone(), Action::Overlay)];
    press.extend(cfg.mics.iter().map(|m| (m.mute_key.clone(), Action::Mute(m.id))));
    press.extend(cfg.sounds.iter().map(|s| (s.key.clone(), Action::Sound(s.id))));
    Bindings {
        // Startwert true: eine beim Belegen noch gehaltene Taste löst nicht sofort aus
        press: press.into_iter().filter(|(k, _)| !k.0.is_empty()).map(|(k, a)| (k, a, true)).collect(),
        talk: cfg
            .mics
            .iter()
            .filter(|m| m.enabled && m.talk != TalkMode::Open)
            .map(|m| (m.id, m.talk, m.talk_key.clone(), None))
            .collect(),
    }
}

/// Alle Tasten gedrückt; Zusatztasten müssen genau passen, damit F1 und Strg+F1 sich nicht stören.
fn pressed(k: &Hotkey, exact: bool, is_down: &dyn Fn(u8) -> bool) -> bool {
    !k.0.is_empty() && k.0.iter().all(|v| is_down(*v)) && (!exact || MODS.iter().all(|m| k.0.contains(m) || !is_down(*m)))
}

pub fn spawn(core: Arc<Core>) {
    std::thread::Builder::new().name("hotkeys".into()).spawn(move || run(core)).unwrap();
}

fn run(core: Arc<Core>) {
    let mut version = 0;
    let mut b = Bindings { press: vec![], talk: vec![] };
    loop {
        let v = core.version.load(Relaxed);
        if v != version {
            version = v;
            b = collect(&core.cfg.lock().unwrap());
            for (id, s) in core.strips.lock().unwrap().iter() {
                if !b.talk.iter().any(|t| t.0 == *id) {
                    s.talk_blocked.store(false, Relaxed);
                }
            }
        }
        if b.press.is_empty() && b.talk.is_empty() {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        }
        let paused = core.capturing_key.load(Relaxed);
        for (k, a, was) in &mut b.press {
            let now = pressed(k, true, &down);
            if now && !*was && !paused {
                match *a {
                    Action::MuteAll => core.toggle_mute_all(),
                    Action::Mute(id) => core.toggle_mute(id),
                    Action::StopSounds => core.send(Cmd::StopSound(None)),
                    Action::Overlay => core.edit(|c| c.overlay.on ^= true),
                    Action::Sound(id) => core.send(Cmd::Play(id)),
                }
            }
            *was = now;
        }
        for (id, mode, k, last) in &mut b.talk {
            if pressed(k, false, &down) {
                *last = Some(Instant::now());
            }
            // Kurz nachlaufen lassen, damit das Satzende nicht abgeschnitten wird
            let held = last.is_some_and(|t| t.elapsed() < Duration::from_millis(if *mode == TalkMode::PushToTalk { 180 } else { 20 }));
            if let Some(s) = core.strip(*id) {
                s.talk_blocked.store(held != (*mode == TalkMode::PushToTalk), Relaxed);
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

// ---------------------------------------------------------------- Aufnehmen und Benennen

pub enum Capture {
    Waiting(Hotkey),
    Done(Hotkey),
    Cancel,
}

/// Pro Bild aufrufen, solange eine Belegung aufgenommen wird. `held` merkt sich reine Zusatztasten.
pub fn capture(held: &mut Vec<u8>) -> Capture {
    if down(ESC) {
        return Capture::Cancel;
    }
    let mods: Vec<u8> = MODS.into_iter().filter(|m| down(*m)).collect();
    // Links- und Rechtsklick sind tabu, die einzelnen L/R-Zusatztasten stecken schon in MODS
    let key = (0x04u8..=0xFE).find(|v| !MODS.contains(v) && !(0xA0..=0xA5).contains(v) && !matches!(v, 0x5B | 0x5C) && down(*v));
    if let Some(k) = key {
        let mut all = mods;
        all.push(k);
        return Capture::Done(Hotkey(all));
    }
    if mods.is_empty() && !held.is_empty() {
        return Capture::Done(Hotkey(std::mem::take(held)));
    }
    if mods.len() > held.len() {
        *held = mods.clone();
    }
    Capture::Waiting(Hotkey(mods))
}

pub fn label(k: &Hotkey) -> String {
    k.0.iter().map(|v| key_name(*v)).collect::<Vec<_>>().join(" + ")
}

fn key_name(vk: u8) -> String {
    match vk {
        0x10 => return "Umschalt".into(),
        0x11 => return "Strg".into(),
        0x12 => return "Alt".into(),
        0x04 => return "Maus Mitte".into(),
        0x05 => return "Maus 4".into(),
        0x06 => return "Maus 5".into(),
        0x13 => return "Pause".into(),
        _ => {}
    }
    unsafe {
        let sc = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX);
        let ext = sc & 0xFF00 != 0 || matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x6F | 0x90);
        let mut buf = [0u16; 64];
        let n = GetKeyNameTextW((((sc & 0xFF) << 16) | ((ext as u32) << 24)) as i32, buf.as_mut_ptr(), 64);
        if n > 0 { String::from_utf16_lossy(&buf[..n as usize]) } else { format!("Taste {vk}") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_must_match_exactly() {
        let on = |keys: &'static [u8]| move |v: u8| keys.contains(&v);
        let f1 = Hotkey(vec![0x70]);
        let ctrl_f1 = Hotkey(vec![0x11, 0x70]);
        assert!(pressed(&f1, true, &on(&[0x70])));
        assert!(!pressed(&f1, true, &on(&[0x11, 0x70])));
        assert!(pressed(&f1, false, &on(&[0x11, 0x70])), "Push-to-Talk auch beim Ducken");
        assert!(pressed(&ctrl_f1, true, &on(&[0x11, 0x70])));
        assert!(!pressed(&Hotkey::default(), true, &on(&[0x70])));
        assert_eq!(label(&ctrl_f1), "Strg + F1");
    }

    #[test]
    fn collects_only_bound_keys() {
        let mut c = Config::default();
        assert!(collect(&c).press.is_empty());
        c.mute_all_key = Hotkey(vec![0x77]);
        c.mics.push(crate::model::MicCfg { id: 3, enabled: true, talk: TalkMode::PushToTalk, ..Default::default() });
        let b = collect(&c);
        assert_eq!((b.press.len(), b.press[0].1, b.talk.len()), (1, Action::MuteAll, 1));
    }
}
