//! Richtet VB-CABLE ein: laden, installieren, umbenennen, überzählige Geräte abschalten und die
//! Windows-Standardgeräte in Ordnung halten. Alles lässt sich wieder zurücknehmen.

use crate::model::CableUndo;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use wasapi::{DeviceEnumerator, Direction, Role};
use windows_sys::Win32::Foundation::PROPERTYKEY;
use windows_sys::core::{GUID, HRESULT, PCWSTR};

pub const NAME: &str = "Mic-Tool";
/// Name des Wiedergabegeräts, in das MicTool spielt. Es muss aktiv bleiben.
const INNER: &str = "Mic-Tool intern";
const PAGE: &str = "https://vb-audio.com/Cable/";
const BASE: &str = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack";
const ROLES: [Role; 3] = [Role::Console, Role::Multimedia, Role::Communications];

#[derive(Clone, Default, PartialEq, Debug)]
pub enum Job {
    #[default]
    Idle,
    Loading,
    Installing,
    /// Installiert, aber die Geräte erscheinen erst nach einem Neustart
    Restart,
    Failed(String),
}

// ---------------------------------------------------------------- Planen

#[derive(Clone, Debug, PartialEq)]
pub struct Endpoint {
    pub id: String,
    /// "CABLE Output"
    pub desc: String,
    /// "VB-Audio Virtual Cable"
    pub iface: String,
    pub render: bool,
}

impl Endpoint {
    fn is_vb_cable(&self) -> bool {
        let n = self.iface.to_lowercase();
        n.contains("vb-audio") && n.contains("cable")
    }
}

/// Zusätzliches 16-Kanal-Gerät neuerer VB-CABLE-Versionen
pub fn is_16ch(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("16ch") || n.contains("16 ch")
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Plan {
    pub iface: String,
    /// Aufnahmegerät, das andere Programme als Mikrofon sehen
    pub mic: String,
    /// (ID, alter Name, neuer Name)
    pub rename: Vec<(String, String, String)>,
    pub hide: Vec<String>,
}

fn mic_label(mics: &[&str]) -> String {
    let s = match mics {
        [one] => format!("{NAME} {one}"),
        _ => NAME.to_string(),
    };
    s.chars().take(60).collect::<String>().trim_end().to_string()
}

/// `used`: (ID des Wiedergabegeräts, Name des Mikros), je eingeschaltetem Mikro ein Eintrag.
/// Kabel, die MicTool nicht benutzt, bleiben unangetastet.
pub fn plan(eps: &[Endpoint], used: &[(String, String)]) -> Vec<Plan> {
    let mut out = vec![];
    for r in eps.iter().filter(|e| e.render && e.is_vb_cable() && !is_16ch(&e.desc)) {
        let mics: Vec<&str> = used.iter().filter(|u| u.0 == r.id).map(|u| u.1.as_str()).collect();
        if mics.is_empty() && !r.desc.starts_with(NAME) {
            continue;
        }
        let same = |e: &&Endpoint| e.iface == r.iface;
        let Some(m) = eps.iter().filter(same).find(|e| !e.render && !is_16ch(&e.desc)) else { continue };
        let mut p = Plan { iface: r.iface.clone(), mic: m.id.clone(), ..Default::default() };
        for (e, want) in [(m, mic_label(&mics)), (r, INNER.to_string())] {
            if e.desc != want {
                p.rename.push((e.id.clone(), e.desc.clone(), want));
            }
        }
        p.hide = eps.iter().filter(same).filter(|e| is_16ch(&e.desc)).map(|e| e.id.clone()).collect();
        out.push(p);
    }
    out
}

/// Muss auf einem Thread mit initialisiertem COM laufen.
pub fn scan() -> Vec<Endpoint> {
    let mut out = vec![];
    let Ok(en) = DeviceEnumerator::new() else { return out };
    for dir in [Direction::Render, Direction::Capture] {
        let Ok(col) = en.get_device_collection(dir) else { continue };
        for i in 0..col.get_nbr_devices().unwrap_or(0) {
            let Ok(d) = col.get_device_at_index(i) else { continue };
            if let (Ok(id), Ok(desc), Ok(iface)) = (d.get_id(), d.get_description(), d.get_interface_friendlyname()) {
                out.push(Endpoint { id, desc, iface, render: dir == Direction::Render });
            }
        }
    }
    out
}

/// Standardgeräte für die drei Windows-Rollen, leer = keins
pub fn defaults(render: bool) -> [String; 3] {
    let dir = if render { Direction::Render } else { Direction::Capture };
    let en = DeviceEnumerator::new().ok();
    ROLES.map(|r| en.as_ref().and_then(|e| e.get_default_device_for_role(dir, r).ok()?.get_id().ok()).unwrap_or_default())
}

// ---------------------------------------------------------------- Ändern

/// Dieselbe Schnittstelle, die auch die Windows-Soundeinstellungen benutzen. Sie ist nicht
/// dokumentiert, aber seit Windows 7 unverändert. Adminrechte braucht sie nicht.
struct Policy(*mut *const [usize; 15]);

const CLSID_POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
const KEY_DESC: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };
const VT_LPWSTR: u16 = 31;

