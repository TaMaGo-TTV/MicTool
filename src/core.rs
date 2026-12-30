//! Verbindet Konfiguration, Engine, Hotkeys, Tray und Oberfläche.
//! Alle schreiben in `cfg` und rufen `touch()`, der Kern-Thread setzt die Änderung um und speichert.

use crate::cable::{self, Job};
use crate::devices::{self, DevList};
use crate::engine::{Engine, SinkInfo, ST_RUN, ST_WAIT, StripShared};
use crate::guard::{Alert, Seen, Watch};
use crate::model::{Config, FxKind, MicCfg, SoundCfg, VstCfg};
use crate::sound::{Clip, Cut};
use crate::update;
use crate::vst::VstHost;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Cmd {
    Sync,
    Rescan,
    Play(u32),
    /// Nur auf dem Abhörgerät, die anderen hören es nicht
    Preview(u32),
    /// Bild der Tonspur für den Zuschnitt vorbereiten
    Wave(u32),
    /// Probealarm des Mikro-Wächters
    TryAlert,
    StopSound(Option<u32>),
    Beep(bool),
    AddSounds(Vec<PathBuf>),
    VstPicked { slot: u32, path: PathBuf },
    VstState(u32, VstCfg),
    /// Einstellungen in eine Datei sichern bzw. daraus laden
    Backup(PathBuf),
    Restore(PathBuf),
    Quit(Sender<()>),
}

#[derive(Clone)]
pub struct Wave {
    pub id: u32,
    pub path: String,
    pub secs: f32,
    pub peaks: Arc<Vec<f32>>,
}

/// Momentaufnahme für die Oberfläche
#[derive(Default, Clone)]
pub struct View {
    pub devs: DevList,
    pub main: Option<SinkInfo>,
    pub monitor: Option<SinkInfo>,
    pub echo: Option<SinkInfo>,
    pub message: Option<(String, Instant)>,
    pub sound_errors: HashMap<u32, String>,
    pub wave: Option<Wave>,
}

pub struct Core {
    pub cfg: Mutex<Config>,
    pub view: Mutex<View>,
    pub strips: Mutex<HashMap<u32, Arc<StripShared>>>,
    pub tx: Sender<Cmd>,
    pub vst: Arc<VstHost>,
    pub version: AtomicU64,
    /// Oberfläche nimmt gerade eine Tastenkombination auf
    pub capturing_key: AtomicBool,
    pub ui_open: AtomicBool,
    /// Auto-Einrichtung läuft: so lange nicht am Klang drehen
    pub busy: AtomicBool,
    pub dir: PathBuf,
    /// Stand der VB-CABLE-Installation
    pub job: Mutex<Job>,
    pub update: Mutex<update::State>,
    /// Siehe `overlay::NORMAL` und Nachbarn
    pub overlay_mode: AtomicU8,
    /// Letzter Hinweis des Mikro-Wächters, gezeigt wird er von `overlay`
    pub alert: Mutex<Option<(String, Instant)>>,
    pub remote: Mutex<crate::remote::Status>,
    /// Wann die Fernbedienung zuletzt nach dem Stand gefragt hat
    pub remote_seen: Mutex<Option<Instant>>,
    on_change: Mutex<Vec<Box<dyn Fn() + Send>>>,
}

pub fn default_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("MICTOOL_DIR") {
        return d.into();
    }
    // Portabel: liegt neben der EXE ein Ordner "mictool-daten", wird er benutzt
    if let Some(p) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("mictool-daten"))) {
        if p.is_dir() {
            return p;
        }
    }
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("MicTool")
}

/// Liest Einstellungen, auch ältere: Die KI-Rauschunterdrückung (nur in 1.2.0 bis 1.3.1) gibt es
/// nicht mehr. War sie an, übernimmt die normale, sonst fällt sie weg.
fn parse_config(mut v: serde_json::Value) -> Result<Config, serde_json::Error> {
    fn walk(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Array(a) => {
                let is = |s: &serde_json::Value, k: &str| s["kind"] == k;
                if a.iter().any(|s| is(s, "Deep") && s["enabled"] == true) {
                    if let Some(d) = a.iter_mut().find(|s| is(s, "Denoise")) {
                        d["enabled"] = true.into();
                    } else if let Some(d) = a.iter_mut().find(|s| is(s, "Deep") && s["enabled"] == true) {
                        d["kind"] = "Denoise".into();
                        d["p"] = serde_json::json!([]);
                    }
                }
                a.retain(|s| !is(s, "Deep"));
                a.iter_mut().for_each(walk);
            }
            serde_json::Value::Object(o) => o.values_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut v);
    serde_json::from_value(v)
}

