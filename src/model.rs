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
}

impl FxKind {
    pub const ALL: [FxKind; 17] = [
        FxKind::Denoise,
        FxKind::Gate,
        FxKind::Expander,
        FxKind::LowCut,
        FxKind::Hum,
        FxKind::Eq3,
        FxKind::ParamEq,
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
            FxKind::ParamEq | FxKind::Invert | FxKind::Vst => &[],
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
}

impl BandKind {
    pub const ALL: [BandKind; 6] = [
        BandKind::Peak,
        BandKind::LowShelf,
        BandKind::HighShelf,
        BandKind::HighPass,
        BandKind::LowPass,
        BandKind::Notch,
    ];
    pub fn name(self) -> &'static str {
        match self {
            BandKind::LowShelf => "Tiefen-Shelf",
            BandKind::Peak => "Glocke",
            BandKind::HighShelf => "Höhen-Shelf",
            BandKind::HighPass => "Hochpass",
            BandKind::LowPass => "Tiefpass",
            BandKind::Notch => "Kerbe",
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
pub const TONES: [Tone; 6] = [
    tone("Neutral", "Klingt wie nach der Auto-Einrichtung, ohne Färbung.", (180.0, 0.0), (350.0, 0.0, 0.9), (3500.0, 0.0, 0.8), (8000.0, 0.0)),
    tone("Bass", "Tief und kräftig.", (190.0, 6.0), (420.0, -1.5, 0.9), (3500.0, 0.0, 0.8), (8000.0, -1.5)),
    tone("Warm", "Weich und angenehm, weniger Schärfe.", (260.0, 3.0), (500.0, 1.0, 0.8), (3500.0, -2.0, 0.8), (8000.0, -2.5)),
    tone("Klar", "Hell und gut verständlich, setzt sich im Spiel durch.", (200.0, -3.5), (350.0, -2.5, 0.9), (3500.0, 4.0, 0.8), (8500.0, 2.5)),
    tone("V-Shape", "Viel Bass und Höhen, zurückgenommene Mitten.", (180.0, 5.0), (900.0, -5.0, 0.6), (3500.0, 1.0, 0.8), (6500.0, 5.0)),
    tone("Radio", "Dicht und präsent wie im Studio.", (150.0, 4.0), (400.0, -3.5, 0.9), (4000.0, 3.0, 0.8), (10000.0, 2.5)),
];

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
}

impl Default for SoundCfg {
    fn default() -> Self {
        SoundCfg { id: 0, name: String::new(), path: String::new(), gain_db: 0.0, looped: false, key: Hotkey::default() }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ChainPreset {
    pub name: String,
    pub chain: Vec<FxSlot>,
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
    pub chain_presets: Vec<ChainPreset>,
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
            chain_presets: vec![],
            start_hidden: false,
            safety_ms: 10.0,
            next_id: 1,
        }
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
        }
        for c in &mut self.chain_presets {
            c.chain.iter_mut().for_each(FxSlot::sanitize);
        }
        self.sounds_out_db = finite(self.sounds_out_db, -6.0).clamp(-40.0, 12.0);
        self.sounds_mon_db = finite(self.sounds_mon_db, -12.0).clamp(-40.0, 12.0);
        self.duck_db = finite(self.duck_db, 0.0).clamp(-40.0, 0.0);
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
