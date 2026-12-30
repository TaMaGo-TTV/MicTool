//! Fernbedienung: ein winziger Webserver für Handy und Stream Deck. Ab Werk aus.
//! Jede Adresse enthält einen zufälligen Schlüssel, ohne den es nur "nicht gefunden" gibt.
//! Der Schlüssel des Stream Decks gilt nur auf diesem PC, das Handy darf nur aus dem eigenen Netz kommen.

use crate::core::{Cmd, Core, short_name};
use crate::engine::ST_WAIT;
use crate::model::{Config, RemoteCfg};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("remote.html");
/// Fertige Android-App, gebaut mit android/bauen.ps1
const APP: &[u8] = include_bytes!("../android/MicTool.apk");
/// versionCode der App. Ist er höher als der auf dem Handy, bietet die App dort die neue Fassung an.
const APP_VERSION: u32 = 2;
const MAX_CLIENTS: usize = 24;

/// Für die Oberfläche
#[derive(Default, Clone)]
pub struct Status {
    pub error: Option<String>,
    /// Adressen dieses PCs im Heimnetz, die wahrscheinlichste zuerst
    pub addrs: Vec<Ipv4Addr>,
}

/// 128 Bit Zufall. None, falls Windows keinen liefert: dann bleibt der Zugang zu.
pub fn new_key() -> Option<String> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut b = [0u8; 16];
    let ok = unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), 16, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } == 0;
    ok.then(|| b.iter().map(|v| format!("{v:02x}")).collect())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Route {
    Page,
    State,
    App,
    /// None = umschalten
    MuteAll(Option<bool>),
    Mute(u32, Option<bool>),
    Sound(u32),
    Stop(Option<u32>),
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | x ^ y) == 0
}

/// Wer darf was: None heißt "nicht gefunden", ohne zu verraten, warum
fn route(cfg: &RemoteCfg, method: &str, path: &str, from: IpAddr) -> Option<Route> {
    let mut p = path.split('?').next()?.strip_prefix('/')?.split('/');
    let key = p.next()?;
    let rest: Vec<&str> = p.filter(|s| !s.is_empty()).collect();
    let phone = cfg.phone && !cfg.phone_key.is_empty() && same(key, &cfg.phone_key);
    let deck = cfg.deck && !cfg.deck_key.is_empty() && from.is_loopback() && same(key, &cfg.deck_key);
    let get = method == "GET";
    if !(phone || deck) || !(get || method == "POST") {
        return None;
    }
    let to = |s: Option<&&str>| match s.copied() {
        None => Some(None),
        Some("an") => Some(Some(true)),
        Some("aus") => Some(Some(false)),
        _ => None,
    };
    let r = match rest[..] {
        [] if phone && get => return Some(Route::Page),
        ["stand"] if phone && get => return Some(Route::State),
        ["app"] if phone && get => return Some(Route::App),
        ["stumm", ref t @ ..] if t.len() < 2 => Route::MuteAll(to(t.first())?),
        ["mikro", id, ref t @ ..] if t.len() < 2 => Route::Mute(id.parse().ok()?, to(t.first())?),
        ["sound", id] => Route::Sound(id.parse().ok()?),
        ["stopp"] => Route::Stop(None),
        ["stopp", id] => Route::Stop(Some(id.parse().ok()?)),
        _ => return None,
    };
    // Browser rufen Adressen auch mal von selbst ab (Vorschau, Verlauf): das Handy muss ausdrücklich senden
    (deck || !get).then_some(r)
}

/// Nur Heimnetz, falls der PC doch einmal direkt am Internet hängt
fn at_home(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_loopback() || v.is_private() || v.is_link_local(),
        IpAddr::V6(v) => v.is_loopback(),
    }
}

fn state(core: &Core) -> String {
    let (cfg, view) = (core.cfg.lock().unwrap().clone(), core.view.lock().unwrap().clone());
    let playing = |id: u32| [&view.main, &view.monitor].into_iter().flatten().any(|s| s.playing.iter().any(|p| p.0 == id));
    let gone = |id: u32| core.strip(id).is_none_or(|s| s.status.load(Relaxed) == ST_WAIT);
    let mics: Vec<_> = cfg.mics.iter().filter(|m| m.enabled).map(|m| serde_json::json!({"id": m.id, "name": short_name(&m.device.name), "stumm": m.muted, "weg": gone(m.id)})).collect();
    let sounds: Vec<_> = cfg.sounds.iter().map(|s| serde_json::json!({"id": s.id, "name": s.name, "an": playing(s.id)})).collect();
    serde_json::json!({"app": APP_VERSION, "stumm": cfg.mute_all, "mikros": mics, "sounds": sounds}).to_string()
}

