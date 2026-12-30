//! Symbol im Infobereich. Linksklick: Schnellzugriff, Doppelklick: großes Fenster, Rechtsklick: Menü.

use crate::core::{Cmd, Core, short_name};
use crate::model::{Config, builtin_chains};
use crossbeam_channel::Sender;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum UiCmd {
    Full,
    /// Schnellzugriff an dieser Bildschirmposition (physische Pixel)
    Flyout(i32, i32),
    Quit,
}

pub type UiSender = Arc<dyn Fn(UiCmd) + Send + Sync>;

const REFRESH: u32 = WM_APP + 1;

/// Das M der Icon-Familie (Designregel): runde Linie mit Verlauf auf dunkler Kachel, der Punkt ersetzt
/// das Ende rechts unten. Gold im Normalfall, stumm in Rot. Vierfache Überabtastung für glatte Kanten.
pub fn icon_rgba(size: u32, muted: bool) -> Vec<u8> {
    const LINE: [[f32; 2]; 5] = [[54.0, 204.0], [54.0, 64.0], [128.0, 148.0], [202.0, 64.0], [202.0, 162.0]];
    let (tile, stops): ([f32; 3], [[f32; 3]; 3]) = if muted {
        ([50.0, 17.0, 19.0], [[213.0, 26.0, 42.0], [234.0, 115.0, 125.0], [255.0, 204.0, 208.0]])
    } else {
        ([35.0, 26.0, 7.0], [[214.0, 134.0, 0.0], [240.0, 181.0, 37.0], [255.0, 238.0, 193.0]])
    };
    // Kleine Größen brauchen eine dickere Linie, sonst verschwimmt sie
    let (half, dot) = if size <= 24 { (18.0, 19.0) } else { (15.0, 15.0) };
    let segment = |x: f32, y: f32, [x0, y0]: [f32; 2], [x1, y1]: [f32; 2]| {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let t = (((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - x0 - t * dx).hypot(y - y0 - t * dy)
    };
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut n, mut sum) = (0.0f32, [0.0f32; 3]);
            for s in 0..16 {
                let x = (px as f32 + (s % 4) as f32 / 4.0 + 0.125) / size as f32 * 256.0;
                let y = (py as f32 + (s / 4) as f32 / 4.0 + 0.125) / size as f32 * 256.0;
                let (qx, qy) = (((x - 128.0).abs() - 68.0).max(0.0), ((y - 128.0).abs() - 68.0).max(0.0));
                if qx.hypot(qy) > 60.0 {
                    continue;
                }
                n += 1.0;
                let c = if (x - 202.0).hypot(y - 204.0) < dot {
                    [255.0; 3]
                } else if LINE.windows(2).any(|w| segment(x, y, w[0], w[1]) < half) {
                    let t = (((x - 50.0) - (y - 210.0)) / 300.0).clamp(0.0, 1.0) * 2.0;
                    let i = (t as usize).min(1);
                    std::array::from_fn(|c| stops[i][c] + (stops[i + 1][c] - stops[i][c]) * (t - i as f32))
                } else {
                    tile
                };
                (0..3).for_each(|i| sum[i] += c[i]);
            }
            out.extend(sum.map(|v| (v / n.max(1.0)).round() as u8));
            out.push((n / 16.0 * 255.0) as u8);
        }
    }
    out
}

/// Größe des Symbols im Infobereich bei der eingestellten Bildschirmskalierung
fn icon(muted: bool) -> Option<Icon> {
    let s = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
    Icon::from_rgba(icon_rgba(s, muted), s, s).ok()
}

fn menu(cfg: &Config) -> Menu {
    let m = Menu::new();
    let sep = || PredefinedMenuItem::separator();
    let _ = m.append(&MenuItem::with_id("open", "MicTool öffnen", true, None));
    let _ = m.append(&sep());
    let _ = m.append(&CheckMenuItem::with_id("mute_all", "Alle Mikros stumm", true, cfg.mute_all, None));
    for mic in cfg.mics.iter().filter(|m| m.enabled) {
        let id = mic.id;
        let s = Submenu::new(short_name(&mic.device.name), true);
        let _ = s.append(&CheckMenuItem::with_id(format!("mute:{id}"), "Stumm", true, mic.muted, None));
        let _ = s.append(&CheckMenuItem::with_id(format!("mon:{id}"), "Abhören", true, mic.monitor, None));
        let _ = s.append(&CheckMenuItem::with_id(format!("fx:{id}"), "Effekte", true, mic.chain_on, None));
        let c = Submenu::new("Preset laden", true);
        for n in builtin_chains().iter().map(|(n, _)| n.to_string()).chain(cfg.chain_presets.iter().map(|p| p.name.clone())) {
            let _ = c.append(&MenuItem::with_id(format!("chain:{id}:{n}"), &n, true, None));
        }
        let _ = s.append(&c);
        let _ = m.append(&s);
    }
    let _ = m.append(&sep());
    if !cfg.sounds.is_empty() {
        let _ = m.append(&MenuItem::with_id("stop", "Sounds stoppen", true, None));
    }
    let _ = m.append(&MenuItem::with_id("quit", "Beenden", true, None));
    m
}

