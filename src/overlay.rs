//! Stumm-Anzeige über allen Fenstern: Schild, Symbol und Leiste, jede für sich schaltbar.
//! Klicks gehen hindurch, außer beim Verschieben. Gezeichnet wird selbst, ohne Grafiktreiber,
//! damit neben einem Spiel weder RAM noch GPU gebraucht wird.

use crate::core::Core;
use crate::model::{OverlayCfg, OverlayWhen};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// `Core::overlay_mode`: normal, Vorschau (Seite in MicTool offen), Verschieben mit der Maus
pub const NORMAL: u8 = 0;
pub const PREVIEW: u8 = 1;
pub const MOVE: u8 = 2;

pub const PILL: usize = 0;
pub const DOT: usize = 1;
pub const BAR: usize = 2;

const REFRESH: u32 = WM_APP + 1;
/// So laut (nach den Effekten) muss es sein, um als Reden zu zählen: -36 dB
const TALK: f32 = 0.016;

static THREAD: AtomicU32 = AtomicU32::new(0);

pub fn poke() {
    let id = THREAD.load(Relaxed);
    if id != 0 {
        unsafe { PostThreadMessageW(id, REFRESH, 0, 0) };
    }
}

pub fn set_mode(core: &Core, mode: u8) {
    if core.overlay_mode.swap(mode, Relaxed) != mode {
        poke();
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    Open,
    Muted,
    /// Stumm, aber es redet jemand
    Talking,
}

// ---------------------------------------------------------------- Zeichnen

type Rgb = [f32; 3];

const fn rgb(v: u32) -> Rgb {
    [(v >> 16) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

/// Bild mit vormultiplizierter Deckkraft (R, G, B, A)
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub px: Vec<[f32; 4]>,
}

impl Image {
    fn new(w: i32, h: i32) -> Self {
        Image { w, h, px: vec![[0.0; 4]; (w * h) as usize] }
    }
    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if a > 0.0 && x >= 0 && y >= 0 && x < self.w && y < self.h {
            let p = &mut self.px[(y * self.w + x) as usize];
            for i in 0..4 {
                p[i] = p[i] * (1.0 - a) + if i < 3 { c[i] * a } else { a };
            }
        }
    }
    /// `dist` liefert den Abstand zum Rand der Form in Pixeln, innen negativ
    fn fill(&mut self, c: Rgb, a: f32, dist: impl Fn(f32, f32) -> f32) {
        for y in 0..self.h {
            for x in 0..self.w {
                self.blend(x, y, c, (0.5 - dist(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0) * a);
            }
        }
    }
    /// Für UpdateLayeredWindow
    fn bgra(&self) -> Vec<u8> {
        self.px.iter().flat_map(|p| [p[2], p[1], p[0], p[3]].map(|v| (v * 255.0).round() as u8)).collect()
    }
}

fn round_rect([x0, y0, x1, y1]: [f32; 4], r: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| {
        let qx = (x - (x0 + x1) / 2.0).abs() - (x1 - x0) / 2.0 + r;
        let qy = (y - (y0 + y1) / 2.0).abs() - (y1 - y0) / 2.0 + r;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    }
}

fn line(a: (f32, f32), b: (f32, f32), r: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - a.0 - t * dx).hypot(y - a.1 - t * dy) - r
    }
}

/// Mikrofon auf einem 24er-Raster um (cx, cy), auf Wunsch durchgestrichen
fn mic(img: &mut Image, cx: f32, cy: f32, s: f32, off: bool, bg: Rgb) {
    let at = |x: f32, y: f32| (cx + (x - 12.0) * s, cy + (y - 12.0) * s);
    let white = rgb(0xFFFFFF);
    img.fill(white, 1.0, line(at(12.0, 6.0), at(12.0, 11.0), 3.0 * s));
    let (ax, ay) = at(12.0, 11.0);
    let r = 6.2 * s;
    img.fill(white, 1.0, |x, y| {
        // Untere Hälfte eines Rings mit runden Enden
        let d = if y > ay { ((x - ax).hypot(y - ay) - r).abs() } else { ((x - ax).abs() - r).hypot(y - ay) };
        d - 0.85 * s
    });
    img.fill(white, 1.0, line(at(12.0, 17.4), at(12.0, 20.6), 0.85 * s));
    img.fill(white, 1.0, line(at(8.8, 20.8), at(15.2, 20.8), 0.85 * s));
    if off {
        img.fill(bg, 1.0, line(at(5.0, 3.6), at(20.4, 19.0), 1.1 * s));
        img.fill(white, 1.0, line(at(4.0, 4.6), at(19.4, 20.0), 0.9 * s));
    }
}

