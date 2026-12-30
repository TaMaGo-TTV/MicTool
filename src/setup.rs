//! Auto-Einrichtung: aus kurzen Aufnahmen (Stille, Tastatur, Maus, Vorlesen, Flüstern, laut sprechen)
//! eine passende Effektkette berechnen. Die Kette wird dabei auf die Aufnahmen selbst angewendet
//! und nachgeregelt, das Ergebnis ist also gemessen und nicht nur geschätzt.

use crate::dsp::{self, Biquad, SR, db_to_lin, lin_to_db};
use crate::model::{Band, BandKind, FxKind, FxSlot};
use rustfft::{FftPlanner, num_complex::Complex32};

/// Rohaufnahmen in der Reihenfolge der Schritte
#[derive(Default, Clone)]
pub struct Takes {
    pub quiet: Vec<f32>,
    pub keys: Vec<f32>,
    pub mouse: Vec<f32>,
    pub read: Vec<f32>,
    /// Leer = übersprungen, dann darf Geflüstertes verloren gehen
    pub whisper: Vec<f32>,
    pub loud: Vec<f32>,
}

/// Messwerte, jeweils in dB. Abstände: wie viel leiser als die Stimme.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub level: f32,
    pub noise: f32,
    pub keys: f32,
    pub mouse: f32,
    /// mittlere Abweichung vom ausgewogenen Sprachklang
    pub tone: f32,
    /// Wie viel Prozent des Geflüsterten zu hören sind
    pub whisper: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub chain: Vec<FxSlot>,
    pub before: Stats,
    pub after: Stats,
    /// Was eingestellt wurde und warum
    pub notes: Vec<String>,
    /// Was der Nutzer selbst verbessern kann
    pub tips: Vec<String>,
}

const FR: usize = 480;

fn frames(x: &[f32]) -> Vec<f32> {
    x.chunks_exact(FR).map(|c| 10.0 * (c.iter().map(|v| v * v).sum::<f32>() / FR as f32).max(1e-12).log10()).collect()
}
fn pct(v: &[f32], p: f32) -> f32 {
    let mut v = v.to_vec();
    v.sort_by(f32::total_cmp);
    v.get(((v.len().max(1) - 1) as f32 * p) as usize).copied().unwrap_or(-120.0)
}
fn mean_db(v: impl Iterator<Item = f32>) -> f32 {
    let (s, n) = v.fold((0.0, 0), |(s, n), d| (s + 10f32.powf(d * 0.1), n + 1));
    10.0 * (s / n.max(1) as f32).max(1e-12).log10()
}
/// Pegel der lautesten Stellen, für kurze Geräusche wie Tastenanschläge
fn bursts(x: &[f32]) -> f32 {
    pct(&frames(x), 0.97)
}

/// In welchen 10-ms-Stücken wird gesprochen?
fn active(read: &[f32], noise: f32) -> Vec<bool> {
    let f = frames(read);
    let thr = (noise + 8.0).max(pct(&f, 0.95) - 30.0);
    f.iter().map(|d| *d > thr).collect()
}

/// Leiser als das ist unhörbar. Mikros mit eigenem Noise Gate liefern in Pausen gar nichts,
/// jedes bisschen Restrauschen sähe dagegen sonst wie ein lautes Geräusch aus.
const INAUDIBLE: f32 = -80.0;
/// Ab hier stört ein Geräusch bei der Stille-Aufnahme
const NOTICEABLE: f32 = -58.0;

fn room(quiet: &[f32]) -> f32 {
    pct(&frames(quiet), 0.5).max(INAUDIBLE)
}

/// Schaltet das Mikro (oder sein Treiber) in Pausen selbst stumm?
fn gates_itself(quiet: &[f32]) -> bool {
    pct(&frames(quiet), 0.2) < -95.0
}