pub fn load_chain(cfg: &mut Config, mic: usize, name: &str) {
    let own = cfg.chain_presets.iter().find(|p| p.name == name).map(|p| p.chain.clone());
    let chain = own.or_else(|| builtin_chains().into_iter().find(|(n, _)| *n == name).map(|(_, c)| c));
    if let Some(c) = chain {
        cfg.assign_chain(mic, c);
    }
}

fn on_menu(core: &Core, ui: &UiSender, id: &str) {
    let mut it = id.splitn(3, ':');
    let (what, mic, arg) = (it.next().unwrap_or(""), it.next().and_then(|m| m.parse::<u32>().ok()), it.next().unwrap_or(""));
    match (what, mic) {
        ("open", _) => ui(UiCmd::Full),
        ("quit", _) => ui(UiCmd::Quit),
        ("mute_all", _) => core.toggle_mute_all(),
        ("stop", _) => core.send(Cmd::StopSound(None)),
        ("mute", Some(m)) => core.toggle_mute(m),
        (_, Some(m)) => core.edit(|c| {
            let Some(i) = c.mics.iter().position(|x| x.id == m) else { return };
            match what {
                "mon" => c.mics[i].monitor ^= true,
                "fx" => c.mics[i].chain_on ^= true,
                "chain" => load_chain(c, i, arg),
                _ => {}
            }
        }),
        _ => {}
    }
}

pub fn spawn(core: Arc<Core>, ui: UiSender) {
    let thread = Arc::new(AtomicU32::new(0));
    let t = thread.clone();
    core.on_change(move || {
        let id = t.load(Relaxed);
        if id != 0 {
            unsafe { PostThreadMessageW(id, REFRESH, 0, 0) };
        }
    });

    let u = ui.clone();
    let click: Sender<UiCmd> = {
        // Einfachklick erst nach der Doppelklickzeit wäre träge: sofort öffnen, Doppelklick wechselt zum großen Fenster
        let (tx, rx) = crossbeam_channel::unbounded();
        std::thread::spawn(move || rx.iter().for_each(|c| u(c)));
        tx
    };
    TrayIconEvent::set_event_handler(Some(move |e| match e {
        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, position, .. } => {
            let _ = click.send(UiCmd::Flyout(position.x as i32, position.y as i32));
        }
        TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => {
            let _ = click.send(UiCmd::Full);
        }
        _ => {}
    }));
    let (c2, u2) = (core.clone(), ui.clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| on_menu(&c2, &u2, e.id().as_ref()))));

    std::thread::Builder::new()
        .name("tray".into())
        .spawn(move || unsafe {
            let mut m: MSG = std::mem::zeroed();
            // Nachrichtenschlange anlegen, bevor andere Threads etwas schicken
            PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            thread.store(GetCurrentThreadId(), Relaxed);
            let cfg = core.cfg.lock().unwrap().clone();
            let mut muted = cfg.mute_all;
            let tray: Option<TrayIcon> = TrayIconBuilder::new()
                .with_icon(icon(muted).expect("Symbol"))
                .with_tooltip("MicTool")
                .with_menu(Box::new(menu(&cfg)))
                .with_menu_on_left_click(false)
                .build()
                .ok();
            let Some(tray) = tray else {
                core.say("Symbol im Infobereich konnte nicht angelegt werden.");
                return;
            };
            let mut last = cfg;
            while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                if m.message == REFRESH && m.hwnd.is_null() {
                    let cfg = core.cfg.lock().unwrap().clone();
                    // Reglerbewegungen ändern das Menü nicht
                    if menu_key(&cfg) != menu_key(&last) {
                        tray.set_menu(Some(Box::new(menu(&cfg))));
                    }
                    let active = cfg.mics.iter().filter(|m| m.enabled);
                    let now = cfg.mute_all || (active.clone().count() > 0 && active.clone().all(|m| m.muted));
                    if now != muted {
                        muted = now;
                        let _ = tray.set_icon(icon(muted));
                        let _ = tray.set_tooltip(Some(if muted { "MicTool: stumm" } else { "MicTool" }));
                    }
                    last = cfg;
                    continue;
                }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        })
        .unwrap();
}

fn menu_key(c: &Config) -> impl PartialEq + use<> {
    let mics: Vec<_> = c
        .mics
        .iter()
        .map(|m| (m.id, m.enabled, m.muted, m.monitor, m.chain_on, m.device.name.clone()))
        .collect();
    let names: Vec<_> = c.chain_presets.iter().map(|p| p.name.clone()).collect();
    (mics, names, c.mute_all, c.sounds.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_and_presets() {
        for m in [false, true] {
            let p = icon_rgba(32, m);
            assert_eq!(p.len(), 32 * 32 * 4);
            assert_eq!(p[3], 0, "Ecke ist durchsichtig");
            assert_eq!(p[(16 * 32 + 3) * 4 + 3], 255);
        }
        let mut c = Config::default();
        c.mics.push(Default::default());
        load_chain(&mut c, 0, "Laute Tastatur");
        assert_eq!(c.mics[0].chain.len(), 5);
        let ids: std::collections::HashSet<_> = c.mics[0].chain.iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), 5);
    }
}
