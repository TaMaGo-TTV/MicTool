//! Audio-Engine: ein Aufnahme-Thread pro Mikro, ein Wiedergabe-Thread pro Ausgabegerät.
//! Dazwischen liegen Ringpuffer mit Driftausgleich, weil jedes Gerät seine eigene Uhr hat.

use crate::devices::DevList;
use crate::dsp::{self, Fx, SR, db_to_lin};
use crate::hidden::{Hidden, REFUSED};
use crate::model::{ChannelPick, Config, FxKind, FxSlot, MicCfg};
use crate::sound::{Clip, Cut};
use crate::vst::VstHost;
use crossbeam_channel::{Receiver, Sender, unbounded};
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use wasapi::{
    AudioClient, AudioClientProperties, DeviceEnumerator, Direction, SampleType, StreamMode, StreamOption, WasapiError, WaveFormat,
};

#[derive(Default)]
pub struct AtomicF32(AtomicU32);
impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        AtomicF32(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed)
    }
    /// Spitzenwert halten, bis die Oberfläche ihn abholt
    pub fn raise(&self, v: f32) {
        if v > self.get() {
            self.set(v)
        }
    }
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
}

pub const TAP: usize = 4096;

/// Die letzten Samples für die Spektrumanzeige
pub struct Tap {
    buf: Vec<AtomicF32>,
    pos: AtomicUsize,
}
impl Default for Tap {
    fn default() -> Self {
        Tap { buf: (0..TAP).map(|_| AtomicF32::default()).collect(), pos: AtomicUsize::new(0) }
    }
}
impl Tap {
    fn push(&self, x: &[f32]) {
        let mut p = self.pos.load(Relaxed);
        for v in x {
            self.buf[p].set(*v);
            p = (p + 1) % TAP;
        }
        self.pos.store(p, Relaxed);
    }
    pub fn read(&self) -> Vec<f32> {
        let p = self.pos.load(Relaxed);
        (0..TAP).map(|i| self.buf[(p + i) % TAP].get()).collect()
    }
}

pub const ST_OFF: u8 = 0;
pub const ST_RUN: u8 = 1;
pub const ST_WAIT: u8 = 2;

pub const TEST_LIVE: u8 = 0;
pub const TEST_REC: u8 = 1;
pub const TEST_PLAY: u8 = 2;
/// Auto-Einrichtung: das Rohsignal wird nach `grab` mitgeschrieben, nach außen bleibt es still
pub const TEST_GRAB: u8 = 3;
pub const TEST_SECS: f32 = 15.0;

/// Gemeinsamer Zustand eines Mikros zwischen Audio-Thread und Oberfläche
#[derive(Default)]
pub struct StripShared {
    /// PC-Ton, keine Stimme
    pub pc: AtomicBool,
    pub status: AtomicU8,
    pub error: Mutex<String>,
    pub in_peak: AtomicF32,
    /// Dasselbe noch einmal für den Mikro-Wächter: `in_peak` leert die Oberfläche
    pub watch_peak: AtomicF32,
    pub watch_clip: AtomicBool,
    pub out_peak: AtomicF32,
    pub muted: AtomicBool,
    /// Was trotz Stummschaltung hereinkommt, nach den Effekten: für "Du bist stumm!"
    pub muted_peak: AtomicF32,
    /// Push-to-Talk / Push-to-Mute sperrt gerade
    pub talk_blocked: AtomicBool,
    pub chain_on: AtomicBool,
    pub monitor: AtomicBool,
    pub monitor_gain: AtomicF32,
    pub tap_on: AtomicBool,
    pub pre: Tap,
    pub post: Tap,
    pub latency: AtomicUsize,
    pub cpu: AtomicF32,
    pub meters: Mutex<HashMap<u32, Arc<AtomicF32>>>,
    pub test: AtomicU8,
    pub test_len: AtomicF32,
    /// Mitschnitt für die Auto-Einrichtung; Platz reserviert die Oberfläche vorher
    pub grab: Mutex<Vec<f32>>,
    /// Diese Aufnahme in der Testschleife spielen statt der selbst gemachten
    pub inject: Mutex<Option<Vec<f32>>>,
}

pub struct LiveSlot {
    pub id: u32,
    pub enabled: bool,
    pub meter: Arc<AtomicF32>,
    /// None = vorhandene Instanz mit dieser ID weiterverwenden
    pub fx: Option<Box<dyn Fx>>,
}

pub enum StripMsg {
    Chain(Vec<LiveSlot>),
    Params(FxSlot),
    Sinks { main: Option<Producer<f32>>, monitor: Option<Producer<f32>> },
    /// Nur Ausgang trennen bzw. neu verbinden, der andere bleibt unberührt
    SetMain(Option<Producer<f32>>),
    SetMonitor(Option<Producer<f32>>),
}