/// Sofort-Prüfung eines Schritts. Err = bitte wiederholen.
pub fn check(step: usize, x: &[f32], quiet: &[f32]) -> Result<String, String> {
    let f = frames(x);
    // Stille darf still sein. Ob das Mikro überhaupt geht, zeigt sich beim Sprechen.
    if step >= 3 && f.iter().all(|d| *d < -100.0) {
        return Err("Vom Mikrofon kommt kein Ton. Ist es am Gerät stummgeschaltet?".into());
    }
    let noise = room(quiet);
    match step {
        0 if pct(&f, 0.97) > (room(x) + 14.0).max(NOTICEABLE) => Err("Dabei war etwas zu hören. Bitte noch einmal ganz still sein.".into()),
        0 if room(x) <= INAUDIBLE => Ok("Völlig still".into()),
        0 => Ok(format!("Grundrauschen {:.0} dB", room(x))),
        1 | 2 if bursts(x) < noise + 4.0 => Ok("Kaum zu hören, sehr gut".into()),
        1 | 2 => Ok(format!("{:.0} dB über dem Raum", bursts(x) - noise)),
        4 => {
            if pct(&f, 0.9) < noise + 6.0 {
                return Err("Dein Flüstern ist kaum lauter als der Raum. Bitte näher ans Mikro oder überspringen.".into());
            }
            Ok(format!("{:.0} dB über dem Raum", pct(&f, 0.9) - noise))
        }
        _ => {
            let a = active(x, noise);
            let secs = a.iter().filter(|v| **v).count() as f32 / 100.0;
            if pct(&f, 0.95) < noise + 10.0 || secs < f.len() as f32 / 100.0 * 0.25 {
                return Err("Zu wenig Sprache erkannt. Bitte näher ans Mikro und noch einmal.".into());
            }
            Ok(format!("{secs:.0} s Sprache erkannt"))
        }
    }
}

// ---------------------------------------------------------------- Klangbild

/// Terzbänder und ausgewogenes Sprachspektrum (Byrne u. a. 1994, Mittel über viele Sprachen),
/// dazu etwas mehr Präsenz und weniger Mulm für bessere Verständlichkeit
pub const THIRDS: [(f32, f32); 21] = [
    (125.0, 57.7),
    (160.0, 56.8),
    (200.0, 60.0),
    (250.0, 59.3),
    (315.0, 57.8),
    (400.0, 61.1),
    (500.0, 61.7),
    (630.0, 60.5),
    (800.0, 56.8),
    (1000.0, 53.7),
    (1250.0, 53.0),
    (1600.0, 52.5),
    (2000.0, 50.0),
    (2500.0, 50.1),
    (3150.0, 49.0),
    (4000.0, 47.8),
    (5000.0, 46.5),
    (6300.0, 45.8),
    (8000.0, 45.0),
    (10000.0, 44.4),
    (12500.0, 41.8),
];
type Thirds = [f32; THIRDS.len()];

const N: usize = 4096;

/// Mittleres Leistungsspektrum der ausgewählten Stücke
fn psd(x: &[f32], n: usize, pick: impl Fn(usize) -> bool) -> Vec<f32> {
    let fft = FftPlanner::new().plan_fft_forward(n);
    let mut p = vec![0.0; n / 2];
    let mut k = 0;
    let mut b = vec![Complex32::default(); n];
    for s in (0..x.len().saturating_sub(n)).step_by(n / 2) {
        if !pick((s + n / 2) / FR) {
            continue;
        }
        for (i, b) in b.iter_mut().enumerate() {
            *b = Complex32::new(x[s + i] * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()), 0.0);
        }
        fft.process(&mut b);
        p.iter_mut().zip(&b).for_each(|(p, b)| *p += b.norm_sqr());
        k += 1;
    }
    let g = 8.0 / 3.0 / (n as f32 * n as f32) * 2.0 / k.max(1) as f32;
    p.iter_mut().for_each(|v| *v *= g);
    p
}

fn thirds(p: &[f32]) -> Thirds {
    let hz = SR / (p.len() * 2) as f32;
    THIRDS.map(|(f, _)| {
        let (a, b) = ((f * 0.891 / hz) as usize, (f * 1.122 / hz).ceil() as usize);
        p[a..b.min(p.len())].iter().sum::<f32>().max(1e-14)
    })
}

/// Wie verlässlich jede Terz ist (0 bis 1), gemessen am Rohsignal: Was im Rauschen untergeht oder was
/// das Mikro gar nicht überträgt, zählt nicht. Sonst würde der EQ dort nur Rauschen anheben.
fn trust(read: &[f32], act: &[bool], quiet: &[f32]) -> Thirds {
    let s = thirds(&psd(read, N, |i| act.get(i).copied().unwrap_or(false)));
    let n = thirds(&psd(quiet, N, |_| true));
    let top = s.iter().cloned().fold(0.0, f32::max);
    std::array::from_fn(|i| {
        let ramp = |v: f32, lo: f32, hi: f32| ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        let want = THIRDS[i].1 - 61.7;
        ramp(10.0 * (s[i] / n[i]).log10(), 4.0, 12.0) * ramp(10.0 * (s[i] / top).log10() - want, -34.0, -22.0)
    })
}

