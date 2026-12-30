//! Neue Versionen holen. Geladen wird im Hintergrund, eingespielt nur auf Klick oder beim nächsten
//! Start von MicTool, nie mitten im Gespräch.

use std::path::{Path, PathBuf};

/// Das Repo ist privat. Ohne Anmeldung ist es für GitHub nicht da, dann hilft nur `gh` (siehe dort).
/// Wird es öffentlich, klappt es ohne Änderung für alle. Nie einen Zugangsschlüssel ins Programm einbauen!
pub const REPO: &str = "TaMaGo-TTV/MicTool";
const API: &str = "https://api.github.com/";
const SETUP: &str = "MicTool-Setup.exe";

#[derive(Clone, PartialEq, Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Loading(String),
    /// Geladen und geprüft
    Ready(String),
    Current,
    Failed(String),
}

type Version = [u32; 3];

fn version(s: &str) -> Option<Version> {
    let mut it = s.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let v = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(v)
}

fn current() -> Version {
    version(env!("CARGO_PKG_VERSION")).unwrap()
}

#[derive(Debug, PartialEq)]
struct Release {
    version: String,
    url: String,
    sha256: String,
}

/// Liest die Antwort von GitHub. Ok(None) = es gibt nichts Neueres.
fn parse(json: &[u8], now: Version) -> Result<Option<Release>, String> {
    let bad = || "Die Antwort von GitHub ist unverständlich.".to_string();
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|_| bad())?;
    let tag = v["tag_name"].as_str().ok_or_else(bad)?;
    if version(tag).ok_or_else(bad)? <= now {
        return Ok(None);
    }
    let (url, sha256) = asset(&v, SETUP)?;
    Ok(Some(Release { version: tag.trim_start_matches('v').into(), url, sha256 }))
}

/// Adresse und Prüfsumme einer Datei aus einer Veröffentlichung
fn asset(release: &serde_json::Value, name: &str) -> Result<(String, String), String> {
    let a = release["assets"].as_array().and_then(|l| l.iter().find(|a| a["name"] == name)).ok_or_else(|| format!("In der Veröffentlichung fehlt {name}."))?;
    // Diese Adresse geht mit und ohne Anmeldung, die aus dem Browser nur ohne
    let (url, digest) = (a["url"].as_str().unwrap_or(""), a["digest"].as_str().unwrap_or(""));
    if !url.strip_prefix(&format!("{API}repos/{REPO}/releases/assets/")).is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())) {
        return Err("Die Datei liegt an einer unerwarteten Adresse.".into());
    }
    let sha = digest.strip_prefix("sha256:").filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("Zur Datei fehlt die Prüfsumme.")?;
    Ok((url.into(), sha.to_lowercase()))
}

fn sha256(data: &[u8]) -> String {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut h = [0u8; 32];
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, h.as_mut_ptr(), 32) };
    if r != 0 { String::new() } else { h.iter().map(|b| format!("{b:02x}")).collect() }
}

/// Lädt eine Adresse, in den Speicher oder in eine Datei
type Fetch<'a> = &'a dyn Fn(&str, Option<&Path>) -> Result<Vec<u8>, String>;

const OFFLINE: &str = "GitHub ist nicht erreichbar. Bist du online?";
const NOTHING: &str = "Nichts gefunden. Das MicTool-Repo ist privat, Updates gehen nur auf PCs mit GitHub-Anmeldung (gh) und Zugriff darauf.";

/// Dateien gibt GitHub nur mit dieser Angabe heraus, sonst kommt ihre Beschreibung
const RAW: [&str; 2] = ["-H", "Accept: application/octet-stream"];

fn github(url: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    let mut c = crate::cable::tool("curl.exe");
    c.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15"]);
    match to {
        Some(p) => c.args(RAW).args(["--max-time", "900", "--max-filesize", "200000000", "-o"]).arg(p),
        None => c.args(["--max-time", "30"]),
    };
    let o = c.arg(url).output().map_err(|e| e.to_string())?;
    match o.status.code() {
        Some(0) => Ok(o.stdout),
        // 404: für Unangemeldete gibt es das private Repo nicht
        Some(22) => gh(url, to),
        _ => Err(OFFLINE.into()),
    }
}