/// Text als Deckkraft-Maske, von Windows gezeichnet
fn text(t: &str, px: i32) -> (i32, i32, Vec<u8>) {
    let t: Vec<u16> = t.encode_utf16().collect();
    let face: Vec<u16> = "Segoe UI Semibold".encode_utf16().chain([0]).collect();
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let font = CreateFontW(-px, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET as _, OUT_DEFAULT_PRECIS as _, CLIP_DEFAULT_PRECIS as _, ANTIALIASED_QUALITY as _, 0, face.as_ptr());
        let old_font = SelectObject(dc, font as _);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, t.as_ptr(), t.len() as i32, &mut size);
        let (w, h) = (size.cx.max(1), size.cy.max(1));
        let mut out = vec![0; (w * h) as usize];
        if let Some((bmp, bits)) = dib(dc, w, h) {
            let old = SelectObject(dc, bmp as _);
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, 0x00FF_FFFF);
            TextOutW(dc, 0, 0, t.as_ptr(), t.len() as i32);
            GdiFlush();
            for (i, o) in out.iter_mut().enumerate() {
                *o = *bits.add(i * 4 + 1);
            }
            SelectObject(dc, old);
            DeleteObject(bmp as _);
        }
        SelectObject(dc, old_font);
        DeleteObject(font as _);
        DeleteDC(dc);
        (w, h, out)
    }
}

unsafe fn dib(dc: HDC, w: i32, h: i32) -> Option<(HBITMAP, *mut u8)> {
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = std::ptr::null_mut();
        let b = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        (!b.is_null() && !bits.is_null()).then_some((b, bits as *mut u8))
    }
}