enum Garbage {
    Chain(#[allow(dead_code)] Vec<LiveSlot>),
    Msg(#[allow(dead_code)] StripMsg),
    Prod(#[allow(dead_code)] Option<Producer<f32>>),
    Rec(#[allow(dead_code)] Vec<f32>),
}

/// Der eigentliche Signalweg eines Mikros, unabhängig von WASAPI und damit testbar.
pub struct Processor {
    sh: Arc<StripShared>,
    rx: Receiver<StripMsg>,
    garbage: Sender<Garbage>,
    chain: Vec<LiveSlot>,
    main: Option<Producer<f32>>,
    monitor: Option<Producer<f32>>,
    mute_gain: f32,
    rec: Vec<f32>,
    rec_pos: usize,
    last_test: u8,
    /// Samples, die der Ausgang nach einer Testaufnahme noch gesperrt bleibt
    hold: usize,
}

impl Processor {
    fn new(sh: Arc<StripShared>, rx: Receiver<StripMsg>, garbage: Sender<Garbage>) -> Self {
        Processor {
            sh,
            rx,
            garbage,
            chain: vec![],
            main: None,
            monitor: None,
            mute_gain: 0.0,
            rec: Vec::with_capacity((TEST_SECS * SR) as usize + 4800),
            rec_pos: 0,
            last_test: TEST_LIVE,
            hold: 0,
        }
    }

    fn poll(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                StripMsg::Chain(mut new) => {
                    for s in &mut new {
                        if s.fx.is_none() {
                            if let Some(old) = self.chain.iter_mut().find(|o| o.id == s.id) {
                                s.fx = old.fx.take();
                            }
                        }
                    }
                    let old = std::mem::replace(&mut self.chain, new);
                    let _ = self.garbage.send(Garbage::Chain(old));
                }
                StripMsg::Params(cfg) => {
                    if let Some(s) = self.chain.iter_mut().find(|s| s.id == cfg.id) {
                        s.enabled = cfg.enabled;
                        if let Some(fx) = &mut s.fx {
                            fx.set(&cfg);
                        }
                    }
                    let _ = self.garbage.send(Garbage::Msg(StripMsg::Params(cfg)));
                }
                StripMsg::Sinks { main, monitor } => {
                    let _ = self.garbage.send(Garbage::Prod(std::mem::replace(&mut self.main, main)));
                    let _ = self.garbage.send(Garbage::Prod(std::mem::replace(&mut self.monitor, monitor)));
                }
                StripMsg::SetMain(p) => {
                    let _ = self.garbage.send(Garbage::Prod(std::mem::replace(&mut self.main, p)));
                }
                StripMsg::SetMonitor(p) => {
                    let _ = self.garbage.send(Garbage::Prod(std::mem::replace(&mut self.monitor, p)));
                }
            }
        }
    }

    fn run(&mut self, buf: &mut [f32]) {
        self.poll();
        let sh = self.sh.clone();
        let top = peak(buf);
        sh.in_peak.raise(top);
        sh.watch_peak.raise(top);
        // Ein einzelner Ausreißer ist noch kein Übersteuern
        if top >= 0.985 && buf.iter().filter(|v| v.abs() >= 0.985).count() >= 3 {
            sh.watch_clip.store(true, Relaxed);
        }

        // Testaufnahme: Rohsignal aufnehmen und danach in Schleife durch die Kette schicken
        let test = sh.test.load(Relaxed);
        if test != self.last_test {
            if test == TEST_REC {
                self.rec.clear();
            } else if test == TEST_PLAY {
                if let Some(v) = sh.inject.try_lock().ok().and_then(|mut i| i.take()) {
                    let _ = self.garbage.send(Garbage::Rec(std::mem::replace(&mut self.rec, v)));
                }
            }
            self.rec_pos = 0;
            self.last_test = test;
        }
        match test {
            TEST_REC => {
                let room = ((TEST_SECS * SR) as usize).saturating_sub(self.rec.len());
                self.rec.extend_from_slice(&buf[..buf.len().min(room)]);
                sh.test_len.set(self.rec.len() as f32 / SR);
                if room <= buf.len() {
                    sh.test.store(TEST_PLAY, Relaxed);
                }
            }
            TEST_GRAB => {
                if let Ok(mut g) = sh.grab.try_lock() {
                    let room = g.capacity() - g.len();
                    g.extend_from_slice(&buf[..buf.len().min(room)]);
                }
            }
            TEST_PLAY if !self.rec.is_empty() => {
                for x in buf.iter_mut() {
                    *x = self.rec[self.rec_pos];
                    self.rec_pos = (self.rec_pos + 1) % self.rec.len();
                }
            }
            _ => {}
        }

        let tap = sh.tap_on.load(Relaxed);
        if tap {
            sh.pre.push(buf);
        }
        let mut lat = 0;
        if sh.chain_on.load(Relaxed) {
            for s in self.chain.iter_mut().filter(|s| s.enabled) {
                if let Some(fx) = &mut s.fx {
                    s.meter.set(fx.process(buf));
                    lat += fx.latency();
                }
            }
        }
        sh.latency.store(lat, Relaxed);
        // Ein defekter Effekt darf nicht die ganze Kette vergiften
        for x in buf.iter_mut() {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        if tap {
            sh.post.push(buf);
        }

        let playing = test == TEST_PLAY;
        if let Some(p) = &mut self.monitor {
            let g = if playing || (sh.monitor.load(Relaxed) && test == TEST_LIVE) { sh.monitor_gain.get() } else { 0.0 };
            push_ring(p, buf.iter().map(|x| x * g));
        }
        // Aufnahmen gehen nie nach außen: ohne Ausblenden sperren, und danach noch so lange,
        // bis auch die Verzögerungspuffer der Effekte leer sind
        if playing {
            self.mute_gain = 0.0;
        }
        if playing || test == TEST_GRAB {
            self.hold = lat as usize + 480;
        }
        let held = self.hold > 0;
        if !playing && test != TEST_GRAB {
            self.hold = self.hold.saturating_sub(buf.len());
        }
        if sh.muted.load(Relaxed) {
            sh.muted_peak.raise(peak(buf));
        }
        let blocked = sh.muted.load(Relaxed) || sh.talk_blocked.load(Relaxed) || held;
        let target = if blocked { 0.0 } else { 1.0 };
        for x in buf.iter_mut() {
            self.mute_gain += (target - self.mute_gain) * 0.004;
            *x *= self.mute_gain;
        }
        if blocked && self.mute_gain < 1e-3 {
            self.mute_gain = 0.0;
        }
        sh.out_peak.raise(peak(buf));
        if let Some(p) = &mut self.main {
            push_ring(p, buf.iter().copied());
        }
    }
}

fn peak(b: &[f32]) -> f32 {
    b.iter().fold(0f32, |a, v| a.max(v.abs()))
}

fn push_ring(p: &mut Producer<f32>, it: impl ExactSizeIterator<Item = f32>) {
    // Voller Puffer heißt: das Ausgabegerät steht gerade. Dann verwerfen statt blockieren.
    let n = it.len().min(p.slots());
    if let Ok(chunk) = p.write_chunk_uninit(n) {
        chunk.fill_from_iter(it);
    }
}

// ---------------------------------------------------------------- Driftausgleich

/// Liest aus einem Ringpuffer und passt die Lesegeschwindigkeit minimal an,
/// damit der Füllstand trotz unterschiedlicher Geräteuhren konstant bleibt.
pub struct Source {
    pub id: u32,
    cons: Consumer<f32>,
    target: f32,
    avg: f32,
    ratio: f64,
    frac: f64,
    hist: [f32; 4],
    primed: bool,
    pub underruns: u32,
}

impl Source {
    pub fn new(id: u32, cons: Consumer<f32>, safety_ms: f32) -> Self {
        let target = 480.0 + safety_ms * 0.001 * SR;
        Source { id, cons, target, avg: target, ratio: 1.0, frac: 0.0, hist: [0.0; 4], primed: false, underruns: 0 }
    }

    pub fn mix_into(&mut self, out: &mut [f32], gain: f32) {
        let fill = self.cons.slots();
        if !self.primed {
            if (fill as f32) < self.target {
                return;
            }
            self.primed = true;
            self.avg = self.target;
        }
        if fill as f32 > self.target + 4800.0 {
            let drop = fill - self.target as usize;
            if let Ok(c) = self.cons.read_chunk(drop) {
                c.commit_all();
            }
            self.avg = self.target;
        } else {
            self.avg += (fill as f32 - self.avg) * 0.02;
        }
        let err = (self.avg - self.target) / self.target;
        self.ratio = 1.0 + (err as f64 * 0.004).clamp(-0.004, 0.004);

        for o in out.iter_mut() {
            while self.frac >= 1.0 {
                match self.cons.pop() {
                    Ok(v) => {
                        self.hist = [self.hist[1], self.hist[2], self.hist[3], v];
                        self.frac -= 1.0;
                    }
                    Err(_) => {
                        // Leergelaufen: neu vorpuffern
                        self.primed = false;
                        self.underruns += 1;
                        self.hist = [0.0; 4];
                        self.frac = 0.0;
                        return;
                    }
                }
            }
            let [a, b, c, d] = self.hist;
            let f = self.frac as f32;
            let c1 = 0.5 * (c - a);
            let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
            let c3 = 0.5 * (d - a) + 1.5 * (b - c);
            *o += (((c3 * f + c2) * f + c1) * f + b) * gain;
            self.frac += self.ratio;
        }
    }
}

// ---------------------------------------------------------------- Wiedergabe

pub enum SinkMsg {
    Add(Source),
    Remove(u32),
    Play { id: u32, clip: Arc<Clip>, cut: Cut, gain: f32, looped: bool, monitor: bool },
    Stop(u32),
    StopAll,
}

#[derive(Default)]
pub struct SinkShared {
    /// Soll in Mitschnitten des PC-Tons fehlen
    pub hide: AtomicBool,
    pub status: AtomicU8,
    pub error: Mutex<String>,
    pub peak: AtomicF32,
    pub sounds_gain: AtomicF32,
    pub duck: AtomicF32,
    pub underruns: AtomicU32,
    /// (Sound-ID, Fortschritt 0..1)
    pub playing: Mutex<Vec<(u32, f32)>>,
}

struct Playing {
    id: u32,
    clip: Arc<Clip>,
    cut: Cut,
    pos: usize,
    gain: f32,
    looped: bool,
    fade: f32,
    stopping: bool,
}

pub struct Mixer {
    sh: Arc<SinkShared>,
    rx: Receiver<SinkMsg>,
    sources: Vec<Source>,
    voices: Vec<Playing>,
    duck: f32,
    mono: Vec<f32>,
}

impl Mixer {
    fn new(sh: Arc<SinkShared>, rx: Receiver<SinkMsg>) -> Self {
        Mixer { sh, rx, sources: vec![], voices: vec![], duck: 1.0, mono: vec![] }
    }

    /// `out` ist stereo verschachtelt
    fn render(&mut self, out: &mut [f32]) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                SinkMsg::Add(s) => self.sources.push(s),
                SinkMsg::Remove(id) => self.sources.retain(|s| s.id != id),
                SinkMsg::Play { id, clip, cut, gain, looped, .. } => {
                    self.voices.iter_mut().filter(|v| v.id == id).for_each(|v| v.stopping = true);
                    self.voices.push(Playing { id, clip, cut, pos: cut.from, gain, looped, fade: 1.0, stopping: false });
                }
                SinkMsg::Stop(id) => self.voices.iter_mut().filter(|v| v.id == id).for_each(|v| v.stopping = true),
                SinkMsg::StopAll => self.voices.iter_mut().for_each(|v| v.stopping = true),
            }
        }
        self.mono.clear();
        self.mono.resize(out.len() / 2, 0.0);
        for s in &mut self.sources {
            let before = s.underruns;
            s.mix_into(&mut self.mono, 1.0);
            self.sh.underruns.fetch_add(s.underruns - before, Relaxed);
        }
        let duck_to = if self.voices.is_empty() { 1.0 } else { self.sh.duck.get() };
        for (o, m) in out.chunks_exact_mut(2).zip(&self.mono) {
            self.duck += (duck_to - self.duck) * 0.0004;
            o[0] = m * self.duck;
            o[1] = m * self.duck;
        }
        let sg = self.sh.sounds_gain.get();
        for v in &mut self.voices {
            for o in out.chunks_exact_mut(2) {
                if v.pos >= v.cut.to {
                    if v.looped && v.cut.to > v.cut.from {
                        v.pos = v.cut.from;
                    } else {
                        v.fade = 0.0;
                        break;
                    }
                }
                if v.stopping {
                    v.fade -= 1.0 / 480.0;
                    if v.fade <= 0.0 {
                        break;
                    }
                }
                let (l, r) = v.clip.frame(v.pos);
                let g = v.gain * sg * v.fade * v.cut.gain(v.pos);
                o[0] += l * g;
                o[1] += r * g;
                v.pos += 1;
            }
        }
        self.voices.retain(|v| v.fade > 0.0);
        if let Ok(mut p) = self.sh.playing.try_lock() {
            p.clear();
            p.extend(self.voices.iter().filter(|v| !v.stopping).map(|v| (v.id, v.cut.progress(v.pos))));
        }
        for x in out.iter_mut() {
            *x = soft_clip(*x);
        }
        self.sh.peak.raise(peak(out));
    }
}