/// Räumt das heruntergeladene KI-Paket früherer Versionen weg (26 MB)
fn drop_ai_package(dir: &Path) {
    let d = dir.join("ki");
    let _ = std::fs::remove_file(d.join("MicTool-KI.dll"));
    let _ = std::fs::remove_file(d.join("LIZENZEN.txt"));
    let _ = std::fs::remove_dir(d); // klappt nur, wenn sonst nichts darin liegt
}

fn load_config(dir: &Path) -> (Config, Option<String>) {
    let path = dir.join("config.json");
    let Ok(text) = std::fs::read_to_string(&path) else { return (Config::default(), None) };
    match serde_json::from_str(&text).and_then(parse_config) {
        Ok(mut c) => {
            c.sanitize();
            (c, None)
        }
        Err(e) => {
            let _ = std::fs::copy(&path, dir.join("config.defekt.json"));
            (Config::default(), Some(format!("Einstellungen waren defekt ({e}). Kopie liegt in config.defekt.json.")))
        }
    }
}

fn read_backup(b: &[u8]) -> Result<Config, String> {
    let v: serde_json::Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
    // Fehlende Felder sind erlaubt, deshalb ginge sonst jede JSON-Datei als leere Sicherung durch
    if !v["mics"].is_array() || !v["next_id"].is_number() {
        return Err("Es fehlen die Mikrofone.".into());
    }
    parse_config(v).map_err(|e| e.to_string())
}

/// Beim Programmstart ein bereitliegendes Update einspielen. true = MicTool soll sich beenden.
pub fn update_on_start(dir: &Path, hidden: bool) -> bool {
    let (cfg, _) = load_config(dir);
    update::on_start(dir, cfg.auto_update, hidden || cfg.start_hidden)
}

fn save_config(dir: &Path, cfg: &Config) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("config.json.neu");
    std::fs::write(&tmp, serde_json::to_vec_pretty(cfg)?)?;
    // Umbenennen ist unteilbar: ein Absturz hinterlässt nie eine halbe Datei
    std::fs::rename(tmp, dir.join("config.json"))
}

/// "Tischmikrofon (RØDE NT-USB Mini)" -> "RØDE NT-USB Mini"
pub fn short_name(full: &str) -> &str {
    match (full.find('('), full.rfind(')')) {
        (Some(a), Some(b)) if b > a + 1 => full[a + 1..b].trim(),
        _ => full,
    }
}

impl Core {
    pub fn start(dir: PathBuf) -> Arc<Core> {
        let _ = std::fs::create_dir_all(&dir);
        drop_ai_package(&dir);
        let (mut cfg, mut message) = load_config(&dir);
        let (tx, rx) = unbounded();
        let t2 = tx.clone();
        let vst = Arc::new(VstHost::new(
            dir.clone(),
            Box::new(move |slot, state| {
                let _ = t2.send(Cmd::VstState(slot, state));
            }),
        ));
        if let Some(bad) = vst.crashed_plugin() {
            for s in cfg.mics.iter_mut().flat_map(|m| &mut m.chain) {
                if let Some(v) = s.vst.as_mut().filter(|v| v.path == bad) {
                    v.path.clear();
                }
            }
            message = Some(format!("Das Plugin {bad} ist beim Laden abgestürzt und wurde entfernt."));
        }
        let core = Arc::new(Core {
            cfg: Mutex::new(cfg),
            view: Mutex::new(View { message: message.map(|m| (m, Instant::now())), ..Default::default() }),
            strips: Default::default(),
            tx,
            vst,
            version: AtomicU64::new(1),
            capturing_key: AtomicBool::new(false),
            ui_open: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            update: Mutex::new(update::waiting(&dir)),
            dir,
            job: Default::default(),
            overlay_mode: AtomicU8::new(0),
            alert: Default::default(),
            remote: Default::default(),
            remote_seen: Default::default(),
            on_change: Default::default(),
        });
        let c = core.clone();
        std::thread::Builder::new().name("kern".into()).spawn(move || Worker::new(c).run(rx)).unwrap();
        if update::possible() {
            let c = core.clone();
            std::thread::spawn(move || {
                // Beim Hochfahren gibt es Wichtigeres
                std::thread::sleep(Duration::from_secs(40));
                loop {
                    if c.cfg.lock().unwrap().auto_update {
                        c.look_for_update();
                    }
                    std::thread::sleep(Duration::from_secs(12 * 3600));
                }
            });
        }
        core
    }