/// `s`: Pixel je Einheit, `len`: Länge der Leiste in Pixeln, `frame`: Rahmen zum Anfassen mit
/// diesen Lageanteilen. Er ragt so über die Form hinaus, dass sie dabei nicht verrutscht.
pub fn draw(part: usize, look: Look, s: f32, len: i32, frame: Option<(f32, f32)>) -> Image {
    let label = (part == PILL).then(|| {
        let t = match look {
            Look::Open => "Mikro an",
            Look::Muted => "Stumm",
            Look::Talking => "Du bist stumm!",
        };
        text(t, (15.0 * s).round() as i32)
    });
    let (w, h) = match (&label, part) {
        (Some(l), _) => ((52.0 * s).round() as i32 + l.0, (36.0 * s).round() as i32),
        (_, DOT) => ((40.0 * s).round() as i32, (40.0 * s).round() as i32),
        _ => (len.max(8), (5.0 * s).round().max(2.0) as i32),
    };
    let (fw, fh) = if frame.is_some() { (w.max((60.0 * s) as i32), h + (22.0 * s) as i32) } else { (w, h) };
    let mut img = Image::new(fw, fh);
    let (ox, oy) = frame.map_or((0, 0), |(x, y)| (((fw - w) as f32 * x).round() as i32, ((fh - h) as f32 * y).round() as i32));
    if frame.is_some() {
        let b = [0.0, 0.0, fw as f32, fh as f32];
        let edge = (1.5 * s).max(1.0);
        img.fill(rgb(0xE8A33D), 1.0, round_rect(b, 6.0 * s));
        let inner = round_rect([edge, edge, b[2] - edge, b[3] - edge], 5.0 * s);
        // Innen durchscheinend, aber nie ganz leer: sonst ginge der Klick hindurch
        for y in 0..fh {
            for x in 0..fw {
                let k = (0.5 - inner(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                let p = &mut img.px[(y * fw + x) as usize];
                *p = std::array::from_fn(|i| p[i] * (1.0 - k) + if i == 3 { 0.35 * k } else { 0.0 });
            }
        }
    }
    let r = [ox as f32, oy as f32, (ox + w) as f32, (oy + h) as f32];
    let cy = (r[1] + r[3]) / 2.0;
    match part {
        PILL => {
            let (edge, bg) = match look {
                Look::Open => (rgb(0x97C459), rgb(0x15181C)),
                Look::Muted => (rgb(0xE24B4A), rgb(0x15181C)),
                Look::Talking => (rgb(0xFAC775), rgb(0x9A5B0C)),
            };
            let e = (1.5 * s).max(1.0);
            img.fill(edge, 1.0, round_rect(r, 18.0 * s));
            img.fill(bg, 1.0, round_rect([r[0] + e, r[1] + e, r[2] - e, r[3] - e], 18.0 * s - e));
            mic(&mut img, r[0] + 22.0 * s, cy, 0.92 * s, look != Look::Open, bg);
            let (tw, th, mask) = label.unwrap();
            let (tx, ty) = (ox + (36.0 * s).round() as i32, oy + (h - th) / 2);
            for (i, m) in mask.iter().enumerate() {
                img.blend(tx + i as i32 % tw, ty + i as i32 / tw, rgb(0xFFFFFF), *m as f32 / 255.0);
            }
        }
        DOT => {
            let bg = match look {
                Look::Open => rgb(0x3B6D11),
                Look::Muted => rgb(0xA32D2D),
                Look::Talking => rgb(0xBA7517),
            };
            img.fill(bg, 1.0, round_rect(r, 20.0 * s));
            mic(&mut img, (r[0] + r[2]) / 2.0, cy, 1.05 * s, look != Look::Open, bg);
        }
        _ => {
            let c = match look {
                Look::Open => rgb(0x97C459),
                Look::Muted => rgb(0xE24B4A),
                Look::Talking => rgb(0xEF9F27),
            };
            for y in oy..oy + h {
                (ox..ox + w).for_each(|x| img.blend(x, y, c, 1.0));
            }
        }
    }
    img
}

/// Hinweis des Mikro-Wächters
fn draw_alert(t: &str, s: f32) -> Image {
    let (tw, th, mask) = text(t, (16.0 * s).round() as i32);
    let (w, h) = ((60.0 * s).round() as i32 + tw, (42.0 * s).round() as i32);
    let mut img = Image::new(w, h);
    let (r, e, bg) = ([0.0, 0.0, w as f32, h as f32], (1.5 * s).max(1.0), rgb(0x9A5B0C));
    img.fill(rgb(0xFAC775), 1.0, round_rect(r, 21.0 * s));
    img.fill(bg, 1.0, round_rect([e, e, r[2] - e, r[3] - e], 21.0 * s - e));
    mic(&mut img, 25.0 * s, r[3] / 2.0, s, true, bg);
    let (tx, ty) = ((42.0 * s).round() as i32, (h - th) / 2);
    for (i, m) in mask.iter().enumerate() {
        img.blend(tx + i as i32 % tw, ty + i as i32 / tw, rgb(0xFFFFFF), *m as f32 / 255.0);
    }
    img
}

// ---------------------------------------------------------------- Lage

#[derive(Clone, Copy, PartialEq, Debug)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

struct Monitor {
    name: String,
    area: Rect,
    scale: f32,
    primary: bool,
}

fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> i32 {
        unsafe {
            let mut i: MONITORINFOEXW = std::mem::zeroed();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO) != 0 {
                let (mut dx, mut dy) = (96, 96);
                GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                let r = i.monitorInfo.rcMonitor;
                let n = i.szDevice.iter().position(|c| *c == 0).unwrap_or(i.szDevice.len());
                (*(out as *mut Vec<Monitor>)).push(Monitor {
                    name: String::from_utf16_lossy(&i.szDevice[..n]),
                    area: Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top },
                    scale: dx as f32 / 96.0,
                    primary: i.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                });
            }
        }
        1
    }
    let mut out: Vec<Monitor> = vec![];
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut out as *mut _ as LPARAM) };
    out
}

/// Der gewählte Bildschirm, sonst der Hauptbildschirm
fn choose<'a>(all: &'a [Monitor], name: &str) -> Option<&'a Monitor> {
    all.iter().find(|m| m.name == name).or(all.iter().find(|m| m.primary)).or(all.first())
}

/// Lage in Prozent des freien Platzes: 0 = ganz links/oben, 100 = ganz rechts/unten.
/// So passt sie auch nach einem Wechsel der Auflösung.
fn place(area: Rect, w: i32, h: i32, x: f32, y: f32) -> (i32, i32) {
    let f = |start: i32, room: i32, p: f32| start + (room as f32 * p / 100.0).round() as i32;
    (f(area.x, area.w - w, x), f(area.y, area.h - h, y))
}