#[repr(C)]
struct PropText {
    vt: u16,
    pad: [u16; 3],
    text: *const u16,
    rest: usize,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn ok(what: &str, hr: HRESULT) -> Result<(), String> {
    if hr >= 0 { Ok(()) } else { Err(format!("{what} (Fehler {hr:#010x})")) }
}

impl Policy {
    fn new() -> Result<Self, String> {
        use windows_sys::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
        let mut p = std::ptr::null_mut();
        ok("Windows gibt die Geräteverwaltung nicht frei", unsafe {
            CoCreateInstance(&CLSID_POLICY, std::ptr::null_mut(), CLSCTX_ALL, &IID_POLICY, &mut p)
        })?;
        Ok(Policy(p as _))
    }

    fn slot(&self, i: usize) -> usize {
        unsafe { (**self.0)[i] }
    }

    fn rename(&self, id: &str, name: &str) -> Result<(), String> {
        type F = unsafe extern "system" fn(*mut core::ffi::c_void, PCWSTR, i32, *const PROPERTYKEY, *const PropText) -> HRESULT;
        let (id, name) = (wide(id), wide(name));
        let v = PropText { vt: VT_LPWSTR, pad: [0; 3], text: name.as_ptr(), rest: 0 };
        let f: F = unsafe { std::mem::transmute(self.slot(12)) };
        ok("Gerät ließ sich nicht umbenennen", unsafe { f(self.0 as _, id.as_ptr(), 0, &KEY_DESC, &v) })
    }

    fn set_default(&self, id: &str, role: usize) -> Result<(), String> {
        type F = unsafe extern "system" fn(*mut core::ffi::c_void, PCWSTR, i32) -> HRESULT;
        let f: F = unsafe { std::mem::transmute(self.slot(13)) };
        ok("Standardgerät ließ sich nicht setzen", unsafe { f(self.0 as _, wide(id).as_ptr(), role as i32) })
    }

    fn show(&self, id: &str, on: bool) -> Result<(), String> {
        type F = unsafe extern "system" fn(*mut core::ffi::c_void, PCWSTR, i32) -> HRESULT;
        let f: F = unsafe { std::mem::transmute(self.slot(14)) };
        ok("Gerät ließ sich nicht umschalten", unsafe { f(self.0 as _, wide(id).as_ptr(), on as i32) })
    }
}

impl Drop for Policy {
    fn drop(&mut self) {
        let f: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32 = unsafe { std::mem::transmute(self.slot(2)) };
        unsafe { f(self.0 as _) };
    }
}

/// Setzt die Standardgeräte. Leere IDs und bereits passende bleiben unberührt.
pub fn set_defaults(render: bool, want: &[String; 3]) -> Result<(), String> {
    let now = defaults(render);
    let p = Policy::new()?;
    let mut res = Ok(());
    for (role, id) in want.iter().enumerate().filter(|(i, id)| !id.is_empty() && now[*i] != **id) {
        res = p.set_default(id, role).and(res);
    }
    res
}

/// Führt einen Plan aus und merkt sich in `undo`, wie es vorher war.
pub fn apply(plan: &Plan, undo: &mut CableUndo) -> Result<(), String> {
    let p = Policy::new()?;
    for (id, old, new) in &plan.rename {
        p.rename(id, new)?;
        if !old.starts_with(NAME) && !undo.names.iter().any(|n| n.0 == *id) {
            undo.names.push((id.clone(), old.clone()));
        }
    }
    for id in &plan.hide {
        p.show(id, false)?;
        if !undo.hidden.contains(id) {
            undo.hidden.push(id.clone());
        }
    }
    Ok(())
}

pub fn revert(undo: &CableUndo) -> Result<(), String> {
    let p = Policy::new()?;
    // Alles versuchen, auch wenn ein Gerät inzwischen fehlt
    let mut res = Ok(());
    for (id, name) in &undo.names {
        res = p.rename(id, name).and(res);
    }
    for id in &undo.hidden {
        res = p.show(id, true).and(res);
    }
    res
}

// ---------------------------------------------------------------- Installieren

pub fn tool(name: &str) -> Command {
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
    let mut c = Command::new(root.join("System32").join(name));
    c.creation_flags(0x0800_0000); // ohne Konsolenfenster
    c
}

/// Neueste Paketnummer auf der Herstellerseite
fn newest(page: &str) -> Option<u32> {
    page.split("VBCABLE_Driver_Pack").skip(1).filter_map(|s| s.split(".zip").next()?.parse().ok()).max()
}

/// Gültige, von Windows anerkannte Signatur?
fn signed(path: &Path) -> bool {
    use windows_sys::Win32::Security::WinTrust::*;
    let file = wide(&path.to_string_lossy());
    let mut info = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: file.as_ptr(), ..Default::default() };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    unsafe {
        let r = WinVerifyTrust(-1isize as _, &mut action, &mut data as *mut _ as _);
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(-1isize as _, &mut action, &mut data as *mut _ as _);
        r == 0
    }
}

