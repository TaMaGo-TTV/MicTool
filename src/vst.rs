//! Schlanker Host für 64-Bit-VST2-Plugins.
//! Laden, Entladen und Editorfenster laufen auf einem eigenen Thread mit Nachrichtenschleife,
//! nur `processReplacing` wird vom Audio-Thread gerufen.

use crate::dsp::{Fx, SR};
use crate::model::{FxSlot, VstCfg};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use std::collections::HashMap;
use std::ffi::{CString, c_char, c_void};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const BLOCK: usize = 512;

type Dispatcher = unsafe extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize;
type Process = unsafe extern "C" fn(*mut AEffect, *const *const f32, *mut *mut f32, i32);

/// Binäre Schnittstelle eines VST2-Plugins
#[repr(C)]
struct AEffect {
    magic: i32,
    dispatcher: Option<Dispatcher>,
    _process: *const c_void,
    set_param: Option<unsafe extern "C" fn(*mut AEffect, i32, f32)>,
    get_param: Option<unsafe extern "C" fn(*mut AEffect, i32) -> f32>,
    num_programs: i32,
    num_params: i32,
    num_inputs: i32,
    num_outputs: i32,
    flags: i32,
    _r1: isize,
    _r2: isize,
    initial_delay: i32,
    _q1: i32,
    _q2: i32,
    _ratio: f32,
    _object: *mut c_void,
    _user: *mut c_void,
    _id: i32,
    _version: i32,
    process_replacing: Option<Process>,
    _process_f64: *const c_void,
    _future: [u8; 56],
}

const MAGIC: i32 = i32::from_be_bytes(*b"VstP");
const FLAG_EDITOR: i32 = 1;
const FLAG_REPLACING: i32 = 1 << 4;
const FLAG_CHUNKS: i32 = 1 << 5;

mod op {
    pub const OPEN: i32 = 0;
    pub const CLOSE: i32 = 1;
    pub const PARAM_NAME: i32 = 8;
    pub const SAMPLE_RATE: i32 = 10;
    pub const BLOCK_SIZE: i32 = 11;
    pub const MAINS: i32 = 12;
    pub const EDIT_RECT: i32 = 13;
    pub const EDIT_OPEN: i32 = 14;
    pub const EDIT_CLOSE: i32 = 15;
    pub const EDIT_IDLE: i32 = 19;
    pub const GET_CHUNK: i32 = 23;
    pub const SET_CHUNK: i32 = 24;
    pub const NAME: i32 = 45;
    pub const START: i32 = 71;
    pub const STOP: i32 = 72;
}

unsafe extern "C" fn host_callback(_: *mut AEffect, op: i32, _i: i32, _v: isize, ptr: *mut c_void, _o: f32) -> isize {
    let put = |s: &[u8]| {
        if !ptr.is_null() {
            unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), ptr as *mut u8, s.len()) };
        }
        1
    };
    match op {
        1 => 2400, // VST 2.4
        16 => SR as isize,
        17 => BLOCK as isize,
        32 | 33 => put(b"MicTool\0"),
        34 => 100,
        38 => 1, // Sprache
        _ => 0,
    }
}

/// Zeiger auf ein geladenes Plugin. Der VST-Thread besitzt es, der Audio-Thread darf nur verarbeiten.
#[derive(Clone, Copy)]
struct Ptr(*mut AEffect);
unsafe impl Send for Ptr {}
unsafe impl Sync for Ptr {}