/// Dasselbe über das GitHub-Werkzeug, in dem der Nutzer angemeldet ist. MicTool sieht den Schlüssel dabei nie.
fn gh(url: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    use std::os::windows::process::CommandExt;
    // Fester Ort statt Suchpfad, damit sich kein fremdes gh.exe dazwischenschiebt
    let exe = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("GitHub CLI\\gh.exe")).filter(|p| p.is_file()).ok_or(NOTHING)?;
    let mut c = std::process::Command::new(exe);
    c.creation_flags(0x0800_0000).env("GH_PROMPT_DISABLED", "1").env("GH_NO_UPDATE_NOTIFIER", "1").env_remove("GH_HOST");
    c.args(["api", "--hostname", "github.com"]);
    if let Some(p) = to {
        c.args(RAW).stdout(std::fs::File::create(p).map_err(|e| e.to_string())?);
    }
    let o = c.arg(url.strip_prefix(API).ok_or(NOTHING)?).stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(o.stdout) } else { Err(NOTHING.into()) }
}

fn folder(dir: &Path) -> PathBuf {
    dir.join("update")
}

/// Bereitliegende Version: (Version, Prüfsumme, schon einmal versucht)
fn ready(dir: &Path, now: Version) -> Option<(String, String, bool)> {
    let t = std::fs::read_to_string(folder(dir).join("bereit.txt")).ok()?;
    let mut l = t.lines();
    let (v, sha, tried) = (l.next()?.to_string(), l.next()?.to_string(), l.next() == Some("versucht"));
    (version(&v)? > now).then_some((v, sha, tried))
}

