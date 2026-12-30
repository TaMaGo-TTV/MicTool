//! Geführter Ablauf der Auto-Einrichtung: sechs Aufnahmen, Auswertung, Vorher-Nachher-Vergleich.

use crate::core::Core;
use crate::dsp::SR;
use crate::engine::{ST_RUN, StripShared, TEST_GRAB, TEST_LIVE, TEST_PLAY, TEST_SECS};
use crate::model::{Config, FxKind, FxSlot};
use crate::setup::{self, Outcome, Takes};
use crate::widgets::*;
use eframe::egui::{self, Align2, FontId, Frame, Margin, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct Step {
    title: &'static str,
    what: &'static str,
    secs: f32,
}
const STEPS: [Step; 6] = [
    Step { title: "Stille", what: "Sag nichts und fass nichts an. Lüfter, PC und alles andere, was sonst läuft, bleibt an.", secs: 5.0 },
    Step { title: "Tastatur", what: "Tippe so, wie du es im Spiel oder beim Schreiben tust, und sag dabei nichts.", secs: 6.0 },
    Step { title: "Maus", what: "Klicke schnell und kräftig in das Feld, dreh auch am Mausrad, und sag dabei nichts.", secs: 5.0 },
    Step { title: "Vorlesen", what: "Lies den Text in deiner normalen Sprechlautstärke vor, so wie du im Voicechat redest.", secs: 14.0 },
    Step { title: "Flüstern", what: "Flüstere den Satz so leise, wie man dich gerade noch hören soll.", secs: 6.0 },
    Step { title: "Laut", what: "Lies den Satz so laut, wie du beim Zocken höchstens wirst.", secs: 5.0 },
];
const WHISPER: usize = 4;
const TEXT_READ: &str = "Hallo, hört ihr mich gut? Ich teste gerade mein Mikrofon.\n\
    Sechs nasse Katzen sitzen zitternd auf der Straße, und keine sagt etwas.\n\
    Mein Bruder baut am Montag eine große Brücke über den Bach.\n\
    Zum Schluss schnell noch ein paar Zahlen: drei, sieben, zwölf, sechzig.";
const TEXT_WHISPER: &str = "Pst, sei ganz leise, da kommt jemand die Treppe hoch. Warte noch kurz, dann schleichen wir zusammen weiter.";
const TEXT_LOUD: &str = "Achtung, hinter dir! Alle sofort zurück zur Basis!";

enum Phase {
    /// Wartet auf den Startknopf, dazu ein Hinweis, falls die letzte Aufnahme nicht brauchbar war
    Ready(Option<String>),
    /// Kurzer Vorlauf, damit der Klick auf den Knopf nicht mit aufgenommen wird
    Lead(Instant),
    Rec(Instant),
    Work,
    Failed(String),
    Done(Box<Outcome>),
}

/// Einstellungen von vorher, für "Verwerfen"
struct Old {
    chain: Vec<FxSlot>,
    chain_on: bool,
}

pub struct Wizard {
    pub mic: u32,
    step: usize,
    phase: Phase,
    takes: Takes,
    done: [Option<String>; 6],
    typed: String,
    clicks: u32,
    result: Arc<Mutex<Option<Result<Outcome, String>>>>,
    old: Option<Old>,
}

pub enum End {
    Open,
    Closed,
}

impl Wizard {
    pub fn new(mic: u32) -> Self {
        Wizard {
            mic,
            step: 0,
            phase: Phase::Ready(None),
            takes: Takes::default(),
            done: Default::default(),
            typed: String::new(),
            clicks: 0,
            result: Default::default(),
            old: None,
        }
    }

    /// Zum Ansehen ohne Mikro, nur für automatische Bildschirmfotos
    pub fn demo(mic: u32) -> Self {
        let mut w = Self::new(mic);
        let s = setup::Stats { level: -38.0, noise: 27.0, keys: 14.0, mouse: 19.0, tone: 5.2, whisper: Some(100.0) };
        let e = setup::Stats { level: -20.0, noise: 71.0, keys: 52.0, mouse: 60.0, tone: 2.1, whisper: Some(91.0) };
        w.done = std::array::from_fn(|_| Some("ok".into()));
        w.phase = Phase::Done(Box::new(Outcome {
            chain: vec![],
            before: s,
            after: e,
            notes: vec!["Deine Stimme liegt um 118 Hz, darunter wird Rumpeln entfernt.".into(), "EQ für klare Sprache: Wärme -2.5 dB, Präsenz +3.0 dB.".into()],
            tips: vec!["Dein Mikro ist sehr leise eingestellt. Mit höherem Windows-Mikrofonpegel rauscht es weniger.".into()],
        }));
        w
    }

    /// Bricht ab und stellt die Einstellungen von vorher wieder her
    pub fn cancel(&mut self, core: &Core, cfg: &mut Config) {
        self.stop(core);
        if let (Some(o), Some(m)) = (self.old.take(), cfg.mics.iter_mut().find(|m| m.id == self.mic)) {
            (m.chain, m.chain_on) = (o.chain, o.chain_on);
        }
    }

    fn stop(&self, core: &Core) {
        core.capturing_key.store(false, Relaxed);
        if let Some(sh) = core.strip(self.mic) {
            sh.test.store(TEST_LIVE, Relaxed);
            *sh.inject.lock().unwrap() = None;
            *sh.grab.lock().unwrap() = vec![];
        }
        core.touch();
    }

    fn take(&mut self) -> &mut Vec<f32> {
        let t = &mut self.takes;
        [&mut t.quiet, &mut t.keys, &mut t.mouse, &mut t.read, &mut t.whisper, &mut t.loud].into_iter().nth(self.step).unwrap()
    }

    fn tick(&mut self, core: &Core, cfg: &mut Config, i: usize, sh: &StripShared) {
        match &self.phase {
            Phase::Lead(t) if t.elapsed().as_secs_f32() > 1.2 => {
                let n = (STEPS[self.step].secs * SR) as usize;
                *sh.grab.lock().unwrap() = Vec::with_capacity(n);
                sh.test.store(TEST_GRAB, Relaxed);
                self.phase = Phase::Rec(Instant::now());
            }
            Phase::Rec(t) => {
                let secs = STEPS[self.step].secs;
                let mut g = sh.grab.lock().unwrap();
                if g.len() as f32 >= secs * SR - 1.0 {
                    let x = std::mem::take(&mut *g);
                    drop(g);
                    sh.test.store(TEST_LIVE, Relaxed);
                    core.capturing_key.store(false, Relaxed);
                    let quiet = if self.step == 0 { &x } else { &self.takes.quiet };
                    match setup::check(self.step, &x, quiet) {
                        Err(e) => {
                            // Aufheben, falls der Nutzer sie trotzdem verwenden will
                            *self.take() = x;
                            self.phase = Phase::Ready(Some(e));
                        }
                        Ok(s) => {
                            self.done[self.step] = Some(s);
                            *self.take() = x;
                            if self.step + 1 < STEPS.len() {
                                self.step += 1;
                                self.phase = Phase::Ready(None);
                            } else {
                                let (t, r) = (self.takes.clone(), self.result.clone());
                                self.phase = Phase::Work;
                                std::thread::spawn(move || {
                                    let o = std::panic::catch_unwind(|| setup::analyse(&t));
                                    *r.lock().unwrap() = Some(o.unwrap_or_else(|_| Err("Die Auswertung ist abgestürzt.".into())));
                                });
                            }
                        }
                    }
                } else if t.elapsed().as_secs_f32() > secs + 3.0 {
                    drop(g);
                    self.stop(core);
                    self.phase = Phase::Ready(Some("Das Mikrofon liefert keinen Ton. Ist es angeschlossen?".into()));
                }
            }
            Phase::Work => {
                let r = self.result.lock().unwrap().take();
                match r {
                    Some(Ok(o)) => {
                        let m = &mut cfg.mics[i];
                        self.old = Some(Old { chain: m.chain.clone(), chain_on: m.chain_on });
                        m.chain_on = true;
                        let tone = m.chain.iter().find(|s| s.kind == FxKind::Tone).cloned();
                        let echo = m.chain.iter().find(|s| s.kind == FxKind::Echo).cloned();
                        cfg.assign_chain(i, o.chain.clone());
                        // Ein selbst gewähltes Klangprofil übersteht die neue Messung
                        if let Some(t) = tone {
                            let n = cfg.tone_mut(i);
                            (n.p, n.enabled) = (t.p, t.enabled);
                        }
                        // Die Echo-Unterdrückung hängt von den Lautsprechern ab, die misst hier niemand
                        if let Some(e) = echo {
                            let id = cfg.new_id();
                            cfg.mics[i].chain.insert(0, FxSlot { id, ..e });
                        }
                        self.phase = Phase::Done(Box::new(o));
                    }
                    Some(Err(e)) => self.phase = Phase::Failed(e),
                    None => {}
                }
            }
            _ => {}
        }
    }

    pub fn show(&mut self, ui: &mut Ui, core: &Arc<Core>, cfg: &mut Config, i: usize, sh: &StripShared, level: f32) -> End {
        self.tick(core, cfg, i, sh);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.heading("Auto-Einrichtung");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                (!matches!(self.phase, Phase::Done(_)) && ui.button("Abbrechen").clicked()).then(|| self.cancel(core, cfg))
            })
            .inner
        })
        .inner
        .map_or_else(|| self.body(ui, core, cfg, i, sh, level), |_| End::Closed)
    }

    fn body(&mut self, ui: &mut Ui, core: &Arc<Core>, cfg: &mut Config, i: usize, sh: &StripShared, level: f32) -> End {
        if let Phase::Done(o) = &self.phase {
            let o = o.clone();
            return self.outcome(ui, core, cfg, i, sh, &o);
        }
        hint(ui, "Sechs kurze Aufnahmen, zusammen unter einer Minute. Andere hören dabei nichts von dir.");
        ui.add_space(10.0);
        self.progress(ui);
        ui.add_space(14.0);

        match &self.phase {
            Phase::Work => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Einstellungen werden berechnet und an deinen Aufnahmen geprüft ...");
                });
                return End::Open;
            }
            Phase::Failed(e) => {
                ui.label(RichText::new(e).color(RED));
                if ui.button("Von vorn beginnen").clicked() {
                    *self = Self::new(self.mic);
                }
                return End::Open;
            }
            _ => {}
        }

        let s = &STEPS[self.step];
        ui.label(RichText::new(s.what).size(16.0));
        ui.add_space(6.0);
        let w = ui.available_width().min(620.0);
        let rec = matches!(self.phase, Phase::Rec(_));
        match self.step {
            1 => {
                let e = ui.add_enabled(!matches!(self.phase, Phase::Ready(_)), egui::TextEdit::multiline(&mut self.typed).desired_width(w).desired_rows(4).hint_text("Hier tippen"));
                if matches!(self.phase, Phase::Lead(_) | Phase::Rec(_)) {
                    e.request_focus();
                }
            }
            2 => {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 120.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, rec, "Klickfeld"));
                self.clicks += (resp.clicked() || resp.secondary_clicked()) as u32;
                ui.painter().rect_filled(r, 6.0, if resp.is_pointer_button_down_on() { HOVER } else { CARD });
                let t = if rec { format!("{} Klicks", self.clicks) } else { "Hier klicken".into() };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, t, FontId::proportional(16.0), if rec { TEXT } else { DIM });
            }
            3..=5 => {
                Frame::new().fill(CARD).corner_radius(6.0).inner_margin(Margin::same(16)).show(ui, |ui| {
                    ui.set_width(w - 32.0);
                    ui.label(RichText::new([TEXT_READ, TEXT_WHISPER, TEXT_LOUD][self.step - 3]).size(18.0).line_height(Some(28.0)));
                });
            }
            _ => {}
        }
        ui.add_space(8.0);

        match &self.phase {
            Phase::Ready(err) => {
                if let Some(e) = err {
                    ui.label(RichText::new(e).color(ACCENT));
                }
                let failed = err.is_some();
                let ok = sh.status.load(Relaxed) == ST_RUN;
                ui.horizontal(|ui| {
                    if ui.add_enabled_ui(ok, |ui| accent_button(ui, &format!("Aufnahme starten ({:.0} s)", s.secs))).inner.clicked() {
                        (self.typed, self.clicks) = (String::new(), 0);
                        // Tippen darf keine Sprechtasten oder Sounds auslösen
                        core.capturing_key.store(true, Relaxed);
                        self.phase = Phase::Lead(Instant::now());
                    }
                    if self.step > 0 && ui.button("Letzte wiederholen").clicked() {
                        self.step -= 1;
                        self.done[self.step] = None;
                        self.phase = Phase::Ready(None);
                    }
                    if self.step == 0 && failed && self.takes.quiet.len() as f32 >= s.secs * SR - 1.0 && ui.button("Trotzdem verwenden").on_hover_text("Wenn es bei dir nicht leiser wird").clicked() {
                        self.done[0] = Some("mit Geräuschen".into());
                        self.step = 1;
                        self.phase = Phase::Ready(None);
                    }
                    if self.step == WHISPER && ui.button("Überspringen").on_hover_text("Wenn du nie flüsterst, wird dafür strenger gefiltert").clicked() {
                        self.takes.whisper.clear();
                        self.done[self.step] = Some("übersprungen".into());
                        self.step += 1;
                        self.phase = Phase::Ready(None);
                    }
                });
                if !ok {
                    hint(ui, "Das Mikrofon ist gerade nicht bereit.");
                }
            }
            Phase::Lead(_) => {
                ui.label(RichText::new("Gleich geht es los ...").color(ACCENT));
                ui.add_space(9.0);
            }
            Phase::Rec(t) => {
                let k = (t.elapsed().as_secs_f32() / s.secs).min(1.0);
                ui.label(RichText::new(format!("Aufnahme läuft, noch {:.0} s", (s.secs * (1.0 - k)).ceil())).color(RED));
                let (r, _) = ui.allocate_exact_size(vec2(w, 6.0), Sense::hover());
                ui.painter().rect_filled(r, 3.0, RAISED);
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * k, r.height())), 3.0, RED);
                meter(ui, vec2(w, 10.0), level, &[]);
            }
            _ => {}
        }
        End::Open
    }

    fn progress(&self, ui: &mut Ui) {
        let w = (ui.available_width().min(760.0) - 5.0 * 10.0) / 6.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (k, s) in STEPS.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(w, 44.0), Sense::hover());
                let now = k == self.step && !matches!(self.phase, Phase::Work | Phase::Failed(_));
                let c = if self.done[k].is_some() { GREEN } else if now { ACCENT } else { LINE };
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(w, 3.0)), 1.5, c);
                text_elided(ui, pos2(r.left(), r.top() + 17.0), w, s.title, 14.0, if now || self.done[k].is_some() { TEXT } else { DIM });
                text_elided(ui, pos2(r.left(), r.top() + 35.0), w, self.done[k].as_deref().unwrap_or(""), 12.0, DIM);
            }
        });
    }

    fn outcome(&mut self, ui: &mut Ui, core: &Arc<Core>, cfg: &mut Config, i: usize, sh: &StripShared, o: &Outcome) -> End {
        let mut end = End::Open;
        hint(ui, "Fertig. Vergleiche in Ruhe über Kopfhörer, nur du hörst es. Der Vorher-Ton ist auf gleiche Lautstärke gebracht.");
        ui.add_space(8.0);
        let playing = sh.test.load(Relaxed) == TEST_PLAY;
        let on = cfg.mics[i].chain_on;
        ui.horizontal(|ui| {
            for (t, after) in [("Vorher anhören", false), ("Nachher anhören", true)] {
                if chip(ui, t, playing && on == after).clicked() {
                    // Vorher und nachher brauchen verschiedene Pegel, deshalb jedes Mal neu einlegen
                    sh.test.store(TEST_LIVE, Relaxed);
                    let g = if after { 1.0 } else { setup::match_level(&self.takes.read, o) };
                    let mut x = Vec::with_capacity((TEST_SECS * SR) as usize + 4800);
                    x.extend(self.takes.read.iter().map(|v| v * g));
                    cfg.mics[i].chain_on = after;
                    let (sh, core) = (core.strip(self.mic), core.clone());
                    // Der Audio-Thread muss den Wechsel erst bemerken, sonst übernimmt er die Aufnahme nicht
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(60));
                        if let Some(sh) = sh {
                            *sh.inject.lock().unwrap() = Some(x);
                            sh.test.store(TEST_PLAY, Relaxed);
                            core.touch(); // Abhöre öffnen
                        }
                    });
                }
            }
            if playing && ui.button("Stopp").clicked() {
                sh.test.store(TEST_LIVE, Relaxed);
                core.touch();
            }
        });

        ui.add_space(4.0);
        tone_row(ui, cfg, i);
        tone_sliders(ui, cfg, i);

        let foot = 52.0;
        let h = (ui.available_height() - foot).max(120.0);
        ScrollArea::vertical().max_height(h).min_scrolled_height(h).auto_shrink(false).show(ui, |ui| {
            section(ui, "Gemessen");
            egui::Grid::new("messwerte").num_columns(3).min_row_height(20.0).spacing([28.0, 6.0]).show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 20.0;
                let dim = |t: &str| RichText::new(t).small().color(DIM);
                ui.label("");
                ui.label(dim("Vorher"));
                ui.label(dim("Nachher"));
                ui.end_row();
                let (a, b) = (&o.before, &o.after);
                let softer = |v: f32| if v > 90.0 { "nicht hörbar".to_string() } else { format!("{v:.0} dB leiser als du") };
                for (n, x, y, good) in [
                    ("Raumrauschen", softer(a.noise), softer(b.noise), b.noise > a.noise + 1.0),
                    ("Tastatur", softer(a.keys), softer(b.keys), b.keys > a.keys + 1.0),
                    ("Mausklicks", softer(a.mouse), softer(b.mouse), b.mouse > a.mouse + 1.0),
                    ("Lautstärke", de(format!("{:.0} dB", a.level)), de(format!("{:.0} dB", b.level)), (b.level - setup::TARGET).abs() < (a.level - setup::TARGET).abs()),
                    ("Abweichung vom Zielklang", de(format!("{:.1} dB", a.tone)), de(format!("{:.1} dB", b.tone)), b.tone < a.tone),
                ] {
                    ui.label(n);
                    ui.label(RichText::new(x).color(DIM));
                    ui.label(RichText::new(y).color(if good { GREEN } else { TEXT }));
                    ui.end_row();
                }
                if let (Some(x), Some(y)) = (a.whisper, b.whisper) {
                    ui.label("Flüstern hörbar");
                    ui.label(RichText::new(format!("{x:.0} %")).color(DIM));
                    ui.label(RichText::new(format!("{y:.0} %")).color(if y >= 70.0 { GREEN } else { TEXT }));
                    ui.end_row();
                }
            });
            section(ui, "Eingestellt");
            o.notes.iter().for_each(|n| {
                ui.label(n);
            });
            if !o.tips.is_empty() {
                section(ui, "Das kannst du noch verbessern");
                for t in &o.tips {
                    ui.horizontal_top(|ui| {
                        ui.label(icon(ic::WARN, 14.0).color(ACCENT));
                        ui.label(t);
                    });
                }
            }
        });
        ui.horizontal(|ui| {
            if accent_button(ui, "Übernehmen").clicked() {
                self.stop(core);
                self.old = None;
                cfg.own_choice(i);
                cfg.mics[i].chain_on = true;
                end = End::Closed;
            }
            if ui.button("Noch einmal messen").clicked() {
                self.cancel(core, cfg);
                *self = Self::new(self.mic);
            }
            if ui.button("Verwerfen").on_hover_text("Alles bleibt so, wie es vorher war").clicked() {
                self.cancel(core, cfg);
                end = End::Closed;
            }
        });
        end
    }
}
