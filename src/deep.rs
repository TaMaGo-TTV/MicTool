//! Gründliche Rauschunterdrückung mit DeepFilterNet 3. Das Netz ist größer als MicTool selbst und
//! steckt deshalb in einem eigenen Paket (Ordner `ki`), das erst auf Knopfdruck geladen wird.

use crate::dsp::Fx;
use crate::model::FxSlot;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};

/// Fassung der Schnittstelle, steht auch im Namen des Pakets
pub const ABI: u32 = 1;
pub const DLL: &str = "MicTool-KI.dll";
const N: usize = 480;

#[derive(Clone, Copy)]
struct Api {
    new: unsafe extern "C" fn(*mut u32) -> *mut c_void,
    limit: unsafe extern "C" fn(*mut c_void, f32),
    run: unsafe extern "C" fn(*mut c_void, *const f32, *mut f32) -> i32,
    free: unsafe extern "C" fn(*mut c_void),
}

static HOME: Mutex<Option<PathBuf>> = Mutex::new(None);
static API: Mutex<Option<Api>> = Mutex::new(None);

/// Wo das Paket liegt bzw. hinkommt
pub fn folder(dir: &Path) -> PathBuf {
    dir.join("ki")
}

pub fn set_home(dir: &Path) {
    *HOME.lock().unwrap() = Some(folder(dir));
}

pub fn present() -> bool {
    HOME.lock().unwrap().as_ref().is_some_and(|d| d.join(DLL).is_file())
}

fn api() -> Option<Api> {
    let mut a = API.lock().unwrap();
    if a.is_none() {
        let path = HOME.lock().unwrap().as_ref()?.join(DLL);
        let w: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
        // Bleibt bis zum Programmende geladen
        unsafe {
            let h = LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
            if h.is_null() {
                return None;
            }
            let get = |n: &std::ffi::CStr| GetProcAddress(h, n.as_ptr() as _);
            let abi: unsafe extern "C" fn() -> u32 = std::mem::transmute(get(c"mictool_ki_abi")?);
            if abi() != ABI {
                return None;
            }
            *a = Some(Api {
                new: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(get(c"mictool_ki_new")?),
                limit: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(get(c"mictool_ki_limit")?),
                run: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(get(c"mictool_ki_run")?),
                free: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(get(c"mictool_ki_free")?),
            });
        }
    }
    *a
}

pub struct Deep {
    api: Api,
    net: *mut c_void,
    delay: usize,
    inp: [f32; N],
    out: [f32; N],
    n: usize,
    /// Das Netz ist ausgefallen: ab da unverändert durchreichen statt stumm zu bleiben
    broken: bool,
}

// SAFETY: Das Netz gehört nur diesem Effekt und wird immer nur von einem Thread zugleich benutzt.
unsafe impl Send for Deep {}

impl Deep {
    /// None, solange das Paket fehlt
    pub fn new() -> Option<Self> {
        let api = api()?;
        let mut delay = 0;
        let net = unsafe { (api.new)(&mut delay) };
        (!net.is_null()).then(|| Deep { api, net, delay: delay as usize, inp: [0.0; N], out: [0.0; N], n: 0, broken: false })
    }
}

impl Drop for Deep {
    fn drop(&mut self) {
        unsafe { (self.api.free)(self.net) };
    }
}

impl Fx for Deep {
    fn set(&mut self, s: &FxSlot) {
        unsafe { (self.api.limit)(self.net, s.p[0]) };
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            self.inp[self.n] = if x.is_finite() { *x } else { 0.0 };
            *x = self.out[self.n];
            self.n += 1;
            if self.n == N {
                self.n = 0;
                self.broken = self.broken || unsafe { (self.api.run)(self.net, self.inp.as_ptr(), self.out.as_mut_ptr()) } != 0;
                if self.broken {
                    self.out = self.inp;
                }
            }
        }
        0.0
    }
    fn latency(&self) -> usize {
        N + self.delay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::tests::{noise, rms_db};
    use crate::model::FxKind;

    /// Braucht das gebaute Paket: MICTOOL_KI = Ordner mit MicTool-KI.dll
    #[test]
    fn removes_noise_if_present() {
        let Some(d) = std::env::var_os("MICTOOL_KI") else { return };
        *HOME.lock().unwrap() = Some(d.into());
        let mut fx = Deep::new().expect("Paket lädt nicht");
        assert_eq!(fx.latency(), 1920);
        fx.set(&FxSlot::new(FxKind::Deep));
        let x = noise(480_000, 0.03);
        let mut y = x.clone();
        let t = std::time::Instant::now();
        y.chunks_mut(441).for_each(|c| {
            fx.process(c);
        });
        println!("{:.2} % eines Kerns", t.elapsed().as_secs_f32() * 10.0);
        assert!(rms_db(&y[240_000..]) - rms_db(&x[240_000..]) < -25.0);
        // Ohne Absenkung kommt das Original heraus, nur verzögert
        fx.set(&FxSlot::with(FxKind::Deep, &[6.0]));
        let mut z = x.clone();
        z.chunks_mut(480).for_each(|c| {
            fx.process(c);
        });
        assert!((rms_db(&z[240_000..]) - rms_db(&x[240_000..]) + 6.0).abs() < 2.0);
    }
}