    pub fn on_change(&self, f: impl Fn() + Send + 'static) {
        self.on_change.lock().unwrap().push(Box::new(f));
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    /// Nach jeder Änderung an `cfg` aufrufen
    pub fn touch(&self) {
        self.version.fetch_add(1, Relaxed);
        self.send(Cmd::Sync);
    }

    pub fn edit(&self, f: impl FnOnce(&mut Config)) {
        f(&mut self.cfg.lock().unwrap());
        self.touch();
    }

    pub fn strip(&self, id: u32) -> Option<Arc<StripShared>> {
        self.strips.lock().unwrap().get(&id).cloned()
    }

    pub fn say(&self, msg: impl Into<String>) {
        self.view.lock().unwrap().message = Some((msg.into(), Instant::now()));
    }

    /// Lädt und installiert VB-CABLE im Hintergrund. Eingerichtet wird es, sobald seine Geräte erscheinen.
    pub fn install_cable(self: &Arc<Self>) {
        {
            let mut j = self.job.lock().unwrap();
            if matches!(*j, Job::Loading | Job::Installing) {
                return;
            }
            *j = Job::Loading;
        }
        let core = self.clone();
        std::thread::spawn(move || {
            let set = |j| *core.job.lock().unwrap() = j;
            if let Err(e) = cable::install(set) {
                return set(Job::Failed(e));
            }
            for _ in 0..20 {
                core.send(Cmd::Rescan);
                std::thread::sleep(Duration::from_millis(750));
                if core.view.lock().unwrap().devs.outputs.iter().any(|d| d.cable) {
                    return set(Job::Idle);
                }
            }
            set(Job::Restart);
        });
    }

    /// Sucht und lädt eine neue Version. Blockiert, also nie vom Oberflächen-Thread aus rufen.
    pub fn look_for_update(&self) {
        use update::State::*;
        {
            let mut s = self.update.lock().unwrap();
            if matches!(*s, Checking | Loading(_)) {
                return;
            }
            *s = Checking;
        }
        update::check(&self.dir, |s| *self.update.lock().unwrap() = s);
    }

    pub fn toggle_mute_all(&self) {
        self.set_mute_all(None);
    }

    /// None = umschalten
    pub fn set_mute_all(&self, to: Option<bool>) {
        let was = self.cfg.lock().unwrap().mute_all;
        let now = to.unwrap_or(!was);
        if now != was {
            self.edit(|c| c.mute_all = now);
            self.send(Cmd::Beep(!now));
        }
    }

    pub fn toggle_mute(&self, mic: u32) {
        self.set_mute(mic, None);
    }

    pub fn set_mute(&self, mic: u32, to: Option<bool>) {
        let Some(was) = self.cfg.lock().unwrap().mics.iter().find(|m| m.id == mic).map(|m| m.muted) else { return };
        let now = to.unwrap_or(!was);
        if now != was {
            self.edit(|c| c.mics.iter_mut().filter(|m| m.id == mic).for_each(|m| m.muted = now));
            self.send(Cmd::Beep(!now));
        }
    }

    pub fn remote_live(&self) -> bool {
        self.remote_seen.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(4))
    }

    pub fn quit(&self) {
        let (tx, rx) = unbounded();
        self.send(Cmd::Quit(tx));
        let _ = rx.recv_timeout(Duration::from_secs(4));
    }
}

struct Worker {
    core: Arc<Core>,
    engine: Engine,
    devs: DevList,
    clips: HashMap<u32, (String, Arc<Clip>)>,
    beeps: [Arc<Clip>; 2],
    watches: HashMap<u32, Watch>,
    watched: Instant,
    dirty: Option<Instant>,
    /// Wofür das Kabel zuletzt eingerichtet wurde; None = Geräte haben sich geändert
    cable_key: Option<(Vec<(String, String)>, bool, bool)>,
    apps_seen: Option<Instant>,
}

