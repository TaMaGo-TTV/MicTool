//! Effekte. Intern läuft alles mono, 48 kHz, f32.

use crate::model::{Band, BandKind, FxKind, FxSlot, TONES};
use nnnoiseless::DenoiseState;
use std::collections::VecDeque;
use std::f64::consts::PI;

pub const SR: f32 = 48_000.0;

pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}
pub fn lin_to_db(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}
/// Einpol-Koeffizient für eine Zeitkonstante in ms
pub fn coef(ms: f32) -> f32 {
    1.0 - (-1.0 / (SR * 0.001 * ms.max(0.01))).exp()
}

/// Ein Effekt in der Kette. `process` liefert den Anzeigewert (Pegeländerung in dB).
pub trait Fx: Send {
    fn set(&mut self, slot: &FxSlot);
    fn process(&mut self, buf: &mut [f32]) -> f32;
    fn latency(&self) -> usize {
        0
    }
}

/// Erzeugt einen Effekt. VST-Plugins baut `vst.rs`, weil sie einen eigenen Thread brauchen.
pub fn build(slot: &FxSlot) -> Option<Box<dyn Fx>> {
    let mut fx: Box<dyn Fx> = match slot.kind {
        FxKind::LowCut => Box::new(LowCut::default()),
        FxKind::Hum => Box::new(Hum::default()),
        FxKind::Denoise => Box::new(Denoise::new()),
        FxKind::Gate => Box::new(Gate::default()),
        FxKind::Expander => Box::new(Dynamics::new(DynMode::Expand)),
        FxKind::Compressor => Box::new(Dynamics::new(DynMode::Compress)),
        FxKind::UpwardCompressor => Box::new(Dynamics::new(DynMode::Upward)),
        FxKind::Eq3 => Box::new(Eq3::default()),
        FxKind::ParamEq => Box::new(ParamEq::default()),
        FxKind::Tone => Box::new(ToneFx::default()),
        FxKind::DeEsser => Box::new(DeEsser::default()),
        FxKind::AutoGain => Box::new(AutoGain::default()),
        FxKind::Saturation => Box::new(Saturation::default()),
        FxKind::Gain => Box::new(Gain { cur: 1.0, target: 1.0 }),
        FxKind::Invert => Box::new(Invert),
        FxKind::Limiter => Box::new(Limiter::new()),
        FxKind::Thump => Box::new(Thump::default()),
        FxKind::Deep => Box::new(crate::deep::Deep::new()?),
        FxKind::GraphicEq => Box::new(GraphicEq::default()),
        FxKind::Tilt => Box::new(Tilt::default()),
        FxKind::DynEq => Box::new(DynEq::default()),
        // Echo baut die Engine, weil es mithören muss, was aus den Lautsprechern kommt
        FxKind::Vst | FxKind::Echo => return None,
    };
    fx.set(slot);
    Some(fx)
}

// ---------------------------------------------------------------- Biquad

#[derive(Clone, Copy)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Default for Biquad {
    fn default() -> Self {
        Biquad { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }
}

impl Biquad {
    /// Formeln aus dem "Audio EQ Cookbook" von Robert Bristow-Johnson
    pub fn design(kind: BandKind, freq: f32, gain_db: f32, q: f32) -> Self {
        let w = 2.0 * PI * (freq as f64).clamp(5.0, 23_000.0) / SR as f64;
        let (sn, cs) = w.sin_cos();
        let al = sn / (2.0 * (q as f64).max(0.05));
        let a = 10f64.powf(gain_db as f64 / 40.0);
        let sq = 2.0 * a.sqrt() * al;
        let (b0, b1, b2, a0, a1, a2) = match kind {
            BandKind::Peak => (1.0 + al * a, -2.0 * cs, 1.0 - al * a, 1.0 + al / a, -2.0 * cs, 1.0 - al / a),
            BandKind::LowShelf => (
                a * ((a + 1.0) - (a - 1.0) * cs + sq),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cs),
                a * ((a + 1.0) - (a - 1.0) * cs - sq),
                (a + 1.0) + (a - 1.0) * cs + sq,
                -2.0 * ((a - 1.0) + (a + 1.0) * cs),
                (a + 1.0) + (a - 1.0) * cs - sq,
            ),
            BandKind::HighShelf => (
                a * ((a + 1.0) + (a - 1.0) * cs + sq),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cs),
                a * ((a + 1.0) + (a - 1.0) * cs - sq),
                (a + 1.0) - (a - 1.0) * cs + sq,
                2.0 * ((a - 1.0) - (a + 1.0) * cs),
                (a + 1.0) - (a - 1.0) * cs - sq,
            ),
            BandKind::HighPass => {
                ((1.0 + cs) / 2.0, -(1.0 + cs), (1.0 + cs) / 2.0, 1.0 + al, -2.0 * cs, 1.0 - al)
            }
            BandKind::LowPass => ((1.0 - cs) / 2.0, 1.0 - cs, (1.0 - cs) / 2.0, 1.0 + al, -2.0 * cs, 1.0 - al),
            BandKind::Notch => (1.0, -2.0 * cs, 1.0, 1.0 + al, -2.0 * cs, 1.0 - al),
            BandKind::BandPass => (al, 0.0, -al, 1.0 + al, -2.0 * cs, 1.0 - al),
        };
        Biquad { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0 }
    }

    pub fn from_band(b: &Band) -> Self {
        Self::design(b.kind, b.freq, b.gain, b.q)
    }

    /// Neue Koeffizienten übernehmen, Zustand behalten (kein Knacksen beim Ziehen)
    pub fn retune(&mut self, n: Biquad) {
        let (z1, z2) = (self.z1, self.z2);
        *self = Biquad { z1, z2, ..n };
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let x = x as f64;
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y as f32
    }

    /// Betrag des Frequenzgangs in dB, für die Kurve in der Oberfläche
    pub fn mag_db(&self, freq: f32) -> f32 {
        let w = 2.0 * PI * freq as f64 / SR as f64;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let num = (self.b0 + self.b1 * c1 + self.b2 * c2).powi(2) + (self.b1 * s1 + self.b2 * s2).powi(2);
        let den = (1.0 + self.a1 * c1 + self.a2 * c2).powi(2) + (self.a1 * s1 + self.a2 * s2).powi(2);
        (10.0 * (num / den).max(1e-12).log10()) as f32
    }
}