fn fetch(url: &str, dir: &Path) -> Result<PathBuf, String> {
    let zip = dir.join("vbcable.zip");
    let run = |c: &mut Command| c.output().map(|o| o.status.success()).unwrap_or(false);
    if !run(tool("curl.exe").args(["-fsSL", "--max-time", "120", "-o"]).arg(&zip).arg(url)) {
        return Err("VB-CABLE ließ sich nicht herunterladen. Bist du online?".into());
    }
    if !run(tool("tar.exe").arg("-xf").arg(&zip).arg("-C").arg(dir)) {
        return Err("Das heruntergeladene Paket ist beschädigt.".into());
    }
    let exe = dir.join("VBCABLE_Setup_x64.exe");
    if exe.is_file() { Ok(exe) } else { Err("Im Paket fehlt das Installationsprogramm.".into()) }
}

fn run_setup(exe: &Path) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError};
    use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    // Zwischen Prüfung und Start darf niemand die Datei austauschen: nur Lesen erlauben
    let _lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(exe).map_err(|e| e.to_string())?;
    if !signed(exe) {
        return Err("Das Installationsprogramm hat keine gültige Signatur und wurde nicht gestartet.".into());
    }
    let (verb, file, args) = (wide("runas"), wide(&exe.to_string_lossy()), wide("-i -h"));
    let dir = wide(&exe.parent().unwrap().to_string_lossy());
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: args.as_ptr(),
        lpDirectory: dir.as_ptr(),
        nShow: 1,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut i) == 0 {
            return Err(match GetLastError() {
                ERROR_CANCELLED => "Installation abgebrochen.".into(),
                e => format!("Das Installationsprogramm ließ sich nicht starten (Fehler {e})."),
            });
        }
        WaitForSingleObject(i.hProcess, INFINITE);
        CloseHandle(i.hProcess);
    }
    Ok(())
}