impl Ptr {
    fn call(self, op: i32, index: i32, value: isize, ptr: *mut c_void, opt: f32) -> isize {
        unsafe { (*self.0).dispatcher.map_or(0, |d| d(self.0, op, index, value, ptr, opt)) }
    }
    fn text(self, op: i32, index: i32) -> String {
        let mut b = [0u8; 512]; // großzügig, manche Plugins schreiben mehr als erlaubt
        self.call(op, index, 0, b.as_mut_ptr() as *mut c_void, 0.0);
        let n = b.iter().position(|c| *c == 0).unwrap_or(0);
        String::from_utf8_lossy(&b[..n]).trim().to_string()
    }
    fn flags(self) -> i32 {
        unsafe { (*self.0).flags }
    }
    fn get(self, i: i32) -> f32 {
        unsafe { (*self.0).get_param.map_or(0.0, |g| g(self.0, i)) }
    }
    fn set(self, i: i32, v: f32) {
        unsafe {
            if let Some(s) = (*self.0).set_param {
                s(self.0, i, v)
            }
        }
    }
    fn num_params(self) -> i32 {
        unsafe { (*self.0).num_params.clamp(0, 4096) }
    }
    fn state(self) -> (Vec<u8>, Vec<f32>) {
        if self.flags() & FLAG_CHUNKS != 0 {
            let mut p: *mut c_void = null_mut();
            let n = self.call(op::GET_CHUNK, 0, 0, &mut p as *mut _ as *mut c_void, 0.0);
            // Obergrenze, damit ein defektes Plugin die Konfiguration nicht aufbläht
            if n > 0 && n < 8 << 20 && !p.is_null() {
                return (unsafe { std::slice::from_raw_parts(p as *const u8, n as usize) }.to_vec(), vec![]);
            }
        }
        (vec![], (0..self.num_params()).map(|i| self.get(i)).collect())
    }
}

// ---------------------------------------------------------------- Effekt in der Kette

struct VstFx {
    ptr: Ptr,
    key: u64,
    tx: Sender<Req>,
    ins: Vec<Vec<f32>>,
    outs: Vec<Vec<f32>>,
}
impl Fx for VstFx {
    fn set(&mut self, _: &FxSlot) {}
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        let Some(f) = (unsafe { (*self.ptr.0).process_replacing }) else { return 0.0 };
        for part in buf.chunks_mut(BLOCK) {
            let n = part.len();
            for i in &mut self.ins {
                i[..n].copy_from_slice(part);
            }
            let mut ip = [std::ptr::null::<f32>(); 32];
            let mut op = [null_mut::<f32>(); 32];
            ip.iter_mut().zip(&self.ins).for_each(|(a, b)| *a = b.as_ptr());
            op.iter_mut().zip(&mut self.outs).for_each(|(a, b)| *a = b.as_mut_ptr());
            unsafe { f(self.ptr.0, ip.as_ptr(), op.as_mut_ptr(), n as i32) };
            if self.outs.len() >= 2 {
                for (i, x) in part.iter_mut().enumerate() {
                    *x = (self.outs[0][i] + self.outs[1][i]) * 0.5;
                }
            } else {
                part.copy_from_slice(&self.outs[0][..n]);
            }
        }
        0.0
    }
    fn latency(&self) -> usize {
        unsafe { (*self.ptr.0).initial_delay.max(0) as usize }
    }
}
impl Drop for VstFx {
    fn drop(&mut self) {
        let _ = self.tx.send(Req::Unload(self.key));
    }
}

// ---------------------------------------------------------------- Host

#[derive(Clone, Default, PartialEq)]
pub struct VstInfo {
    pub name: String,
    pub error: String,
    pub has_editor: bool,
    pub params: Vec<(String, f32)>,
}

enum Req {
    Load { slot: u32, cfg: VstCfg, reply: Sender<Result<(Ptr, u64), String>> },
    Unload(u64),
    Edit(u32),
    SetParam(u32, i32, f32),
}

pub struct VstHost {
    tx: Sender<Req>,
    pub info: Arc<Mutex<HashMap<u32, VstInfo>>>,
    marker: PathBuf,
}

struct Loaded {
    slot: u32,
    key: u64,
    ptr: Ptr,
    lib: HMODULE,
    path: String,
    wnd: HWND,
    last_save: Instant,
}

pub type StateSink = Box<dyn Fn(u32, VstCfg) + Send>;