/// Zwei Biquads hintereinander
#[inline]
pub fn tick2(f: &mut [Biquad; 2], x: f32) -> f32 {
    let y = f[0].tick(x);
    f[1].tick(y)
}

// ---------------------------------------------------------------- Einfache Effekte

struct Gain {
    cur: f32,
    target: f32,
}
impl Fx for Gain {
    fn set(&mut self, s: &FxSlot) {
        self.target = db_to_lin(s.p[0]);
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            self.cur += (self.target - self.cur) * 0.002;
            *x *= self.cur;
        }
        lin_to_db(self.cur)
    }
}

struct Invert;
impl Fx for Invert {
    fn set(&mut self, _: &FxSlot) {}
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        buf.iter_mut().for_each(|x| *x = -*x);
        0.0
    }
}

#[derive(Default)]
struct LowCut {
    f: [Biquad; 2],
}
impl Fx for LowCut {
    fn set(&mut self, s: &FxSlot) {
        // Butterworth 4. Ordnung = 24 dB/Oktave
        self.f[0].retune(Biquad::design(BandKind::HighPass, s.p[0], 0.0, 0.5412));
        self.f[1].retune(Biquad::design(BandKind::HighPass, s.p[0], 0.0, 1.3066));
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            *x = tick2(&mut self.f, *x);
        }
        0.0
    }
}

#[derive(Default)]
struct Hum {
    f: [Biquad; 10],
    n: usize,
}
impl Fx for Hum {
    fn set(&mut self, s: &FxSlot) {
        self.n = (s.p[1].round() as usize).clamp(1, 10);
        for (i, f) in self.f.iter_mut().enumerate() {
            f.retune(Biquad::design(BandKind::Notch, s.p[0] * (i + 1) as f32, 0.0, s.p[2]));
        }
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            for f in &mut self.f[..self.n] {
                *x = f.tick(*x);
            }
        }
        0.0
    }
}

#[derive(Default)]
struct Eq3 {
    f: [Biquad; 3],
}
impl Fx for Eq3 {
    fn set(&mut self, s: &FxSlot) {
        self.f[0].retune(Biquad::design(BandKind::LowShelf, 250.0, s.p[0], 0.7));
        self.f[1].retune(Biquad::design(BandKind::Peak, 1200.0, s.p[1], 0.55));
        self.f[2].retune(Biquad::design(BandKind::HighShelf, 5000.0, s.p[2], 0.7));
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            for f in &mut self.f {
                *x = f.tick(*x);
            }
        }
        0.0
    }
}

#[derive(Default)]
struct ParamEq {
    f: [Biquad; crate::model::MAX_BANDS],
    on: [bool; crate::model::MAX_BANDS],
}
impl Fx for ParamEq {
    fn set(&mut self, s: &FxSlot) {
        for i in 0..self.f.len() {
            self.on[i] = s.bands.get(i).is_some_and(|b| b.on);
            if let Some(b) = s.bands.get(i) {
                self.f[i].retune(Biquad::from_band(b));
            }
        }
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for (f, _) in self.f.iter_mut().zip(&self.on).filter(|(_, on)| **on) {
            for x in buf.iter_mut() {
                *x = f.tick(*x);
            }
        }
        0.0
    }
}

#[derive(Default)]
struct GraphicEq {
    f: [Biquad; 10],
}
/// Mittenfrequenz des k-ten Bands im 10-Band-EQ, je eine Oktave auseinander
pub fn graphic_hz(k: usize) -> f32 {
    31.25 * (1 << k) as f32
}
impl Fx for GraphicEq {
    fn set(&mut self, s: &FxSlot) {
        for (k, f) in self.f.iter_mut().enumerate() {
            f.retune(Biquad::design(BandKind::Peak, graphic_hz(k), s.p[k], 1.2));
        }
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            *x = self.f.iter_mut().fold(*x, |x, f| f.tick(x));
        }
        0.0
    }
}

#[derive(Default)]
struct Tilt {
    f: [Biquad; 2],
}
impl Fx for Tilt {
    fn set(&mut self, s: &FxSlot) {
        self.f[0].retune(Biquad::design(BandKind::LowShelf, s.p[1], -s.p[0] * 0.5, 0.4));
        self.f[1].retune(Biquad::design(BandKind::HighShelf, s.p[1], s.p[0] * 0.5, 0.4));
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            *x = tick2(&mut self.f, *x);
        }
        0.0
    }
}

