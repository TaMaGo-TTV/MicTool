//! Mikro-Wächter: merkt, wenn ein laufendes Mikro plötzlich weg ist, nichts mehr liefert oder dauernd übersteuert.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Alert {
    Gone,
    Silent,
    Loud,
}

impl Alert {
    /// Kurz für die Anzeige über dem Spiel, dazu ein Rat fürs Fenster
    pub fn text(self, mic: &str) -> (String, &'static str) {
        match self {
            Alert::Gone => (format!("{mic}: nicht mehr verbunden"), "Steckt das Kabel noch, ist es eingeschaltet?"),
            Alert::Silent => (format!("{mic}: kein Ton mehr"), "Ist es am Gerät selbst stummgeschaltet?"),
            Alert::Loud => (format!("{mic}: übersteuert"), "Geh etwas weiter weg oder stell in Windows den Eingangspegel niedriger."),
        }
    }
}

/// Was seit dem letzten Mal vom Mikro kam
#[derive(Clone, Copy)]
pub struct Seen {
    pub running: bool,
    pub peak: f32,
    pub clipped: bool,
    /// In MicTool stumm: dann stören weder Stille noch Übersteuern
    pub muted: bool,
}

/// Darunter liefert ein Mikro nicht einmal mehr Eigenrauschen (-96 dB, kleinster Schritt bei 16 Bit)
const DEAD: f32 = 1.6e-5;
const GONE: Duration = Duration::from_secs(3);
const SILENT: Duration = Duration::from_secs(15);
/// Für Mikros, die in Sprechpausen von selbst ganz still werden
const SILENT_GATED: Duration = Duration::from_secs(180);
const LOUD_WINDOW: Duration = Duration::from_secs(20);
const LOUD_COUNT: usize = 6;
const LOUD_AGAIN: Duration = Duration::from_secs(300);

/// Zustand eines Mikros. `tick` etwa einmal pro Sekunde rufen.
#[derive(Default)]
pub struct Watch {
    last: Option<Instant>,
    /// Lief schon einmal mit Ton, erst dann kann etwas "plötzlich" fehlen
    heard: bool,
    gone: Option<Instant>,
    silent: Option<Instant>,
    told: bool,
    /// So oft war es kurz völlig still und kam von selbst wieder
    gaps: u32,
    loud: Vec<Instant>,
    loud_told: Option<Instant>,
}

impl Watch {
    pub fn tick(&mut self, now: Instant, s: Seen) -> Option<Alert> {
        // Nach dem Ruhezustand zählt die verschlafene Zeit nicht
        if self.last.replace(now).is_some_and(|t| now - t > Duration::from_secs(6)) {
            (self.gone, self.silent) = (None, None);
            self.loud.clear();
        }
        if !s.running {
            self.silent = None;
            self.loud.clear();
            let since = *self.gone.get_or_insert(now);
            if self.heard && now - since >= GONE {
                // Erst wieder melden, wenn es zwischendurch da war
                self.heard = false;
                return Some(Alert::Gone);
            }
            return None;
        }
        self.gone = None;

        if s.peak > DEAD {
            self.heard = true;
            self.told = false;
            if self.silent.take().is_some_and(|t| now - t >= Duration::from_secs(2)) {
                self.gaps += 1;
            }
        } else if s.muted {
            self.silent = None;
        } else {
            let since = *self.silent.get_or_insert(now);
            let limit = if self.gaps >= 3 { SILENT_GATED } else { SILENT };
            if self.heard && !self.told && now - since >= limit {
                self.told = true;
                return Some(Alert::Silent);
            }
        }

        if s.clipped && !s.muted {
            self.loud.push(now);
        }
        self.loud.retain(|t| now - *t < LOUD_WINDOW);
        if self.loud.len() >= LOUD_COUNT && self.loud_told.is_none_or(|t| now - t >= LOUD_AGAIN) {
            self.loud_told = Some(now);
            self.loud.clear();
            return Some(Alert::Loud);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: Seen = Seen { running: true, peak: 0.01, clipped: false, muted: false };
    const DEAD_AIR: Seen = Seen { peak: 0.0, ..OK };

    /// Spielt Abschnitte (Dauer in Sekunden, was ankommt) durch und liefert Zeitpunkt und Art der Meldungen
    fn play(parts: &[(u64, Seen)]) -> Vec<(u64, Alert)> {
        let (mut w, t0, mut t, mut out) = (Watch::default(), Instant::now(), 0, vec![]);
        for (n, s) in parts {
            for _ in 0..*n {
                out.extend(w.tick(t0 + Duration::from_secs(t), *s).map(|a| (t, a)));
                t += 1;
            }
        }
        out
    }

    #[test]
    fn unplugging_is_reported_once() {
        let off = Seen { running: false, peak: 0.0, ..OK };
        assert_eq!(play(&[(5, OK), (60, off)]), [(8, Alert::Gone)]);
        assert_eq!(play(&[(5, OK), (2, off), (20, OK)]), [], "kurzes Umstecken stört nicht");
        assert_eq!(play(&[(60, off)]), [], "war nie da");
        assert_eq!(play(&[(5, OK), (10, off), (5, OK), (10, off)]).len(), 2);
    }

    #[test]
    fn dead_air_is_reported_but_not_pauses() {
        assert_eq!(play(&[(5, OK), (60, DEAD_AIR)]), [(20, Alert::Silent)]);
        assert_eq!(play(&[(60, DEAD_AIR)]), [], "lieferte noch nie Ton");
        assert_eq!(play(&[(5, OK), (60, Seen { muted: true, ..DEAD_AIR })]), []);
        // Leises Rauschen ist kein Ausfall
        assert_eq!(play(&[(5, OK), (60, Seen { peak: 5e-5, ..OK })]), []);
        // Ein Headset mit eigenem Gate wird in Pausen ganz still: daran gewöhnt sich der Wächter
        let gate = [(5, OK), (4, DEAD_AIR), (5, OK), (4, DEAD_AIR), (5, OK), (4, DEAD_AIR), (5, OK)];
        assert_eq!(play(&[&gate[..], &[(100, DEAD_AIR)]].concat()), []);
        assert_eq!(play(&[&gate[..], &[(200, DEAD_AIR)]].concat()).len(), 1);
    }

    #[test]
    fn constant_clipping_is_reported_but_not_a_shout() {
        let clip = Seen { peak: 1.0, clipped: true, ..OK };
        assert_eq!(play(&[(5, OK), (3, clip), (60, OK)]), []);
        assert_eq!(play(&[(5, OK), (100, clip)]), [(10, Alert::Loud)], "nicht alle paar Sekunden");
        assert_eq!(play(&[(5, OK), (60, Seen { muted: true, ..clip })]), []);
    }

    #[test]
    fn sleep_does_not_count() {
        let (mut w, t) = (Watch::default(), Instant::now());
        assert!(w.tick(t, OK).is_none());
        assert!(w.tick(t + Duration::from_secs(1), DEAD_AIR).is_none());
        assert!(w.tick(t + Duration::from_secs(9000), DEAD_AIR).is_none());
    }
}