impl Worker {
    fn new(core: Arc<Core>) -> Self {
        let engine = Engine::new(core.vst.clone());
        let beeps = [Arc::new(Clip::beep(false)), Arc::new(Clip::beep(true))];
        Worker { core, engine, devs: DevList::default(), clips: HashMap::new(), beeps, watches: HashMap::new(), watched: Instant::now(), dirty: None, cable_key: None, apps_seen: None }
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        com_init();
        // Geräteänderungen meldet Windows von selbst, kein Abfragen nötig
        let en = wasapi::DeviceEnumerator::new().ok();
        let _reg = en.as_ref().and_then(|en| {
            let mut cb = wasapi::DeviceEventCallbacks::new();
            let send = |tx: &Sender<Cmd>| {
                let tx = tx.clone();
                move || {
                    let _ = tx.send(Cmd::Rescan);
                }
            };
            let (a, b, c, d) = (send(&self.core.tx), send(&self.core.tx), send(&self.core.tx), send(&self.core.tx));
            cb.set_device_added_callback(move |_| a());
            cb.set_device_removed_callback(move |_| b());
            cb.set_device_state_callback(move |_, _| c());
            cb.set_default_device_callback(move |_, _, _| d());
            en.register_notification_callback(cb).ok()
        });
        self.rescan();
        self.apply();
        self.cables();

        loop {
            let idle = if self.core.ui_open.load(Relaxed) {
                Duration::from_millis(33)
            } else if self.dirty.is_some() || self.core.remote_live() {
                Duration::from_millis(200)
            } else {
                Duration::from_secs(1)
            };
            let (mut sync, mut rescan) = (false, false);
            match rx.recv_timeout(idle) {
                Ok(first) => {
                    let mut next = Some(first);
                    while let Some(cmd) = next {
                        match cmd {
                            Cmd::Sync => {
                                sync = true;
                                self.dirty.get_or_insert_with(Instant::now);
                            }
                            Cmd::Rescan => rescan = true,
                            Cmd::Quit(done) => {
                                self.save();
                                self.engine = Engine::new(self.core.vst.clone());
                                let _ = done.send(());
                                return;
                            }
                            other => self.handle(other),
                        }
                        next = rx.try_recv().ok();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            sync |= self.follow_apps(sync);
            if rescan {
                // Windows meldet beim Einstecken mehrere Ereignisse kurz hintereinander
                std::thread::sleep(Duration::from_millis(150));
                self.rescan();
            }
            if sync || rescan || self.engine.hold_expired() {
                self.apply();
                self.cables();
            }
            if sync {
                for f in &*self.core.on_change.lock().unwrap() {
                    f();
                }
            }
            if self.dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(700)) {
                self.save();
            }
            self.engine.collect_garbage();
            self.watch();
            if self.core.ui_open.load(Relaxed) || self.core.remote_live() {
                let (main, monitor, echo) = (self.engine.main_info(), self.engine.monitor_info(), self.engine.echo_info());
                let mut v = self.core.view.lock().unwrap();
                v.main = main;
                v.monitor = monitor;
                v.echo = echo;
            }
        }
    }

    /// Mikro-Wächter, einmal pro Sekunde
    fn watch(&mut self) {
        let now = Instant::now();
        if now - self.watched < Duration::from_millis(950) {
            return;
        }
        self.watched = now;
        let (g, mics) = {
            let c = self.core.cfg.lock().unwrap();
            let mics: Vec<_> = c.mics.iter().filter(|m| m.enabled && !m.is_pc()).map(|m| (m.id, m.device.name.clone(), m.muted || c.mute_all)).collect();
            (c.guard.clone(), mics)
        };
        if !g.on || self.core.busy.load(Relaxed) {
            self.watches.clear();
            return;
        }
        self.watches.retain(|id, _| mics.iter().any(|m| m.0 == *id));
        for (id, name, muted) in mics {
            let Some(sh) = self.core.strip(id) else { continue };
            let status = sh.status.load(Relaxed);
            let seen = Seen { running: status == ST_RUN, peak: sh.watch_peak.take(), clipped: sh.watch_clip.swap(false, Relaxed), muted };
            if status != ST_RUN && status != ST_WAIT {
                continue;
            }
            let on = |a: &Alert| match a {
                Alert::Gone => g.gone,
                Alert::Silent => g.silent,
                Alert::Loud => g.loud,
            };
            if let Some(a) = self.watches.entry(id).or_default().tick(now, seen).filter(on) {
                self.alert(a, short_name(&name), g.beep);
            }
        }
    }

    fn alert(&mut self, a: Alert, mic: &str, beep: bool) {
        let (text, advice) = a.text(mic);
        self.core.say(format!("{text}. {advice}"));
        *self.core.alert.lock().unwrap() = Some((text, Instant::now()));
        crate::overlay::poke();
        if beep {
            let clip = Arc::new(Clip::alarm());
            let cut = Cut::whole(&clip);
            self.play(u32::MAX - 1, clip, cut, 1.0, false, true);
        }
    }

    /// Aus dem Speicher oder frisch von der Platte. Fehler landen in der Oberfläche.
    fn clip(&mut self, id: u32) -> Option<(SoundCfg, Arc<Clip>)> {
        let s = self.core.cfg.lock().unwrap().sounds.iter().find(|s| s.id == id).cloned()?;
        let clip = match self.clips.get(&id) {
            Some((p, c)) if *p == s.path => Ok(c.clone()),
            _ => Clip::load(Path::new(&s.path)).map(Arc::new),
        };
        let mut view = self.core.view.lock().unwrap();
        match clip {
            Ok(c) => {
                view.sound_errors.remove(&id);
                self.clips.insert(id, (s.path.clone(), c.clone()));
                Some((s, c))
            }
            Err(e) => {
                view.message = Some((format!("{}: {e}", s.name), Instant::now()));
                view.sound_errors.insert(id, e);
                None
            }
        }
    }

    /// Schaltet den Klang um, wenn ein Programm mit eigener Regel startet oder endet
    fn follow_apps(&mut self, now: bool) -> bool {
        let used = {
            let c = self.core.cfg.lock().unwrap();
            c.rule.is_some() || c.rules.iter().any(|r| r.on)
        };
        // Nach einer Änderung an den Regeln schnell reagieren, sonst reicht alle zwei Sekunden
        let every = Duration::from_millis(if now { 300 } else { 2000 });
        if !used || self.core.busy.load(Relaxed) || self.apps_seen.is_some_and(|t| t.elapsed() < every) {
            return false;
        }
        self.apps_seen = Some(Instant::now());
        let running = crate::apps::running();
        let changed = self.core.cfg.lock().unwrap().follow_apps(&running);
        if changed {
            self.dirty.get_or_insert_with(Instant::now);
        }
        changed
    }

    fn save(&mut self) {
        self.dirty = None;
        let cfg = self.core.cfg.lock().unwrap().clone();
        if let Err(e) = save_config(&self.core.dir, &cfg) {
            self.core.say(format!("Einstellungen konnten nicht gespeichert werden: {e}"));
        }
    }

    fn rescan(&mut self) {
        self.devs = devices::scan();
        self.cable_key = None;
        self.core.view.lock().unwrap().devs = self.devs.clone();
        // Jedes angeschlossene Mikro bekommt automatisch einen eigenen Kanal
        let mut cfg = self.core.cfg.lock().unwrap();
        let first = cfg.mics.is_empty();
        let mut added = false;
        // VB-CABLE kann sich als Standard-Mikrofon eingetragen haben, dann zählt das erste echte
        let main = self.devs.inputs.iter().filter(|d| !d.cable).min_by_key(|d| !d.default).map(|d| d.id.clone());
        for d in self.devs.inputs.iter().filter(|d| !d.cable) {
            if cfg.mics.iter().any(|m| m.device.id == d.id || m.device.name == d.name) {
                continue;
            }
            let id = cfg.new_id();
            cfg.mics.push(MicCfg { id, device: d.to_ref(), enabled: first && main.as_ref() == Some(&d.id), ..Default::default() });
            let i = cfg.mics.len() - 1;
            let (_, chain) = crate::model::builtin_chains().swap_remove(0);
            cfg.assign_chain(i, chain);
            added = true;
        }
        drop(cfg);
        if added {
            self.core.touch();
        }
    }

    fn apply(&mut self) {
        let cfg = self.core.cfg.lock().unwrap().clone();
        self.engine.apply(&cfg, &self.devs);
        *self.core.strips.lock().unwrap() = self.engine.shared.clone();
        self.clips.retain(|id, (path, _)| cfg.sounds.iter().any(|s| s.id == *id && s.path == *path));
    }

    /// Hält Namen und Standardgeräte passend zu den eingeschalteten Mikros
    fn cables(&mut self) {
        // Testläufe mit eigenem Datenordner sollen die Geräte des PCs nicht verändern
        if std::env::var_os("MICTOOL_DIR").is_some() && std::env::var_os("MICTOOL_CABLE").is_none() {
            return;
        }
        let cfg = self.core.cfg.lock().unwrap().clone();
        let main = self.devs.main_out(&cfg.main_out);
        // Der PC-Ton gibt dem Kabel nur dann den Namen, wenn kein Mikro an ist
        let voice = cfg.mics.iter().any(|m| m.enabled && !m.is_pc());
        let used: Vec<(String, String)> = cfg
            .mics
            .iter()
            .filter(|m| m.enabled && !(voice && m.is_pc()))
            .filter_map(|m| {
                let out = match &m.output {
                    Some(r) => devices::find(&self.devs.outputs, r),
                    None => main,
                }?;
                Some((out.id.clone(), short_name(&m.device.name).to_string()))
            })
            .collect();
        let key = (used, cfg.cable.auto, cfg.cable.default_mic);
        if self.cable_key.as_ref() == Some(&key) {
            return;
        }
        let mut c = cfg.cable.clone();
        let res = configure(&self.devs, &key.0, &mut c);
        self.cable_key = Some(key);
        // Umbenennen meldet Windows nicht über unsere Ereignisse, also selbst nachsehen
        self.devs = devices::scan();
        self.core.view.lock().unwrap().devs = self.devs.clone();
        if c != cfg.cable {
            // Schalter gehören der Oberfläche, hier nur den Rest zurückschreiben
            let mut cfg = self.core.cfg.lock().unwrap();
            cfg.cable = crate::model::CableCfg { auto: cfg.cable.auto, default_mic: cfg.cable.default_mic, ..c };
            drop(cfg);
            self.dirty.get_or_insert_with(Instant::now);
        }
        if let Err(e) = res {
            self.core.say(format!("VB-CABLE: {e}"));
        }
    }

    fn play(&mut self, id: u32, clip: Arc<Clip>, cut: Cut, gain: f32, looped: bool, only_monitor: bool) {
        if self.engine.play(id, &clip, cut, gain, looped, only_monitor) {
            self.apply();
            self.engine.play(id, &clip, cut, gain, looped, only_monitor);
        }
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play(id) | Cmd::Preview(id) => {
                let only_me = matches!(cmd, Cmd::Preview(_));
                if let Some((s, c)) = self.clip(id) {
                    let cut = Cut::of(&s, c.frames());
                    self.play(id, c, cut, crate::dsp::db_to_lin(s.gain_db), s.looped && !only_me, only_me);
                }
            }
            Cmd::Wave(id) => {
                if let Some((s, c)) = self.clip(id) {
                    let wave = Wave { id, path: s.path, secs: c.frames() as f32 / crate::dsp::SR, peaks: Arc::new(c.wave(800)) };
                    self.core.view.lock().unwrap().wave = Some(wave);
                }
            }
            Cmd::TryAlert => {
                let beep = self.core.cfg.lock().unwrap().guard.beep;
                self.alert(Alert::Silent, "Probe", beep);
            }
            Cmd::StopSound(id) => self.engine.stop_sound(id),
            Cmd::Beep(on) => {
                if self.core.cfg.lock().unwrap().mute_beep {
                    let clip = self.beeps[on as usize].clone();
                    let cut = Cut::whole(&clip);
                    self.play(u32::MAX, clip, cut, 1.0, false, true);
                }
            }
            Cmd::AddSounds(paths) => {
                let mut cfg = self.core.cfg.lock().unwrap();
                for p in paths {
                    let id = cfg.new_id();
                    let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    cfg.sounds.push(SoundCfg { id, name, path: p.to_string_lossy().into(), ..Default::default() });
                }
                drop(cfg);
                self.core.touch();
            }
            Cmd::VstPicked { slot, path } => self.set_vst(slot, VstCfg { path: path.to_string_lossy().into(), ..Default::default() }),
            Cmd::VstState(slot, state) => self.set_vst(slot, state),
            Cmd::Backup(path) => {
                let c = self.core.cfg.lock().unwrap().for_backup();
                let r = serde_json::to_vec_pretty(&c).map_err(std::io::Error::from).and_then(|b| std::fs::write(&path, b));
                self.core.say(match r {
                    Ok(()) => format!("Einstellungen gesichert: {}", path.display()),
                    Err(e) => format!("Sichern hat nicht geklappt: {e}"),
                });
            }
            Cmd::Restore(path) => {
                let new = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| read_backup(&b));
                match new {
                    Ok(new) => {
                        // Für den Fall, dass es die falsche Datei war
                        let old = self.core.cfg.lock().unwrap().clone();
                        let _ = serde_json::to_vec_pretty(&old).map(|b| std::fs::write(self.core.dir.join("config.vorher.json"), b));
                        self.core.cfg.lock().unwrap().restore(new);
                        self.rescan();
                        self.core.touch();
                        self.core.say("Einstellungen geladen. Die bisherigen liegen als config.vorher.json im Einstellungsordner.");
                    }
                    Err(e) => self.core.say(format!("Das ist keine Sicherung von MicTool: {e}")),
                }
            }
            Cmd::Sync | Cmd::Rescan | Cmd::Quit(_) => {}
        }
    }

