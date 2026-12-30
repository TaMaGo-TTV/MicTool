//! Ausgabe, die Bildschirmübertragungen nicht mitschneiden.
//! Discord nimmt beim Übertragen den Ton aller Programme auf, egal an welches Gerät er geht, also
//! auch den ins virtuelle Mikrofon. Zuschauer hören die Stimme dann doppelt. Windows nimmt Streams mit
//! dem Schalter PREVENT_LOOPBACK davon aus. Er steht nicht in den SDK-Headern und `wasapi` reicht
//! ihn nicht durch, deshalb hier der direkte Weg. Lehnt Windows ihn ab, öffnet die Engine normal.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::AtomicBool;
use wasapi::{AudioClient, Device, Handle, WasapiError, WaveFormat};
use windows_core::{GUID, HRESULT};

const EVENTCALLBACK: u32 = 0x0004_0000;
const PREVENT_LOOPBACK: u32 = 0x0100_0000;
const SRC_DEFAULT_QUALITY: u32 = 0x0800_0000;
const AUTOCONVERTPCM: u32 = 0x8000_0000;
const IID_RENDER: GUID = GUID::from_u128(0xF294ACFC_3146_4483_A7BF_ADDCA7C260E2);

type Obj = *mut c_void;

/// Windows hat den Schalter abgelehnt, MicTool ist in Mitschnitten also zu hören
pub static REFUSED: AtomicBool = AtomicBool::new(false);

/// Zeiger auf Methode `i` eines COM-Objekts
unsafe fn method(o: Obj, i: usize) -> Obj {
    unsafe { *(*(o as *const *const Obj)).add(i) }
}
fn ok(hr: i32) -> Result<(), WasapiError> {
    Ok(HRESULT(hr).ok()?)
}

pub struct Hidden {
    client: AudioClient,
    render: Obj,
    frames: u32,
    event: Handle,
}

impl Hidden {
    /// `fmt` muss Stereo mit 32-Bit-Float sein, so schreibt `fill`.
    pub fn open(dev: &Device, fmt: &WaveFormat) -> Result<Self, WasapiError> {
        let client = dev.get_iaudioclient()?;
        let c = client.as_raw();
        let flags = EVENTCALLBACK | PREVENT_LOOPBACK | SRC_DEFAULT_QUALITY | AUTOCONVERTPCM;
        // SAFETY: Reihenfolge und Signaturen von IAudioClient sind fest: 3 Initialize, 4 GetBufferSize, 14 GetService.
        // `client` hält das Objekt am Leben, alle Zeiger zeigen auf lebende Variablen.
        unsafe {
            let initialize: unsafe extern "system" fn(Obj, i32, u32, i64, i64, *const c_void, *const GUID) -> i32 = std::mem::transmute(method(c, 3));
            ok(initialize(c, 0, flags, 0, 0, fmt.as_raw(), std::ptr::null()))?;
            let mut frames = 0;
            let size: unsafe extern "system" fn(Obj, *mut u32) -> i32 = std::mem::transmute(method(c, 4));
            ok(size(c, &mut frames))?;
            let event = client.set_get_eventhandle()?;
            let mut render = null_mut();
            let service: unsafe extern "system" fn(Obj, *const GUID, *mut Obj) -> i32 = std::mem::transmute(method(c, 14));
            ok(service(c, &IID_RENDER, &mut render))?;
            Ok(Hidden { client, render, frames, event })
        }
    }

    pub fn client(&self) -> &AudioClient {
        &self.client
    }
    pub fn wait(&self, ms: u32) {
        let _ = self.event.wait_for_event(ms);
    }

    /// Füllt den freien Platz. `f` bekommt genau so viele Stereo-Samples, wie hineinpassen.
    pub fn fill(&self, mut f: impl FnMut(&mut [f32])) -> Result<(), WasapiError> {
        let c = self.client.as_raw();
        // SAFETY: 6 GetCurrentPadding bei IAudioClient, 3 GetBuffer und 4 ReleaseBuffer bei IAudioRenderClient.
        // Windows gibt Platz für `n` Frames zu je zwei f32, der bis ReleaseBuffer uns gehört.
        unsafe {
            let mut used = 0;
            let padding: unsafe extern "system" fn(Obj, *mut u32) -> i32 = std::mem::transmute(method(c, 6));
            ok(padding(c, &mut used))?;
            let n = self.frames.saturating_sub(used);
            if n == 0 {
                return Ok(());
            }
            let mut buf: *mut f32 = null_mut();
            let get: unsafe extern "system" fn(Obj, u32, *mut *mut f32) -> i32 = std::mem::transmute(method(self.render, 3));
            ok(get(self.render, n, &mut buf))?;
            let out = std::slice::from_raw_parts_mut(buf, n as usize * 2);
            out.fill(0.0);
            f(out);
            let release: unsafe extern "system" fn(Obj, u32, u32) -> i32 = std::mem::transmute(method(self.render, 4));
            ok(release(self.render, n, 0))
        }
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: 2 ist Release, die Referenz stammt aus GetService und wird genau einmal abgegeben.
        unsafe {
            let release: unsafe extern "system" fn(Obj) -> u32 = std::mem::transmute(method(self.render, 2));
            release(self.render);
        }
    }
}