/// Glocke, deren Höhe vom Pegel im eigenen Bereich abhängt
#[derive(Default)]
struct DynEq {
    bp: Biquad,
    thr: f32,
    max: f32,
    att: f32,
    rel: f32,
    env: f32,
    gr: f32,
}
impl Fx for DynEq {
    fn set(&mut self, s: &FxSlot) {
        self.bp.retune(Biquad::design(BandKind::BandPass, s.p[0], 0.0, s.p[1]));
        self.thr = s.p[2];
        self.max = s.p[3];
        self.att = coef(s.p[4]);
        self.rel = coef(s.p[5]);
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        let fall = coef(20.0);
        for x in buf {
            let b = self.bp.tick(*x);
            let a = b.abs();
            self.env = if a > self.env { a } else { self.env + (a - self.env) * fall };
            // 10 dB über der Schwelle wirkt die volle Änderung
            let t = self.max * ((lin_to_db(self.env) - self.thr) * 0.1).clamp(0.0, 1.0);
            self.gr += (t - self.gr) * if t.abs() > self.gr.abs() { self.att } else { self.rel };
            *x += b * (db_to_lin(self.gr) - 1.0);
        }
        self.gr
    }
}

/// Bänder eines Klangprofils bei gegebener Stärke, dazu der Ausgleich in dB, damit Sprache gleich laut bleibt
pub fn tone_curve(s: &FxSlot) -> ([Band; 4], f32) {
    let mut b = TONES[(s.p[0].round() as usize).min(TONES.len() - 1)].bands;
    b.iter_mut().for_each(|b| b.gain *= s.p[1] * 0.01);
    let f = b.map(|b| Biquad::from_band(&b));
    let (mut was, mut now) = (0.0, 0.0);
    for (hz, db) in crate::setup::THIRDS {
        // Höhen wirken lauter, als ihr Pegel vermuten lässt
        let l = db + if hz > 1800.0 { 4.0 } else { 0.0 };
        was += 10f32.powf(l * 0.1);
        now += 10f32.powf((l + f.iter().map(|f| f.mag_db(hz)).sum::<f32>()) * 0.1);
    }
    (b, 10.0 * (was / now).log10())
}

#[derive(Default)]
struct ToneFx {
    f: [Biquad; 4],
    cur: Option<f32>,
    target: f32,
}
impl Fx for ToneFx {
    fn set(&mut self, s: &FxSlot) {
        let (b, comp) = tone_curve(s);
        self.f.iter_mut().zip(&b).for_each(|(f, b)| f.retune(Biquad::from_band(b)));
        self.target = db_to_lin(comp + s.p[2]);
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        let mut g = self.cur.unwrap_or(self.target);
        for x in buf {
            g += (self.target - g) * 0.002;
            *x = self.f.iter_mut().fold(*x, |x, f| f.tick(x)) * g;
        }
        self.cur = Some(g);
        0.0
    }
}

#[derive(Default)]
struct Saturation {
    drive: f32,
    mix: f32,
}
impl Fx for Saturation {
    fn set(&mut self, s: &FxSlot) {
        self.drive = db_to_lin(s.p[0]);
        self.mix = s.p[1] * 0.01;
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        // Pegelausgleich: ein Signal um -18 dBFS bleibt etwa gleich laut
        let r = 0.125;
        let comp = r / (r * self.drive).tanh();
        for x in buf {
            let wet = (*x * self.drive).tanh() * comp;
            *x += (wet - *x) * self.mix;
        }
        0.0
    }
}

// ---------------------------------------------------------------- Dynamik

#[derive(Default)]
struct Gate {
    open: f32,
    close: f32,
    att: f32,
    rel: f32,
    hold: usize,
    floor: f32,
    env: f32,
    gain: f32,
    is_open: bool,
    held: usize,
}
impl Fx for Gate {
    fn set(&mut self, s: &FxSlot) {
        self.open = db_to_lin(s.p[0]);
        self.close = db_to_lin(s.p[1].min(s.p[0]));
        self.att = coef(s.p[2] / 3.0);
        self.hold = (s.p[3] * 0.001 * SR) as usize;
        self.rel = coef(s.p[4] / 3.0);
        self.floor = if s.p[5] <= -79.5 { 0.0 } else { db_to_lin(s.p[5]) };
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        let fall = coef(20.0);
        for x in buf {
            let a = x.abs();
            self.env = if a > self.env { a } else { self.env + (a - self.env) * fall };
            if self.env > self.open {
                self.is_open = true;
                self.held = 0;
            } else if self.env < self.close && self.is_open {
                self.held += 1;
                if self.held > self.hold {
                    self.is_open = false;
                }
            } else {
                self.held = 0;
            }
            let (t, c) = if self.is_open { (1.0, self.att) } else { (self.floor, self.rel) };
            self.gain += (t - self.gain) * c;
            *x *= self.gain;
        }
        lin_to_db(self.gain).max(-60.0)
    }
}

#[derive(PartialEq)]
enum DynMode {
    Compress,
    Expand,
    Upward,
}