/// Abweichung vom Zielklang je Terz, positiv = es fehlt etwas
fn tone(read: &[f32], act: &[bool], quiet: &[f32]) -> Thirds {
    let s = thirds(&psd(read, N, |i| act.get(i).copied().unwrap_or(false)));
    let n = thirds(&psd(quiet, N, |_| true));
    let mut d = [0.0; THIRDS.len()];
    for i in 0..d.len() {
        d[i] = THIRDS[i].1 - 10.0 * (s[i] - n[i]).max(s[i] * 0.05).log10();
    }
    // Terzen schwanken je nach Text, deshalb über Nachbarn glätten
    let raw = d;
    for i in 0..d.len() {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(d.len() - 1));
        d[i] = (raw[a] + 2.0 * raw[i] + raw[b]) * 0.25;
    }
    // Gesamtpegel herausrechnen, gemessen an 200 Hz bis 4 kHz
    let m = d[2..=15].iter().sum::<f32>() / 14.0;
    d.iter_mut().for_each(|v| *v -= m);
    d
}

fn deviation(d: &Thirds, w: &Thirds) -> f32 {
    d.iter().zip(w).map(|(d, w)| d.abs() * w).sum::<f32>() / w.iter().sum::<f32>().max(0.1)
}

/// Fünf EQ-Bänder so einstellen, dass die Abweichung klein wird (kleinste Quadrate mit Dämpfung)
fn fit_eq(d: &Thirds, w: &Thirds) -> Vec<Band> {
    let mut bands = [
        (BandKind::LowShelf, 170.0, 0.7, -8.0, 4.0),
        (BandKind::Peak, 340.0, 0.9, -7.0, 4.0),
        (BandKind::Peak, 1000.0, 0.8, -6.0, 5.0),
        (BandKind::Peak, 3200.0, 0.8, -6.0, 7.0),
        (BandKind::HighShelf, 7500.0, 0.7, -7.0, 8.0),
    ];
    const B: usize = 5;
    for b in &mut bands {
        let near: Vec<f32> = THIRDS.iter().zip(w).filter(|(t, _)| (t.0 / b.1).ln().abs() < 0.5).map(|(_, w)| *w).collect();
        b.4 *= near.iter().sum::<f32>() / near.len().max(1) as f32;
    }
    let mut g = [0.0f32; B];
    let resp = |k: usize, g: f32, f: f32| {
        let b = bands[k];
        Biquad::design(b.0, b.1, g, b.2).mag_db(f)
    };
    let base: Vec<[f32; THIRDS.len()]> = (0..B).map(|k| THIRDS.map(|(f, _)| resp(k, 6.0, f) / 6.0)).collect();
    // Gauß-Seidel mit Grenzen, die Dämpfung verhindert gegeneinander arbeitende Bänder
    for _ in 0..60 {
        for k in 0..B {
            let (mut num, mut den) = (0.0, 0.3);
            for i in 0..THIRDS.len() {
                let rest = d[i] - (0..B).filter(|j| *j != k).map(|j| base[j][i] * g[j]).sum::<f32>();
                num += w[i] * base[k][i] * rest;
                den += w[i] * base[k][i] * base[k][i];
            }
            g[k] = (num / den).clamp(bands[k].3, bands[k].4);
        }
    }
    // Nur zu drei Vierteln korrigieren, damit die Stimme nach dir klingt und nicht nach Durchschnitt
    bands.iter().zip(g).map(|(b, g)| Band::new(b.0, b.1, (g * 0.75 * 2.0).round() / 2.0, b.2)).collect()
}