fn answer(core: &Core, r: Option<Route>) -> (&'static str, &'static str, Vec<u8>) {
    let done = ("204 No Content", "text/plain", vec![]);
    match r {
        Some(Route::Page) => ("200 OK", "text/html; charset=utf-8", PAGE.into()),
        Some(Route::State) => {
            *core.remote_seen.lock().unwrap() = Some(Instant::now());
            ("200 OK", "application/json", state(core).into())
        }
        // Der Dateiname steht im Typ, sonst hieße die Datei beim Laden nur "app"
        Some(Route::App) => ("200 OK", "application/vnd.android.package-archive\r\nContent-Disposition: attachment; filename=\"MicTool.apk\"", APP.into()),
        Some(Route::MuteAll(to)) => {
            core.set_mute_all(to);
            done
        }
        Some(Route::Mute(id, to)) => {
            core.set_mute(id, to);
            done
        }
        Some(Route::Sound(id)) => {
            core.send(Cmd::Play(id));
            done
        }
        Some(Route::Stop(id)) => {
            core.send(Cmd::StopSound(id));
            done
        }
        None => ("404 Not Found", "text/plain; charset=utf-8", "Nicht gefunden".into()),
    }
}

/// Erste Zeile der Anfrage: Methode und Pfad. Alles Weitere braucht MicTool nicht.
fn read_request(s: &mut TcpStream) -> Option<(String, String)> {
    let end = Instant::now() + Duration::from_secs(4);
    let (mut buf, mut n) = ([0u8; 8192], 0);
    while !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
        if n == buf.len() || Instant::now() > end {
            return None;
        }
        match s.read(&mut buf[n..]) {
            Ok(k) if k > 0 => n += k,
            _ => return None,
        }
    }
    let line = std::str::from_utf8(buf[..n].split(|b| *b == b'\r').next()?).ok()?;
    let mut p = line.split(' ');
    let (method, path, version) = (p.next()?, p.next()?, p.next()?);
    version.starts_with("HTTP/1.").then(|| (method.to_string(), path.to_string()))
}

fn handle(core: &Core, mut s: TcpStream, from: IpAddr) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(4)));
    let Some((method, path)) = read_request(&mut s) else { return };
    let cfg = core.cfg.lock().unwrap().remote.clone();
    let (status, kind, body) = answer(core, route(&cfg, &method, &path, from));
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'\r\n\r\n",
        body.len()
    );
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(&body));
}

/// Port und ob andere Geräte im Netz ihn erreichen
type Want = (u16, bool);

struct Server {
    want: Want,
    port: u16,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Server {
    fn start(core: Arc<Core>, want: Want) -> std::io::Result<Server> {
        let l = TcpListener::bind((if want.1 { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST }, want.0))?;
        let port = l.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let end = stop.clone();
        let join = std::thread::Builder::new().name("fernbedienung".into()).spawn(move || {
            let busy = Arc::new(AtomicUsize::new(0));
            for s in l.incoming() {
                if end.load(Relaxed) {
                    return;
                }
                let Ok(s) = s else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let Ok(from) = s.peer_addr().map(|a| a.ip()) else { continue };
                if !at_home(from) || busy.load(Relaxed) >= MAX_CLIENTS {
                    continue;
                }
                busy.fetch_add(1, Relaxed);
                let (core, b) = (core.clone(), busy.clone());
                let ok = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
                    handle(&core, s, from);
                    b.fetch_sub(1, Relaxed);
                });
                if ok.is_err() {
                    busy.fetch_sub(1, Relaxed);
                }
            }
        })?;
        Ok(Server { want, port, stop, join: Some(join) })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        // Weckt den wartenden Thread, damit er das Ende bemerkt
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_secs(1));
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn addresses() -> Vec<Ipv4Addr> {
    let mut all = vec![];
    // Verschickt nichts, Windows wählt dabei nur aus, über welche Karte es ins Netz ginge
    let main = UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect("192.0.2.1:9").and_then(|_| s.local_addr()));
    all.extend(main.ok().map(|a| a.ip()));
    if let Some(name) = std::env::var("COMPUTERNAME").ok().and_then(|n| (n.as_str(), 0).to_socket_addrs().ok()) {
        all.extend(name.map(|a| a.ip()));
    }
    let mut out: Vec<Ipv4Addr> = vec![];
    for ip in all {
        if let IpAddr::V4(v) = ip {
            if v.is_private() && !out.contains(&v) {
                out.push(v);
            }
        }
    }
    out
}

fn want(c: &Config) -> Option<Want> {
    // Für Tests: nie ins Netz, sonst fragt die Windows-Firewall
    let local = std::env::var_os("MICTOOL_LOCAL").is_some();
    (c.remote.phone || c.remote.deck).then_some((c.remote.port, c.remote.phone && !local))
}