/// Lädt VB-CABLE vom Hersteller und startet dessen Installation. Windows fragt dabei nach Adminrechten.
pub fn install(step: impl Fn(Job)) -> Result<(), String> {
    step(Job::Loading);
    let page = tool("curl.exe").args(["-fsSL", "--max-time", "20", PAGE]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let url = format!("{BASE}{}.zip", newest(&page.unwrap_or_default()).unwrap_or(46));
    let dir = std::env::temp_dir().join(format!("mictool-vbcable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let r = fetch(&url, &dir).and_then(|exe| {
        step(Job::Installing);
        run_setup(&exe)
    });
    let _ = std::fs::remove_dir_all(&dir);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(id: &str, desc: &str, iface: &str, render: bool) -> Endpoint {
        Endpoint { id: id.into(), desc: desc.into(), iface: iface.into(), render }
    }

    fn vb() -> Vec<Endpoint> {
        vec![
            ep("kh", "Kopfhörer", "HyperX", true),
            ep("16", "CABLE In 16ch", "VB-Audio Virtual Cable", true),
            ep("in", "CABLE Input", "VB-Audio Virtual Cable", true),
            ep("rode", "Tischmikrofon", "RØDE NT-USB Mini", false),
            ep("out", "CABLE Output", "VB-Audio Virtual Cable", false),
            ep("bin", "CABLE-B Input", "VB-Audio Cable B", true),
            ep("bout", "CABLE-B Output", "VB-Audio Cable B", false),
        ]
    }

    fn uses(l: &[(&str, &str)]) -> Vec<(String, String)> {
        l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn names_cable_after_mic_and_hides_the_extra_device() {
        let mut e = vb();
        let p = plan(&e, &uses(&[("in", "RØDE NT-USB Mini")]));
        assert_eq!(p.len(), 1, "Kabel B benutzt MicTool nicht, es bleibt in Ruhe");
        assert_eq!((p[0].mic.as_str(), &p[0].hide), ("out", &vec!["16".to_string()]));
        for (id, _, new) in &p[0].rename {
            e.iter_mut().find(|e| e.id == *id).unwrap().desc = new.clone();
        }
        e.retain(|e| e.id != "16");
        assert_eq!(e.iter().find(|e| e.id == "out").unwrap().desc, "Mic-Tool RØDE NT-USB Mini");
        // Danach gibt es nichts mehr zu tun
        let p = plan(&e, &uses(&[("in", "RØDE NT-USB Mini")]));
        assert!(p[0].rename.is_empty() && p[0].hide.is_empty());
        // Zwei Mikros im selben Kabel, und keins mehr: neutraler Name
        for u in [uses(&[("in", "A"), ("in", "B")]), vec![]] {
            assert_eq!(plan(&e, &u)[0].rename, [("out".into(), "Mic-Tool RØDE NT-USB Mini".into(), "Mic-Tool".into())]);
        }
    }

    #[test]
    fn each_cable_gets_its_own_mic() {
        let p = plan(&vb(), &uses(&[("in", "RØDE"), ("bin", "HyperX"), ("kh", "StreamCam")]));
        let names: Vec<_> = p.iter().map(|p| (p.mic.as_str(), p.rename[0].2.as_str())).collect();
        assert_eq!(names, [("out", "Mic-Tool RØDE"), ("bout", "Mic-Tool HyperX")]);
        assert!(p[1].hide.is_empty());
        assert!(mic_label(&[&"x".repeat(200)]).len() <= 60);
    }

    #[test]
    fn package_is_unpacked_and_unsigned_setup_refused() {
        let dir = std::env::temp_dir().join(format!("mictool-paket-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ziel")).unwrap();
        std::fs::write(dir.join("VBCABLE_Setup_x64.exe"), "kein Programm").unwrap();
        assert!(tool("tar.exe").current_dir(&dir).args(["-a", "-cf", "p.zip", "VBCABLE_Setup_x64.exe"]).status().unwrap().success());
        let url = |f: &str| format!("file:///{}", dir.join(f).display()).replace('\\', "/");
        let exe = fetch(&url("p.zip"), &dir.join("ziel")).unwrap();
        assert!(run_setup(&exe).unwrap_err().contains("Signatur"));
        assert!(fetch(&url("fehlt.zip"), &dir.join("ziel")).unwrap_err().contains("herunterladen"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Prüft die undokumentierte Windows-Schnittstelle an echten Geräten, schreibt aber nur Werte,
    /// die schon gelten: `cargo test --lib cable -- --ignored`
    #[test]
    #[ignore]
    fn windows_accepts_current_values() {
        crate::core::com_init();
        let before = (scan(), defaults(true), defaults(false));
        let p = Policy::new().unwrap();
        let e = before.0.iter().find(|e| !e.render).unwrap();
        p.rename(&e.id, &e.desc).unwrap();
        p.show(&e.id, true).unwrap();
        p.set_default(&before.2[0], 0).unwrap();
        assert!(p.rename("gibtsnicht", "x").is_err());
        assert_eq!(before, (scan(), defaults(true), defaults(false)));
        println!("{:#?}", before);
    }

    #[test]
    fn download_checks() {
        assert_eq!(newest("a/VBCABLE_Driver_Pack43.zip b VBCABLE_Driver_Pack46.zip x VBCABLE_Driver_PackMAC.zip"), Some(46));
        assert_eq!(newest("nichts"), None);
        assert!(signed(Path::new("C:\\Windows\\explorer.exe")));
        assert!(!signed(&std::env::current_exe().unwrap()));
    }
}
