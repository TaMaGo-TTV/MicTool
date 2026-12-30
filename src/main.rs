#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crossbeam_channel::unbounded;
use mictool::tray::{UiCmd, UiSender};
use mictool::{core, hotkeys, overlay, remote, tray, ui};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Threading::{CreateEventW, EVENT_MODIFY_STATE, GetCurrentProcess, INFINITE, OpenEventW, SetEvent, SetProcessWorkingSetSize, WaitForSingleObject};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn signal(name: &str) -> bool {
    unsafe {
        let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
        if h.is_null() {
            return false;
        }
        SetEvent(h);
        CloseHandle(h);
        true
    }
}

/// Bittet ein laufendes MicTool, sich zu beenden, und wartet darauf (für Installer und Deinstallation)
fn quit_running(name: &str) {
    for _ in 0..80 {
        if !signal(&format!("{name}-Ende")) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Nur eine Instanz: ein zweiter Start holt das Fenster der ersten nach vorn.
    // Mit eigenem Datenordner (Tests) ist auch eine zweite erlaubt.
    let name = match std::env::var("MICTOOL_DIR") {
        Ok(d) => format!("MicTool-{:x}", d.bytes().fold(5381u64, |h, b| h.wrapping_mul(33) ^ b as u64)),
        Err(_) => "MicTool-Fenster".into(),
    };
    let has = |a: &str| args.iter().any(|x| x == a);
    if has("--quit") || has("--reset") {
        quit_running(&name);
        if has("--reset") {
            core::reset_windows(&core::default_dir());
        }
        return;
    }
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, wide(&name).as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { SetEvent(event) };
        return;
    }
    let end = unsafe { CreateEventW(std::ptr::null(), 0, 0, wide(&format!("{name}-Ende")).as_ptr()) };

    if core::update_on_start(&core::default_dir(), has("--tray")) {
        return;
    }
    let core = core::Core::start(core::default_dir());
    let (tx, rx) = unbounded::<UiCmd>();
    let ctx: Arc<Mutex<Option<eframe::egui::Context>>> = Default::default();
    let send: UiSender = {
        let ctx = ctx.clone();
        Arc::new(move |c| {
            let _ = tx.send(c);
            if let Some(ctx) = &*ctx.lock().unwrap() {
                ctx.request_repaint();
            }
        })
    };
    {
        let (send, event) = (send.clone(), event as usize);
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(event as _, INFINITE) } == 0 {
                send(UiCmd::Full);
            }
        });
    }
    {
        let (send, end) = (send.clone(), end as usize);
        std::thread::spawn(move || {
            if unsafe { WaitForSingleObject(end as _, INFINITE) } == 0 {
                send(UiCmd::Quit);
            }
        });
    }
    hotkeys::spawn(core.clone());
    overlay::spawn(core.clone());
    remote::spawn(core.clone());
    tray::spawn(core.clone(), send);

    let hidden = has("--tray") || (core.cfg.lock().unwrap().start_hidden && !has("--open"));
    let mut next = if has("--flyout") {
        Some(UiCmd::Flyout(i32::MAX / 2, i32::MAX / 2))
    } else {
        (!hidden).then_some(UiCmd::Full)
    };
    let mut fly_closed: Option<std::time::Instant> = None;
    loop {
        let cmd = match next.take() {
            Some(c) => c,
            None => match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            },
        };
        match cmd {
            UiCmd::Quit => break,
            // Der Klick aufs Tray-Symbol nimmt dem offenen Schnellzugriff erst den Fokus:
            // dann soll er zubleiben statt sofort wieder aufzugehen.
            UiCmd::Flyout(..) if fly_closed.is_some_and(|t| t.elapsed().as_millis() < 350) => continue,
            _ => {}
        }
        let slot = ctx.clone();
        next = ui::run(core.clone(), rx.clone(), cmd, move |c| *slot.lock().unwrap() = Some(c));
        *ctx.lock().unwrap() = None;
        // Der Grafiktreiber bleibt nach dem ersten Fenster geladen: seinen ungenutzten RAM an Windows zurückgeben
        unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
        if matches!(cmd, UiCmd::Flyout(..)) {
            fly_closed = Some(std::time::Instant::now());
        }
    }
    core.quit();
}