pub fn spawn(core: Arc<Core>) {
    let (tx, rx) = crossbeam_channel::bounded(1);
    core.on_change(move || {
        let _ = tx.try_send(());
    });
    let run = move || {
        let mut server: Option<Server> = None;
        loop {
            let w = want(&core.cfg.lock().unwrap());
            if server.as_ref().map(|s| s.want) != w {
                // Erst zu, dann neu auf: sonst wäre der Port noch belegt
                drop(server.take());
                let res = w.map(|w| Server::start(core.clone(), w)).transpose();
                core.remote.lock().unwrap().error = res.as_ref().err().map(|e| match e.kind() {
                    std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => "Der Port ist schon belegt. Stell unten einen anderen ein.".into(),
                    _ => format!("Die Fernbedienung konnte nicht starten: {e}"),
                });
                server = res.ok().flatten();
            }
            let phone = w.is_some() && core.cfg.lock().unwrap().remote.phone;
            if phone {
                let a = addresses();
                core.remote.lock().unwrap().addrs = a;
            }
            // Im WLAN kann der PC eine neue Adresse bekommen
            let _ = rx.recv_timeout(Duration::from_secs(if phone { 15 } else { 24 * 3600 }));
        }
    };
    std::thread::Builder::new().name("fernbedienung".into()).spawn(run).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));
    const PC: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

    fn cfg() -> RemoteCfg {
        RemoteCfg { phone: true, deck: true, phone_key: "a".repeat(32), deck_key: "b".repeat(32), ..Default::default() }
    }

    #[test]
    fn only_the_right_key_opens() {
        let c = cfg();
        let (p, d) = (format!("/{}", c.phone_key), format!("/{}", c.deck_key));
        let go = |m: &str, path: String, ip| route(&c, m, &path, ip);
        assert_eq!(go("GET", format!("{p}/"), HOME), Some(Route::Page));
        assert_eq!(go("GET", format!("{p}/stand?x=1"), HOME), Some(Route::State));
        assert_eq!(go("GET", format!("{p}/app"), HOME), Some(Route::App));
        assert_eq!(go("GET", format!("{d}/app"), PC), None);
        assert_eq!(go("POST", format!("{p}/stumm"), HOME), Some(Route::MuteAll(None)));
        assert_eq!(go("POST", format!("{p}/mikro/3/aus"), HOME), Some(Route::Mute(3, Some(false))));
        assert_eq!(go("POST", format!("{p}/stopp/7"), HOME), Some(Route::Stop(Some(7))));
        assert_eq!(go("GET", format!("{p}/stumm"), HOME), None, "bloßes Abrufen schaltet nichts");
        assert_eq!(go("GET", format!("{d}/stumm/an"), PC), Some(Route::MuteAll(Some(true))));
        assert_eq!(go("GET", format!("{d}/sound/4"), PC), Some(Route::Sound(4)));
        assert_eq!(go("GET", format!("{d}/sound/4"), HOME), None, "Schlüssel des Stream Decks gilt nur am PC");
        assert_eq!(go("GET", format!("{d}/"), PC), None);
        for bad in ["/", "", "//stand", "/x/stand", "stumm", "/aaaa/stumm"] {
            assert_eq!(go("GET", bad.into(), PC), None, "{bad}");
            assert_eq!(go("POST", bad.into(), PC), None, "{bad}");
        }
        for bad in ["stumm/vielleicht", "stumm/an/aus", "mikro", "mikro/x", "sound/-1", "sound/99999999999", "../stand"] {
            assert_eq!(go("POST", format!("{p}/{bad}"), HOME), None, "{bad}");
        }
        assert_eq!(go("DELETE", format!("{p}/stumm"), HOME), None);
    }

    #[test]
    fn switched_off_or_without_key_nothing_opens() {
        let off = RemoteCfg { phone: false, deck: false, ..cfg() };
        assert_eq!(route(&off, "POST", &format!("/{}/stumm", off.phone_key), PC), None);
        assert_eq!(route(&off, "GET", &format!("/{}/stumm", off.deck_key), PC), None);
        let empty = RemoteCfg { phone: true, deck: true, ..Default::default() };
        assert_eq!(route(&empty, "GET", "//stand", PC), None);
        assert_eq!(route(&empty, "GET", "//stumm", PC), None);
        // Eine von Hand verstümmelte Einstellung sperrt den Zugang, statt ihn zu öffnen
        let mut c = Config { remote: RemoteCfg { phone_key: "kurz".into(), ..cfg() }, ..Default::default() };
        c.sanitize();
        assert!(!c.remote.phone && c.remote.deck);
        assert!(c.for_backup().remote.deck_key.is_empty(), "Schlüssel bleiben aus der Sicherung");
    }

    #[test]
    fn app_matches_its_version() {
        assert!(include_str!("../android/AndroidManifest.xml").contains(&format!("android:versionCode=\"{APP_VERSION}\"")));
        assert!(APP.starts_with(b"PK"));
    }

    #[test]
    fn keys_are_long_and_different() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert!(a.len() == 32 && a != b);
    }

    #[test]
    fn strangers_are_turned_away() {
        for (ip, ok) in [("192.168.0.5", true), ("10.1.2.3", true), ("172.20.0.1", true), ("127.0.0.1", true), ("8.8.8.8", false), ("172.32.0.1", false)] {
            assert_eq!(at_home(ip.parse().unwrap()), ok, "{ip}");
        }
    }
}