/// Unter 0,9 unverändert, darüber weich gegen 1,0
fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.9 { x } else { x.signum() * (0.9 + 0.1 * ((a - 0.9) / 0.1).tanh()) }
}

// ---------------------------------------------------------------- WASAPI-Threads

fn rt_thread_setup() {
    crate::core::com_init();
    unsafe {
        use windows_sys::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
        let name: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
        let mut idx = 0;
        AvSetMmThreadCharacteristicsW(name.as_ptr(), &mut idx);
        // Denormalisierte Zahlen auf 0 setzen, sonst bremsen ausklingende Filter die CPU
        #[cfg(target_arch = "x86_64")]
        {
            let mut csr = 0u32;
            std::arch::asm!("stmxcsr [{}]", in(reg) &mut csr, options(nostack));
            csr |= 0x8040;
            std::arch::asm!("ldmxcsr [{}]", in(reg) &csr, options(nostack));
        }
    }
}

struct Worker {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}
impl Worker {
    fn spawn(name: &str, f: impl FnOnce(Arc<AtomicBool>) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let join = std::thread::Builder::new().name(name.into()).spawn(move || f(s)).ok();
        Worker { stop, join }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// Führt `f` immer wieder aus, bis gestoppt wird. Bei Gerätefehlern wird nach kurzer Pause neu geöffnet.
fn keep_open(stop: &AtomicBool, status: &AtomicU8, error: &Mutex<String>, mut f: impl FnMut() -> Result<(), WasapiError>) {
    while !stop.load(Relaxed) {
        if let Err(e) = f() {
            status.store(ST_WAIT, Relaxed);
            *error.lock().unwrap() = e.to_string();
            for _ in 0..10 {
                if stop.load(Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    status.store(ST_OFF, Relaxed);
}

fn as_f32(b: &[u8]) -> impl Iterator<Item = f32> + '_ {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
}

/// Ein Stereo-Sample zu Mono
fn pick_channel(frame: &[u8], pick: ChannelPick) -> f32 {
    let mut it = as_f32(frame);
    let (l, r) = (it.next().unwrap_or(0.0), it.next().unwrap_or(0.0));
    match pick {
        ChannelPick::Mix => (l + r) * 0.5,
        ChannelPick::Left => l,
        ChannelPick::Right => r,
    }
}

fn capture(dev: &str, raw: bool, pick: ChannelPick, stop: &AtomicBool, p: &mut Processor) -> Result<(), WasapiError> {
    let device = DeviceEnumerator::new()?.get_device(dev)?;
    let open = |raw: bool| -> Result<_, WasapiError> {
        let mut client = device.get_iaudioclient()?;
        if raw {
            client.set_properties(AudioClientProperties::new().set_option(StreamOption::Raw))?;
        }
        let ch = (client.get_mixformat()?.get_nchannels() as usize).clamp(1, 2);
        let fmt = WaveFormat::new(32, 32, SampleType::Float, SR as usize, ch, None);
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 400_000 };
        client.initialize_client(&fmt, Direction::Capture, mode, None)?;
        Ok((client, ch))
    };
    // Nicht jeder Treiber kann den Raw-Modus
    let (client, ch) = if raw { open(true).or_else(|_| open(false))? } else { open(false)? };
    let event = client.set_get_eventhandle()?;
    let cap = client.get_audiocaptureclient()?;
    let mut bytes = vec![0u8; client.get_buffer_size()? as usize * ch * 4];
    let mut mono: Vec<f32> = Vec::with_capacity(bytes.len() / 4);
    client.start_stream()?;
    p.sh.status.store(ST_RUN, Relaxed);
    while !stop.load(Relaxed) {
        let _ = event.wait_for_event(200);
        while let Some(n) = cap.get_next_packet_size()? {
            if n == 0 {
                break;
            }
            let need = n as usize * ch * 4;
            if bytes.len() < need {
                bytes.resize(need, 0);
            }
            let (got, _) = cap.read_from_device(&mut bytes)?;
            if got == 0 {
                break;
            }
            let t = Instant::now();
            mono.clear();
            let data = &bytes[..got as usize * ch * 4];
            if ch == 1 {
                mono.extend(as_f32(data));
            } else {
                mono.extend(data.chunks_exact(8).map(|f| pick_channel(f, pick)));
            }
            p.run(&mut mono);
            let load = t.elapsed().as_secs_f32() / (got as f32 / SR);
            p.sh.cpu.set(p.sh.cpu.get() * 0.95 + load * 0.05);
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

/// Nimmt auf, was alle Programme abspielen, außer MicTool und auf Wunsch dem Sprachchat.
/// Windows lässt nur ein Programm weg. Das ist der Chat, denn MicTool versteckt seine Ausgaben selbst.
/// Klappt das Verstecken nicht, muss MicTool es sein: Sonst liefe sein Ton im Kreis.
fn pc_sound(speaker: Option<&str>, skip_chat: bool, pick: ChannelPick, stop: &AtomicBool, p: &mut Processor) -> Result<(), WasapiError> {
    if let Some(dev) = speaker {
        p.sh.status.store(ST_RUN, Relaxed);
        return crate::speaker::record(dev, skip_chat, stop, |f| pick_channel(f, pick), |b| {
            let (t, n) = (Instant::now(), b.len());
            p.run(b);
            p.sh.cpu.set(p.sh.cpu.get() * 0.95 + t.elapsed().as_secs_f32() / (n as f32 / SR) * 0.05);
        });
    }
    let without = || Some(()).filter(|_| skip_chat && !REFUSED.load(Relaxed)).and_then(|_| crate::apps::voice_chat()).unwrap_or(std::process::id());
    let pid = without();
    let mut client = AudioClient::new_application_loopback_client(pid, false).join()?;
    let fmt = WaveFormat::new(32, 32, SampleType::Float, SR as usize, 2, None);
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 400_000 };
    client.initialize_client(&fmt, Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let cap = client.get_audiocaptureclient()?;
    let mut bytes = vec![0u8; 4800 * 8];
    let mut mono: Vec<f32> = Vec::with_capacity(4800);
    client.start_stream()?;
    p.sh.status.store(ST_RUN, Relaxed);
    let mut looked = Instant::now();
    while !stop.load(Relaxed) {
        let _ = event.wait_for_event(200);
        while let Some(n) = cap.get_next_packet_size()?.filter(|n| *n > 0) {
            if bytes.len() < n as usize * 8 {
                bytes.resize(n as usize * 8, 0);
            }
            let (got, info) = cap.read_from_device(&mut bytes)?;
            if got == 0 {
                break;
            }
            let t = Instant::now();
            mono.clear();
            mono.extend(bytes[..got as usize * 8].chunks_exact(8).map(|f| if info.flags.silent { 0.0 } else { pick_channel(f, pick) }));
            p.run(&mut mono);
            let load = t.elapsed().as_secs_f32() / (got as f32 / SR);
            p.sh.cpu.set(p.sh.cpu.get() * 0.95 + load * 0.05);
        }
        // Discord wurde gestartet oder beendet: neu öffnen
        if looked.elapsed() > Duration::from_secs(2) {
            looked = Instant::now();
            if without() != pid {
                break;
            }
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

/// Hört mit, was auf einem Wiedergabegerät läuft, und verteilt es an die Echo-Unterdrückungen
fn loopback(dev: &str, stop: &AtomicBool, sh: &SinkShared, to: &Mutex<Vec<Producer<f32>>>, pause: &AtomicBool) -> Result<(), WasapiError> {
    let mut client = DeviceEnumerator::new()?.get_device(dev)?.get_iaudioclient()?;
    let fmt = WaveFormat::new(32, 32, SampleType::Float, SR as usize, 2, None);
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 400_000 };
    client.initialize_client(&fmt, Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let cap = client.get_audiocaptureclient()?;
    let mut bytes = vec![0u8; client.get_buffer_size()? as usize * 8];
    let mut mono: Vec<f32> = Vec::with_capacity(bytes.len() / 8);
    client.start_stream()?;
    sh.status.store(ST_RUN, Relaxed);
    while !stop.load(Relaxed) {
        let _ = event.wait_for_event(200);
        while let Some(n) = cap.get_next_packet_size()?.filter(|n| *n > 0) {
            if bytes.len() < n as usize * 8 {
                bytes.resize(n as usize * 8, 0);
            }
            let (got, info) = cap.read_from_device(&mut bytes)?;
            if got == 0 {
                break;
            }
            let g = if info.flags.silent || pause.load(Relaxed) { 0.0 } else { 0.5 };
            mono.clear();
            mono.extend(bytes[..got as usize * 8].chunks_exact(8).map(|f| if g == 0.0 { 0.0 } else { as_f32(f).sum::<f32>() * g }));
            sh.peak.raise(peak(&mono));
            let mut to = to.lock().unwrap();
            to.retain(|p| !p.is_abandoned());
            to.iter_mut().for_each(|p| push_ring(p, mono.iter().copied()));
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

fn playback(dev: &str, stop: &AtomicBool, m: &mut Mixer) -> Result<(), WasapiError> {
    let device = DeviceEnumerator::new()?.get_device(dev)?;
    let fmt = WaveFormat::new(32, 32, SampleType::Float, SR as usize, 2, None);
    let hide = m.sh.hide.load(Relaxed);
    // Ohne Gewähr von Windows: Klappt es versteckt nicht, dann eben sichtbar
    if hide && let Ok(h) = Hidden::open(&device, &fmt) {
        h.fill(|b| m.render(b))?;
        h.client().start_stream()?;
        REFUSED.store(false, Relaxed);
        m.sh.status.store(ST_RUN, Relaxed);
        while !stop.load(Relaxed) && m.sh.hide.load(Relaxed) {
            h.wait(200);
            h.fill(|b| m.render(b))?;
        }
        let _ = h.client().stop_stream();
        return Ok(());
    }
    let mut client = device.get_iaudioclient()?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    client.initialize_client(&fmt, Direction::Render, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;
    let mut buf: Vec<f32> = vec![];
    let mut bytes: Vec<u8> = vec![];
    let mut fill = |m: &mut Mixer| -> Result<(), WasapiError> {
        let n = client.get_available_space_in_frames()? as usize;
        if n > 0 {
            buf.clear();
            buf.resize(n * 2, 0.0);
            m.render(&mut buf);
            bytes.clear();
            bytes.extend(buf.iter().flat_map(|v| v.to_le_bytes()));
            render.write_to_device(&bytes, None)?;
        }
        Ok(())
    };
    fill(m)?;
    client.start_stream()?;
    if hide {
        REFUSED.store(true, Relaxed);
    }
    m.sh.status.store(ST_RUN, Relaxed);
    while !stop.load(Relaxed) && m.sh.hide.load(Relaxed) == hide {
        let _ = event.wait_for_event(200);
        fill(m)?;
    }
    let _ = client.stop_stream();
    Ok(())
}

// ---------------------------------------------------------------- Steuerung

struct Strip {
    _worker: Worker,
    tx: Sender<StripMsg>,
    key: (String, bool, ChannelPick),
    chain: Vec<FxSlot>,
    main: Option<String>,
    monitor: Option<String>,
}

struct Sink {
    _worker: Worker,
    tx: Sender<SinkMsg>,
    sh: Arc<SinkShared>,
}

pub struct Engine {
    strips: HashMap<u32, Strip>,
    sinks: HashMap<String, Sink>,
    pub shared: HashMap<u32, Arc<StripShared>>,
    garbage_tx: Sender<Garbage>,
    garbage_rx: Receiver<Garbage>,
    pub vst: Arc<VstHost>,
    safety_ms: f32,
    main_id: Option<String>,
    monitor_id: Option<String>,
    hold: HashMap<String, Instant>,
    /// Mithören für die Echo-Unterdrückung: Gerät und Thread, nur solange sie jemand braucht
    listen: Option<(String, Worker, Arc<SinkShared>)>,
    listeners: Arc<Mutex<Vec<Producer<f32>>>>,
    listen_pause: Arc<AtomicBool>,
}

/// Was die Oberfläche über einen Ausgang wissen will
#[derive(Clone, Default)]
pub struct SinkInfo {
    pub status: u8,
    pub error: String,
    pub peak: f32,
    pub underruns: u32,
    pub playing: Vec<(u32, f32)>,
}

impl SinkInfo {
    fn of(s: &SinkShared) -> Self {
        SinkInfo {
            status: s.status.load(Relaxed),
            error: s.error.lock().unwrap().clone(),
            peak: s.peak.take(),
            underruns: s.underruns.load(Relaxed),
            playing: s.playing.lock().unwrap().clone(),
        }
    }
}

impl Engine {
    pub fn new(vst: Arc<VstHost>) -> Self {
        let (garbage_tx, garbage_rx) = unbounded();
        Engine {
            strips: HashMap::new(),
            sinks: HashMap::new(),
            shared: HashMap::new(),
            garbage_tx,
            garbage_rx,
            vst,
            safety_ms: 10.0,
            main_id: None,
            monitor_id: None,
            hold: HashMap::new(),
            listen: None,
            listeners: Default::default(),
            listen_pause: Default::default(),
        }
    }

    pub fn shared(&mut self, id: u32) -> Arc<StripShared> {
        self.shared.entry(id).or_default().clone()
    }

    pub fn main_info(&self) -> Option<SinkInfo> {
        self.info(self.main_id.as_ref()?)
    }
    pub fn monitor_info(&self) -> Option<SinkInfo> {
        self.info(self.monitor_id.as_ref()?)
    }
    fn info(&self, id: &str) -> Option<SinkInfo> {
        Some(SinkInfo::of(&self.sinks.get(id)?.sh))
    }
    /// Was die Echo-Unterdrückung gerade von den Lautsprechern mithört
    pub fn echo_info(&self) -> Option<SinkInfo> {
        self.listen.as_ref().map(|l| SinkInfo::of(&l.2))
    }

    /// Bringt laufende Threads in Einklang mit der Konfiguration. Startet nur neu, was sich geändert hat.
    pub fn apply(&mut self, cfg: &Config, devs: &DevList) {
        self.main_id = devs.main_out(&cfg.main_out).map(|d| d.id.clone());
        self.monitor_id = devs.monitor_out(&cfg.monitor_out).map(|d| d.id.clone());
        let reconnect_all = (self.safety_ms - cfg.safety_ms).abs() > 0.01;
        self.safety_ms = cfg.safety_ms;

        // Gewünschte Verbindungen je Mikro
        struct Want<'a> {
            mic: &'a MicCfg,
            dev: String,
            main: Option<String>,
            monitor: Option<String>,
        }
        let mut wants = vec![];
        for mic in &cfg.mics {
            let sh = self.shared(mic.id);
            sh.muted.store(mic.muted || cfg.mute_all, Relaxed);
            sh.chain_on.store(mic.chain_on, Relaxed);
            sh.pc.store(mic.is_pc(), Relaxed);
            sh.monitor.store(mic.monitor, Relaxed);
            sh.monitor_gain.set(db_to_lin(mic.monitor_db));
            if !mic.enabled {
                sh.test.store(TEST_LIVE, Relaxed);
                continue;
            }
            let dev = if mic.is_pc() {
                // Leer = alle Lautsprecher
                mic.speaker.as_ref().map_or(Some(String::new()), |s| crate::devices::find(&devs.outputs, s).map(|d| d.id.clone()))
            } else {
                crate::devices::find(&devs.inputs, &mic.device).map(|d| d.id.clone())
            };
            let Some(dev) = dev else {
                sh.status.store(ST_WAIT, Relaxed);
                *sh.error.lock().unwrap() = "Gerät nicht angeschlossen".into();
                continue;
            };
            let main = match &mic.output {
                None => self.main_id.clone(),
                Some(r) => crate::devices::find(&devs.outputs, r).map(|d| d.id.clone()),
            };
            let listen = mic.monitor || sh.test.load(Relaxed) != TEST_LIVE;
            let monitor = if listen { self.monitor_id.clone() } else { None };
            wants.push(Want { mic, dev, main, monitor });
        }

        // Echo kommt aus den Lautsprechern, also vom Standardgerät und nicht unbedingt vom Abhörgerät
        let echo = wants.iter().any(|w| w.mic.chain_on && w.mic.chain.iter().any(|s| s.enabled && s.kind == FxKind::Echo));
        let speakers = devs.monitor_out(&None).filter(|_| echo).map(|d| d.id.clone());
        // Wer sich selbst abhört, dessen Stimme liefe sonst als vermeintliches Echo mit
        self.listen_pause.store(wants.iter().any(|w| w.monitor.is_some() && w.monitor == speakers), Relaxed);
        if self.listen.as_ref().map(|l| &l.0) != speakers.as_ref() {
            self.listen = None;
            if let Some(dev) = speakers.clone() {
                let (to, pause, d) = (self.listeners.clone(), self.listen_pause.clone(), dev.clone());
                let sh = Arc::new(SinkShared::default());
                let s2 = sh.clone();
                let w = Worker::spawn("echo", move |stop| {
                    rt_thread_setup();
                    keep_open(&stop, &s2.status, &s2.error, || loopback(&d, &stop, &s2, &to, &pause));
                });
                self.listen = Some((dev, w, sh));
            }
        }

        // Beim PC-Ton ohne Sprachchat, bei Mikros ohne die Filter von Windows
        let special = |m: &MicCfg| if m.is_pc() { m.skip_chat } else { !m.windows_fx };
        let pc = wants.iter().any(|w| w.mic.is_pc());

        // Nicht mehr gebrauchte Mikros stoppen
        let ids: HashSet<u32> = wants.iter().map(|w| w.mic.id).collect();
        let gone: Vec<u32> = self
            .strips
            .iter()
            .filter(|(id, s)| {
                !ids.contains(id)
                    || wants.iter().any(|w| w.mic.id == **id && (w.dev.as_str(), special(w.mic), w.mic.channel) != (s.key.0.as_str(), s.key.1, s.key.2))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some(s) = self.strips.remove(&id) {
                for sink in [&s.main, &s.monitor].into_iter().flatten() {
                    self.disconnect(sink, id);
                }
            }
        }
        self.shared.retain(|id, _| cfg.mics.iter().any(|m| m.id == *id));

        // Ausgänge öffnen und schließen
        let now = Instant::now();
        self.hold.retain(|_, t| *t > now);
        let mut need: HashSet<String> = self.hold.keys().cloned().collect();
        need.extend(wants.iter().flat_map(|w| [w.main.clone(), w.monitor.clone()]).flatten());
        // Offen halten: Windows liefert beim Mithören sonst nichts, solange kein Programm Ton abspielt
        need.extend(speakers);
        need.retain(|id| devs.outputs.iter().any(|d| d.id == *id));
        let dead: Vec<String> = self.sinks.keys().filter(|k| !need.contains(*k)).cloned().collect();
        for k in dead {
            self.sinks.remove(&k);
            for s in self.strips.values_mut() {
                // Verbindung vergessen, damit sie bei Bedarf neu entsteht
                if s.main.as_ref() == Some(&k) {
                    s.main = None;
                    let _ = s.tx.send(StripMsg::SetMain(None));
                }
                if s.monitor.as_ref() == Some(&k) {
                    s.monitor = None;
                    let _ = s.tx.send(StripMsg::SetMonitor(None));
                }
            }
        }
        // Was im virtuellen Mikrofon landet, hören Zuschauer schon über Discord, Sounds eingeschlossen.
        // Im Mitschnitt des PC-Tons käme es ein zweites Mal. Die Echo-Unterdrückung hört am Gerät mit, das geht weiter.
        let cable = |id: &str| devs.outputs.iter().any(|d| d.id == id && d.cable);
        let through_cable = self.main_id.as_deref().is_some_and(cable);
        // Auch der PC-Ton darf nichts davon wieder einfangen.
        let hide = |id: &str| pc || through_cable || cable(id);
        for k in need {
            let hide = hide(&k);
            if let Some(s) = self.sinks.get(&k) {
                s.sh.hide.store(hide, Relaxed);
            }
            self.sinks.entry(k.clone()).or_insert_with(|| {
                let (tx, rx) = unbounded();
                let sh = Arc::new(SinkShared { hide: hide.into(), ..Default::default() });
                let mut mixer = Mixer::new(sh.clone(), rx);
                let s2 = sh.clone();
                let _worker = Worker::spawn("ausgabe", move |stop| {
                    rt_thread_setup();
                    keep_open(&stop, &s2.status, &s2.error, || playback(&k, &stop, &mut mixer));
                });
                Sink { _worker, tx, sh }
            });
        }
        for (id, s) in &self.sinks {
            let mon = Some(id) == self.monitor_id.as_ref() && Some(id) != self.main_id.as_ref();
            s.sh.sounds_gain.set(db_to_lin(if mon { cfg.sounds_mon_db } else { cfg.sounds_out_db }));
            s.sh.duck.set(if mon { 1.0 } else { db_to_lin(cfg.duck_db) });
        }

        // Mikros starten und verbinden
        for w in wants {
            let id = w.mic.id;
            let sh = self.shared(id);
            if !self.strips.contains_key(&id) {
                let (tx, rx) = unbounded();
                let mut proc = Processor::new(sh.clone(), rx, self.garbage_tx.clone());
                let (dev, raw, ch, pc) = (w.dev.clone(), special(w.mic), w.mic.channel, w.mic.is_pc());
                let s2 = sh.clone();
                let _worker = Worker::spawn("mikro", move |stop| {
                    rt_thread_setup();
                    keep_open(&stop, &s2.status, &s2.error, || if pc { pc_sound(Some(dev.as_str()).filter(|d| !d.is_empty()), raw, ch, &stop, &mut proc) } else { capture(&dev, raw, ch, &stop, &mut proc) });
                });
                self.strips.insert(
                    id,
                    Strip {
                        _worker,
                        tx,
                        key: (w.dev, raw, ch),
                        chain: vec![],
                        main: None,
                        monitor: None,
                    },
                );
            }
            self.sync_chain(id, &w.mic.chain, &sh);
            self.connect(id, w.main, false, reconnect_all);
            self.connect(id, w.monitor, true, reconnect_all);
        }
        self.collect_garbage();
    }

    fn source_id(mic: u32, monitor: bool) -> u32 {
        mic * 2 + monitor as u32
    }

    fn disconnect(&self, sink: &str, mic: u32) {
        if let Some(s) = self.sinks.get(sink) {
            let _ = s.tx.send(SinkMsg::Remove(Self::source_id(mic, false)));
            let _ = s.tx.send(SinkMsg::Remove(Self::source_id(mic, true)));
        }
    }

    fn connect(&mut self, mic: u32, want: Option<String>, monitor: bool, force: bool) {
        let strip = self.strips.get_mut(&mic).unwrap();
        let cur = if monitor { &mut strip.monitor } else { &mut strip.main };
        if *cur == want && !force {
            return;
        }
        let sid = Self::source_id(mic, monitor);
        if let Some(s) = cur.as_ref().and_then(|c| self.sinks.get(c)) {
            let _ = s.tx.send(SinkMsg::Remove(sid));
        }
        let mut prod = None;
        *cur = None;
        if let Some((k, s)) = want.and_then(|k| self.sinks.get(&k).map(|s| (k, s))) {
            let (p, c) = RingBuffer::new(SR as usize / 2);
            let _ = s.tx.send(SinkMsg::Add(Source::new(sid, c, self.safety_ms)));
            prod = Some(p);
            *cur = Some(k);
        }
        let _ = strip.tx.send(if monitor { StripMsg::SetMonitor(prod) } else { StripMsg::SetMain(prod) });
    }

    fn sync_chain(&mut self, mic: u32, want: &[FxSlot], sh: &StripShared) {
        let strip = self.strips.get_mut(&mic).unwrap();
        let path = |s: &FxSlot| s.vst.as_ref().map(|v| v.path.clone());
        let same = strip.chain.len() == want.len()
            && strip.chain.iter().zip(want).all(|(a, b)| a.id == b.id && a.kind == b.kind && path(a) == path(b));
        if same {
            for (old, new) in strip.chain.iter_mut().zip(want) {
                // Der Plugin-Zustand kommt vom Plugin selbst und muss nicht zurückgeschickt werden
                if (old.enabled, &old.p, &old.bands) != (new.enabled, &new.p, &new.bands) {
                    let mut msg = new.clone();
                    msg.vst = None;
                    let _ = strip.tx.send(StripMsg::Params(msg));
                    *old = new.clone();
                }
            }
            return;
        }
        let mut meters = sh.meters.lock().unwrap();
        let live = want
            .iter()
            .map(|s| {
                let known = strip.chain.iter().any(|o| o.id == s.id && o.kind == s.kind && path(o) == path(s));
                let fx = if known {
                    None
                } else if s.kind == FxKind::Vst {
                    self.vst.load(s)
                } else if s.kind == FxKind::Echo {
                    let (p, c) = RingBuffer::new(SR as usize / 2);
                    self.listeners.lock().unwrap().push(p);
                    Some(Box::new(crate::echo::Echo::new(c)) as Box<dyn Fx>)
                } else {
                    dsp::build(s)
                };
                LiveSlot { id: s.id, enabled: s.enabled, meter: meters.entry(s.id).or_default().clone(), fx }
            })
            .collect();
        meters.retain(|id, _| want.iter().any(|s| s.id == *id));
        let _ = strip.tx.send(StripMsg::Chain(live));
        // Auch Parameter bekannter Effekte nachziehen, falls sich beides zugleich geändert hat
        for s in want {
            let mut m = s.clone();
            m.vst = None;
            let _ = strip.tx.send(StripMsg::Params(m));
        }
        strip.chain = want.to_vec();
    }

    /// Spielt einen Sound auf Hauptausgang und Abhöre.
    /// Gibt true zurück, wenn dafür erst ein Ausgang geöffnet werden muss (dann `apply` und erneut rufen).
    pub fn play(&mut self, id: u32, clip: &Arc<Clip>, cut: Cut, gain: f32, looped: bool, only_monitor: bool) -> bool {
        let mut targets = vec![];
        if !only_monitor {
            targets.extend(self.main_id.clone().map(|k| (k, false)));
        }
        if let Some(k) = self.monitor_id.clone().filter(|k| only_monitor || Some(k) != self.main_id.as_ref()) {
            targets.push((k, true));
        }
        let secs = if looped { 3600.0 * 12.0 } else { clip.frames() as f32 / SR + 5.0 };
        let until = Instant::now() + Duration::from_secs_f32(secs);
        let mut missing = false;
        for (k, _) in &targets {
            let h = self.hold.entry(k.clone()).or_insert(until);
            *h = (*h).max(until);
            missing |= !self.sinks.contains_key(k);
        }
        if missing {
            return true;
        }
        for (k, monitor) in targets {
            let _ = self.sinks[&k].tx.send(SinkMsg::Play { id, clip: clip.clone(), cut, gain, looped, monitor });
        }
        false
    }

    pub fn stop_sound(&mut self, id: Option<u32>) {
        for s in self.sinks.values() {
            let _ = s.tx.send(id.map_or(SinkMsg::StopAll, SinkMsg::Stop));
        }
        if id.is_none() {
            let soon = Instant::now() + Duration::from_secs(5);
            self.hold.values_mut().for_each(|t| *t = (*t).min(soon));
        }
    }

    /// true, wenn ein nur für Sounds geöffneter Ausgang wieder geschlossen werden kann
    pub fn hold_expired(&self) -> bool {
        let now = Instant::now();
        self.hold.values().any(|t| *t <= now)
    }

    pub fn collect_garbage(&self) {
        while self.garbage_rx.try_recv().is_ok() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::tests::{rms_db, sine};

    #[test]
    fn drift_is_compensated() {
        // Aufnahmeuhr läuft 300 ppm schneller bzw. langsamer als die Wiedergabe
        for ppm in [300.0, -300.0] {
            let (mut p, c) = RingBuffer::new(24_000);
            let mut s = Source::new(1, c, 10.0);
            let mut produced = 0.0f64;
            let mut n = 0u64;
            let mut late = vec![];
            for block in 0..60 * 100 {
                produced += 480.0 * (1.0 + ppm * 1e-6);
                while (n as f64) < produced {
                    let ph = n as f64 / SR as f64 * 440.0;
                    let _ = p.push((ph.fract() * std::f64::consts::TAU).sin() as f32 * 0.5);
                    n += 1;
                }
                let mut out = [0.0; 480];
                s.mix_into(&mut out, 1.0);
                if block > 5900 {
                    late.extend(out);
                }
            }
            assert_eq!(s.underruns, 0, "{ppm} ppm");
            assert!((s.avg - s.target).abs() < 200.0, "{ppm} ppm: Füllstand {}", s.avg);
            assert!((rms_db(&late) - rms_db(&sine(440.0, 0.5, 48_000))).abs() < 0.1);
            // Keine Sprünge im Signal
            let step = late.windows(2).fold(0f32, |a, w| a.max((w[1] - w[0]).abs()));
            assert!(step < 0.5 * std::f32::consts::TAU * 440.0 / SR * 1.05, "{step}");
        }
    }

    fn processor() -> (Processor, Sender<StripMsg>, Consumer<f32>, Consumer<f32>, Arc<StripShared>) {
        let sh = Arc::new(StripShared::default());
        sh.chain_on.store(true, Relaxed);
        sh.monitor_gain.set(1.0);
        let (tx, rx) = unbounded();
        let (g, _) = unbounded();
        let mut p = Processor::new(sh.clone(), rx, g);
        let (mp, mc) = RingBuffer::new(200_000);
        let (np, nc) = RingBuffer::new(200_000);
        p.main = Some(mp);
        p.monitor = Some(np);
        (p, tx, mc, nc, sh)
    }
    fn drain(c: &mut Consumer<f32>) -> Vec<f32> {
        std::iter::from_fn(|| c.pop().ok()).collect()
    }
    fn feed(p: &mut Processor, x: &[f32]) {
        for c in x.chunks(480) {
            p.run(&mut c.to_vec());
        }
    }

    #[test]
    fn mute_and_monitor_routing() {
        let (mut p, _tx, mut main, mut mon, sh) = processor();
        let x = sine(300.0, 0.5, 48_000);
        feed(&mut p, &x);
        assert!((rms_db(&drain(&mut main)[24_000..]) - rms_db(&x)).abs() < 0.1);
        assert!(rms_db(&drain(&mut mon)) < -100.0);
        assert_eq!(sh.muted_peak.take(), 0.0);
        // Stumm: nichts zum Ausgang, aber die Abhöre läuft weiter
        sh.muted.store(true, Relaxed);
        sh.monitor.store(true, Relaxed);
        feed(&mut p, &x);
        assert_eq!(rms_db(&drain(&mut main)[24_000..]), -120.0);
        assert!((rms_db(&drain(&mut mon)) - rms_db(&x)).abs() < 0.1);
        assert!((sh.muted_peak.take() - 0.5).abs() < 0.01, "für die Warnung beim Reden");
    }

    #[test]
    fn test_recording_loops_only_to_monitor() {
        let (mut p, _tx, mut main, mut mon, sh) = processor();
        sh.test.store(TEST_REC, Relaxed);
        let x = sine(300.0, 0.5, 48_000);
        feed(&mut p, &x);
        assert!((sh.test_len.get() - 1.0).abs() < 0.01);
        drain(&mut main);
        drain(&mut mon);
        sh.test.store(TEST_PLAY, Relaxed);
        feed(&mut p, &vec![0.0; 96_000]);
        assert!(rms_db(&drain(&mut main)[24_000..]) < -100.0, "Test darf nicht nach außen dringen");
        assert!((rms_db(&drain(&mut mon)) - rms_db(&x)).abs() < 0.2);
    }

    #[test]
    fn setup_grabs_raw_signal_silently_and_plays_injected_takes() {
        let (mut p, _tx, mut main, mut mon, sh) = processor();
        *sh.grab.lock().unwrap() = Vec::with_capacity(24_000);
        sh.test.store(TEST_GRAB, Relaxed);
        let x = sine(300.0, 0.5, 48_000);
        feed(&mut p, &x);
        assert_eq!(*sh.grab.lock().unwrap(), x[..24_000], "Rohsignal, und nur so viel wie reserviert");
        assert_eq!(rms_db(&drain(&mut main)), -120.0, "Aufnahmen dürfen nicht nach außen dringen");
        assert!(rms_db(&drain(&mut mon)) < -100.0);
        sh.test.store(TEST_LIVE, Relaxed);
        feed(&mut p, &[0.0; 480]);
        *sh.inject.lock().unwrap() = Some(vec![0.25; 4800]);
        sh.test.store(TEST_PLAY, Relaxed);
        feed(&mut p, &[0.0; 9600]);
        assert_eq!(drain(&mut mon)[5000], 0.25);
        assert!(drain(&mut main).iter().all(|v| *v == 0.0), "Kein Sample der Aufnahme nach außen");
    }

    #[test]
    fn no_tail_of_a_take_leaks_after_playback() {
        let (mut p, tx, mut main, mut mon, sh) = processor();
        // Ein Effekt mit Verzögerung hält beim Umschalten noch Reste der Aufnahme
        let s = FxSlot::with(FxKind::Denoise, &[0.0, 0.0]);
        tx.send(StripMsg::Chain(vec![LiveSlot { id: s.id, enabled: true, meter: Default::default(), fx: dsp::build(&s) }])).unwrap();
        *sh.inject.lock().unwrap() = Some(sine(300.0, 0.5, 48_000));
        sh.test.store(TEST_PLAY, Relaxed);
        feed(&mut p, &[0.0; 48_000]);
        assert!(sh.latency.load(Relaxed) > 0 && peak(&drain(&mut mon)) > 0.2, "Die Aufnahme läuft, mit Verzögerung");
        sh.test.store(TEST_LIVE, Relaxed);
        feed(&mut p, &[0.0; 24_000]);
        assert!(peak(&drain(&mut main)) < 1e-3);
        // Danach ist der Ausgang wieder offen
        feed(&mut p, &[0.0; 480]);
        assert!(p.mute_gain > 0.99);
    }

    #[test]
    fn chain_rebuild_keeps_instances_and_recovers_from_nan() {
        let (mut p, tx, mut main, _mon, _sh) = processor();
        let slot = |id, db| {
            let mut s = FxSlot::new(FxKind::Gain);
            s.id = id;
            s.p[0] = db;
            s
        };
        let live = |s: &FxSlot, new: bool| LiveSlot {
            id: s.id,
            enabled: true,
            meter: Default::default(),
            fx: if new { dsp::build(s) } else { None },
        };
        let (a, b) = (slot(1, 6.0), slot(2, -12.0));
        tx.send(StripMsg::Chain(vec![live(&a, true)])).unwrap();
        feed(&mut p, &[0.1; 9600]);
        assert!((drain(&mut main)[9599] - 0.1 * db_to_lin(6.0)).abs() < 1e-3);
        // Zweiten Effekt davor einfügen, der erste behält seine Instanz
        tx.send(StripMsg::Chain(vec![live(&b, true), live(&a, false)])).unwrap();
        feed(&mut p, &[0.1; 9600]);
        assert!((drain(&mut main)[9599] - 0.1 * db_to_lin(-6.0)).abs() < 1e-3);
        feed(&mut p, &[f32::NAN; 480]);
        assert!(drain(&mut main).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn mixer_plays_ducks_and_stops() {
        let sh = Arc::new(SinkShared::default());
        sh.sounds_gain.set(1.0);
        sh.duck.set(1.0);
        let (tx, rx) = unbounded();
        let mut m = Mixer::new(sh.clone(), rx);
        let clip = Arc::new(Clip::from_f32(&vec![0.25; 9600 * 2]));
        tx.send(SinkMsg::Play { id: 5, clip: clip.clone(), cut: Cut::whole(&clip), gain: 1.0, looped: false, monitor: false }).unwrap();
        let mut out = vec![0.0; 960];
        m.render(&mut out);
        assert!((out[100] - 0.25).abs() < 1e-3);
        assert_eq!(sh.playing.lock().unwrap()[0].0, 5);
        for _ in 0..25 {
            m.render(&mut out);
        }
        assert!(sh.playing.lock().unwrap().is_empty() && out[0] == 0.0);
        tx.send(SinkMsg::Play { id: 5, cut: Cut { from: 4800, to: 5200, fade_in: 0, fade_out: 0 }, clip, gain: 1.0, looped: true, monitor: false }).unwrap();
        for _ in 0..50 {
            m.render(&mut out);
        }
        assert!(out[0] > 0.2, "Schleife läuft weiter");
        tx.send(SinkMsg::StopAll).unwrap();
        m.render(&mut out);
        m.render(&mut out);
        assert_eq!(out[100], 0.0);
        assert!(soft_clip(5.0) <= 1.0 && soft_clip(0.5) == 0.5);
    }
}
