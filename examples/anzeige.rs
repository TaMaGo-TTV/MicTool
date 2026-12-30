//! Prüft die Stumm-Anzeige: `cargo run --release --example anzeige -- bild.bmp`
//! Vorher `MICTOOL_DIR` auf einen Testordner setzen. Malt alle Formen in ein Bild und spielt dann
//! am echten Bildschirm Umschalten, Verschieben und Abschalten durch, ohne die Maus zu bewegen.
use mictool::core::Core;
use mictool::model::{MicCfg, OverlayWhen};
use mictool::overlay::{self, BAR, DOT, Look, MOVE, NORMAL, PILL, draw};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn sheet(path: &str) {
    let (w, h) = (900i32, 560i32);
    // Oben heller, unten dunkler Hintergrund
    let mut px: Vec<[f32; 3]> = (0..w * h).map(|i| if i / w < h / 2 { [0.75, 0.8, 0.85] } else { [0.16, 0.2, 0.24] }).collect();
    for half in 0..2 {
        for (r, look) in [Look::Muted, Look::Talking, Look::Open].into_iter().enumerate() {
            for (c, (part, s)) in [(PILL, 1.0), (PILL, 2.0), (DOT, 1.0), (DOT, 2.0), (BAR, 1.0)].into_iter().enumerate() {
                let img = draw(part, look, s, 120, (r == 1 && half == 1).then_some((0.5, 0.5)));
                let (ox, oy) = ([15, 200, 500, 590, 720][c], half * h / 2 + 8 + r as i32 * 90);
                for (i, p) in img.px.iter().enumerate() {
                    let q = &mut px[((oy + i as i32 / img.w) * w + ox + i as i32 % img.w) as usize];
                    (0..3).for_each(|k| q[k] = q[k] * (1.0 - p[3]) + p[k]);
                }
            }
        }
    }
    let mut b = b"BM".to_vec();
    for v in [54 + w * h * 4, 0, 54, 40, w, -h, 1 | 32 << 16, 0, w * h * 4, 0, 0, 0, 0] {
        b.extend(v.to_le_bytes());
    }
    b.extend(px.iter().flat_map(|p| [(p[2] * 255.0) as u8, (p[1] * 255.0) as u8, (p[0] * 255.0) as u8, 255]));
    std::fs::write(path, b).unwrap();
}

/// Fotografiert nur die Fläche dieses einen Fensters vom Bildschirm
fn photo(path: &str, [x, y, w, h]: [i32; 4]) {
    use windows_sys::Win32::Graphics::Gdi::*;
    let mut b = b"BM".to_vec();
    for v in [54 + w * h * 4, 0, 54, 40, w, -h, 1 | 32 << 16, 0, w * h * 4, 0, 0, 0, 0] {
        b.extend(v.to_le_bytes());
    }
    let mut px = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp as _);
        BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(dc, old);
        let mut i: BITMAPINFO = std::mem::zeroed();
        i.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        GetDIBits(dc, bmp, 0, h as u32, px.as_mut_ptr() as _, &mut i, DIB_RGB_COLORS);
        DeleteObject(bmp as _);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
    }
    b.extend(px);
    std::fs::write(path, b).unwrap();
}