/// Kompressor, Expander und Upward Compressor teilen sich Pegelmessung und Glättung.
struct Dynamics {
    mode: DynMode,
    ratio: f32,
    thr: f32,
    att: f32,
    rel: f32,
    x1: f32,
    x2: f32,
    env: f32,
    gr: f32,
}
impl Dynamics {
    fn new(mode: DynMode) -> Self {
        Dynamics { mode, ratio: 1.0, thr: 0.0, att: 1.0, rel: 1.0, x1: 0.0, x2: 0.0, env: 0.0, gr: 0.0 }
    }
    fn curve(&self, lvl: f32) -> f32 {
        let over = lvl - self.thr;
        match self.mode {
            DynMode::Compress => {
                let knee = self.x1;
                let slope = 1.0 / self.ratio - 1.0;
                if over <= -knee * 0.5 {
                    0.0
                } else if over < knee * 0.5 {
                    slope * (over + knee * 0.5).powi(2) / (2.0 * knee)
                } else {
                    slope * over
                }
            }
            DynMode::Expand => {
                if over >= 0.0 { 0.0 } else { (over * (self.ratio - 1.0)).max(self.x1) }
            }
            DynMode::Upward => {
                if over >= 0.0 {
                    return 0.0;
                }
                let boost = (-over * (1.0 - 1.0 / self.ratio)).min(self.x1);
                // Unterhalb der Rauschgrenze die Anhebung über 12 dB ausblenden
                boost * ((lvl - self.x2) / 12.0 + 1.0).clamp(0.0, 1.0)
            }
        }
    }
}
impl Fx for Dynamics {
    fn set(&mut self, s: &FxSlot) {
        self.ratio = s.p[0].max(1.0);
        self.thr = s.p[1];
        self.att = coef(s.p[2]);
        self.rel = coef(s.p[3]);
        self.x1 = s.p[4];
        self.x2 = s.p.get(5).copied().unwrap_or(0.0);
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        let fall = coef(10.0);
        let makeup = if self.mode == DynMode::Compress { self.x2 } else { 0.0 };
        for x in buf {
            let a = x.abs();
            self.env = if a > self.env { a } else { self.env + (a - self.env) * fall };
            let t = self.curve(lin_to_db(self.env));
            // Kompressor: "Anstieg" = stärker absenken. Expander/Upward: "Anstieg" = auf lautes Signal reagieren.
            let rising = match self.mode {
                DynMode::Compress | DynMode::Upward => t < self.gr,
                DynMode::Expand => t > self.gr,
            };
            self.gr += (t - self.gr) * if rising { self.att } else { self.rel };
            *x *= db_to_lin(self.gr + makeup);
        }
        self.gr
    }
}

#[derive(Default)]
struct DeEsser {
    lp: [Biquad; 2],
    hp: [Biquad; 2],
    thr: f32,
    max: f32,
    env: f32,
    gr: f32,
}
impl Fx for DeEsser {
    fn set(&mut self, s: &FxSlot) {
        // Linkwitz-Riley-Weiche: beide Bänder sind in Phase und addieren sich wieder zu 0 dB
        for i in 0..2 {
            self.lp[i].retune(Biquad::design(BandKind::LowPass, s.p[0], 0.0, 0.7071));
            self.hp[i].retune(Biquad::design(BandKind::HighPass, s.p[0], 0.0, 0.7071));
        }
        self.thr = s.p[1];
        self.max = s.p[2];
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        let (up, down) = (coef(1.0), coef(40.0));
        for x in buf {
            let h = tick2(&mut self.hp, *x);
            let a = h.abs();
            self.env += (a - self.env) * if a > self.env { up } else { down };
            let t = (-(lin_to_db(self.env) - self.thr) * 0.75).clamp(self.max, 0.0);
            self.gr += (t - self.gr) * 0.02;
            *x = tick2(&mut self.lp, *x) + h * db_to_lin(self.gr);
        }
        self.gr
    }
}

const THUMP_AHEAD: usize = 240; // 5 ms

/// Tischstöße: Ein Schlag steckt fast nur in den Tiefen, bei Sprache kommen die Mitten mit.
/// Die Tiefen dürfen deshalb nie weit über den Mitten liegen, was darüber hinausgeht, wird abgesenkt.
struct Thump {
    lp: [Biquad; 2],
    hp: [Biquad; 2],
    mid: [Biquad; 2],
    delay: [(f32, f32); THUMP_AHEAD],
    pos: usize,
    low_env: f32,
    mid_env: f32,
    gr: f32,
    over: f32,
    max: f32,
}
impl Default for Thump {
    fn default() -> Self {
        let f = [Biquad::default(); 2];
        Thump { lp: f, hp: f, mid: f, delay: [(0.0, 0.0); THUMP_AHEAD], pos: 0, low_env: 0.0, mid_env: 0.0, gr: 0.0, over: 9.0, max: -30.0 }
    }
}
impl Fx for Thump {
    fn set(&mut self, s: &FxSlot) {
        for i in 0..2 {
            self.lp[i].retune(Biquad::design(BandKind::LowPass, s.p[2], 0.0, 0.7071));
            self.hp[i].retune(Biquad::design(BandKind::HighPass, s.p[2], 0.0, 0.7071));
            self.mid[i].retune(Biquad::design(BandKind::HighPass, s.p[2] * 1.5, 0.0, 0.7071));
        }
        self.over = 18.0 - 0.18 * s.p[0];
        self.max = s.p[1];
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        // Die Mitten klingen langsam aus: So schützt jeder Vokal die bassigen Laute um ihn herum (m, b, d).
        // Werte mit examples/stoss.rs an hohen und tiefen Stimmen ausgemessen
        let (low_fall, mid_fall, down, up) = (coef(25.0), coef(300.0), coef(1.2), coef(50.0));
        let mut most = 0f32;
        for x in buf {
            let (l, h) = (tick2(&mut self.lp, *x), tick2(&mut self.hp, *x));
            let m = tick2(&mut self.mid, *x).abs();
            self.low_env = l.abs().max(self.low_env * (1.0 - low_fall));
            self.mid_env = m.max(self.mid_env * (1.0 - mid_fall));
            // Unter -52 dB stört nichts, dort soll auch nichts pumpen
            let t = (lin_to_db(self.mid_env).max(-52.0) + self.over - lin_to_db(self.low_env)).clamp(self.max, 0.0);
            self.gr += (t - self.gr) * if t < self.gr { down } else { up };
            most = most.min(self.gr);
            let (l, h) = std::mem::replace(&mut self.delay[self.pos], (l, h));
            self.pos = (self.pos + 1) % THUMP_AHEAD;
            *x = l * db_to_lin(self.gr) + h;
        }
        most
    }
    fn latency(&self) -> usize {
        THUMP_AHEAD
    }
}