/// Umkehrung von `place`, rastet an Rändern und in der Mitte ein
fn percent(area: Rect, w: i32, h: i32, left: i32, top: i32, snap: i32) -> (f32, f32) {
    let f = |v: i32, room: i32| {
        if room <= 0 {
            return 50.0;
        }
        let v = v.clamp(0, room);
        let near = [0, room / 2, room].into_iter().find(|t| (v - t).abs() <= snap);
        near.unwrap_or(v) as f32 / room as f32 * 100.0
    };
    (f(left - area.x, area.w - w), f(top - area.y, area.h - h))
}

// ---------------------------------------------------------------- Fenster

struct Window {
    hwnd: HWND,
    rect: Rect,
    /// 0 bis 1, für weiches Ein- und Ausblenden
    fade: f32,
    drawn: Option<Drawn>,
    moving: bool,
}

type Drawn = (Look, Rect, u8, u32, Option<(f32, f32)>);

struct State {
    core: Arc<Core>,
    cfg: OverlayCfg,
    muted: bool,
    wins: Vec<Window>,
    changed: Option<Instant>,
    /// Gerade eingeschaltet: kurz zeigen, wo was ist
    hello: Option<Instant>,
    loud: Vec<Instant>,
    /// Fenster und Griffpunkt
    drag: Option<(usize, i32, i32)>,
    raised: Instant,
    hidden_from_capture: bool,
    /// Fenster des Mikro-Wächters und was darin steht. Gibt es nur, solange er etwas meldet.
    alert: Option<(Window, String, u8)>,
}

/// So lange steht ein Hinweis des Mikro-Wächters
const ALERT: Duration = Duration::from_secs(7);

pub fn spawn(core: Arc<Core>) {
    core.on_change(poke);
    std::thread::Builder::new().name("anzeige".into()).spawn(move || run(core)).unwrap();
}