/// Netzbrummen: (Grundfrequenz, höchster Oberton)
fn find_hum(quiet: &[f32]) -> Option<(f32, usize)> {
    const M: usize = 16384;
    let p = psd(quiet, M, |_| true);
    let hz = SR / M as f32;
    [50.0f32, 60.0]
        .into_iter()
        .filter_map(|f| {
            let hit: Vec<usize> = (1..=8)
                .filter(|h| {
                    let c = (f * *h as f32 / hz).round() as usize;
                    let top = p[c - 2..=c + 2].iter().cloned().fold(0.0, f32::max);
                    let mut near: Vec<f32> = p[c - 14..c - 4].iter().chain(&p[c + 5..c + 15]).copied().collect();
                    near.sort_by(f32::total_cmp);
                    top > near[near.len() / 2] * 20.0 && top > 1e-10
                })
                .collect();
            // 300 Hz ist Oberton von beiden, deshalb zählen mindestens zwei Treffer
            (hit.len() >= 2).then(|| (f, hit.len(), *hit.last().unwrap()))
        })
        .max_by_key(|h| h.1)
        .map(|h| (h.0, h.2))
}

/// Tiefe und mittlere Grundfrequenz der Stimme
fn voice_pitch(x: &[f32], act: &[bool]) -> Option<(f32, f32)> {
    let y: Vec<f32> = x.chunks_exact(6).map(|c| c.iter().sum::<f32>() / 6.0).collect(); // 8 kHz
    let mut v = vec![];
    for (i, w) in y.windows(480).step_by(160).enumerate() {
        if !act.get(i * 2 + 3).copied().unwrap_or(false) {
            continue;
        }
        let e = |k: usize| w[k..k + 360].iter().map(|a| a * a).sum::<f32>();
        let r = |k: usize| w[..360].iter().zip(&w[k..]).map(|(a, b)| a * b).sum::<f32>() / (e(0) * e(k)).sqrt().max(1e-12);
        let rs: Vec<f32> = (20..115).map(r).collect();
        let top = rs.iter().cloned().fold(0.0, f32::max);
        if top > 0.7 {
            // Kleinste Periode nahe am Maximum, sonst landet man eine Oktave zu tief
            let k = (1..rs.len() - 1).find(|k| rs[*k] > top * 0.92 && rs[*k] >= rs[k - 1] && rs[*k] >= rs[k + 1]);
            v.extend(k.map(|k| 8000.0 / (k + 20) as f32));
        }
    }
    (v.len() > 20).then(|| (pct(&v, 0.1), pct(&v, 0.5)))
}

// ---------------------------------------------------------------- Kette bauen

/// Schickt eine Aufnahme durch die Kette, Verzögerung herausgerechnet
pub fn render(chain: &[FxSlot], x: &[f32]) -> Vec<f32> {
    let mut fx: Vec<_> = chain.iter().filter(|s| s.enabled).filter_map(dsp::build).collect();
    let lat: usize = fx.iter().map(|f| f.latency()).sum();
    let mut y = x.to_vec();
    y.resize(x.len() + lat, 0.0);
    for c in y.chunks_mut(FR) {
        for f in &mut fx {
            f.process(c);
        }
    }
    y.drain(..lat);
    y
}

/// In welchen 10-ms-Stücken wird geflüstert?
fn whispered(x: &[f32], noise: f32) -> Vec<bool> {
    let f = frames(x);
    let thr = (noise + 5.0).max(pct(&f, 0.95) - 18.0);
    f.iter().map(|d| *d > thr).collect()
}

/// Anteil der Stücke in Prozent, die gegenüber der gleichmäßigen Pegeländerung `gain` weniger als 10 dB verloren haben
fn kept(before: &[f32], after: &[f32], act: &[bool], gain: f32) -> f32 {
    let (a, b) = (frames(before), frames(after));
    let (mut ok, mut all) = (0.0, 0.0f32);
    for i in (0..b.len().min(act.len())).filter(|i| act[*i]) {
        all += 1.0;
        ok += (b[i] > a[i] + gain - 10.0) as u32 as f32;
    }
    100.0 * ok / all.max(1.0)
}

fn measure(quiet: &[f32], keys: &[f32], mouse: &[f32], read: &[f32], act: &[bool], w: &Thirds) -> Stats {
    let level = speech_level(read, act);
    Stats {
        level,
        noise: level - mean_db(frames(quiet).into_iter().skip(50)),
        keys: level - bursts(keys),
        mouse: level - bursts(mouse),
        tone: deviation(&tone(read, act, quiet), w),
        whisper: None,
    }
}