#[derive(Default)]
struct AutoGain {
    target: f32,
    max: f32,
    speed: f32,
    floor: f32,
    pow: f32,
    gain_db: f32,
}
impl Fx for AutoGain {
    fn set(&mut self, s: &FxSlot) {
        self.target = s.p[0];
        self.max = s.p[1];
        self.speed = coef(s.p[2] * 1000.0);
        self.floor = s.p[3];
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        let c = coef(150.0);
        for x in buf {
            self.pow += (*x * *x - self.pow) * c;
            let lvl = 10.0 * self.pow.max(1e-12).log10();
            // In Sprechpausen Verstärkung einfrieren, sonst pumpt das Rauschen hoch
            if lvl > self.floor {
                let want = (self.target - lvl).clamp(-24.0, self.max);
                let k = if want < self.gain_db { self.speed * 4.0 } else { self.speed };
                self.gain_db += (want - self.gain_db) * k.min(1.0);
            }
            *x *= db_to_lin(self.gain_db);
        }
        self.gain_db
    }
}

const LOOKAHEAD: usize = 72; // 1,5 ms

/// Limiter mit Vorausschau: gleitendes Minimum + Mittelung garantiert, dass die Obergrenze hält.
struct Limiter {
    ceil: f32,
    rel: f32,
    delay: [f32; LOOKAHEAD],
    avg: [f32; LOOKAHEAD],
    sum: f64,
    pos: usize,
    n: u64,
    mins: VecDeque<(u64, f32)>,
    r: f32,
}
impl Limiter {
    fn new() -> Self {
        Limiter {
            ceil: 1.0,
            rel: 0.001,
            delay: [0.0; LOOKAHEAD],
            avg: [1.0; LOOKAHEAD],
            sum: LOOKAHEAD as f64,
            pos: 0,
            n: 0,
            mins: VecDeque::with_capacity(LOOKAHEAD + 1),
            r: 1.0,
        }
    }
}
impl Fx for Limiter {
    fn set(&mut self, s: &FxSlot) {
        self.ceil = db_to_lin(s.p[0]);
        self.rel = coef(s.p[1]);
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        let mut low = 1f32;
        for x in buf {
            let a = x.abs();
            let g = if a > self.ceil { self.ceil / a } else { 1.0 };
            while self.mins.back().is_some_and(|m| m.1 >= g) {
                self.mins.pop_back();
            }
            self.mins.push_back((self.n, g));
            while self.mins.front().is_some_and(|m| m.0 + (LOOKAHEAD as u64) <= self.n) {
                self.mins.pop_front();
            }
            self.n += 1;
            let m = self.mins[0].1;
            self.r = (self.r + (1.0 - self.r) * self.rel).min(m);
            self.sum += (self.r - self.avg[self.pos]) as f64;
            self.avg[self.pos] = self.r;
            self.delay[self.pos] = *x;
            self.pos = (self.pos + 1) % LOOKAHEAD;
            let gain = (self.sum / LOOKAHEAD as f64) as f32;
            low = low.min(gain);
            *x = (self.delay[self.pos] * gain).clamp(-self.ceil, self.ceil);
        }
        lin_to_db(low)
    }
    fn latency(&self) -> usize {
        LOOKAHEAD - 1
    }
}

// ---------------------------------------------------------------- Rauschunterdrückung

const NF: usize = DenoiseState::FRAME_SIZE;

struct Denoise {
    st: Box<DenoiseState<'static>>,
    inp: [f32; NF],
    out: [f32; NF],
    prev: [f32; NF],
    n: usize,
    mix: f32,
    vad_thr: f32,
    vad_hold: u32,
    gain: f32,
    /// Wie weit Geflüstertes über der Stille liegen muss (dB), None = Schutz aus
    soft: Option<f32>,
    /// Pegel der letzten Frames und der Stille dazwischen
    recent: [f32; SUSTAIN],
    floor: f32,
}
/// So viele Frames (je 10 ms) muss es ununterbrochen zu hören sein. Tastenschläge sind kürzer.
const SUSTAIN: usize = 8;
impl Denoise {
    fn new() -> Self {
        Denoise {
            st: DenoiseState::new(),
            inp: [0.0; NF],
            out: [0.0; NF],
            prev: [0.0; NF],
            n: 0,
            mix: 1.0,
            vad_thr: 0.0,
            vad_hold: 0,
            gain: 1.0,
            soft: None,
            recent: [-120.0; SUSTAIN],
            floor: -60.0,
        }
    }