    fn set_vst(&self, slot: u32, v: VstCfg) {
        let mut cfg = self.core.cfg.lock().unwrap();
        let s = cfg.mics.iter_mut().flat_map(|m| &mut m.chain).find(|s| s.id == slot && s.kind == FxKind::Vst);
        if let Some(s) = s.filter(|s| s.vst.as_ref() != Some(&v)) {
            s.vst = Some(v);
            drop(cfg);
            self.core.touch();
        }
    }
}

/// Vor dem Deinstallieren: Kabelnamen, Standard-Mikrofon und Autostart zurücksetzen
pub fn reset_windows(dir: &Path) {
    set_autostart(false);
    let (mut cfg, _) = load_config(dir);
    if cfg.cable.undo == Default::default() {
        return;
    }
    com_init();
    cfg.cable.auto = false;
    let _ = configure(&devices::scan(), &[], &mut cfg.cable);
    cfg.cable.auto = true;
    let _ = save_config(dir, &cfg);
}

fn configure(devs: &DevList, used: &[(String, String)], c: &mut crate::model::CableCfg) -> Result<(), String> {
    let real = |l: &[devices::DevInfo], id: &str| l.iter().any(|d| d.id == id && !d.cable);
    let (now_in, now_out) = (cable::defaults(false), cable::defaults(true));
    for i in 0..3 {
        if real(&devs.inputs, &now_in[i]) {
            c.last_in[i] = now_in[i].clone();
        }
        if real(&devs.outputs, &now_out[i]) {
            c.last_out[i] = now_out[i].clone();
        }
    }
    if !c.auto {
        let undo = std::mem::take(&mut c.undo);
        if undo == Default::default() {
            return Ok(());
        }
        let r = cable::revert(&undo);
        return if undo.default_set { cable::set_defaults(false, &c.last_in).and(r) } else { r };
    }
    let plans = cable::plan(&cable::scan(), used);
    let mut res = Ok(());
    for p in &plans {
        res = cable::apply(p, &mut c.undo).and(res);
        if !c.undo.done.contains(&p.iface) {
            c.undo.done.push(p.iface.clone());
            // Die Installation macht das Kabel gern zur Standard-Wiedergabe: dann wäre am Kopfhörer nichts zu hören
            let fallback = devs.monitor_out(&None).map(|d| d.id.clone()).unwrap_or_default();
            let want = std::array::from_fn(|i| match () {
                _ if now_out[i].is_empty() || real(&devs.outputs, &now_out[i]) => String::new(),
                _ if real(&devs.outputs, &c.last_out[i]) => c.last_out[i].clone(),
                _ => fallback.clone(),
            });
            res = cable::set_defaults(true, &want).and(res);
        }
    }
    // Standard-Mikrofon: nur beim Umschalten anfassen, spätere eigene Wahl in Windows bleibt
    match plans.first() {
        Some(p) if c.default_mic && !c.undo.default_set => {
            c.undo.default_set = true;
            res = cable::set_defaults(false, &std::array::from_fn(|_| p.mic.clone())).and(res);
        }
        _ if !c.default_mic && c.undo.default_set => {
            c.undo.default_set = false;
            res = cable::set_defaults(false, &c.last_in).and(res);
        }
        _ => {}
    }
    res
}

