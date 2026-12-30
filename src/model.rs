//! Datenmodell: alles, was gespeichert wird, plus die Parameter-Tabellen der Effekte.
//! Die Tabellen steuern DSP, Oberfläche und Standardwerte gemeinsam.

use serde::{Deserialize, Serialize};

pub struct ParamSpec {
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub log: bool,
}

const fn p(name: &'static str, unit: &'static str, min: f32, max: f32, default: f32) -> ParamSpec {
    ParamSpec { name, unit, min, max, default, log: false }
}
const fn pl(name: &'static str, unit: &'static str, min: f32, max: f32, default: f32) -> ParamSpec {
    ParamSpec { name, unit, min, max, default, log: true }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum FxKind {
    LowCut,
    Hum,
    Denoise,
    Gate,
    Expander,
    Eq3,
    ParamEq,
    Tone,
    DeEsser,
    Compressor,
    UpwardCompressor,
    AutoGain,
    Saturation,
    Gain,
    Invert,
    Limiter,
    Vst,
    Thump,
    Echo,
    GraphicEq,
    Tilt,
    DynEq,
}

impl FxKind {
    pub const ALL: [FxKind; 22] = [
        FxKind::Denoise,
        FxKind::Echo,
        FxKind::Thump,
        FxKind::Gate,
        FxKind::Expander,
        FxKind::LowCut,
        FxKind::Hum,
        FxKind::Eq3,
        FxKind::GraphicEq,
        FxKind::ParamEq,
        FxKind::DynEq,
        FxKind::Tilt,
        FxKind::Tone,
        FxKind::DeEsser,
        FxKind::Compressor,
        FxKind::UpwardCompressor,
        FxKind::AutoGain,
        FxKind::Limiter,
        FxKind::Gain,
        FxKind::Saturation,
        FxKind::Invert,
        FxKind::Vst,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FxKind::LowCut => "Trittschallfilter",
            FxKind::Hum => "Brummfilter",
            FxKind::Denoise => "Rauschunterdrückung",
            FxKind::Gate => "Rausch-Gate",
            FxKind::Expander => "Expander",
            FxKind::Eq3 => "3-Band-Equalizer",
            FxKind::ParamEq => "Parametrischer EQ",
            FxKind::Tone => "Klangprofil",
            FxKind::DeEsser => "De-Esser",
            FxKind::Compressor => "Kompressor",
            FxKind::UpwardCompressor => "Upward Compressor",
            FxKind::AutoGain => "Auto-Pegel",
            FxKind::Saturation => "Sättigung",
            FxKind::Gain => "Verstärkung",
            FxKind::Invert => "Audiopolarität umkehren",
            FxKind::Limiter => "Limiter",
            FxKind::Vst => "VST-2.x-Plugin",
            FxKind::Thump => "Tischstoß-Filter",
            FxKind::Echo => "Echo-Unterdrückung",
            FxKind::GraphicEq => "10-Band-Equalizer",
            FxKind::Tilt => "Klangwaage",
            FxKind::DynEq => "Dynamischer EQ",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            FxKind::LowCut => "Entfernt Rumpeln, Tischstöße und Wind unterhalb der Sprache.",
            FxKind::Hum => "Filtert Netzbrummen samt Obertönen heraus.",
            FxKind::Denoise => "Neuronales Netz (RNNoise) trennt Sprache von Tastatur, Lüfter und Raum.",
            FxKind::Gate => "Schaltet stumm, solange du nicht sprichst.",
            FxKind::Expander => "Senkt leise Stellen sanft ab, natürlicher als ein Gate.",
            FxKind::Eq3 => "Drei Regler für Tiefen, Mitten und Höhen.",
            FxKind::ParamEq => "Frei ziehbare Bänder mit Live-Spektrum.",
            FxKind::Tone => "Gibt deiner Stimme einen Charakter, ohne sie lauter zu machen.",
            FxKind::DeEsser => "Zähmt scharfe S- und Z-Laute.",
            FxKind::Compressor => "Gleicht laute und leise Stellen an.",
            FxKind::UpwardCompressor => "Hebt leise Stellen an, ohne laute zu drücken.",
            FxKind::AutoGain => "Regelt langsam auf eine Ziellautstärke nach.",
            FxKind::Saturation => "Fügt warme Obertöne hinzu.",
            FxKind::Gain => "Macht das Signal lauter oder leiser.",
            FxKind::Invert => "Dreht die Phase. Hilft, wenn zwei Mikros sich auslöschen.",
            FxKind::Limiter => "Harte Obergrenze gegen Übersteuern. Gehört ans Ende.",
            FxKind::Vst => "Lädt ein 64-Bit-VST2-Plugin (.dll).",
            FxKind::Thump => "Fängt dumpfe Schläge auf den Tisch und Plopplaute ab. Greift nur in dem Moment ein, deine Stimme behält ihre Tiefe.",
            FxKind::Echo => "Entfernt, was aus deinen Lautsprechern zurück ins Mikro kommt. Mit Kopfhörern brauchst du das nicht.",
            FxKind::GraphicEq => "Zehn feste Bänder zum Schieben, wie an der Stereoanlage.",
            FxKind::Tilt => "Ein Regler von dunkel bis hell.",
            FxKind::DynEq => "Senkt oder hebt einen Bereich nur dann, wenn er zu laut wird. Gut gegen Dröhnen und Näseln.",
        }
    }

    pub fn specs(self) -> &'static [ParamSpec] {
        match self {
            FxKind::LowCut => const { &[pl("Frequenz", "Hz", 20.0, 400.0, 80.0)] },
            FxKind::Hum => {
                const {
                    &[
                        p("Netzfrequenz", "Hz", 50.0, 60.0, 50.0),
                        p("Obertöne", "", 1.0, 10.0, 6.0),
                        pl("Schmalheit", "Q", 5.0, 80.0, 30.0),
                    ]
                }
            }
            FxKind::Denoise => {
                const { &[p("Stärke", "%", 0.0, 100.0, 100.0), p("Sprach-Schwelle", "%", 0.0, 95.0, 0.0), p("Flüsterschutz", "%", 0.0, 100.0, 50.0)] }
            }
            FxKind::Gate => {
                const {
                    &[
                        p("Öffnen ab", "dB", -80.0, 0.0, -42.0),
                        p("Schließen unter", "dB", -80.0, 0.0, -48.0),
                        pl("Anstieg", "ms", 0.5, 200.0, 5.0),
                        pl("Halten", "ms", 1.0, 2000.0, 200.0),
                        pl("Abfall", "ms", 5.0, 2000.0, 150.0),
                        p("Absenkung", "dB", -80.0, 0.0, -80.0),
                    ]
                }
            }
            FxKind::Expander => {
                const {
                    &[
                        p("Verhältnis", ":1", 1.0, 20.0, 2.0),
                        p("Schwelle", "dB", -80.0, 0.0, -42.0),
                        pl("Anstieg", "ms", 0.5, 100.0, 5.0),
                        pl("Abfall", "ms", 5.0, 1000.0, 120.0),
                        p("Max. Absenkung", "dB", -80.0, 0.0, -40.0),
                    ]
                }
            }
            FxKind::Eq3 => {
                const {
                    &[
                        p("Tiefen", "dB", -20.0, 20.0, 0.0),
                        p("Mitten", "dB", -20.0, 20.0, 0.0),
                        p("Höhen", "dB", -20.0, 20.0, 0.0),
                    ]
                }
            }
            FxKind::Tone => {
                const {
                    &[
                        p("Profil", "", 0.0, (TONES.len() - 1) as f32, 0.0),
                        p("Stärke", "%", 0.0, 150.0, 100.0),
                        p("Lautstärke", "dB", -12.0, 12.0, 0.0),
                    ]
                }
            }
            FxKind::DeEsser => {
                const {
                    &[
                        pl("Frequenz", "Hz", 3000.0, 12000.0, 6000.0),
                        p("Schwelle", "dB", -70.0, 0.0, -36.0),
                        p("Max. Absenkung", "dB", -24.0, 0.0, -10.0),
                    ]
                }
            }
            FxKind::Compressor => {
                const {
                    &[
                        p("Verhältnis", ":1", 1.0, 20.0, 3.0),
                        p("Schwelle", "dB", -60.0, 0.0, -22.0),
                        pl("Anstieg", "ms", 0.5, 200.0, 8.0),
                        pl("Abfall", "ms", 5.0, 1000.0, 120.0),
                        p("Knie", "dB", 0.0, 24.0, 8.0),
                        p("Ausgleich", "dB", 0.0, 24.0, 4.0),
                    ]
                }
            }
            FxKind::UpwardCompressor => {
                const {
                    &[
                        p("Verhältnis", ":1", 1.0, 10.0, 2.0),
                        p("Schwelle", "dB", -60.0, 0.0, -24.0),
                        pl("Anstieg", "ms", 0.5, 200.0, 15.0),
                        pl("Abfall", "ms", 5.0, 1000.0, 150.0),
                        p("Max. Anhebung", "dB", 0.0, 24.0, 10.0),
                        p("Rauschgrenze", "dB", -80.0, -20.0, -55.0),
                    ]
                }
            }
            FxKind::AutoGain => {
                const {
                    &[
                        p("Ziel", "dB", -40.0, -6.0, -20.0),
                        p("Max. Anhebung", "dB", 0.0, 30.0, 12.0),
                        pl("Tempo", "s", 0.3, 10.0, 2.0),
                        p("Rauschgrenze", "dB", -80.0, -20.0, -50.0),
                    ]
                }
            }
            FxKind::Saturation => {
                const { &[p("Antrieb", "dB", 0.0, 30.0, 8.0), p("Anteil", "%", 0.0, 100.0, 40.0)] }
            }
            FxKind::Gain => const { &[p("Verstärkung", "dB", -30.0, 30.0, 0.0)] },
            FxKind::Limiter => {
                const { &[p("Obergrenze", "dB", -40.0, 0.0, -3.0), pl("Abfall", "ms", 5.0, 1000.0, 60.0)] }
            }
            FxKind::Thump => {
                const { &[p("Empfindlichkeit", "%", 0.0, 100.0, 50.0), p("Max. Absenkung", "dB", -40.0, 0.0, -30.0), pl("Bereich bis", "Hz", 80.0, 300.0, 200.0)] }
            }
            FxKind::GraphicEq => {
                const {
                    &[
                        p("31", "dB", -12.0, 12.0, 0.0),
                        p("63", "dB", -12.0, 12.0, 0.0),
                        p("125", "dB", -12.0, 12.0, 0.0),
                        p("250", "dB", -12.0, 12.0, 0.0),
                        p("500", "dB", -12.0, 12.0, 0.0),
                        p("1k", "dB", -12.0, 12.0, 0.0),
                        p("2k", "dB", -12.0, 12.0, 0.0),
                        p("4k", "dB", -12.0, 12.0, 0.0),
                        p("8k", "dB", -12.0, 12.0, 0.0),
                        p("16k", "dB", -12.0, 12.0, 0.0),
                    ]
                }
            }
            FxKind::Tilt => const { &[p("Dunkel bis hell", "dB", -12.0, 12.0, 0.0), pl("Drehpunkt", "Hz", 300.0, 3000.0, 900.0)] },
            FxKind::DynEq => {
                const {
                    &[
                        pl("Frequenz", "Hz", 60.0, 12000.0, 250.0),
                        pl("Schmalheit", "Q", 0.4, 8.0, 1.2),
                        p("Schwelle", "dB", -70.0, 0.0, -34.0),
                        p("Änderung", "dB", -18.0, 12.0, -8.0),
                        pl("Anstieg", "ms", 1.0, 200.0, 10.0),
                        pl("Abfall", "ms", 10.0, 1000.0, 150.0),
                    ]
                }
            }
            FxKind::ParamEq | FxKind::Invert | FxKind::Vst | FxKind::Echo => &[],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum BandKind {
    LowShelf,
    Peak,
    HighShelf,
    HighPass,
    LowPass,
    Notch,
    BandPass,
}

impl BandKind {
    pub const ALL: [BandKind; 7] = [
        BandKind::Peak,
        BandKind::LowShelf,
        BandKind::HighShelf,
        BandKind::HighPass,
        BandKind::LowPass,
        BandKind::Notch,
        BandKind::BandPass,
    ];
    pub fn name(self) -> &'static str {
        match self {
            BandKind::LowShelf => "Tiefen-Shelf",
            BandKind::Peak => "Glocke",
            BandKind::HighShelf => "Höhen-Shelf",
            BandKind::HighPass => "Hochpass",
            BandKind::LowPass => "Tiefpass",
            BandKind::Notch => "Kerbe",
            BandKind::BandPass => "Bandpass",
        }
    }
    pub fn has_gain(self) -> bool {
        matches!(self, BandKind::LowShelf | BandKind::Peak | BandKind::HighShelf)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Band {
    pub on: bool,
    pub kind: BandKind,
    pub freq: f32,
    pub gain: f32,
    pub q: f32,
}

impl Band {
    pub const fn new(kind: BandKind, freq: f32, gain: f32, q: f32) -> Self {
        Band { on: true, kind, freq, gain, q }
    }
}

pub const MAX_BANDS: usize = 12;

pub struct Tone {
    pub name: &'static str,
    pub hint: &'static str,
    /// Immer Tiefen, zwei Glocken, Höhen: So gleitet der Klang beim Umschalten ohne Knacksen
    pub bands: [Band; 4],
}

const fn tone(name: &'static str, hint: &'static str, low: (f32, f32), a: (f32, f32, f32), b: (f32, f32, f32), high: (f32, f32)) -> Tone {
    let bands = [
        Band::new(BandKind::LowShelf, low.0, low.1, 0.7),
        Band::new(BandKind::Peak, a.0, a.1, a.2),
        Band::new(BandKind::Peak, b.0, b.1, b.2),
        Band::new(BandKind::HighShelf, high.0, high.1, 0.7),
    ];
    Tone { name, hint, bands }
}

/// Klangprofile. Die Nummer wird gespeichert, neue deshalb nur hinten anfügen.
pub const TONES: [Tone; 9] = [
    tone("Neutral", "Klingt wie nach der Auto-Einrichtung, ohne Färbung.", (180.0, 0.0), (350.0, 0.0, 0.9), (3500.0, 0.0, 0.8), (8000.0, 0.0)),
    tone("Bass", "Tief und kräftig.", (190.0, 6.0), (420.0, -1.5, 0.9), (3500.0, 0.0, 0.8), (8000.0, -1.5)),
    tone("Warm", "Weich und angenehm, weniger Schärfe.", (260.0, 3.0), (500.0, 1.0, 0.8), (3500.0, -2.0, 0.8), (8000.0, -2.5)),
    tone("Klar", "Hell und gut verständlich, setzt sich im Spiel durch.", (200.0, -3.5), (350.0, -2.5, 0.9), (3500.0, 4.0, 0.8), (8500.0, 2.5)),
    tone("V-Shape", "Viel Bass und Höhen, zurückgenommene Mitten.", (180.0, 5.0), (900.0, -5.0, 0.6), (3500.0, 1.0, 0.8), (6500.0, 5.0)),
    tone("Radio", "Dicht und präsent wie im Studio.", (150.0, 4.0), (400.0, -3.5, 0.9), (4000.0, 3.0, 0.8), (10000.0, 2.5)),
    tone("Podcast", "Nah und ruhig, volle Stimme mit sanften Höhen.", (170.0, 3.0), (380.0, -2.0, 0.9), (2800.0, 2.0, 0.7), (9000.0, 0.5)),
    tone("Luftig", "Offen und leicht, viel Glanz ganz oben.", (180.0, -2.0), (450.0, -1.5, 0.8), (5000.0, 1.5, 0.7), (9500.0, 5.0)),
    tone("Kräftig", "Mehr Körper und Biss, gut für dünne Stimmen.", (220.0, 2.0), (280.0, 2.5, 0.8), (2500.0, 3.0, 0.9), (8000.0, 0.0)),
];

/// Startpunkte für den parametrischen EQ
pub const EQ_TEMPLATES: [(&str, [Band; 5]); 6] = {
    use BandKind::*;
    const fn t(low: (f32, f32), a: (f32, f32, f32), b: (f32, f32, f32), c: (f32, f32, f32), high: (f32, f32)) -> [Band; 5] {
        [
            Band::new(LowShelf, low.0, low.1, 0.7),
            Band::new(Peak, a.0, a.1, a.2),
            Band::new(Peak, b.0, b.1, b.2),
            Band::new(Peak, c.0, c.1, c.2),
            Band::new(HighShelf, high.0, high.1, 0.7),
        ]
    }
    [
        ("Gerade", t((110.0, 0.0), (300.0, 0.0, 1.0), (1000.0, 0.0, 1.0), (3500.0, 0.0, 1.0), (9000.0, 0.0))),
        ("Weniger Mulm", t((110.0, 0.0), (280.0, -5.0, 1.1), (500.0, -2.0, 1.2), (3500.0, 1.5, 0.9), (9000.0, 0.0))),
        ("Weniger Näseln", t((110.0, 0.0), (350.0, 0.0, 1.0), (1000.0, -5.0, 1.6), (3500.0, 1.0, 1.0), (9000.0, 0.0))),
        ("Mehr Verständlichkeit", t((130.0, -2.0), (300.0, -2.5, 1.0), (1800.0, 2.0, 1.0), (3800.0, 3.5, 0.9), (9000.0, 1.0))),
        ("Mehr Luft", t((110.0, 0.0), (300.0, -1.0, 1.0), (1000.0, 0.0, 1.0), (5500.0, 1.5, 0.8), (10000.0, 5.0))),
        ("Headset ausgleichen", t((160.0, 4.0), (900.0, -3.0, 1.0), (2800.0, -1.5, 1.4), (4500.0, 0.0, 1.0), (7000.0, 4.0))),
    ]
};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct VstCfg {
    pub path: String,
    /// Plugin-Zustand (Chunk oder Parameterliste)
    #[serde(default)]
    pub chunk: Vec<u8>,
    #[serde(default)]
    pub params: Vec<f32>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct FxSlot {
    pub id: u32,
    pub kind: FxKind,
    pub enabled: bool,
    #[serde(default)]
    pub p: Vec<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<Band>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst: Option<VstCfg>,
}

impl FxSlot {
    pub fn new(kind: FxKind) -> Self {
        let bands = if kind == FxKind::ParamEq {
            vec![
                Band::new(BandKind::LowShelf, 110.0, 0.0, 0.7),
                Band::new(BandKind::Peak, 300.0, 0.0, 1.0),
                Band::new(BandKind::Peak, 1000.0, 0.0, 1.0),
                Band::new(BandKind::Peak, 3500.0, 0.0, 1.0),
                Band::new(BandKind::HighShelf, 9000.0, 0.0, 0.7),
            ]
        } else {
            vec![]
        };
        FxSlot {
            id: 0,
            kind,
            enabled: true,
            p: kind.specs().iter().map(|s| s.default).collect(),
            bands,
            vst: (kind == FxKind::Vst).then(VstCfg::default),
        }
    }

    pub fn with(kind: FxKind, p: &[f32]) -> Self {
        let mut s = Self::new(kind);
        s.p[..p.len()].copy_from_slice(p);
        s
    }

    pub fn eq(bands: &[Band]) -> Self {
        let mut s = Self::new(FxKind::ParamEq);
        s.bands = bands.to_vec();
        s
    }

    /// Parameter auf Tabellenlänge und gültige Bereiche bringen (alte oder kaputte Configs).
    pub fn sanitize(&mut self) {
        sanitize_params(&mut self.p, self.kind.specs());
        self.bands.truncate(MAX_BANDS);
        for b in &mut self.bands {
            b.freq = finite(b.freq, 1000.0).clamp(20.0, 20000.0);
            b.gain = finite(b.gain, 0.0).clamp(-24.0, 24.0);
            b.q = finite(b.q, 1.0).clamp(0.1, 20.0);
        }
        if self.kind == FxKind::Vst && self.vst.is_none() {
            self.vst = Some(VstCfg::default());
        }
    }
}

fn finite(v: f32, d: f32) -> f32 {
    if v.is_finite() { v } else { d }
}

fn sanitize_params(p: &mut Vec<f32>, specs: &[ParamSpec]) {
    p.truncate(specs.len());
    for (i, s) in specs.iter().enumerate() {
        if i >= p.len() {
            p.push(s.default);
        } else {
            p[i] = finite(p[i], s.default).clamp(s.min, s.max);
        }
    }
}

// ---------------------------------------------------------------- Ketten-Presets

pub fn builtin_chains() -> Vec<(&'static str, Vec<FxSlot>)> {
    use BandKind::*;
    use FxKind::*;
    vec![
        (
            "Sprache klar",
            vec![
                FxSlot::with(LowCut, &[85.0]),
                FxSlot::with(Denoise, &[90.0, 0.0]),
                FxSlot::eq(&[
                    Band::new(LowShelf, 110.0, 0.0, 0.7),
                    Band::new(Peak, 280.0, -2.5, 1.1),
                    Band::new(Peak, 3500.0, 2.0, 0.9),
                    Band::new(HighShelf, 9000.0, 1.5, 0.7),
                ]),
                FxSlot::with(Compressor, &[3.0, -24.0, 8.0, 120.0, 8.0, 5.0]),
                FxSlot::with(Limiter, &[-3.0, 60.0]),
            ],
        ),
        (
            "Radio / Podcast",
            vec![
                FxSlot::with(LowCut, &[70.0]),
                FxSlot::with(Expander, &[2.0, -46.0, 5.0, 150.0, -24.0]),
                FxSlot::eq(&[
                    Band::new(LowShelf, 130.0, 3.5, 0.7),
                    Band::new(Peak, 320.0, -3.5, 1.2),
                    Band::new(Peak, 4000.0, 2.5, 0.9),
                    Band::new(HighShelf, 10000.0, 3.0, 0.7),
                ]),
                FxSlot::with(DeEsser, &[6200.0, -38.0, -9.0]),
                FxSlot::with(Compressor, &[4.0, -28.0, 6.0, 140.0, 10.0, 8.0]),
                FxSlot::with(Saturation, &[6.0, 25.0]),
                FxSlot::with(Limiter, &[-2.0, 60.0]),
            ],
        ),
        (
            "Laute Tastatur",
            vec![
                FxSlot::with(LowCut, &[100.0]),
                FxSlot::with(Denoise, &[100.0, 55.0]),
                FxSlot::with(Gate, &[-44.0, -50.0, 3.0, 180.0, 120.0, -80.0]),
                FxSlot::with(Compressor, &[2.5, -22.0, 8.0, 120.0, 8.0, 4.0]),
                FxSlot::with(Limiter, &[-3.0, 60.0]),
            ],
        ),
        (
            "Headset aufwerten",
            vec![
                FxSlot::with(LowCut, &[90.0]),
                FxSlot::with(Denoise, &[100.0, 0.0]),
                FxSlot::eq(&[
                    Band::new(LowShelf, 160.0, 4.0, 0.7),
                    Band::new(Peak, 900.0, -3.0, 1.0),
                    Band::new(Peak, 2800.0, -1.5, 1.4),
                    Band::new(HighShelf, 7000.0, 4.0, 0.7),
                ]),
                FxSlot::with(Compressor, &[3.0, -24.0, 6.0, 110.0, 8.0, 5.0]),
                FxSlot::with(Limiter, &[-3.0, 60.0]),
            ],
        ),
        ("Leer", vec![]),
    ]
}

// ---------------------------------------------------------------- Konfiguration

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct DevRef {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TalkMode {
    #[default]
    Open,
    PushToTalk,
    PushToMute,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ChannelPick {
    #[default]
    Mix,
    Left,
    Right,
}

/// Tastenkombination als virtuelle Tastencodes; leer = nicht belegt.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
#[serde(transparent)]
pub struct Hotkey(pub Vec<u8>);

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct MicCfg {
    pub id: u32,
    pub device: DevRef,
    pub enabled: bool,
    pub muted: bool,
    pub chain_on: bool,
    pub chain: Vec<FxSlot>,
    /// None = Hauptausgang
    pub output: Option<DevRef>,
    pub monitor: bool,
    pub monitor_db: f32,
    pub channel: ChannelPick,
    /// Windows-eigene Klangverbesserungen zulassen. Normalerweise aus: "Voice Clarity" schaltet sonst in
    /// Pausen stumm und schneidet Geflüstertes ab. Ersetzt das frühere `raw`, das ab Werk aus war.
    pub windows_fx: bool,
    pub talk: TalkMode,
    pub talk_key: Hotkey,
    pub mute_key: Hotkey,
    /// Nur beim PC-Ton: Discord und TeamSpeak weglassen, sonst hören sich die Freunde selbst
    pub skip_chat: bool,
    /// Nur beim PC-Ton: von diesem Lautsprecher, None = von allen
    pub speaker: Option<DevRef>,
}

/// Kennung der Quelle "PC-Ton": was aus den Lautsprechern kommt, wird wie ein Mikro behandelt
pub const PC_ID: &str = "pc-ton";

impl MicCfg {
    pub fn is_pc(&self) -> bool {
        self.device.id == PC_ID
    }
}

impl Default for MicCfg {
    fn default() -> Self {
        MicCfg {
            id: 0,
            device: DevRef::default(),
            enabled: false,
            muted: false,
            chain_on: true,
            chain: vec![],
            output: None,
            monitor: false,
            monitor_db: 0.0,
            channel: ChannelPick::Mix,
            windows_fx: false,
            talk: TalkMode::Open,
            talk_key: Hotkey::default(),
            mute_key: Hotkey::default(),
            skip_chat: true,
            speaker: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct SoundCfg {
    pub id: u32,
    pub name: String,
    pub path: String,
    pub gain_db: f32,
    pub looped: bool,
    pub key: Hotkey,
    /// Ausschnitt in Sekunden, `end` 0 = bis zum Schluss
    pub start: f32,
    pub end: f32,
    pub fade_in: f32,
    pub fade_out: f32,
}

impl Default for SoundCfg {
    fn default() -> Self {
        SoundCfg { id: 0, name: String::new(), path: String::new(), gain_db: 0.0, looped: false, key: Hotkey::default(), start: 0.0, end: 0.0, fade_in: 0.0, fade_out: 0.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ChainPreset {
    pub name: String,
    pub chain: Vec<FxSlot>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum RuleAct {
    Tone(usize),
    Preset(String),
}

/// Solange dieses Programm läuft, gilt ein anderer Klang
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct AppRule {
    pub on: bool,
    /// Dateiname in Kleinbuchstaben, zum Beispiel "obs64.exe"
    pub exe: String,
    pub act: RuleAct,
}

/// Die gerade wirkende Regel und die Ketten von vorher. Wird gespeichert, damit auch nach einem
/// Absturz wieder alles beim Alten ist.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ActiveRule {
    pub exe: String,
    pub act: RuleAct,
    pub saved: Vec<(u32, Vec<FxSlot>)>,
}

/// Wann ein Teil der Stumm-Anzeige zu sehen ist
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum OverlayWhen {
    #[default]
    Muted,
    /// Nur kurz beim Umschalten
    Change,
    Always,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayPart {
    pub on: bool,
    pub when: OverlayWhen,
    /// Größe bzw. Dicke in Prozent
    pub size: f32,
    /// Länge der Leiste in Prozent der Bildschirmbreite
    pub len: f32,
    /// Lage in Prozent, siehe `overlay::place`
    pub x: f32,
    pub y: f32,
    /// Windows-Name des Bildschirms, leer = Hauptbildschirm
    pub screen: String,
}

impl Default for OverlayPart {
    fn default() -> Self {
        OverlayPart { on: false, when: OverlayWhen::Muted, size: 100.0, len: 100.0, x: 99.0, y: 2.0, screen: String::new() }
    }
}

/// Stumm-Anzeige über allen Fenstern
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayCfg {
    pub on: bool,
    pub key: Hotkey,
    /// Schild, Symbol, Leiste
    pub parts: [OverlayPart; 3],
    pub alpha: f32,
    /// Dauer beim Umschalten in Sekunden
    pub secs: f32,
    /// Warnen, wenn man stumm redet
    pub warn: bool,
    /// In Aufnahmen und Streams unsichtbar
    pub hide_capture: bool,
}

impl Default for OverlayCfg {
    fn default() -> Self {
        let part = OverlayPart::default;
        OverlayCfg {
            on: false,
            key: Hotkey::default(),
            parts: [OverlayPart { on: true, ..part() }, OverlayPart { y: 8.0, ..part() }, OverlayPart { x: 50.0, y: 0.0, ..part() }],
            alpha: 95.0,
            secs: 1.5,
            warn: true,
            hide_capture: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    pub mics: Vec<MicCfg>,
    pub main_out: Option<DevRef>,
    pub cable: CableCfg,
    pub monitor_out: Option<DevRef>,
    pub sounds: Vec<SoundCfg>,
    pub sounds_out_db: f32,
    pub sounds_mon_db: f32,
    /// Mikros absenken, solange ein Sound läuft (dB, 0 = aus)
    pub duck_db: f32,
    pub mute_all: bool,
    pub mute_all_key: Hotkey,
    pub stop_sounds_key: Hotkey,
    pub mute_beep: bool,
    pub overlay: OverlayCfg,
    pub guard: GuardCfg,
    pub remote: RemoteCfg,
    pub chain_presets: Vec<ChainPreset>,
    pub rules: Vec<AppRule>,
    pub rule: Option<ActiveRule>,
    /// Neue Versionen im Hintergrund laden und beim nächsten Start einspielen
    pub auto_update: bool,
    pub start_hidden: bool,
    /// Zusätzlicher Puffer in ms; höher = stabiler, niedriger = weniger Verzögerung
    pub safety_ms: f32,
    pub next_id: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            mics: vec![],
            main_out: None,
            cable: CableCfg::default(),
            monitor_out: None,
            sounds: vec![],
            sounds_out_db: -6.0,
            sounds_mon_db: -12.0,
            duck_db: 0.0,
            mute_all: false,
            mute_all_key: Hotkey::default(),
            stop_sounds_key: Hotkey::default(),
            mute_beep: true,
            overlay: OverlayCfg::default(),
            guard: GuardCfg::default(),
            remote: RemoteCfg::default(),
            chain_presets: vec![],
            rules: vec![],
            rule: None,
            auto_update: true,
            start_hidden: false,
            safety_ms: 10.0,
            next_id: 1,
        }
    }
}

/// Mikro-Wächter
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct GuardCfg {
    pub on: bool,
    pub gone: bool,
    pub silent: bool,
    pub loud: bool,
    pub beep: bool,
}

impl Default for GuardCfg {
    fn default() -> Self {
        GuardCfg { on: true, gone: true, silent: true, loud: true, beep: true }
    }
}

/// Fernbedienung über das Netzwerk. Handy und Stream Deck haben getrennte Schlüssel,
/// der des Stream Decks gilt nur auf diesem PC.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct RemoteCfg {
    pub phone: bool,
    pub deck: bool,
    pub port: u16,
    pub phone_key: String,
    pub deck_key: String,
}

impl Default for RemoteCfg {
    fn default() -> Self {
        RemoteCfg { phone: false, deck: false, port: 47370, phone_key: String::new(), deck_key: String::new() }
    }
}

/// Was MicTool an VB-CABLE und den Standardgeräten ändern darf und wie es vorher war
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct CableCfg {
    pub auto: bool,
    /// Das virtuelle Mikrofon als Windows-Standard setzen
    pub default_mic: bool,
    pub undo: CableUndo,
    /// Zuletzt gesehene Standardgeräte, die kein Kabel sind (je Windows-Rolle)
    pub last_in: [String; 3],
    pub last_out: [String; 3],
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct CableUndo {
    pub names: Vec<(String, String)>,
    pub hidden: Vec<String>,
    /// Kabel, bei denen die Standardgeräte schon geregelt sind
    pub done: Vec<String>,
    /// MicTool hat das Standard-Mikrofon umgestellt
    pub default_set: bool,
}

impl Default for CableCfg {
    fn default() -> Self {
        CableCfg { auto: true, default_mic: true, undo: Default::default(), last_in: Default::default(), last_out: Default::default() }
    }
}

impl Config {
    pub fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Setzt eine Kette auf ein Mikro und vergibt frische IDs, damit keine Effekt-Instanzen geteilt werden.
    pub fn assign_chain(&mut self, mic: usize, mut chain: Vec<FxSlot>) {
        for s in &mut chain {
            s.id = self.new_id();
        }
        self.mics[mic].chain = chain;
    }

    /// Nimmt den PC-Ton als weitere Quelle auf und gibt deren ID zurück
    pub fn add_pc(&mut self) -> u32 {
        if let Some(m) = self.mics.iter().find(|m| m.is_pc()) {
            return m.id;
        }
        let id = self.new_id();
        let device = DevRef { id: PC_ID.into(), name: "PC-Ton".into() };
        self.mics.push(MicCfg { id, device, enabled: true, ..Default::default() });
        // Unter die Stimme gelegt, und ohne Filter, die für Sprache gedacht sind
        self.assign_chain(self.mics.len() - 1, vec![FxSlot::with(FxKind::Gain, &[-12.0]), FxSlot::with(FxKind::Limiter, &[])]);
        id
    }

    /// Das Klangprofil des Mikros. Fehlt es in der Kette, kommt es vor die Lautstärkeregelung.
    pub fn tone_mut(&mut self, mic: usize) -> &mut FxSlot {
        let id = self.next_id;
        let c = &mut self.mics[mic].chain;
        let at = c.iter().position(|s| s.kind == FxKind::Tone).unwrap_or_else(|| {
            use FxKind::*;
            let at = c.iter().position(|s| matches!(s.kind, DeEsser | Compressor | UpwardCompressor | AutoGain | Limiter)).unwrap_or(c.len());
            c.insert(at, FxSlot { id, ..FxSlot::new(Tone) });
            self.next_id += 1;
            at
        });
        &mut c[at]
    }

    /// Lädt ein eigenes oder mitgeliefertes Preset
    pub fn load_chain(&mut self, mic: usize, name: &str) {
        let own = self.chain_presets.iter().find(|p| p.name == name).map(|p| p.chain.clone());
        if let Some(c) = own.or_else(|| builtin_chains().into_iter().find(|(n, _)| *n == name).map(|(_, c)| c)) {
            self.assign_chain(mic, c);
        }
    }

    /// Der Nutzer hat selbst eine neue Kette gewählt: Die soll bleiben, auch wenn das Programm der Regel endet.
    pub fn own_choice(&mut self, mic: usize) {
        let id = self.mics[mic].id;
        if let Some(r) = self.rule.as_mut().filter(|r| matches!(r.act, RuleAct::Preset(_))) {
            r.saved.retain(|(m, _)| *m != id);
        }
    }

    /// Stellt zurück, was die aktive Regel geändert hat
    pub fn end_rule(&mut self) {
        let Some(r) = self.rule.take() else { return };
        for (id, old) in r.saved {
            let Some(i) = self.mics.iter().position(|m| m.id == id) else { continue };
            if matches!(r.act, RuleAct::Preset(_)) {
                self.mics[i].chain = old;
            } else if let Some(now) = self.mics[i].chain.iter_mut().find(|s| s.kind == FxKind::Tone) {
                // Nur das Profil zurück: alles andere, was inzwischen verstellt wurde, bleibt
                match old.into_iter().find(|s| s.kind == FxKind::Tone) {
                    Some(t) => (now.p, now.enabled) = (t.p, t.enabled),
                    None => now.p[0] = 0.0,
                }
            }
        }
    }

    /// Passt den Klang an die laufenden Programme an. Bei mehreren Treffern zählt die oberste Regel.
    /// Liefert true, wenn sich etwas geändert hat.
    pub fn follow_apps(&mut self, running: &std::collections::HashSet<String>) -> bool {
        let want = self.rules.iter().find(|r| r.on && running.contains(&r.exe)).cloned();
        if self.rule.as_ref().map(|r| (&r.exe, &r.act)) == want.as_ref().map(|r| (&r.exe, &r.act)) {
            return false;
        }
        self.end_rule();
        if let Some(w) = want {
            let mut saved = vec![];
            for i in (0..self.mics.len()).filter(|i| self.mics[*i].enabled && !self.mics[*i].is_pc()).collect::<Vec<_>>() {
                saved.push((self.mics[i].id, self.mics[i].chain.clone()));
                match &w.act {
                    RuleAct::Tone(k) => {
                        let t = self.tone_mut(i);
                        (t.p[0], t.enabled) = (*k as f32, true);
                    }
                    RuleAct::Preset(n) => self.load_chain(i, n),
                }
            }
            self.rule = Some(ActiveRule { exe: w.exe, act: w.act, saved });
        }
        true
    }

    /// Fassung zum Sichern: ohne das, was nur für diesen PC und diesen Moment gilt
    pub fn for_backup(&self) -> Config {
        let mut c = self.clone();
        c.end_rule();
        c.cable = CableCfg { auto: c.cable.auto, default_mic: c.cable.default_mic, ..Default::default() };
        c.mute_all = false;
        // Die Schlüssel gehören nicht in eine Datei, die man vielleicht weitergibt
        c.remote = RemoteCfg::default();
        c
    }

    /// Übernimmt eine Sicherung. Der Zustand von VB-CABLE auf diesem PC bleibt.
    pub fn restore(&mut self, mut new: Config) {
        new.sanitize();
        new.rule = None;
        new.remote = self.remote.clone();
        new.cable = CableCfg { auto: new.cable.auto, default_mic: new.cable.default_mic, ..self.cable.clone() };
        // Ein Plugin ist ein Programm: aus einer Sicherung nur von einem lokalen Laufwerk laden, nie aus dem Netz
        let local = |p: &str| p.as_bytes().first().is_some_and(|c| c.is_ascii_alphabetic()) && p[1..].starts_with(":\\");
        let chains = new.mics.iter_mut().map(|m| &mut m.chain).chain(new.chain_presets.iter_mut().map(|p| &mut p.chain));
        for v in chains.flatten().filter_map(|s| s.vst.as_mut()).filter(|v| !local(&v.path)) {
            *v = VstCfg::default();
        }
        *self = new;
    }

    /// Kommt von keinem aktiven Mikro etwas durch? Der PC-Ton zählt nur, wenn sonst nichts an ist.
    pub fn all_muted(&self) -> bool {
        let voice = self.mics.iter().any(|m| m.enabled && !m.is_pc());
        let mut on = self.mics.iter().filter(|m| m.enabled && !(voice && m.is_pc())).peekable();
        self.mute_all || (on.peek().is_some() && on.all(|m| m.muted))
    }

    pub fn sanitize(&mut self) {
        let mut max = 0;
        for m in &mut self.mics {
            max = max.max(m.id);
            m.monitor_db = finite(m.monitor_db, 0.0).clamp(-40.0, 12.0);
            for s in &mut m.chain {
                s.sanitize();
                max = max.max(s.id);
            }
        }
        for s in &mut self.sounds {
            max = max.max(s.id);
            s.gain_db = finite(s.gain_db, 0.0).clamp(-40.0, 12.0);
            for t in [&mut s.start, &mut s.end] {
                *t = finite(*t, 0.0).clamp(0.0, 900.0);
            }
            for t in [&mut s.fade_in, &mut s.fade_out] {
                *t = finite(*t, 0.0).clamp(0.0, 10.0);
            }
        }
        for c in &mut self.chain_presets {
            c.chain.iter_mut().for_each(FxSlot::sanitize);
        }
        for r in &mut self.rules {
            r.exe = r.exe.trim().to_lowercase();
        }
        for s in self.rule.iter_mut().flat_map(|r| &mut r.saved).flat_map(|(_, c)| c) {
            s.sanitize();
            max = max.max(s.id);
        }
        self.sounds_out_db = finite(self.sounds_out_db, -6.0).clamp(-40.0, 12.0);
        self.sounds_mon_db = finite(self.sounds_mon_db, -12.0).clamp(-40.0, 12.0);
        self.duck_db = finite(self.duck_db, 0.0).clamp(-40.0, 0.0);
        let r = &mut self.remote;
        if r.port < 1024 {
            r.port = RemoteCfg::default().port;
        }
        // Ohne ordentlichen Schlüssel bleibt der Zugang zu
        for (on, key) in [(&mut r.phone, &mut r.phone_key), (&mut r.deck, &mut r.deck_key)] {
            if key.len() < 32 || !key.bytes().all(|b| b.is_ascii_alphanumeric()) {
                key.clear();
                *on = false;
            }
        }
        let o = &mut self.overlay;
        o.alpha = finite(o.alpha, 95.0).clamp(20.0, 100.0);
        o.secs = finite(o.secs, 1.5).clamp(0.5, 10.0);
        for p in &mut o.parts {
            p.size = finite(p.size, 100.0).clamp(50.0, 300.0);
            p.len = finite(p.len, 100.0).clamp(5.0, 100.0);
            p.x = finite(p.x, 99.0).clamp(0.0, 100.0);
            p.y = finite(p.y, 2.0).clamp(0.0, 100.0);
        }
        self.safety_ms = finite(self.safety_ms, 10.0).clamp(0.0, 80.0);
        self.next_id = self.next_id.max(max + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_and_sanitize() {
        let mut c = Config::default();
        c.mics.push(MicCfg { id: 7, ..Default::default() });
        let (_, chain) = builtin_chains().remove(1);
        c.assign_chain(0, chain);
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(c, back);

        // Fehlende Felder, Reste älterer Versionen, zu kurze Parameter und Ausreißer dürfen nicht stören
        let mut c: Config = serde_json::from_str(
            r#"{"voice_presets":[{"on":true}],"mics":[{"id":3,"raw":false,"voice":{"on":true,"p":[1.0]},"ai":{"on":true},"chain":[{"id":9,"kind":"Gate","enabled":true,"p":[-999.0]}]}]}"#,
        )
        .unwrap();
        c.sanitize();
        let s = &c.mics[0].chain[0];
        assert_eq!(s.p.len(), FxKind::Gate.specs().len());
        assert_eq!(s.p[0], -80.0);
        assert!(c.next_id > 9);
        assert!(!c.mics[0].windows_fx, "alte Einstellungen bekommen das Rohsignal");
    }

    #[test]
    fn tone_goes_before_the_dynamics_and_only_once() {
        let mut c = Config::default();
        c.mics.push(MicCfg::default());
        let (_, chain) = builtin_chains().remove(0);
        c.assign_chain(0, chain);
        c.tone_mut(0).p[0] = 4.0;
        assert_eq!(c.tone_mut(0).p[0], 4.0);
        let kinds: Vec<_> = c.mics[0].chain.iter().map(|s| s.kind).collect();
        assert_eq!(kinds[2..], [FxKind::ParamEq, FxKind::Tone, FxKind::Compressor, FxKind::Limiter]);
        let mut ids: Vec<_> = c.mics[0].chain.iter().map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 6);
    }

    #[test]
    fn all_muted_needs_every_active_mic() {
        let mut c = Config::default();
        assert!(!c.all_muted(), "ohne Mikro ist nichts stumm");
        c.mics = vec![MicCfg { enabled: true, muted: true, ..Default::default() }, MicCfg::default()];
        c.mics[1].enabled = false;
        assert!(c.all_muted());
        c.mics[1].enabled = true;
        assert!(!c.all_muted());
        c.mute_all = true;
        assert!(c.all_muted());
        // Läuft nur noch der PC-Ton, ist die Stimme trotzdem stumm
        c.mute_all = false;
        c.mics[1].muted = true;
        let pc = c.add_pc();
        assert!(c.all_muted() && !c.mics[2].muted && c.mics[2].skip_chat);
        assert_eq!((c.add_pc(), c.mics.len()), (pc, 3), "nur einmal");
        c.mics[0].muted = false;
        c.mics[2].muted = true;
        assert!(!c.all_muted());
        c.mute_all = true;
        c.overlay.parts[0].x = f32::NAN;
        c.overlay.parts[1].size = 9e9;
        c.sanitize();
        assert_eq!((c.overlay.parts[0].x, c.overlay.parts[1].size), (99.0, 300.0));
    }

    #[test]
    fn rules_switch_and_restore() {
        let on = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<std::collections::HashSet<_>>();
        let mut c = Config::default();
        c.mics.push(MicCfg { id: 50, enabled: true, ..Default::default() });
        c.next_id = 51;
        c.load_chain(0, "Sprache klar");
        c.tone_mut(0).p[0] = 2.0;
        let start = c.mics[0].chain.clone();
        c.rules = vec![
            AppRule { on: true, exe: "spiel.exe".into(), act: RuleAct::Tone(3) },
            AppRule { on: true, exe: "obs64.exe".into(), act: RuleAct::Preset("Radio / Podcast".into()) },
        ];
        assert!(!c.follow_apps(&on(&["explorer.exe"])));
        assert!(c.follow_apps(&on(&["spiel.exe", "obs64.exe"])), "die oberste Regel gewinnt");
        assert_eq!(c.tone_mut(0).p[0], 3.0);
        c.mics[0].chain[0].p[0] = 123.0;
        assert!(c.follow_apps(&on(&["obs64.exe"])));
        assert_eq!(c.mics[0].chain.len(), 7);
        assert_eq!(c.for_backup().mics[0].chain[0].p[0], 123.0, "gesichert wird der eigene Klang");
        assert!(c.follow_apps(&on(&[])));
        let mut want = start;
        want[0].p[0] = 123.0;
        assert_eq!(c.mics[0].chain, want, "Klangprofil zurück, eigene Änderung bleibt");
        // Selbst gewählte Kette bleibt nach dem Ende bestehen
        c.follow_apps(&on(&["obs64.exe"]));
        c.load_chain(0, "Leer");
        c.own_choice(0);
        c.follow_apps(&on(&[]));
        assert!(c.mics[0].chain.is_empty() && c.rule.is_none());
    }

    #[test]
    fn backup_keeps_this_pcs_cable_and_refuses_network_plugins() {
        let mut here = Config::default();
        here.cable.undo.default_set = true;
        let mut b = Config { mute_all: true, ..Default::default() };
        b.mics.push(MicCfg::default());
        for p in ["C:\\VST\\gut.dll", "\\\\fremd\\x.dll", "http://x/y.dll", "ä:\\x.dll", ""] {
            let mut s = FxSlot::new(FxKind::Vst);
            s.vst = Some(VstCfg { path: p.into(), ..Default::default() });
            b.mics[0].chain.push(s);
        }
        here.restore(b.for_backup());
        assert!(here.cable.undo.default_set && !here.mute_all);
        let p: Vec<_> = here.mics[0].chain.iter().map(|s| s.vst.as_ref().unwrap().path.as_str()).collect();
        assert_eq!(p, ["C:\\VST\\gut.dll", "", "", "", ""]);
    }

    #[test]
    fn presets_are_within_spec() {
        for (_, chain) in builtin_chains() {
            for s in chain {
                let mut t = s.clone();
                t.sanitize();
                assert_eq!(s, t);
            }
        }
    }
}