    /// Geflüstertes hat keinen Stimmton, das Netz hält es deshalb für Rauschen. Anders als
    /// Tippen und Klicken hält es aber an, und genau daran wird es hier erkannt.
    fn whisper(&mut self, wet: &[f32; NF]) -> bool {
        let l = 10.0 * (wet.iter().map(|v| (v / 32768.0).powi(2)).sum::<f32>() / NF as f32).max(1e-12).log10();
        self.recent.rotate_left(1);
        self.recent[SUSTAIN - 1] = l;
        self.floor = if l < self.floor { self.floor + (l - self.floor) * 0.2 } else { self.floor + 0.005 }.max(-75.0);
        self.soft.is_some_and(|s| self.recent.iter().all(|v| *v > self.floor + s))
    }
}
impl Fx for Denoise {
    fn set(&mut self, s: &FxSlot) {
        self.mix = s.p[0] * 0.01;
        self.vad_thr = s.p[1] * 0.01;
        self.soft = (s.p[2] > 0.0).then(|| 30.0 - s.p[2] * 0.25);
    }
    fn process(&mut self, buf: &mut [f32]) -> f32 {
        for x in buf {
            self.inp[self.n] = *x * 32768.0;
            *x = self.out[self.n] / 32768.0;
            self.n += 1;
            if self.n == NF {
                self.n = 0;
                let mut wet = [0.0; NF];
                let vad = self.st.process_frame(&mut wet, &self.inp);
                let whisper = self.whisper(&wet);
                if vad >= self.vad_thr {
                    self.vad_hold = self.vad_hold.max(20); // 200 ms nachlaufen lassen
                } else if whisper {
                    self.vad_hold = 40; // überbrückt die Lücken zwischen geflüsterten Silben
                } else {
                    self.vad_hold = self.vad_hold.saturating_sub(1);
                }
                let target = if self.vad_thr <= 0.0 || self.vad_hold > 0 { 1.0 } else { 0.0 };
                for i in 0..NF {
                    self.gain += (target - self.gain) * 0.004;
                    // RNNoise gibt um einen Frame verzögert aus, das Original muss dazu passen
                    let dry = self.prev[i];
                    self.out[i] = (dry + (wet[i] - dry) * self.mix) * self.gain;
                }
                self.prev = self.inp;
            }
        }
        0.0
    }
    fn latency(&self) -> usize {
        NF * 2
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sine(f: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amp * (2.0 * std::f32::consts::PI * f * i as f32 / SR).sin()).collect()
    }
    pub fn rms_db(x: &[f32]) -> f32 {
        10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).max(1e-12).log10()
    }
    pub fn noise(n: usize, amp: f32) -> Vec<f32> {
        let mut s = 0x1234_5678u32;
        (0..n)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                (s as f32 / u32::MAX as f32 * 2.0 - 1.0) * amp
            })
            .collect()
    }
    fn run(slot: &FxSlot, mut x: Vec<f32>) -> Vec<f32> {
        let mut fx = build(slot).unwrap();
        // Unregelmäßige Blockgrößen wie im echten Betrieb
        let mut i = 0;
        for k in [441, 480, 37, 960, 128].iter().cycle() {
            if i >= x.len() {
                break;
            }
            let e = (i + k).min(x.len());
            fx.process(&mut x[i..e]);
            i = e;
        }
        x
    }
    fn slot(kind: FxKind, p: &[f32]) -> FxSlot {
        let mut s = FxSlot::new(kind);
        s.p[..p.len()].copy_from_slice(p);
        s
    }
    fn tail_gain(kind: FxKind, p: &[f32], f: f32, amp: f32) -> f32 {
        let x = sine(f, amp, 96_000);
        let y = run(&slot(kind, p), x.clone());
        rms_db(&y[72_000..]) - rms_db(&x[72_000..])
    }

    #[test]
    fn all_effects_stay_finite() {
        for kind in FxKind::ALL {
            let s = FxSlot::new(kind);
            if build(&s).is_none() {
                // Deep nur, wenn das KI-Paket fehlt
                assert!(matches!(kind, FxKind::Vst | FxKind::Echo | FxKind::Deep), "{kind:?}");
                continue;
            }
            for sig in [noise(48_000, 1.5), vec![0.0; 48_000], sine(200.0, 1.0, 48_000)] {
                assert!(run(&s, sig).iter().all(|v| v.is_finite() && v.abs() < 50.0), "{kind:?}");
            }
        }
    }

    #[test]
    fn param_eq_matches_drawn_curve() {
        let mut s = FxSlot::new(FxKind::ParamEq);
        s.bands = vec![Band::new(BandKind::Peak, 1000.0, 9.0, 1.0), Band::new(BandKind::HighShelf, 8000.0, -6.0, 0.7)];
        for f in [100.0, 1000.0, 3000.0, 12000.0] {
            let x = sine(f, 0.1, 96_000);
            let y = run(&s, x.clone());
            let got = rms_db(&y[48_000..]) - rms_db(&x[48_000..]);
            let want: f32 = s.bands.iter().map(|b| Biquad::from_band(b).mag_db(f)).sum();
            assert!((got - want).abs() < 0.1, "{f} Hz: {got} statt {want}");
        }
        let peak = Biquad::from_band(&s.bands[0]).mag_db(1000.0);
        assert!((peak - 9.0).abs() < 0.01);
    }

    #[test]
    fn filters() {
        assert!(tail_gain(FxKind::LowCut, &[100.0], 30.0, 0.5) < -35.0);
        assert!(tail_gain(FxKind::LowCut, &[100.0], 1000.0, 0.5).abs() < 0.1);
        assert!(tail_gain(FxKind::Hum, &[50.0, 6.0, 30.0], 150.0, 0.5) < -40.0);
        assert!(tail_gain(FxKind::Hum, &[50.0, 6.0, 30.0], 1000.0, 0.5).abs() < 0.2);
        assert!((tail_gain(FxKind::Eq3, &[12.0, 0.0, 0.0], 40.0, 0.05) - 12.0).abs() < 0.7);
        assert!((tail_gain(FxKind::Eq3, &[0.0, 0.0, -12.0], 16000.0, 0.05) + 12.0).abs() < 0.7);
        assert!((tail_gain(FxKind::Gain, &[6.0], 500.0, 0.1) - 6.0).abs() < 0.05);
    }

    #[test]
    fn tone_profiles_shape_but_keep_speech_level() {
        let t = |k: usize, f: f32| tail_gain(FxKind::Tone, &[k as f32, 100.0, 0.0], f, 0.05);
        assert!([100.0, 1000.0, 9000.0].iter().all(|f| t(0, *f).abs() < 0.05), "Neutral muss neutral sein");
        assert!(t(1, 100.0) > t(1, 1000.0) + 4.0, "Bass");
        assert!(t(3, 3500.0) > t(3, 150.0) + 6.0, "Klar");
        assert!(t(4, 100.0) > t(4, 900.0) + 6.0 && t(4, 10000.0) > t(4, 900.0) + 6.0, "V-Shape");
        for k in 0..TONES.len() {
            let c = tone_curve(&slot(FxKind::Tone, &[k as f32, 150.0, 0.0])).1;
            assert!(c.abs() < 7.0, "{}: {c} dB", TONES[k].name);
        }
        assert!((tail_gain(FxKind::Tone, &[0.0, 100.0, -6.0], 500.0, 0.1) + 6.0).abs() < 0.05);
    }

    #[test]
    fn new_equalizers() {
        assert!((tail_gain(FxKind::GraphicEq, &[0.0, 0.0, 0.0, 0.0, 0.0, 9.0], 1000.0, 0.05) - 9.0).abs() < 0.2);
        assert!(tail_gain(FxKind::GraphicEq, &[0.0, 0.0, 0.0, 0.0, 0.0, 9.0], 125.0, 0.05).abs() < 0.5);
        assert!(tail_gain(FxKind::Tilt, &[8.0, 900.0], 60.0, 0.05) < -2.5 && tail_gain(FxKind::Tilt, &[8.0, 900.0], 12000.0, 0.05) > 2.5);
        // Dynamisch: laut wird abgesenkt, leise und andere Bereiche bleiben
        let d = [250.0, 1.2, -34.0, -8.0, 10.0, 150.0];
        assert!((tail_gain(FxKind::DynEq, &d, 250.0, 0.3) + 8.0).abs() < 0.5);
        assert!(tail_gain(FxKind::DynEq, &d, 250.0, 0.01).abs() < 0.2);
        assert!(tail_gain(FxKind::DynEq, &d, 4000.0, 0.3).abs() < 0.5);
    }

    #[test]
    fn thump_is_caught_and_voice_stays() {
        // Schlag: 70 Hz, klingt in 60 ms ab. Stimme: Vokal mit tiefem Grundton
        let mut x = vowel(105.0, 192_000);
        x[96_000..].fill(0.0);
        let hit = |i: usize| 0.4 * (-(i as f32) / 2880.0).exp() * (std::f32::consts::TAU * 70.0 * i as f32 / SR).sin();
        for i in 0..24_000 {
            x[144_000 + i] += hit(i);
        }
        let y = run(&FxSlot::new(FxKind::Thump), x.clone());
        let part = |v: &[f32], a: usize, n: usize| rms_db(&v[a..a + n]);
        let voice = part(&y, 40_240, 48_000) - part(&x, 40_000, 48_000);
        let thump = part(&y, 144_240, 12_000) - part(&x, 144_000, 12_000);
        assert!(voice.abs() < 0.5, "Stimme {voice}");
        assert!(thump < -12.0, "Schlag {thump}");
    }

    #[test]
    fn gate_and_expander() {
        let g = [-40.0, -46.0, 5.0, 50.0, 50.0, -80.0];
        assert!(tail_gain(FxKind::Gate, &g, 300.0, 0.1).abs() < 0.1);
        assert!(tail_gain(FxKind::Gate, &g, 300.0, 0.004) < -60.0);
        // Pegel -60 dB, Schwelle -40, 2:1 => 20 dB leiser
        let e = tail_gain(FxKind::Expander, &[2.0, -40.0, 5.0, 50.0, -60.0], 1000.0, 0.001);
        assert!((e + 20.0).abs() < 1.5, "{e}");
        assert!(tail_gain(FxKind::Expander, &[2.0, -40.0, 5.0, 50.0, -60.0], 1000.0, 0.1).abs() < 0.2);
    }

    #[test]
    fn compressors() {
        // 0 dBFS, Schwelle -20, 4:1 => -15 dB
        let c = tail_gain(FxKind::Compressor, &[4.0, -20.0, 5.0, 200.0, 0.0, 0.0], 1000.0, 1.0);
        assert!((c + 15.0).abs() < 1.0, "{c}");
        // -40 dB, Schwelle -20, 2:1 aufwärts => +10 dB
        let u = tail_gain(FxKind::UpwardCompressor, &[2.0, -20.0, 5.0, 50.0, 20.0, -70.0], 1000.0, 0.01);
        assert!((u - 10.0).abs() < 1.0, "{u}");
        // unter der Rauschgrenze keine Anhebung
        let n = tail_gain(FxKind::UpwardCompressor, &[2.0, -20.0, 5.0, 50.0, 20.0, -40.0], 1000.0, 0.001);
        assert!(n.abs() < 0.5, "{n}");
    }

    #[test]
    fn auto_gain_reaches_target() {
        let y = run(&slot(FxKind::AutoGain, &[-20.0, 24.0, 0.5, -60.0]), sine(300.0, 0.03, 480_000));
        assert!((rms_db(&y[400_000..]) + 20.0).abs() < 1.0);
    }

    #[test]
    fn deesser_only_touches_sibilance() {
        let p = [6000.0, -40.0, -12.0];
        assert!(tail_gain(FxKind::DeEsser, &p, 9000.0, 0.3) < -5.0);
        assert!(tail_gain(FxKind::DeEsser, &p, 300.0, 0.3).abs() < 0.3);
    }

    #[test]
    fn limiter_never_exceeds_ceiling() {
        let mut x = noise(96_000, 0.05);
        for i in (0..x.len()).step_by(1777) {
            x[i] = 3.0;
        }
        let y = run(&slot(FxKind::Limiter, &[-6.0, 50.0]), x);
        let max = y.iter().fold(0f32, |a, v| a.max(v.abs()));
        assert!(max <= db_to_lin(-6.0) + 1e-5, "{max}");
        let quiet = tail_gain(FxKind::Limiter, &[-6.0, 50.0], 500.0, 0.1);
        assert!(quiet.abs() < 0.05);
    }

    /// Synthetischer Vokal: Impulsfolge durch drei Formantfilter
    fn vowel(f0: f32, n: usize) -> Vec<f32> {
        let mut out = vec![0.0; n];
        let mut ph = 0.0;
        for (f, q, g) in [(700.0, 2.0, 24.0), (1200.0, 3.0, 20.0), (2600.0, 4.0, 18.0)] {
            let mut bq = Biquad::design(BandKind::Peak, f, g, q);
            ph = 0.0f32;
            for o in out.iter_mut() {
                ph += f0 / SR;
                let i = if ph >= 1.0 {
                    ph -= 1.0;
                    1.0
                } else {
                    0.0
                };
                *o += bq.tick(i) - i;
            }
        }
        let _ = ph;
        let m = out.iter().fold(0f32, |a, v| a.max(v.abs()));
        out.iter_mut().for_each(|v| *v *= 0.5 / m);
        out
    }

    #[test]
    fn whisper_is_told_apart_from_typing() {
        // Anteil der 10-ms-Stücke, die als Geflüstertes gelten: Rauschen, das `len` lang an ist und dann abklingt
        let share = |len: usize, every: usize, decay: f32, guard: f32| {
            let mut d = Denoise::new();
            d.set(&slot(FxKind::Denoise, &[100.0, 60.0, guard]));
            let mut e = 0.0;
            let x: Vec<f32> = noise(480_000, 32768.0)
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    e = if i > 96_000 && i % every < len { 0.01 } else { e * decay };
                    v * (e + 0.0001)
                })
                .collect();
            let hits = x.chunks_exact(NF).skip(200).filter(|c| d.whisper((*c).try_into().unwrap())).count();
            hits as f32 / 800.0
        };
        // Silben von 250 ms gegen schnelles Tippen mit acht Anschlägen je Sekunde
        assert!(share(12_000, 16_000, 0.999, 50.0) > 0.4);
        assert_eq!(share(12_000, 16_000, 0.999, 0.0), 0.0);
        assert_eq!(share(600, 6_000, 0.9985, 50.0), 0.0);
        // Gleichmäßiges Rauschen ist kein Flüstern
        assert_eq!(share(0, 1, 0.0, 50.0), 0.0);
    }

    #[test]
    fn denoise_removes_noise_and_dry_path_is_aligned() {
        // Tiefpassgefiltertes Rauschen wie von Lüfter oder Raum; auf weißes Rauschen ist RNNoise nicht trainiert
        let mut l = 0.0;
        let x: Vec<f32> = noise(480_000, 0.06)
            .iter()
            .map(|v| {
                l += (v - l) * 0.1;
                l
            })
            .collect();
        let y = run(&slot(FxKind::Denoise, &[100.0, 0.0]), x.clone());
        let red = rms_db(&y[240_000..]) - rms_db(&x[240_000..]);
        assert!(red < -25.0, "nur {red} dB");

        let y = run(&slot(FxKind::Denoise, &[0.0, 0.0]), x.clone());
        let d = NF * 2;
        assert!((0..10_000).all(|i| (y[i + d + 5000] - x[i + 5000]).abs() < 1e-4));

        // Der Netz-Pfad muss dieselbe Verzögerung haben, sonst entsteht beim Mischen Kammfilter-Klang
        let v = vowel(140.0, 96_000);
        let w = run(&slot(FxKind::Denoise, &[100.0, 0.0]), v.clone());
        let score = |lag: usize| (40_000..60_000).map(|i| (w[i + lag] * v[i]) as f64).sum::<f64>();
        let best = (d - 60..d + 60).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap();
        assert!(best.abs_diff(d) <= 3, "Versatz {best} statt {d}");
    }
}