fn run(core: Arc<Core>) {
    unsafe {
        // Echte Pixel statt hochgerechneter, unabhängig vom Rest des Programms
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut m: MSG = std::mem::zeroed();
        PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        let (cfg, muted) = {
            let c = core.cfg.lock().unwrap();
            (c.overlay.clone(), c.all_muted())
        };
        let mut s = State {
            core,
            cfg,
            muted,
            wins: vec![],
            changed: None,
            hello: None,
            loud: vec![],
            drag: None,
            raised: Instant::now(),
            hidden_from_capture: false,
            alert: None,
        };
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let (mut timer, mut every) = (0usize, 0u32);
        loop {
            // Das kürzere von beiden, 0 heißt: erst bei einer Änderung
            let want = [s.tick(), s.tick_alert()].into_iter().filter(|w| *w != 0).min().unwrap_or(0);
            if want != every {
                if timer != 0 {
                    KillTimer(std::ptr::null_mut(), timer);
                    timer = 0;
                }
                if want != 0 {
                    timer = SetTimer(std::ptr::null_mut(), 0, want, None);
                }
                every = want;
            }
            if GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) <= 0 {
                return;
            }
            // Mausnachrichten kommen immer durch diese Schleife, eine eigene Fensterprozedur ist unnötig
            let at = (m.lParam as i16 as i32, (m.lParam >> 16) as i16 as i32);
            match m.message {
                REFRESH if m.hwnd.is_null() => s.reload(),
                WM_LBUTTONDOWN => s.grab(m.hwnd, at),
                WM_MOUSEMOVE if m.wParam & 1 == 0 => s.drop(),
                WM_MOUSEMOVE => s.pull(at),
                WM_LBUTTONUP => s.drop(),
                WM_TIMER if m.hwnd.is_null() => {}
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
    }
}

impl State {
    fn reload(&mut self) {
        let (cfg, muted) = {
            let c = self.core.cfg.lock().unwrap();
            (c.overlay.clone(), c.all_muted())
        };
        if muted != self.muted {
            self.muted = muted;
            self.changed = Some(Instant::now());
            self.loud.clear();
        }
        if cfg.on && !self.cfg.on {
            self.hello = Some(Instant::now());
        }
        // Während des Ziehens gilt die Lage unter der Maus
        if self.drag.is_none() {
            self.cfg = cfg;
        }
    }

    /// Redet gerade jemand, obwohl alles stumm ist? Einzelne Knackser zählen nicht.
    fn talking(&mut self) -> bool {
        let top = self.core.strips.lock().unwrap().values().filter(|s| !s.pc.load(Relaxed)).map(|s| s.muted_peak.take()).fold(0.0, f32::max);
        if !self.muted || !self.cfg.warn {
            return false;
        }
        if top > TALK {
            self.loud.push(Instant::now());
        }
        self.loud.retain(|t| t.elapsed() < Duration::from_millis(1200));
        self.loud.len() >= 3
    }

    /// Hinweis des Mikro-Wächters, unabhängig davon, ob die Stumm-Anzeige an ist. Rückgabe wie bei `tick`.
    fn tick_alert(&mut self) -> u32 {
        let now = self.core.alert.lock().unwrap().clone().filter(|(_, t)| t.elapsed() < ALERT).map(|a| a.0);
        if self.alert.is_none() {
            if now.is_none() {
                return 0;
            }
            let Some(w) = Window::new() else { return 0 };
            if self.cfg.hide_capture {
                unsafe { SetWindowDisplayAffinity(w.hwnd, WDA_EXCLUDEFROMCAPTURE) };
            }
            self.alert = Some((w, String::new(), 0));
        }
        let (w, text, shown) = self.alert.as_mut().unwrap();
        let goal = if now.is_some() { 1.0 } else { 0.0 };
        w.fade = if w.fade < goal { (w.fade + 0.15).min(goal) } else { (w.fade - 0.15).max(goal) };
        if w.fade == 0.0 {
            let (w, ..) = self.alert.take().unwrap();
            unsafe { DestroyWindow(w.hwnd) };
            return 0;
        }
        let alpha = (w.fade * 255.0) as u8;
        let new = now.filter(|t| t != text);
        if new.is_some() || *shown != alpha {
            if let Some(t) = new {
                *text = t;
            }
            *shown = alpha;
            let all = monitors();
            if let Some(m) = choose(&all, "") {
                let img = draw_alert(text, m.scale);
                w.put(&img, place(m.area, img.w, img.h, 50.0, 10.0), alpha);
            }
        }
        w.raise();
        if w.fade != goal { 16 } else { 250 }
    }

    /// Bringt alles auf Stand. Rückgabe: Zeit bis zum nächsten Mal in ms, 0 = erst bei einer Änderung.
    fn tick(&mut self) -> u32 {
        let mode = self.core.overlay_mode.load(Relaxed);
        if mode != MOVE && self.drag.is_some() {
            self.drop();
        }
        if !self.cfg.on {
            // Fenster ganz abbauen, dann kostet die Anzeige ausgeschaltet nichts
            self.wins.drain(..).for_each(|w| unsafe {
                DestroyWindow(w.hwnd);
            });
            return 0;
        }
        if self.wins.is_empty() {
            self.wins = (0..self.cfg.parts.len()).filter_map(|_| Window::new()).collect();
            self.hidden_from_capture = false;
        }
        if self.hidden_from_capture != self.cfg.hide_capture {
            self.hidden_from_capture = self.cfg.hide_capture;
            let how = if self.cfg.hide_capture { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
            self.wins.iter().for_each(|w| unsafe {
                SetWindowDisplayAffinity(w.hwnd, how);
            });
        }
        let secs = Duration::from_secs_f32(self.cfg.secs);
        let within = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() < secs);
        // Beim schnellen Einblenden zählen die Bilder nicht als eigene Lautstärkemessung
        let fading = self.wins.iter().any(|w| w.fade > 0.0 && w.fade < 1.0);
        let talking = if fading { self.loud.len() >= 3 } else { self.talking() };
        let (flash, hello) = (within(self.changed), within(self.hello));
        let look = match (self.muted, talking) {
            (true, true) => Look::Talking,
            (true, false) => Look::Muted,
            _ if mode != NORMAL || hello => Look::Muted,
            _ => Look::Open,
        };
        let raise = self.raised.elapsed() > Duration::from_secs(1);
        if raise {
            self.raised = Instant::now();
        }
        let all = monitors();
        let (mut moving, mut busy) = (false, self.muted && self.cfg.warn);
        for (i, w) in self.wins.iter_mut().enumerate() {
            let p = &self.cfg.parts[i];
            let show = p.on
                && (mode != NORMAL
                    || hello
                    || match p.when {
                        OverlayWhen::Muted => self.muted,
                        OverlayWhen::Change => flash || talking,
                        OverlayWhen::Always => true,
                    });
            let goal = if show { 1.0 } else { 0.0 };
            w.fade = if w.fade < goal { (w.fade + 0.15).min(goal) } else { (w.fade - 0.15).max(goal) };
            moving |= w.fade != goal;
            busy |= show;
            if w.fade == 0.0 {
                w.hide();
                continue;
            }
            // Beim Ausblenden nicht noch schnell die Farbe wechseln
            let look = if show { look } else { w.drawn.map_or(look, |d| d.0) };
            let Some(mon) = choose(&all, &p.screen) else { continue };
            w.show(i, look, mon, p.size / 100.0, p.len / 100.0, (p.x, p.y), w.fade * self.cfg.alpha / 100.0, mode == MOVE, raise);
        }
        if moving { 16 } else if busy { 100 } else { 0 }
    }

    fn grab(&mut self, hwnd: HWND, (x, y): (i32, i32)) {
        if self.core.overlay_mode.load(Relaxed) == MOVE {
            if let Some(i) = self.wins.iter().position(|w| w.hwnd == hwnd) {
                self.drag = Some((i, x, y));
                unsafe { SetCapture(hwnd) };
            }
        }
    }

    fn pull(&mut self, (x, y): (i32, i32)) {
        let Some((i, gx, gy)) = self.drag else { return };
        let r = self.wins[i].rect;
        // Zeiger auf dem Bildschirm; er bestimmt auch, auf welchem Monitor die Anzeige landet
        let (cx, cy) = (r.x + x, r.y + y);
        let all = monitors();
        let inside = |m: &&Monitor| (m.area.x..m.area.x + m.area.w).contains(&cx) && (m.area.y..m.area.y + m.area.h).contains(&cy);
        let p = &mut self.cfg.parts[i];
        let Some(m) = all.iter().find(inside).or(choose(&all, &p.screen)) else { return };
        p.screen = m.name.clone();
        (p.x, p.y) = percent(m.area, r.w, r.h, cx - gx, cy - gy, (8.0 * m.scale) as i32);
    }

    fn drop(&mut self) {
        let Some((i, ..)) = self.drag.take() else { return };
        unsafe { ReleaseCapture() };
        let p = self.cfg.parts[i].clone();
        self.core.edit(|c| {
            let to = &mut c.overlay.parts[i];
            (to.x, to.y, to.screen) = (p.x, p.y, p.screen);
        });
    }
}

impl Window {
    fn new() -> Option<Self> {
        let class: Vec<u16> = "MicTool-Anzeige\0".encode_utf16().collect();
        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let c = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL), ..std::mem::zeroed() };
            // Beim zweiten Mal gibt es die Klasse schon, das macht nichts
            RegisterClassW(&c);
            let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            let hwnd = CreateWindowExW(ex, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            (!hwnd.is_null()).then_some(Window { hwnd, rect: Rect { x: 0, y: 0, w: 1, h: 1 }, fade: 0.0, drawn: None, moving: false })
        }
    }

    fn hide(&mut self) {
        if self.drawn.take().is_some() {
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn show(&mut self, part: usize, look: Look, mon: &Monitor, size: f32, len: f32, (x, y): (f32, f32), alpha: f32, moving: bool, raise: bool) {
        let s = mon.scale * size;
        let frame = moving.then_some((x / 100.0, y / 100.0));
        let alpha = (alpha * 255.0).round() as u8;
        let key = (look, mon.area, alpha, (s * 1000.0) as u32 ^ ((len * 1000.0) as u32) << 16, frame.or(Some((x, y))));
        let fresh = self.drawn.is_none();
        if self.drawn != Some(key) || self.moving != moving {
            let img = draw(part, look, s, (mon.area.w as f32 * len) as i32, frame);
            let (left, top) = place(mon.area, img.w, img.h, x, y);
            unsafe {
                if self.moving != moving {
                    let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                    let t = WS_EX_TRANSPARENT as isize;
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if moving { ex & !t } else { ex | t });
                    self.moving = moving;
                }
            }
            self.put(&img, (left, top), alpha);
            self.rect = Rect { x: left, y: top, w: img.w, h: img.h };
            self.drawn = Some(key);
        }
        // Spiele im randlosen Fenster legen sich gern selbst nach oben
        if fresh || raise {
            self.raise();
        }
    }

    fn raise(&self) {
        unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }

    fn put(&self, img: &Image, (left, top): (i32, i32), alpha: u8) {
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if let Some((bmp, bits)) = dib(dc, img.w, img.h) {
                let old = SelectObject(dc, bmp as _);
                let b = img.bgra();
                std::ptr::copy_nonoverlapping(b.as_ptr(), bits, b.len());
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
                let (to, from, size) = (POINT { x: left, y: top }, POINT { x: 0, y: 0 }, SIZE { cx: img.w, cy: img.h });
                UpdateLayeredWindow(self.hwnd, std::ptr::null_mut(), &to, &size, dc, &from, 0, &blend, ULW_ALPHA);
                SelectObject(dc, old);
                DeleteObject(bmp as _);
            }
            DeleteDC(dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_survives_a_round_trip_and_snaps() {
        let a = Rect { x: -1920, y: 100, w: 1920, h: 1080 };
        assert_eq!(place(a, 120, 40, 0.0, 0.0), (-1920, 100));
        assert_eq!(place(a, 120, 40, 100.0, 100.0), (-120, 1140));
        let (x, y) = percent(a, 120, 40, -1500, 700, 8);
        assert_eq!(place(a, 120, 40, x, y), (-1500, 700));
        assert_eq!(percent(a, 120, 40, -1915, 9999, 8), (0.0, 100.0), "rastet ein und bleibt auf dem Bildschirm");
        assert_eq!(percent(a, 120, 40, -1920 + 903, 105, 8), (50.0, 0.0));
        // Volle Breite: kein Platz zum Verschieben, darf nicht durch null teilen
        assert_eq!(percent(a, 1920, 5, -1920, 100, 8).0, 50.0);
    }

    #[test]
    fn frame_does_not_shift_the_shape() {
        let a = Rect { x: 0, y: 0, w: 1920, h: 1080 };
        for (x, y) in [(0.0, 0.0), (50.0, 30.0), (100.0, 100.0)] {
            let bare = draw(BAR, Look::Muted, 1.0, 400, None);
            let framed = draw(BAR, Look::Muted, 1.0, 400, Some((x / 100.0, y / 100.0)));
            let row = (0..framed.h).find(|r| framed.px[(r * framed.w + framed.w / 2) as usize][0] > 0.88 && framed.px[(r * framed.w + framed.w / 2) as usize][1] < 0.31).unwrap();
            let (p, q) = (place(a, bare.w, bare.h, x, y), place(a, framed.w, framed.h, x, y));
            assert!((p.1 - q.1 - row).abs() <= 1, "{p:?} {q:?} {row}");
        }
    }

    #[test]
    fn shapes_are_drawn() {
        for look in [Look::Open, Look::Muted, Look::Talking] {
            for part in [PILL, DOT, BAR] {
                let i = draw(part, look, 1.5, 300, None);
                assert_eq!(i.px.len(), (i.w * i.h) as usize);
                assert!(i.px.iter().all(|p| p.iter().all(|v| (0.0..=1.001).contains(v)) && p[0] <= p[3] + 0.001));
                assert!(i.px[(i.h / 2 * i.w + i.w / 2) as usize][3] > 0.99);
            }
            assert_eq!(draw(PILL, look, 1.0, 0, None).px[0][3], 0.0, "Ecke ist durchsichtig");
        }
        assert!(draw(PILL, Look::Talking, 1.0, 0, None).w > draw(PILL, Look::Muted, 1.0, 0, None).w + 20, "Text wird gemessen");
        let a = draw_alert("RØDE NT-USB Mini: kein Ton mehr", 1.5);
        assert!(a.w > 250 && a.px[(a.h / 2 * a.w + 12) as usize][3] > 0.99 && a.px[0][3] == 0.0);
        let f = draw(DOT, Look::Muted, 1.0, 0, Some((0.5, 0.5)));
        assert!(f.px[(f.h / 2 * f.w + 4) as usize][3] > 0.2, "Rahmen lässt sich anfassen");
    }
}