impl VstHost {
    pub fn new(dir: PathBuf, on_state: StateSink) -> Self {
        let (tx, rx) = unbounded();
        let info: Arc<Mutex<HashMap<u32, VstInfo>>> = Default::default();
        let i2 = info.clone();
        std::thread::Builder::new().name("vst".into()).spawn(move || host_thread(rx, i2, on_state)).unwrap();
        VstHost { tx, info, marker: dir.join("vst-laedt.txt") }
    }

    /// Pfad eines Plugins, das beim letzten Start während des Ladens abgestürzt ist
    pub fn crashed_plugin(&self) -> Option<String> {
        let p = std::fs::read_to_string(&self.marker).ok()?;
        let _ = std::fs::remove_file(&self.marker);
        Some(p)
    }

    pub fn load(&self, slot: &FxSlot) -> Option<Box<dyn Fx>> {
        let cfg = slot.vst.clone().filter(|v| !v.path.is_empty())?;
        let _ = std::fs::write(&self.marker, &cfg.path);
        let (reply, rx) = bounded(1);
        self.tx.send(Req::Load { slot: slot.id, cfg, reply }).ok()?;
        let res = rx.recv().unwrap_or_else(|_| Err("VST-Thread beendet".into()));
        let _ = std::fs::remove_file(&self.marker);
        match res {
            Ok((ptr, key)) => {
                let (ni, no) = unsafe { ((*ptr.0).num_inputs, (*ptr.0).num_outputs) };
                let bufs = |n: i32| (0..n.max(0)).map(|_| vec![0.0; BLOCK]).collect();
                Some(Box::new(VstFx { ptr, key, tx: self.tx.clone(), ins: bufs(ni), outs: bufs(no) }))
            }
            Err(e) => {
                self.info.lock().unwrap().insert(slot.id, VstInfo { error: e, ..Default::default() });
                None
            }
        }
    }

    pub fn open_editor(&self, slot: u32) {
        let _ = self.tx.send(Req::Edit(slot));
    }
    pub fn set_param(&self, slot: u32, i: usize, v: f32) {
        if let Some(p) = self.info.lock().unwrap().get_mut(&slot).and_then(|x| x.params.get_mut(i)) {
            p.1 = v;
        }
        let _ = self.tx.send(Req::SetParam(slot, i as i32, v));
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Liest aus dem PE-Kopf, ob die DLL zu diesem Programm passt, für eine verständliche Fehlermeldung.
fn is_64bit(path: &str) -> Option<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut b = [0u8; 64];
    f.read_exact(&mut b).ok()?;
    if &b[..2] != b"MZ" {
        return None;
    }
    f.seek(SeekFrom::Start(u32::from_le_bytes(b[60..64].try_into().ok()?) as u64)).ok()?;
    let mut h = [0u8; 6];
    f.read_exact(&mut h).ok()?;
    Some(u16::from_le_bytes([h[4], h[5]]) == 0x8664)
}

unsafe fn load_plugin(cfg: &VstCfg) -> Result<(Ptr, HMODULE), String> {
    match is_64bit(&cfg.path) {
        None => return Err("Datei fehlt oder ist keine DLL".into()),
        Some(false) => return Err("32-Bit-Plugin. Es werden nur 64-Bit-Plugins unterstützt".into()),
        _ => {}
    }
    unsafe {
        let lib = LoadLibraryExW(wide(&cfg.path).as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
        if lib.is_null() {
            return Err("DLL konnte nicht geladen werden".into());
        }
        let find = |n: &str| GetProcAddress(lib, CString::new(n).unwrap().as_ptr() as *const u8);
        let Some(entry) = find("VSTPluginMain").or_else(|| find("main")) else {
            FreeLibrary(lib);
            return Err("Kein VST2-Plugin (VST3 wird nicht unterstützt)".into());
        };
        type Host = unsafe extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize;
        let entry: unsafe extern "C" fn(Host) -> *mut AEffect = std::mem::transmute(entry);
        let e = entry(host_callback);
        if e.is_null() || (*e).magic != MAGIC {
            FreeLibrary(lib);
            return Err("Plugin hat sich nicht als VST2 gemeldet".into());
        }
        let p = Ptr(e);
        p.call(op::OPEN, 0, 0, null_mut(), 0.0);
        let err = if (*e).flags & FLAG_REPLACING == 0 || (*e).process_replacing.is_none() {
            Some("Plugin ist zu alt (kein processReplacing)")
        } else if (*e).num_outputs < 1 || (*e).num_outputs > 32 || !(1..=32).contains(&(*e).num_inputs) {
            Some("Plugin hat keinen Audioeingang (Instrumente gehen nicht)")
        } else {
            None
        };
        if let Some(err) = err {
            p.call(op::CLOSE, 0, 0, null_mut(), 0.0);
            FreeLibrary(lib);
            return Err(err.into());
        }
        p.call(op::SAMPLE_RATE, 0, 0, null_mut(), SR);
        p.call(op::BLOCK_SIZE, 0, BLOCK as isize, null_mut(), 0.0);
        if !cfg.chunk.is_empty() && (*e).flags & FLAG_CHUNKS != 0 {
            p.call(op::SET_CHUNK, 0, cfg.chunk.len() as isize, cfg.chunk.as_ptr() as *mut c_void, 0.0);
        } else {
            for (i, v) in cfg.params.iter().enumerate().take(p.num_params() as usize) {
                p.set(i as i32, *v);
            }
        }
        p.call(op::MAINS, 0, 1, null_mut(), 0.0);
        p.call(op::START, 0, 0, null_mut(), 0.0);
        Ok((p, lib))
    }
}

unsafe extern "system" fn wnd_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_CLOSE {
            // Der VST-Thread schließt: erst Editor abmelden, dann Fenster zerstören
            SetWindowLongPtrW(h, GWLP_USERDATA, 1);
            return 0;
        }
        DefWindowProcW(h, m, w, l)
    }
}