fn speech_level(x: &[f32], act: &[bool]) -> f32 {
    mean_db(frames(x).into_iter().zip(act).filter(|(_, a)| **a).map(|(d, _)| d))
}

/// So viel leiser als die Stimme sollen Nebengeräusche sein, dann fallen sie nicht mehr auf
const GOAL: f32 = 45.0;
/// Mittlerer Pegel der fertigen Stimme. Übliche Sprachlautstärke mit genug Luft nach oben.
pub const TARGET: f32 = -20.0;

pub fn analyse(t: &Takes) -> Result<Outcome, String> {
    for (i, x) in [(0, &t.quiet), (1, &t.keys), (2, &t.mouse), (3, &t.read), (5, &t.loud)] {
        if x.len() < SR as usize {
            return Err("Eine Aufnahme ist zu kurz.".into());
        }
        if i >= 3 {
            check(i, x, &t.quiet)?;
        }
    }
    let floor = room(&t.quiet);
    let act = active(&t.read, floor);
    let w = trust(&t.read, &act, &t.quiet);
    let mut before = measure(&t.quiet, &t.keys, &t.mouse, &t.read, &act, &w);
    let soft_act = whispered(&t.whisper, floor);
    let soft_on = soft_act.iter().filter(|v| **v).count() > 50;
    before.whisper = soft_on.then_some(100.0);
    let (mut notes, mut tips) = (vec![], vec![]);

    // Tiefen und Brummen
    let mut chain = vec![];
    let cut = voice_pitch(&t.read, &act).map_or(80.0, |(lo, mid)| {
        notes.push(format!("Deine Stimme liegt um {mid:.0} Hz, darunter wird Rumpeln entfernt."));
        (lo * 0.7).clamp(60.0, 120.0).round()
    });
    chain.push(FxSlot::with(FxKind::LowCut, &[cut]));
    chain.push(FxSlot::new(FxKind::Thump));
    notes.push("Dumpfe Schläge auf den Tisch fängt der Tischstoß-Filter ab.".into());
    if let Some((f, h)) = find_hum(&t.quiet) {
        notes.push(format!("Netzbrummen mit {f:.0} Hz gefunden und herausgefiltert."));
        chain.push(FxSlot::with(FxKind::Hum, &[f, (h as f32).clamp(2.0, 10.0), 30.0]));
    }

    // Rauschunterdrückung: die sanfteste Einstellung, die reicht
    let pre = chain.clone();
    let mut tries: Vec<Option<[f32; 3]>> = vec![None, Some([80.0, 0.0, 0.0]), Some([100.0, 0.0, 0.0])];
    for v in [35.0, 60.0, 80.0] {
        // Mit Flüsteraufnahme auch ausprobieren, wie empfindlich der Schutz sein darf
        tries.extend(if soft_on { &[90.0, 70.0, 50.0, 30.0][..] } else { &[0.0] }.iter().map(|g| Some([100.0, v, *g])));
    }
    struct Try {
        chain: Vec<FxSlot>,
        gap: f32,
        cost: f32,
        /// verlorenes Geflüster in Prozent
        hush: f32,
    }
    let plain = frames(&render(&pre, &t.read));
    let soft_plain = render(&pre, &t.whisper);
    let results: Vec<Try> = std::thread::scope(|s| {
        let (pre, act, plain, soft_act, soft_plain) = (&pre, &act, &plain, &soft_act, &soft_plain);
        let run = move |set: Option<[f32; 3]>| {
            let mut c = pre.clone();
            c.extend(set.map(|p| FxSlot::with(FxKind::Denoise, &p)));
            let r = render(&c, &t.read);
            let l = speech_level(&r, act);
            let worst = bursts(&render(&c, &t.keys)).max(bursts(&render(&c, &t.mouse))).max(pct(&frames(&render(&c, &t.quiet))[50..], 0.9));
            // Wie viel Sprache geht verloren? Stücke, die um mehr als 10 dB leiser wurden
            let f = frames(&r);
            let (mut lost, mut all) = (0.0, 0.0);
            for i in (0..f.len()).filter(|i| act[*i]) {
                all += 1.0;
                if plain[i] - f[i] > 10.0 {
                    lost += 1.0;
                }
            }
            let hush = if soft_on { 100.0 - kept(soft_plain, &render(&c, &t.whisper), soft_act, 0.0) } else { 0.0 };
            Try { chain: c, gap: l - worst, cost: 100.0 * lost / f32::max(all, 1.0), hush }
        };
        let h: Vec<_> = tries.iter().copied().map(|t| s.spawn(move || run(t))).collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let base = results[1].cost.min(results[2].cost);
    let k = results
        .iter()
        .position(|r| r.gap >= GOAL && r.cost < base + 4.0 && r.hush < 20.0)
        .unwrap_or_else(|| {
            // Reicht keine: bester Kompromiss aus Ruhe, unversehrter Sprache und hörbarem Flüstern
            let score = |r: &Try| r.gap.min(GOAL) - 2.0 * (r.cost - base).max(0.0) - 0.4 * r.hush;
            (0..results.len()).max_by(|a, b| score(&results[*a]).total_cmp(&score(&results[*b])).then(b.cmp(a))).unwrap()
        });
    chain = results[k].chain.clone();
    match tries[k] {
        None => notes.push("Dein Raum ist so leise, dass keine Rauschunterdrückung nötig ist. Das spart Verzögerung.".into()),
        Some([s, 0.0, _]) => notes.push(format!("Rauschunterdrückung mit {s:.0} % entfernt Raum- und Tippgeräusche.")),
        Some([s, v, _]) => notes.push(format!("Rauschunterdrückung mit {s:.0} %, zusätzlich öffnet das Mikro nur bei erkannter Sprache ({v:.0} %).")),
    }

    // Gate, wenn danach noch etwas übrig ist und genug Abstand zur leisen Sprache besteht
    let (read, quiet, keys, mouse) = (render(&chain, &t.read), render(&chain, &t.quiet), render(&chain, &t.keys), render(&chain, &t.mouse));
    let level = speech_level(&read, &act);
    let peaks = |x: &[f32]| -> Vec<f32> { x.chunks_exact(FR).map(|c| lin_to_db(c.iter().fold(0f32, |a, v| a.max(v.abs())))).collect() };
    let rest = pct(&peaks(&keys), 0.99).max(pct(&peaks(&mouse), 0.99)).max(pct(&peaks(&quiet)[50..], 0.99));
    let mut soft = pct(&peaks(&read).into_iter().zip(&act).filter(|p| *p.1).map(|p| p.0).collect::<Vec<_>>(), 0.15);
    // Auch Geflüstertes soll das Gate öffnen, sofern es überhaupt über den Nebengeräuschen liegt
    if soft_on {
        let x = render(&chain, &t.whisper);
        let hush = pct(&peaks(&x).into_iter().zip(&soft_act).filter(|p| *p.1).map(|p| p.0).collect::<Vec<_>>(), 0.4);
        soft = soft.min(hush);
    }
    if level - rest < GOAL {
        if rest + 6.0 < soft {
            let open = (rest + (soft - rest) * 0.45).clamp(-75.0, -15.0).round();
            chain.push(FxSlot::with(FxKind::Gate, &[open, open - 5.0, 3.0, 250.0, 150.0, -40.0]));
            notes.push(format!("Ein Gate bei {open:.0} dB schließt in Sprechpausen."));
        } else if !soft_on || results[k].gap < 25.0 {
            tips.push("Tastatur oder Maus sind fast so laut wie deine leise Stimme. Rück das Mikro näher an den Mund und weiter weg von der Tastatur.".into());
        }
    }

    // Klang und Pegel
    let bands = fit_eq(&tone(&read, &act, &quiet), &w);
    let eq = FxSlot::eq(&bands);
    let mut gain = FxSlot::with(FxKind::Gain, &[0.0]);
    let toned = render(&[eq.clone()], &read);
    gain.p[0] = (TARGET - speech_level(&toned, &act)).clamp(-30.0, 30.0).round();
    let what: Vec<String> = bands
        .iter()
        .zip(["Bass", "Wärme", "Mitten", "Präsenz", "Höhen"])
        .filter(|(b, _)| b.gain.abs() >= 1.0)
        .map(|(b, n)| crate::widgets::de(format!("{n} {:+.1} dB", b.gain)))
        .collect();
    notes.push(if what.is_empty() { "Dein Mikro klingt schon ausgewogen, der EQ bleibt fast neutral.".into() } else { format!("EQ für klare Sprache: {}.", what.join(", ")) });
    chain.push(gain.clone());
    chain.push(eq);

    // S-Laute: Spitzen über 5,5 kHz im Verhältnis zur Stimme
    let loud = render(&[gain], &toned);
    let mut hp = [Biquad::design(BandKind::HighPass, 5500.0, 0.0, 0.7071), Biquad::design(BandKind::HighPass, 5500.0, 0.0, 0.7071)];
    let s: Vec<f32> = loud.iter().map(|x| dsp::tick2(&mut hp, *x)).collect();
    let ess = pct(&peaks(&s), 0.98);
    if ess > speech_level(&loud, &act) + 1.0 {
        chain.push(FxSlot::with(FxKind::DeEsser, &[5500.0, (ess - 7.0).round(), -8.0]));
        notes.push("Scharfe S-Laute werden gezähmt.".into());
    }
    let f: Vec<f32> = frames(&loud).into_iter().zip(&act).filter(|p| *p.1).map(|p| p.0).collect();
    let span = pct(&f, 0.95) - pct(&f, 0.25);
    let ratio = if span > 16.0 { 3.0 } else if span > 10.0 { 2.5 } else { 2.0 };
    // Hohe Schwelle: nur laute Stellen zähmen. Sonst müsste der Ausgleich alles Leise mit hochziehen.
    chain.push(FxSlot::with(FxKind::Compressor, &[ratio, -14.0, 8.0, 120.0, 8.0, 2.0]));
    chain.push(FxSlot::with(FxKind::Limiter, &[-2.0, 60.0]));

    // Ausgleich so lange nachregeln, bis die fertige Kette den Zielpegel trifft
    let comp = chain.len() - 2;
    for _ in 0..3 {
        let l = speech_level(&render(&chain, &t.read), &act);
        chain[comp].p[5] = (chain[comp].p[5] + TARGET - l).clamp(0.0, 6.0);
    }
    chain[comp].p[5] = (chain[comp].p[5] * 2.0).round() / 2.0;
    notes.push(format!("Kompressor {ratio}:1 dämpft laute Stellen, der Limiter fängt Schreie ab."));

    // Aussteuerung
    let clipped = |x: &[f32]| x.windows(3).filter(|w| w.iter().all(|v| v.abs() > 0.97)).count();
    let top = lin_to_db(t.loud.iter().chain(&t.read).fold(0f32, |a, v| a.max(v.abs())));
    if clipped(&t.loud) + clipped(&t.read) > 3 {
        tips.push("Beim lauten Sprechen übersteuert das Mikro. Stell in Windows den Mikrofonpegel etwas niedriger und wiederhole die Einrichtung.".into());
    } else if top < -30.0 {
        tips.push("Dein Mikro ist sehr leise eingestellt. Mit höherem Windows-Mikrofonpegel rauscht es weniger.".into());
    }
    if gates_itself(&t.quiet) {
        tips.push("Dein Mikro schaltet in Pausen selbst stumm und kann dabei Leises und Geflüstertes abschneiden, bevor MicTool es bekommt. Schalte in den Windows-Einstellungen unter Sound beim Mikrofon die Audioverbesserungen aus und miss dann noch einmal.".into());
    }
    if before.noise < 20.0 {
        tips.push("Dein Raum ist recht laut. Ein geschlossenes Fenster oder ein leiserer Lüfter hilft mehr als jeder Filter.".into());
    }
    let r = |x: &[f32]| render(&chain, x);
    let mut after = measure(&r(&t.quiet), &r(&t.keys), &r(&t.mouse), &r(&t.read), &act, &w);
    let change = after.level - before.level;
    notes.push(if change.abs() < 1.5 { "Deine Lautstärke bleibt, wie sie ist.".into() } else { format!("Deine Stimme wird {:.0} dB {} und liegt damit auf üblicher Sprachlautstärke.", change.abs(), if change > 0.0 { "lauter" } else { "leiser" }) });
    if soft_on {
        // Leises wird vom Kompressor nicht gedrückt, zählt also mit der vollen Verstärkung
        let up = chain.iter().map(|s| match s.kind {
            FxKind::Gain => s.p[0],
            FxKind::Compressor => s.p[5],
            _ => 0.0,
        });
        let k = kept(&t.whisper, &r(&t.whisper), &soft_act, up.sum());
        after.whisper = Some(k);
        if k >= 60.0 {
            notes.push("Dein Flüstern bleibt hörbar.".into());
        } else {
            tips.push("Dein Flüstern lässt sich kaum von den Nebengeräuschen trennen und geht teilweise verloren. Näher am Mikro klappt es besser.".into());
        }
    }
    for s in &mut chain {
        s.sanitize();
    }
    Ok(Outcome { chain, before, after, notes, tips })
}

/// Lautheit der Vorher-Aufnahme an die Nachher-Aufnahme angleichen, damit der Vergleich fair ist
pub fn match_level(x: &[f32], o: &Outcome) -> f32 {
    let peak = x.iter().fold(1e-4f32, |a, v| a.max(v.abs()));
    db_to_lin(o.after.level - o.before.level).min(0.95 / peak)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::tests::{noise, sine};

    #[test]
    fn hum_is_found_only_when_present() {
        let mut x = noise(192_000, 0.001);
        assert_eq!(find_hum(&x), None);
        for (h, a) in [(1.0, 0.002), (3.0, 0.001), (5.0, 0.001)] {
            for (x, s) in x.iter_mut().zip(sine(50.0 * h, a, 192_000)) {
                *x += s;
            }
        }
        assert_eq!(find_hum(&x), Some((50.0, 5)));
        let y: Vec<f32> = noise(192_000, 0.001).iter().zip(sine(60.0, 0.003, 192_000)).zip(sine(120.0, 0.002, 192_000)).map(|((a, b), c)| a + b + c).collect();
        assert_eq!(find_hum(&y), Some((60.0, 2)));
    }

    #[test]
    fn eq_fit_corrects_a_dull_microphone() {
        let good = [1.0; THIRDS.len()];
        assert!(fit_eq(&[0.0; THIRDS.len()], &good).iter().all(|b| b.gain == 0.0));
        // Mikro mit zu viel Bass und fehlenden Höhen
        let mic = [Biquad::design(BandKind::LowShelf, 170.0, 6.0, 0.7), Biquad::design(BandKind::HighShelf, 7500.0, -8.0, 0.7)];
        let d = THIRDS.map(|(f, _)| -mic.iter().map(|b| b.mag_db(f)).sum::<f32>());
        let b = fit_eq(&d, &good);
        assert!(b[0].gain < -2.5 && b[4].gain > 3.5, "{b:?}");
        let left: f32 = THIRDS.iter().zip(d).map(|(t, d)| (d - b.iter().map(|b| Biquad::from_band(b).mag_db(t.0)).sum::<f32>()).abs()).sum();
        let was = d.iter().map(|v| v.abs()).sum::<f32>();
        assert!(left < was * 0.5, "{left} von {was}: {b:?}");
        // Höhen, die im Rauschen untergehen, werden nicht angehoben
        let mut bad = good;
        bad[16..].fill(0.0);
        assert!(fit_eq(&d, &bad)[4].gain <= 0.0);
    }

    #[test]
    fn pitch_and_checks() {
        let mut ph = 0.0;
        let x: Vec<f32> = (0..96_000)
            .map(|_| {
                ph = (ph + 120.0 / SR) % 1.0;
                (0.5 - ph) * 0.3
            })
            .collect();
        let (lo, mid) = voice_pitch(&x, &[true; 200]).unwrap();
        assert!((lo - 120.0).abs() < 4.0 && (mid - 120.0).abs() < 4.0, "{lo} {mid}");
        let q = noise(96_000, 0.001);
        assert!(check(0, &q, &q).is_ok());
        assert!(check(3, &[0.0; 96_000], &q).is_err());
        // Mikro mit eigenem Gate: Stille ist digital null, ab und zu kommt unhörbares Rauschen durch
        let zero = vec![0.0; 96_000];
        assert!(check(0, &zero, &zero).is_ok() && check(1, &zero, &zero).is_ok());
        let mut gated = zero;
        gated[30_000..45_000].copy_from_slice(&noise(15_000, 0.0002));
        assert!(check(0, &gated, &gated).is_ok() && gates_itself(&gated) && !gates_itself(&q));
        assert!(check(3, &q, &q).is_err());
        let mut loud = q.clone();
        loud[40_000..50_000].iter_mut().for_each(|v| *v *= 100.0);
        assert!(check(0, &loud, &q).is_err());
    }
}