/// Eigene Anzeige-Fenster: sichtbar?, Rechteck, Klicks gehen hindurch?
fn windows() -> Vec<(HWND, bool, [i32; 4], bool)> {
    let class: Vec<u16> = "MicTool-Anzeige\0".encode_utf16().collect();
    let (mut out, mut w) = (vec![], std::ptr::null_mut());
    unsafe {
        loop {
            w = FindWindowExW(std::ptr::null_mut(), w, class.as_ptr(), std::ptr::null());
            if w.is_null() {
                return out;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(w, &mut pid);
            if pid == std::process::id() {
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(w, &mut r);
                out.push((w, IsWindowVisible(w) != 0, [r.left, r.top, r.right - r.left, r.bottom - r.top], GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0));
            }
        }
    }
}

fn main() {
    unsafe { windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    sheet(&std::env::args().nth(1).expect("Bilddatei fehlt"));
    let dir = std::path::PathBuf::from(std::env::var_os("MICTOOL_DIR").expect("MICTOOL_DIR fehlt"));
    let core = Core::start(dir);
    overlay::spawn(core.clone());
    let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
    let show = |t: &str| {
        let v: Vec<_> = windows().into_iter().filter(|w| w.1).map(|w| (w.2, w.3)).collect();
        println!("{t}: {} sichtbar {v:?}", v.len());
        v.len()
    };
    wait(300);
    core.edit(|c| {
        c.mics = vec![MicCfg { id: 1, enabled: true, ..Default::default() }];
        c.mute_all = false;
        c.overlay = Default::default();
    });
    wait(300);
    assert_eq!(windows().len(), 0, "ausgeschaltet gibt es keine Fenster");
    core.edit(|c| {
        c.overlay.on = true;
        c.overlay.parts[2].on = true;
        c.overlay.parts[1].on = true;
        c.overlay.parts[1].when = OverlayWhen::Change;
    });
    wait(500);
    assert_eq!(show("gerade eingeschaltet"), 3);
    wait(1800);
    assert_eq!(show("Mikro an"), 0);
    core.edit(|c| c.mute_all = true);
    wait(500);
    assert_eq!(show("stumm"), 3);
    wait(1800);
    assert_eq!(show("länger stumm"), 2);
    overlay::set_mode(&core, MOVE);
    wait(500);
    assert_eq!(show("verschieben"), 3);
    // Ziehen mit gestellten Mausnachrichten
    let x = |c: &Core| c.cfg.lock().unwrap().overlay.parts.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>();
    let before = x(&core);
    let pill = windows().into_iter().filter(|w| w.1).find(|w| w.2[2] > 90 && w.2[2] < 400).unwrap();
    let at = |x: i32, y: i32| ((y as u16 as u32) << 16 | x as u16 as u32) as isize;
    unsafe {
        PostMessageW(pill.0, WM_LBUTTONDOWN, 1, at(10, 10));
        PostMessageW(pill.0, WM_MOUSEMOVE, 1, at(-400, 300));
        wait(200);
        PostMessageW(pill.0, WM_LBUTTONUP, 0, at(10, 10));
    }
    wait(300);
    println!("Lage vorher {before:?}\nnachher     {:?}", x(&core));
    show("nach dem Ziehen");
    overlay::set_mode(&core, NORMAL);
    wait(300);
    assert!(windows().iter().all(|w| w.3), "danach gehen Klicks wieder hindurch");
    // Reden trotz stumm: Das Schild wird breiter ("Du bist stumm!") und danach wieder schmal
    let width = || windows().iter().filter(|w| w.1 && w.2[3] < 60 && w.2[2] < 400).map(|w| w.2[2]).max().unwrap();
    let calm = width();
    let strip = std::sync::Arc::new(mictool::engine::StripShared::default());
    core.strips.lock().unwrap().insert(999, strip.clone());
    strip.muted_peak.raise(0.2);
    wait(300);
    assert_eq!(width(), calm, "ein einzelner Knackser warnt nicht");
    for _ in 0..25 {
        strip.muted_peak.raise(0.2);
        wait(40);
    }
    println!("Schild {calm} breit, beim Reden {}", width());
    assert!(width() > calm + 30);
    wait(1800);
    assert_eq!(width(), calm);
    core.edit(|c| c.overlay.on = false);
    wait(300);
    assert_eq!(windows().len(), 0);
    // Der Mikro-Wächter meldet sich auch bei ausgeschalteter Stumm-Anzeige und räumt danach auf
    core.edit(|c| c.guard.beep = false);
    core.send(mictool::core::Cmd::TryAlert);
    wait(800);
    assert_eq!(show("Mikro-Wächter"), 1);
    assert!(windows().iter().all(|w| w.3), "Klicks gehen hindurch");
    if let Some(p) = std::env::args().nth(2) {
        photo(&p, windows()[0].2);
    }
    wait(7500);
    assert_eq!(windows().len(), 0);
    println!("Mikros offen: {}", core.strips.lock().unwrap().values().filter(|s| s.status.load(Relaxed) == 1).count());
    core.quit();
}