impl Loaded {
    fn open_editor(&mut self) {
        unsafe {
            if !self.wnd.is_null() {
                SetForegroundWindow(self.wnd);
                return;
            }
            if self.ptr.flags() & FLAG_EDITOR == 0 {
                return;
            }
            let rect = || {
                let mut r: *mut [i16; 4] = null_mut();
                self.ptr.call(op::EDIT_RECT, 0, 0, &mut r as *mut _ as *mut c_void, 0.0);
                if r.is_null() { None } else { Some(((*r)[3] as i32 - (*r)[1] as i32, (*r)[2] as i32 - (*r)[0] as i32)) }
            };
            let class = wide("MicToolVst");
            let inst = GetModuleHandleW(std::ptr::null());
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(wnd_proc);
            wc.hInstance = inst;
            wc.lpszClassName = class.as_ptr();
            wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
            RegisterClassW(&wc);
            let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
            let size = |w: i32, h: i32| {
                let mut r = RECT { left: 0, top: 0, right: w.clamp(120, 4000), bottom: h.clamp(60, 3000) };
                AdjustWindowRectEx(&mut r, style, 0, 0);
                (r.right - r.left, r.bottom - r.top)
            };
            let (w, h) = rect().unwrap_or((640, 400));
            let (cw, ch) = size(w, h);
            let title = wide(&self.ptr.text(op::NAME, 0));
            self.wnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                cw,
                ch,
                null_mut(),
                null_mut(),
                inst,
                std::ptr::null(),
            );
            if self.wnd.is_null() {
                return;
            }
            self.ptr.call(op::EDIT_OPEN, 0, 0, self.wnd, 0.0);
            // Viele Plugins kennen ihre Größe erst nach dem Öffnen
            if let Some((w, h)) = rect() {
                let (cw, ch) = size(w, h);
                SetWindowPos(self.wnd, null_mut(), 0, 0, cw, ch, SWP_NOMOVE | SWP_NOZORDER);
            }
            ShowWindow(self.wnd, SW_SHOW);
            SetForegroundWindow(self.wnd);
        }
    }

    fn close_editor(&mut self) {
        if !self.wnd.is_null() {
            self.ptr.call(op::EDIT_CLOSE, 0, 0, null_mut(), 0.0);
            unsafe { DestroyWindow(self.wnd) };
            self.wnd = null_mut();
        }
    }

    fn cfg(&self) -> VstCfg {
        let (chunk, params) = self.ptr.state();
        VstCfg { path: self.path.clone(), chunk, params }
    }
}