pub fn com_init() {
    use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
}

// ---------------------------------------------------------------- Autostart

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";

pub fn autostart() -> bool {
    use windows_sys::Win32::System::Registry::*;
    let (k, v): (Vec<u16>, Vec<u16>) = (RUN_KEY.encode_utf16().collect(), "MicTool\0".encode_utf16().collect());
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) == 0
    }
}

pub fn set_autostart(on: bool) {
    use windows_sys::Win32::System::Registry::*;
    let (k, v): (Vec<u16>, Vec<u16>) = (RUN_KEY.encode_utf16().collect(), "MicTool\0".encode_utf16().collect());
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let val: Vec<u16> = format!("\"{}\" --tray\0", exe.display()).encode_utf16().collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), REG_SZ, val.as_ptr() as _, (val.len() * 2) as u32);
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_config_files() {
        assert_eq!(short_name("Tischmikrofon (RØDE NT-USB Mini)"), "RØDE NT-USB Mini");
        assert_eq!(short_name("Mikro"), "Mikro");

        let dir = std::env::temp_dir().join(format!("mictool-cfg-{}", std::process::id()));
        let mut c = Config::default();
        c.sounds.push(SoundCfg { id: 4, name: "Tröt".into(), ..Default::default() });
        save_config(&dir, &c).unwrap();
        let (back, msg) = load_config(&dir);
        assert_eq!((back.sounds, back.next_id, msg), (c.sounds.clone(), 5, None));
        let b = serde_json::to_vec(&c.for_backup()).unwrap();
        assert_eq!(read_backup(&b).unwrap().sounds, c.sounds);
        assert!(read_backup(b"{}").is_err() && read_backup(b"[1]").is_err() && read_backup(b"x").is_err());
        // Einstellungen mit der entfernten KI-Rauschunterdrückung
        let mut old = Config::default();
        let slot = |k| crate::model::FxSlot::new(k);
        old.mics = (0..3).map(|id| crate::model::MicCfg { id, chain: vec![slot(FxKind::Gain), slot(FxKind::Denoise), slot(FxKind::Invert)], ..Default::default() }).collect();
        let mut v = serde_json::to_value(&old).unwrap();
        // 0: KI aus, normale an. 1: KI an, normale aus. 2: nur die KI
        for (m, k, on) in [(0, 0, false), (1, 0, true), (2, 1, true)] {
            v["mics"][m]["chain"][k] = serde_json::json!({"id": 9, "kind": "Deep", "enabled": on, "p": [100.0]});
        }
        v["mics"][1]["chain"][1]["enabled"] = false.into();
        std::fs::create_dir_all(dir.join("ki")).unwrap();
        std::fs::write(dir.join("ki/MicTool-KI.dll"), "x").unwrap();
        drop_ai_package(&dir);
        assert!(!dir.join("ki").exists());
        std::fs::write(dir.join("config.json"), v.to_string()).unwrap();
        let (c, msg) = load_config(&dir);
        assert!(msg.is_none(), "{msg:?}");
        let kinds: Vec<Vec<_>> = c.mics.iter().map(|m| m.chain.iter().map(|s| (s.kind, s.enabled)).collect()).collect();
        let rest = vec![(FxKind::Denoise, true), (FxKind::Invert, true)];
        assert_eq!(kinds, [rest.clone(), rest.clone(), [vec![(FxKind::Gain, true)], rest].concat()]);
        assert_eq!(c.mics[2].chain[1].p, slot(FxKind::Denoise).p, "Standardwerte, nicht die der KI");
        std::fs::write(dir.join("config.json"), "{kaputt").unwrap();
        let (_, msg) = load_config(&dir);
        assert!(msg.is_some() && dir.join("config.defekt.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