fn check_with(dir: &Path, now: Version, fetch: Fetch, set: &dyn Fn(State)) -> Result<State, String> {
    set(State::Checking);
    let api = format!("{API}repos/{REPO}/releases/latest");
    let Some(r) = parse(&fetch(&api, None)?, now)? else {
        return Ok(State::Current);
    };
    let d = folder(dir);
    if ready(dir, now).is_some_and(|(v, sha, _)| v == r.version && sha == r.sha256) && d.join(SETUP).is_file() {
        return Ok(State::Ready(r.version));
    }
    set(State::Loading(r.version.clone()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    if let Err(e) = load(fetch, &r.url, &r.sha256, &d.join(SETUP)) {
        let _ = std::fs::remove_dir_all(&d);
        return Err(e);
    }
    std::fs::write(d.join("bereit.txt"), format!("{}\n{}\n", r.version, r.sha256)).map_err(|e| e.to_string())?;
    Ok(State::Ready(r.version))
}

/// Laden und prüfen
fn load(fetch: Fetch, url: &str, sha: &str, to: &Path) -> Result<(), String> {
    fetch(url, Some(to))?;
    if sha256(&std::fs::read(to).map_err(|e| e.to_string())?) != sha {
        return Err("Die geladene Datei ist beschädigt und wurde gelöscht.".into());
    }
    Ok(())
}

/// Holt das KI-Paket aus der neuesten Veröffentlichung, die eins enthält. Es muss also nicht jedes Mal mit hochgeladen werden.
fn ai_with(dir: &Path, fetch: Fetch, set: &dyn Fn(State)) -> Result<State, String> {
    use crate::deep;
    set(State::Checking);
    let list = fetch(&format!("{API}repos/{REPO}/releases?per_page=50"), None)?;
    let list: serde_json::Value = serde_json::from_slice(&list).map_err(|_| "Die Antwort von GitHub ist unverständlich.")?;
    let name = format!("MicTool-KI-{}.zip", deep::ABI);
    let found = list.as_array().into_iter().flatten().find_map(|r| asset(r, &name).ok());
    let (url, sha) = found.ok_or("Das KI-Paket ist noch nicht veröffentlicht.")?;
    set(State::Loading("KI-Paket".into()));
    let new = dir.join("ki-neu");
    let _ = std::fs::remove_dir_all(&new);
    std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
    let r = (|| {
        let zip = new.join("paket.zip");
        load(fetch, &url, &sha, &zip)?;
        let ok = crate::cable::tool("tar.exe").arg("-xf").arg(&zip).arg("-C").arg(&new).status().is_ok_and(|s| s.success());
        if !ok || !new.join(deep::DLL).is_file() {
            return Err("Das KI-Paket ließ sich nicht entpacken.".to_string());
        }
        let _ = std::fs::remove_file(zip);
        let _ = std::fs::remove_dir_all(deep::folder(dir));
        std::fs::rename(&new, deep::folder(dir)).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_dir_all(&new);
    r.map(|_| State::Current)
}

pub fn get_ai(dir: &Path, set: impl Fn(State)) {
    let r = ai_with(dir, &github, &set);
    set(r.unwrap_or_else(State::Failed));
}

pub fn check(dir: &Path, set: impl Fn(State)) {
    let r = check_with(dir, current(), &github, &set);
    set(r.unwrap_or_else(State::Failed));
}

/// Nur eine installierte Fassung kann sich selbst erneuern, Testläufe und portable nicht
pub fn possible() -> bool {
    std::env::var_os("MICTOOL_DIR").is_none() && std::env::current_exe().is_ok_and(|e| e.with_file_name("unins000.exe").is_file())
}

/// Startet den geladenen Installer. Er beendet MicTool selbst und startet es danach wieder.
pub fn install(dir: &Path, hidden: bool) -> Result<(), String> {
    use std::os::windows::fs::OpenOptionsExt;
    let (v, sha, _) = ready(dir, current()).ok_or("Es liegt kein Update bereit.")?;
    let file = folder(dir).join(SETUP);
    // Zwischen Prüfung und Start darf niemand die Datei austauschen: nur Lesen erlauben
    let _lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&file).map_err(|e| e.to_string())?;
    if sha256(&std::fs::read(&file).map_err(|e| e.to_string())?) != sha {
        let _ = std::fs::remove_file(folder(dir).join("bereit.txt"));
        return Err("Der geladene Installer ist beschädigt. Bitte noch einmal nach Updates suchen.".into());
    }
    // Merken, damit ein misslungenes Update nicht bei jedem Start von vorn beginnt
    std::fs::write(folder(dir).join("bereit.txt"), format!("{v}\n{sha}\nversucht\n")).map_err(|e| e.to_string())?;
    std::process::Command::new(&file)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", if hidden { "/UPDATE=--tray" } else { "/UPDATE=--open" }])
        .spawn()
        .map_err(|e| format!("Das Update ließ sich nicht starten: {e}"))?;
    Ok(())
}

/// Beim Programmstart: true heißt, der Installer läuft und MicTool soll sich sofort beenden
pub fn on_start(dir: &Path, auto: bool, hidden: bool) -> bool {
    if !possible() {
        return false;
    }
    match ready(dir, current()) {
        Some((_, _, false)) if auto => install(dir, hidden).is_ok(),
        Some(_) => false,
        None => {
            // Rest eines erledigten Updates
            let _ = std::fs::remove_dir_all(folder(dir));
            false
        }
    }
}

/// Was schon von früher bereitliegt
pub fn waiting(dir: &Path) -> State {
    ready(dir, current()).map_or(State::Idle, |(v, ..)| State::Ready(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, url: &str, sha: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"anderes.zip"}},{{"name":"MicTool-Setup.exe","url":"{url}","digest":"sha256:{sha}"}}]}}"#)
    }

    #[test]
    fn versions_and_answers() {
        assert_eq!(version("v1.10.2"), Some([1, 10, 2]));
        assert!(version("1.10.0") > version("1.9.9"));
        assert!(version("1.2").is_none() && version("1.2.3.4").is_none() && version("neu").is_none());
        let good = format!("{API}repos/{REPO}/releases/assets/123");
        let sha = "a".repeat(64);
        assert_eq!(parse(answer("v1.2.0", &good, &sha).as_bytes(), [1, 2, 0]), Ok(None));
        assert_eq!(parse(answer("v2.0.0", &good, &sha).as_bytes(), [1, 2, 0]).unwrap().unwrap().version, "2.0.0");
        assert!(parse(answer("v2.0.0", "https://example.com/x.exe", &sha).as_bytes(), [1, 2, 0]).is_err());
        assert!(parse(answer("v2.0.0", &format!("{good}/../x"), &sha).as_bytes(), [1, 2, 0]).is_err());
        assert!(parse(answer("v2.0.0", &good, "kurz").as_bytes(), [1, 2, 0]).is_err());
        assert!(parse(b"<html>", [1, 2, 0]).is_err());
    }

    #[test]
    fn loads_checks_and_remembers() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let dir = std::env::temp_dir().join(format!("mictool-upd-{}", std::process::id()));
        let now = [1, 0, 0];
        let url = format!("{API}repos/{REPO}/releases/assets/123");
        let loads = std::cell::Cell::new(0);
        let fetch = |body: &'static [u8]| {
            let (url, loads) = (url.clone(), &loads);
            move |u: &str, to: Option<&Path>| match to {
                None => Ok(answer("v1.0.1", &url, &sha256(b"setup")).into_bytes()),
                Some(p) => {
                    assert_eq!(u, url);
                    loads.set(loads.get() + 1);
                    std::fs::write(p, body).map(|_| vec![]).map_err(|e| e.to_string())
                }
            }
        };
        assert!(check_with(&dir, now, &fetch(b"kaputt"), &|_| {}).is_err());
        assert!(ready(&dir, now).is_none(), "Beschädigtes darf nicht liegen bleiben");
        for _ in 0..2 {
            assert_eq!(check_with(&dir, now, &fetch(b"setup"), &|_| {}), Ok(State::Ready("1.0.1".into())));
        }
        assert_eq!(loads.get(), 2, "schon Geladenes nicht noch einmal laden");
        assert_eq!(ready(&dir, now).map(|r| (r.0, r.2)), Some(("1.0.1".into(), false)));
        assert!(ready(&dir, [1, 0, 1]).is_none(), "eingespielt, also erledigt");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ai_package_is_found_in_older_releases() {
        let dir = std::env::temp_dir().join(format!("mictool-ki-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("quelle")).unwrap();
        std::fs::write(dir.join("quelle").join(crate::deep::DLL), "dll").unwrap();
        let zip = dir.join("p.zip");
        assert!(crate::cable::tool("tar.exe").args(["-a", "-cf"]).arg(&zip).arg("-C").arg(dir.join("quelle")).arg(crate::deep::DLL).status().unwrap().success());
        let zip = std::fs::read(zip).unwrap();
        let url = format!("{API}repos/{REPO}/releases/assets/123");
        let old = answer("v1.0.0", &url, &sha256(&zip)).replace(SETUP, "MicTool-KI-1.zip");
        let list = format!("[{},{old}]", answer("v2.0.0", &url, &"b".repeat(64)));
        let fetch = |_: &str, to: Option<&Path>| match to {
            None => Ok(list.clone().into_bytes()),
            Some(p) => std::fs::write(p, &zip).map(|_| vec![]).map_err(|e| e.to_string()),
        };
        assert_eq!(ai_with(&dir, &fetch, &|_| {}), Ok(State::Current));
        assert_eq!(std::fs::read(crate::deep::folder(&dir).join(crate::deep::DLL)).unwrap(), b"dll");
        assert!(!dir.join("ki-neu").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Braucht Internet und in gh ein Konto mit Zugriff: `cargo test --release live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_private_repo() {
        let dir = std::env::temp_dir().join(format!("mictool-live-{}", std::process::id()));
        println!("Update: {:?}", check_with(&dir, [0, 0, 1], &github, &|s| println!("  {s:?}")));
        println!("KI: {:?}", ai_with(&dir, &github, &|s| println!("  {s:?}")));
        let _ = std::fs::remove_dir_all(dir);
    }
}