fn host_thread(rx: Receiver<Req>, info: Arc<Mutex<HashMap<u32, VstInfo>>>, on_state: StateSink) {
    // Plugin-Oberflächen erwarten COM im Apartment-Modus (Drag & Drop, Dateidialoge)
    unsafe { windows_sys::Win32::System::Ole::OleInitialize(std::ptr::null()) };
    let mut all: Vec<Loaded> = vec![];
    let mut next = 1u64;
    loop {
        let req = if all.iter().all(|l| l.wnd.is_null()) {
            // Ohne offenes Editorfenster schläft der Thread (Plugins mit Timern bekommen 5 Hz)
            let wait = if all.is_empty() { Duration::from_secs(3600) } else { Duration::from_millis(200) };
            rx.recv_timeout(wait)
        } else {
            rx.recv_timeout(Duration::from_millis(15))
        };
        match req {
            Ok(Req::Load { slot, cfg, reply }) => {
                let res = unsafe { load_plugin(&cfg) }.map(|(ptr, lib)| {
                    let key = next;
                    next += 1;
                    let path = cfg.path.clone();
                    let mut name = ptr.text(op::NAME, 0);
                    if name.is_empty() {
                        name = PathBuf::from(&path).file_stem().map(|s| s.to_string_lossy().into()).unwrap_or_default();
                    }
                    let has_editor = ptr.flags() & FLAG_EDITOR != 0;
                    let params = (0..ptr.num_params().min(64)).map(|i| (ptr.text(op::PARAM_NAME, i), ptr.get(i))).collect();
                    info.lock().unwrap().insert(slot, VstInfo { name, has_editor, params, error: String::new() });
                    all.push(Loaded { slot, key, ptr, lib, path, wnd: null_mut(), last_save: Instant::now() });
                    (ptr, key)
                });
                let _ = reply.send(res);
            }
            Ok(Req::Unload(key)) => {
                if let Some(i) = all.iter().position(|l| l.key == key) {
                    let mut l = all.remove(i);
                    l.close_editor();
                    l.ptr.call(op::STOP, 0, 0, null_mut(), 0.0);
                    l.ptr.call(op::MAINS, 0, 0, null_mut(), 0.0);
                    l.ptr.call(op::CLOSE, 0, 0, null_mut(), 0.0);
                    unsafe { FreeLibrary(l.lib) };
                    if !all.iter().any(|o| o.slot == l.slot) {
                        info.lock().unwrap().remove(&l.slot);
                    }
                }
            }
            Ok(Req::Edit(slot)) => {
                if let Some(l) = all.iter_mut().find(|l| l.slot == slot) {
                    l.open_editor();
                }
            }
            Ok(Req::SetParam(slot, i, v)) => {
                if let Some(l) = all.iter().find(|l| l.slot == slot) {
                    l.ptr.set(i, v);
                    on_state(slot, l.cfg());
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        unsafe {
            let mut m: MSG = std::mem::zeroed();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        for l in &mut all {
            if l.wnd.is_null() {
                continue;
            }
            l.ptr.call(op::EDIT_IDLE, 0, 0, null_mut(), 0.0);
            let closing = unsafe { GetWindowLongPtrW(l.wnd, GWLP_USERDATA) } == 1;
            if closing || l.last_save.elapsed() > Duration::from_secs(3) {
                l.last_save = Instant::now();
                on_state(l.slot, l.cfg());
            }
            if closing {
                l.close_editor();
            }
        }
    }
}

const _: () = assert!(std::mem::size_of::<c_char>() == 1);
