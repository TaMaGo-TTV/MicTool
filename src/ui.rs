//! Großes Fenster und Schnellzugriff. Beide werden beim Schließen komplett abgebaut,
//! im Hintergrund bleiben nur Audio, Hotkeys und Tray.

use crate::core::{self, Cmd, Core, View, short_name};
use crate::devices::DevInfo;
use crate::engine::{ST_RUN, ST_WAIT, StripShared, TEST_LIVE, TEST_PLAY, TEST_REC};
use crate::hotkeys::{self, Capture};
use crate::model::*;
use crate::setup_ui::{End, Wizard};
use crate::tray::UiCmd;
use crate::overlay;
use crate::remote;
use crate::update;
use crate::widgets::*;
use crossbeam_channel::Receiver;
use eframe::egui::{
    self, Align, Align2, CentralPanel, ComboBox, FontId, Frame, Id, Layout, Margin, Panel, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, ViewportBuilder, ViewportCommand, pos2, vec2,
};
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Mic(u32),
    Sounds,
    Overlay,
    Remote,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum Sel {
    Input,
    Fx(u32),
    Output,
}

pub struct App {
    core: Arc<Core>,
    rx: Receiver<UiCmd>,
    next: Arc<Mutex<Option<UiCmd>>>,
    flyout: bool,
    had_focus: bool,
    page: Page,
    sel: Sel,
    band: usize,
    levels: HashMap<u32, (f32, f32)>,
    spectrum: Spectrum,
    capture: Option<(Id, Vec<u8>, bool)>,
    preset_name: String,
    calibrate: Option<(u32, Instant, f32)>,
    autostart: bool,
    wizard: Option<Wizard>,
    /// Programme mit Fenster, für die Auswahl bei den Profilen
    apps: (Option<Instant>, Vec<String>),
    /// Stumm-Anzeige gerade mit der Maus verschiebbar
    moving: bool,
    /// Dieser Sound wird gerade zugeschnitten; dazu der Griff unter der Maus (Anfang, Ende)
    trim: Option<u32>,
    grip: Option<bool>,
    qr: Option<(String, qrcodegen::QrCode)>,
    /// Gewählte Adresse, falls der PC mehrere hat
    addr: usize,
    copied: Option<(String, Instant)>,
    speakers: f32,
    shot: Option<(std::path::PathBuf, u32)>,
}

const FLY_W: f32 = 360.0;
const FLY_H: f32 = 520.0;

fn flyout_pos(x: i32, y: i32) -> egui::Pos2 {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    unsafe {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut mi);
        let s = GetDpiForSystem().max(96) as f32 / 96.0;
        let RECT { left, top, right, bottom } = mi.rcWork;
        let (l, t, r, b) = (left as f32 / s, top as f32 / s, right as f32 / s, bottom as f32 / s);
        let px = (x as f32 / s - FLY_W / 2.0).clamp(l + 12.0, (r - FLY_W - 12.0).max(l + 12.0));
        // Taskleiste oben: von oben aufklappen
        let py = if (y as f32 / s) < (t + b) / 2.0 { t + 12.0 } else { b - FLY_H - 12.0 };
        pos2(px, py)
    }
}

/// Fenster zu, während die Auto-Einrichtung noch offen ist: nichts halb Fertiges behalten
impl Drop for App {
    fn drop(&mut self) {
        if let Some(mut w) = self.wizard.take() {
            w.cancel(&self.core, &mut self.core.cfg.lock().unwrap_or_else(|e| e.into_inner()));
        }
    }
}

/// Öffnet ein Fenster und blockiert, bis es zu ist. Gibt zurück, was danach passieren soll.
pub fn run(core: Arc<Core>, rx: Receiver<UiCmd>, cmd: UiCmd, on_ctx: impl FnOnce(egui::Context)) -> Option<UiCmd> {
    let flyout = matches!(cmd, UiCmd::Flyout(..));
    let mut vb = ViewportBuilder::default().with_icon(egui::IconData {
        rgba: crate::tray::icon_rgba(64, false),
        width: 64,
        height: 64,
    });
    vb = match cmd {
        UiCmd::Flyout(x, y) => vb
            .with_title("MicTool Schnellzugriff")
            .with_inner_size([FLY_W, FLY_H])
            .with_position(flyout_pos(x, y))
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top(),
        _ => vb.with_title("MicTool").with_inner_size([1120.0, 740.0]).with_min_inner_size([900.0, 600.0]),
    };
    let opts = eframe::NativeOptions { viewport: vb, centered: !flyout, persist_window: false, ..Default::default() };
    let next = Arc::new(Mutex::new(None));
    let (n2, c2) = (next.clone(), core.clone());
    core.ui_open.store(true, Relaxed);
    let res = eframe::run_native(
        "MicTool",
        opts,
        Box::new(move |cc| {
            setup_style(&cc.egui_ctx);
            on_ctx(cc.egui_ctx.clone());
            Ok(Box::new(App::new(c2, rx, n2, flyout)))
        }),
    );
    core.ui_open.store(false, Relaxed);
    core.capturing_key.store(false, Relaxed);
    core.busy.store(false, Relaxed);
    overlay::set_mode(&core, overlay::NORMAL);
    // Testschleifen nie unbemerkt weiterlaufen lassen
    for s in core.strips.lock().unwrap().values() {
        s.tap_on.store(false, Relaxed);
        s.test.store(TEST_LIVE, Relaxed);
    }
    core.touch();
    if let Err(e) = res {
        core.say(format!("Fenster konnte nicht geöffnet werden: {e}"));
    }
    next.lock().unwrap().take()
}

fn open_url(target: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { ShellExecuteW(std::ptr::null_mut(), w("open").as_ptr(), w(target).as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
}

/// Dateidialog auf eigenem Thread, damit Audio und Fenster weiterlaufen
fn pick(core: &Arc<Core>, title: &str, filter: (&str, &[&str]), done: impl FnOnce(&Core, Vec<std::path::PathBuf>) + Send + 'static) {
    let core = core.clone();
    let d = rfd::FileDialog::new().set_title(title).add_filter(filter.0, filter.1);
    std::thread::spawn(move || {
        if let Some(f) = d.pick_files() {
            done(&core, f);
        }
    });
}

fn save_as(core: &Arc<Core>) {
    let core = core.clone();
    let d = rfd::FileDialog::new().set_title("Einstellungen sichern").add_filter("MicTool-Sicherung", &["json"]).set_file_name("MicTool-Sicherung.json");
    std::thread::spawn(move || {
        if let Some(f) = d.save_file() {
            core.send(Cmd::Backup(f));
        }
    });
}

const AUDIO: &[&str] = &["mp3", "wav", "ogg", "flac", "m4a", "aac"];

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Ok(c) = self.rx.try_recv() {
            match (c, self.flyout) {
                (UiCmd::Full, false) | (UiCmd::Flyout(..), false) => {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                (UiCmd::Flyout(..), true) => ctx.send_viewport_cmd(ViewportCommand::Close),
                (c, _) => self.leave(&ctx, Some(c)),
            }
        }
        if self.flyout {
            let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
            self.had_focus |= focused;
            if (self.had_focus && !focused) || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.leave(&ctx, None);
            }
        }
        let small = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        ctx.request_repaint_after(Duration::from_millis(if small { 500 } else { 33 }));

        let core = self.core.clone();
        let view = core.view.lock().unwrap().clone();
        for (id, s) in core.strips.lock().unwrap().iter() {
            let l = self.levels.entry(*id).or_default();
            *l = ((l.0 * 0.86).max(s.in_peak.take()), (l.1 * 0.86).max(s.out_peak.take()));
            s.tap_on.store(false, Relaxed);
        }

        core.busy.store(self.wizard.is_some(), Relaxed);
        let here = !self.flyout && self.page == Page::Overlay;
        self.moving &= here;
        // Vorschau nur, solange man auf dieser Seite ist und nicht nebenbei spielt
        overlay::set_mode(&core, if self.moving { overlay::MOVE } else if here && ui.input(|i| i.focused) { overlay::PREVIEW } else { overlay::NORMAL });
        let mut cfg = core.cfg.lock().unwrap();
        let before = cfg.clone();
        if self.flyout {
            self.flyout_ui(ui, &mut cfg, &view);
        } else {
            self.full_ui(ui, &mut cfg, &view);
        }
        let changed = *cfg != before;
        drop(cfg);
        if changed {
            core.touch();
        }
        self.screenshot(&ctx);
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

impl App {
    fn new(core: Arc<Core>, rx: Receiver<UiCmd>, next: Arc<Mutex<Option<UiCmd>>>, flyout: bool) -> Self {
        let page = {
            let c = core.cfg.lock().unwrap();
            c.mics.iter().find(|m| m.enabled).or(c.mics.first()).map_or(Page::Settings, |m| Page::Mic(m.id))
        };
        let mut app = App {
            core,
            rx,
            next,
            flyout,
            had_focus: false,
            page,
            sel: Sel::Input,
            band: 0,
            levels: HashMap::new(),
            spectrum: Spectrum::default(),
            capture: None,
            preset_name: String::new(),
            calibrate: None,
            autostart: core::autostart(),
            wizard: None,
            apps: (None, vec![]),
            moving: false,
            trim: None,
            grip: None,
            qr: None,
            addr: 0,
            copied: None,
            speakers: 0.0,
            shot: std::env::var_os("MICTOOL_SHOT").map(|p| (p.into(), 0)),
        };
        if let Page::Mic(id) = page {
            app.select_default(id);
        }
        // Nur für automatische Bildschirmfotos: "sounds", "settings", "setup", "result", "output", "input"
        match std::env::var("MICTOOL_PAGE").as_deref() {
            Ok("sounds") => app.page = Page::Sounds,
            Ok("overlay") => app.page = Page::Overlay,
            Ok("remote") => app.page = Page::Remote,
            Ok("trim") => {
                app.page = Page::Sounds;
                app.trim = app.core.cfg.lock().unwrap().sounds.first().map(|s| s.id);
                app.trim.into_iter().for_each(|id| app.core.send(Cmd::Wave(id)));
            }
            Ok("settings" | "settings2") => app.page = Page::Settings,
            Ok(p @ ("setup" | "result")) => {
                if let Page::Mic(id) = app.page {
                    app.wizard = Some(if p == "setup" { Wizard::new(id) } else { Wizard::demo(id) });
                }
            }
            Ok("output") => app.sel = Sel::Output,
            Ok("input") => app.sel = Sel::Input,
            _ => {}
        }
        app
    }

    fn select_default(&mut self, mic: u32) {
        let c = self.core.cfg.lock().unwrap();
        let chain = c.mics.iter().find(|m| m.id == mic).map(|m| &m.chain[..]).unwrap_or(&[]);
        self.sel = chain.iter().find(|s| s.kind == FxKind::ParamEq).or(chain.first()).map_or(Sel::Input, |s| Sel::Fx(s.id));
    }

    fn leave(&mut self, ctx: &egui::Context, next: Option<UiCmd>) {
        *self.next.lock().unwrap() = next;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Für automatische Tests: MICTOOL_SHOT=datei.bmp fotografiert das Fenster nach 60 Bildern und beendet es.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some((path, n)) = &mut self.shot else { return };
        *n += 1;
        if *n == 60 {
            let path = path.clone();
            let cb = egui::ScreenshotCallback::new(move |img| {
                let (w, h) = (img.resolution()[0] as i32, img.resolution()[1] as i32);
                let mut b = b"BM".to_vec();
                for v in [54 + w * h * 4, 0, 54, 40, w, -h, 1 | 32 << 16, 0, w * h * 4, 0, 0, 0, 0] {
                    b.extend(v.to_le_bytes());
                }
                b.extend(img.pixels().iter().flat_map(|p| [p.b(), p.g(), p.r(), 255]));
                let _ = std::fs::write(path, b);
            });
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(cb));
        } else if *n == 70 {
            self.leave(ctx, Some(UiCmd::Quit));
        }
    }

    // ------------------------------------------------------------ Großes Fenster

    fn full_ui(&mut self, ui: &mut Ui, cfg: &mut Config, view: &View) {
        Panel::left("seite")
            .exact_size(250.0)
            .resizable(false)
            .frame(Frame::new().fill(PANEL).inner_margin(Margin::same(12)))
            .show(ui, |ui| self.sidebar(ui, cfg));
        if let Some((msg, t)) = view.message.as_ref().filter(|(_, t)| t.elapsed().as_secs() < 8) {
            let _ = t;
            Panel::bottom("meldung").frame(Frame::new().fill(RAISED).inner_margin(Margin::symmetric(16, 10))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(icon(ic::WARN, 15.0).color(ACCENT));
                    ui.label(msg);
                });
            });
        }
        if self.wizard.as_ref().is_some_and(|w| self.page != Page::Mic(w.mic)) {
            self.wizard.take().unwrap().cancel(&self.core, cfg);
        }
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(20))).show(ui, |ui| match self.page {
            Page::Mic(id) => match cfg.mics.iter().position(|m| m.id == id) {
                Some(i) => self.mic_page(ui, cfg, i, view),
                None => self.page = cfg.mics.first().map_or(Page::Settings, |m| Page::Mic(m.id)),
            },
            Page::Sounds => self.sounds_page(ui, cfg, view),
            Page::Overlay => self.overlay_page(ui, cfg),
            Page::Remote => self.remote_page(ui, cfg),
            Page::Settings => self.settings_page(ui, cfg, view),
        });
    }

    fn sidebar(&mut self, ui: &mut Ui, cfg: &mut Config) {
        ui.label(RichText::new("Mikrofone").family(bold()).size(15.0));
        let mut go = None;
        for m in &mut cfg.mics {
            let on = self.page == Page::Mic(m.id);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
            let name = short_name(&m.device.name);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
            if on || resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(r, 6.0, if on { RAISED } else { HOVER.gamma_multiply(0.5) });
            }
            let color = if m.enabled { TEXT } else { DIM };
            let w = r.width() - if m.enabled { 54.0 } else { 20.0 };
            text_elided(ui, pos2(r.left() + 10.0, r.top() + 19.0), w, name, 14.0, color);
            let bar = Rect::from_min_max(pos2(r.left() + 10.0, r.bottom() - 15.0), pos2(r.right() - 44.0, r.bottom() - 10.0));
            let missing = m.enabled && self.core.strip(m.id).is_some_and(|s| s.status.load(Relaxed) == ST_WAIT);
            if missing {
                ui.painter().text(bar.left_center(), Align2::LEFT_CENTER, "Nicht verbunden", FontId::proportional(12.0), ACCENT);
            } else if m.enabled {
                let lv = self.levels.get(&m.id).map_or(0.0, |l| l.1);
                paint_meter(ui, bar, lv, &[]);
            } else {
                ui.painter().text(bar.left_center(), Align2::LEFT_CENTER, "Aus", FontId::proportional(12.0), DIM);
            }
            if m.enabled {
                let b = Rect::from_center_size(pos2(r.right() - 22.0, r.center().y), vec2(30.0, 30.0));
                let sym = if m.muted { ic::MIC_OFF } else { ic::MIC };
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(b).id_salt(("stumm", m.id)));
                if icon_button(&mut c, sym, m.muted.then_some(RED), if m.muted { "Freigeben" } else { "Stummschalten" }).clicked() {
                    m.muted = !m.muted;
                    self.core.send(Cmd::Beep(!m.muted));
                }
            }
            if resp.clicked() {
                go = Some(m.id);
            }
        }
        if let Some(id) = go {
            self.page = Page::Mic(id);
            let chain = &cfg.mics.iter().find(|m| m.id == id).unwrap().chain;
            self.sel = chain.iter().find(|s| s.kind == FxKind::ParamEq).or(chain.first()).map_or(Sel::Input, |s| Sel::Fx(s.id));
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let mute = egui::Button::new(
                RichText::new(if cfg.mute_all { "Alle freigeben" } else { "Alle stummschalten" })
                    .color(if cfg.mute_all { ON_ACCENT } else { TEXT }),
            )
            .fill(if cfg.mute_all { RED } else { RAISED });
            if ui.add_sized([ui.available_width(), 34.0], mute).clicked() {
                cfg.mute_all = !cfg.mute_all;
                self.core.send(Cmd::Beep(!cfg.mute_all));
            }
            ui.add_space(4.0);
            for (p, sym, t) in [(Page::Settings, ic::GEAR, "Einstellungen"), (Page::Remote, ic::PHONE, "Fernbedienung"), (Page::Overlay, ic::SCREEN, "Stumm-Anzeige"), (Page::Sounds, ic::MUSIC, "Soundboard")] {
                let on = self.page == p;
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, t));
                if on || resp.hovered() || resp.has_focus() {
                    ui.painter().rect_filled(r, 6.0, if on { RAISED } else { HOVER.gamma_multiply(0.5) });
                }
                ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, sym, FontId::new(16.0, icons()), TEXT);
                ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, t, FontId::proportional(14.0), TEXT);
                if resp.clicked() {
                    self.page = p;
                }
            }
            if let update::State::Ready(v) = &*self.core.update.lock().unwrap() {
                let b = egui::Button::new(RichText::new(format!("Update auf {v} installieren")).color(ON_ACCENT).family(bold())).fill(ACCENT);
                if ui.add_sized([ui.available_width(), 34.0], b).on_hover_text("Dauert ein paar Sekunden. MicTool startet danach von selbst wieder.").clicked() {
                    install_update(&self.core);
                }
            }
        });
    }

    fn mic_page(&mut self, ui: &mut Ui, cfg: &mut Config, i: usize, view: &View) {
        let id = cfg.mics[i].id;
        let Some(sh) = self.core.strip(id) else {
            ui.spinner();
            return;
        };
        ui.horizontal(|ui| {
            toggle(ui, &mut cfg.mics[i].enabled, "Mikrofon aktiv");
            ui.heading(short_name(&cfg.mics[i].device.name));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !cfg.mics[i].enabled || self.wizard.is_some() {
                    return;
                }
                if accent_button(ui, "Auto-Einrichtung").on_hover_text("Misst Raum, Tastatur, Maus und deine Stimme und stellt alles passend ein").clicked() {
                    sh.test.store(TEST_LIVE, Relaxed);
                    self.wizard = Some(Wizard::new(id));
                }
                self.preset_menu(ui, cfg, i);
                let m = &mut cfg.mics[i];
                if icon_button(ui, ic::HEAD, m.monitor.then_some(ACCENT), "Dich selbst über Kopfhörer hören").clicked() {
                    m.monitor = !m.monitor;
                }
                self.test_buttons(ui, &sh);
            });
        });
        if !cfg.mics[i].enabled {
            if let Some(mut w) = self.wizard.take() {
                w.cancel(&self.core, cfg);
            }
            ui.add_space(12.0);
            ui.label("Dieses Mikrofon ist aus.");
            hint(ui, "Schalte es oben ein, um es zu bearbeiten. Die Effektkette bleibt gespeichert.");
            return;
        }
        self.status_line(ui, cfg, i, &sh, view);
        ui.add_space(6.0);
        if let Some(mut w) = self.wizard.take() {
            let level = self.levels.get(&id).map_or(0.0, |l| l.0);
            match w.show(ui, &self.core, cfg, i, &sh, level) {
                End::Open => self.wizard = Some(w),
                End::Closed => {
                    let c = &cfg.mics[i].chain;
                    self.sel = c.iter().find(|s| s.kind == FxKind::ParamEq).or(c.first()).map_or(Sel::Input, |s| Sel::Fx(s.id));
                }
            }
            return;
        }

        if let Some(r) = &cfg.rule {
            hint(ui, &format!("Profil für {} ist aktiv: {}. Endet das Programm, gilt wieder dein normaler Klang.", crate::apps::title(&r.exe), act_name(&r.act)));
        }
        if tone_row(ui, cfg, i) {
            self.sel = cfg.mics[i].chain.iter().find(|s| s.kind == FxKind::Tone).map_or(Sel::Input, |s| Sel::Fx(s.id));
        }
        ui.add_space(8.0);

        let full = ui.available_rect_before_wrap();
        let (l, r) = (
            Rect::from_min_max(full.min, pos2(full.left() + 270.0, full.bottom())),
            Rect::from_min_max(pos2(full.left() + 290.0, full.top()), full.max),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(l).id_salt("kette"), |ui| {
            ScrollArea::vertical().id_salt("kette-rolle").show(ui, |ui| self.chain_list(ui, cfg, i, &sh));
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(r).id_salt("detail"), |ui| {
            ScrollArea::vertical().id_salt("detail-rolle").auto_shrink(false).show(ui, |ui| match self.sel {
                Sel::Input => self.input_detail(ui, cfg, i),
                Sel::Output => self.output_detail(ui, cfg, i, &sh, view),
                Sel::Fx(f) => match cfg.mics[i].chain.iter().position(|s| s.id == f) {
                    Some(k) => self.fx_detail(ui, &mut cfg.mics[i], k, &sh),
                    None => self.sel = Sel::Input,
                },
            });
        });
    }

    fn status_line(&mut self, ui: &mut Ui, cfg: &Config, i: usize, sh: &StripShared, view: &View) {
        let (inp, out) = self.levels.get(&cfg.mics[i].id).copied().unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Eingang").small().color(DIM));
            meter(ui, vec2(170.0, 7.0), inp, &[]);
            ui.add_space(8.0);
            ui.label(RichText::new("Ausgang").small().color(DIM));
            meter(ui, vec2(170.0, 7.0), out, &[]);
            ui.add_space(8.0);
            let test = sh.test.load(Relaxed);
            let (t, c) = if sh.status.load(Relaxed) == ST_WAIT {
                (sh.error.lock().unwrap().clone(), RED)
            } else if test == TEST_REC {
                (format!("Aufnahme {:.0} s, sprich jetzt", sh.test_len.get()), RED)
            } else if test == TEST_PLAY {
                ("Testschleife läuft, nur du hörst sie".into(), ACCENT)
            } else if cfg.mute_all || cfg.mics[i].muted {
                ("Stumm".into(), RED)
            } else if sh.talk_blocked.load(Relaxed) {
                ("Sprechtaste sperrt".into(), ACCENT)
            } else {
                (String::new(), DIM)
            };
            ui.label(RichText::new(t).small().color(c));
        });
        if view.devs.main_out(&cfg.main_out).is_none() && cfg.mics[i].output.is_none() {
            cable_notice(ui, &self.core);
        }
    }

    fn test_buttons(&mut self, ui: &mut Ui, sh: &StripShared) {
        let test = sh.test.load(Relaxed);
        let set = |v: u8| {
            sh.test.store(v, Relaxed);
            self.core.touch(); // Abhöre öffnen oder schließen
        };
        match test {
            TEST_REC => {
                if ui.button(RichText::new("Anhören")).clicked() {
                    set(TEST_PLAY);
                }
            }
            TEST_PLAY => {
                if ui.button("Test beenden").clicked() {
                    set(TEST_LIVE);
                }
            }
            _ => {
                let r = icon_button(ui, ic::REC, None, "Testaufnahme: kurz sprechen, dann in Schleife hören und dabei an den Reglern drehen");
                if r.clicked() {
                    set(TEST_REC);
                }
            }
        }
    }

    fn preset_menu(&mut self, ui: &mut Ui, cfg: &mut Config, i: usize) {
        let mut load = None;
        let mut del = None;
        egui::containers::menu::MenuButton::new("Presets")
            .config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
            .ui(ui, |ui| {
                ui.set_min_width(240.0);
                for (n, _) in builtin_chains() {
                    if ui.button(n).clicked() {
                        load = Some(n.to_string());
                    }
                }
                if !cfg.chain_presets.is_empty() {
                    ui.separator();
                }
                for (k, p) in cfg.chain_presets.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button(&p.name).clicked() {
                            load = Some(p.name.clone());
                        }
                        if icon_button(ui, ic::DEL, None, "Preset löschen").clicked() {
                            del = Some(k);
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.preset_name).hint_text("Name").desired_width(130.0));
                    let name = self.preset_name.trim().to_string();
                    if ui.add_enabled(!name.is_empty(), egui::Button::new("Speichern")).clicked() {
                        cfg.chain_presets.retain(|p| p.name != name);
                        cfg.chain_presets.push(ChainPreset { name, chain: cfg.mics[i].chain.clone() });
                        self.preset_name.clear();
                    }
                });
            });
        if let Some(n) = load {
            cfg.load_chain(i, &n);
            cfg.own_choice(i);
            let c = &cfg.mics[i].chain;
            self.sel = c.iter().find(|s| s.kind == FxKind::ParamEq).or(c.first()).map_or(Sel::Input, |s| Sel::Fx(s.id));
            egui::Popup::close_all(ui.ctx());
        }
        if let Some(k) = del {
            cfg.chain_presets.remove(k);
        }
    }

    // ------------------------------------------------------------ Signalkette

    fn chain_row(&mut self, ui: &mut Ui, sel: Sel, title: &str, sub: &str, active: bool) -> (Rect, egui::Response) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
        let on = self.sel == sel;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, title));
        ui.painter().rect_filled(r, 6.0, if on { RAISED } else if resp.hovered() { HOVER.gamma_multiply(0.6) } else { PANEL });
        if on || resp.has_focus() {
            ui.painter().rect_stroke(r, 6.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
        }
        let c = if active { TEXT } else { DIM };
        let x = r.left() + 34.0;
        let w = r.width() - 86.0;
        if sub.is_empty() {
            text_elided(ui, pos2(x, r.center().y), w, title, 14.0, c);
        } else {
            text_elided(ui, pos2(x, r.top() + 14.0), w, title, 14.0, c);
            text_elided(ui, pos2(x, r.bottom() - 11.0), w, sub, 12.0, DIM);
        }
        if resp.clicked() {
            self.sel = sel;
        }
        (r, resp)
    }

    fn chain_list(&mut self, ui: &mut Ui, cfg: &mut Config, i: usize, sh: &StripShared) {
        ui.spacing_mut().item_spacing.y = 5.0;
        let sym = |ui: &Ui, r: Rect, s: &str| {
            ui.painter().text(pos2(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, s, FontId::new(15.0, icons()), DIM);
        };
        let m = &cfg.mics[i];
        let talk = match m.talk {
            TalkMode::Open => String::new(),
            TalkMode::PushToTalk => format!("Sprechtaste {}", hotkeys::label(&m.talk_key)),
            TalkMode::PushToMute => format!("Stummtaste {}", hotkeys::label(&m.talk_key)),
        };
        let (r, _) = self.chain_row(ui, Sel::Input, "Eingang", &talk, true);
        sym(ui, r, ic::MIC);

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            toggle(ui, &mut cfg.mics[i].chain_on, "Alle Effekte");
            ui.label(if cfg.mics[i].chain_on { "Effekte" } else { "Effekte umgangen" });
        });

        let top = ui.cursor().top();
        let n = cfg.mics[i].chain.len();
        let mut mv = None;
        let chain_on = cfg.mics[i].chain_on;
        for k in 0..n {
            let s = &cfg.mics[i].chain[k];
            let (id, kind, enabled) = (s.id, s.kind, s.enabled);
            let sub = match kind {
                FxKind::Vst => match self.core.vst.info.lock().unwrap().get(&id) {
                    Some(v) if !v.error.is_empty() => "Fehler".into(),
                    Some(v) => v.name.clone(),
                    None => "Kein Plugin gewählt".into(),
                },
                FxKind::Tone => TONES[(s.p[0].round() as usize).min(TONES.len() - 1)].name.into(),
                _ => String::new(),
            };
            let (r, _) = self.chain_row(ui, Sel::Fx(id), kind.name(), &sub, enabled && chain_on);
            // Griff zum Umsortieren
            let grip = Rect::from_min_size(r.min, vec2(30.0, r.height()));
            let g = ui.interact(grip, Id::unique(("griff", id)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
            sym(ui, r, ic::GRIP);
            if g.dragged() {
                if let Some(p) = g.interact_pointer_pos() {
                    let to = (((p.y - top) / 47.0).floor().max(0.0) as usize).min(n - 1);
                    if to != k {
                        mv = Some((k, to));
                    }
                }
            }
            let sw = Rect::from_center_size(pos2(r.right() - 26.0, r.center().y), vec2(36.0, 20.0));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(sw).id_salt(("an", id)));
            toggle(&mut c, &mut cfg.mics[i].chain[k].enabled, kind.name());
            // Kleine Anzeige, wie stark der Effekt gerade regelt
            if enabled && chain_on {
                if let Some(v) = sh.meters.lock().unwrap().get(&id).map(|m| m.get()) {
                    let w = (v.abs() / 24.0).clamp(0.0, 1.0) * (r.width() - 44.0);
                    if w > 1.0 && !matches!(kind, FxKind::Gain) {
                        let b = Rect::from_min_size(pos2(r.left() + 34.0, r.bottom() - 3.0), vec2(w, 2.0));
                        ui.painter().rect_filled(b, 1.0, if v < 0.0 { ACCENT } else { GREEN });
                    }
                }
            }
        }
        if let Some((a, b)) = mv {
            let s = cfg.mics[i].chain.remove(a);
            cfg.mics[i].chain.insert(b, s);
        }

        let mut add = None;
        ui.menu_button("Effekt hinzufügen", |ui| {
            ui.set_min_width(300.0);
            ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                for k in FxKind::ALL {
                    if ui.add(egui::Button::new(k.name()).min_size(vec2(280.0, 26.0))).on_hover_text(k.hint()).clicked() {
                        add = Some(k);
                        ui.close();
                    }
                }
            });
        });
        if let Some(k) = add {
            let mut s = FxSlot::new(k);
            s.id = cfg.new_id();
            self.sel = Sel::Fx(s.id);
            let c = &mut cfg.mics[i].chain;
            // Ein Limiter am Ende soll am Ende bleiben
            let end = if c.last().is_some_and(|l| l.kind == FxKind::Limiter) && k != FxKind::Limiter { c.len() - 1 } else { c.len() };
            let after = |kinds: &[FxKind]| c.iter().rposition(|s| kinds.contains(&s.kind)).map_or(0, |p| p + 1);
            let at = match k {
                // Muss das Mikrofon hören, wie es ist
                FxKind::Echo => 0,
                FxKind::Thump => after(&[FxKind::Echo, FxKind::LowCut]),
                _ => end,
            };
            c.insert(at, s);
        }
        ui.add_space(4.0);

        let (r, _) = self.chain_row(ui, Sel::Output, "Ausgang", "", true);
        sym(ui, r, "\u{E767}");
    }

    fn fx_detail(&mut self, ui: &mut Ui, mic: &mut MicCfg, k: usize, sh: &StripShared) {
        let level = self.levels.get(&mic.id).map_or(0.0, |l| l.0);
        let s = &mut mic.chain[k];
        let mut remove = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(s.kind.name()).family(bold()).size(17.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                remove = icon_button(ui, ic::DEL, None, "Effekt entfernen").clicked();
                if ui.button("Zurücksetzen").clicked() {
                    let fresh = FxSlot::new(s.kind);
                    s.p = fresh.p;
                    s.bands = fresh.bands;
                }
            });
        });
        hint(ui, s.kind.hint());
        ui.add_space(8.0);

        if s.kind == FxKind::ParamEq {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Vorlage").color(DIM));
                for (n, b) in &EQ_TEMPLATES {
                    if chip(ui, n, s.bands[..] == b[..]).clicked() {
                        s.bands = b.to_vec();
                    }
                }
            });
            sh.tap_on.store(true, Relaxed);
            self.spectrum.update(&sh.pre.read());
            eq_graph(ui, &mut s.bands, &mut self.band, &self.spectrum.bins);
            hint(ui, "Punkte ziehen, Mausrad ändert die Breite, Doppelklick fügt ein Band hinzu, Rechtsklick entfernt es.");
            self.band = self.band.min(s.bands.len().saturating_sub(1));
            if let Some(b) = s.bands.get_mut(self.band) {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    toggle(ui, &mut b.on, "Band aktiv");
                    ui.label(RichText::new(format!("Band {}", self.band + 1)).family(bold()));
                    ComboBox::from_id_salt("bandart").selected_text(b.kind.name()).show_ui(ui, |ui| {
                        for k in BandKind::ALL {
                            ui.selectable_value(&mut b.kind, k, k.name());
                        }
                    });
                });
                let sp = |name, unit, min, max, default, log| ParamSpec { name, unit, min, max, default, log };
                param(ui, &sp("Frequenz", "Hz", 20.0, 20000.0, 1000.0, true), &mut b.freq);
                if b.kind.has_gain() {
                    param(ui, &sp("Anhebung", "dB", -18.0, 18.0, 0.0, false), &mut b.gain);
                }
                param(ui, &sp("Güte (Schmalheit)", "Q", 0.1, 20.0, 1.0, true), &mut b.q);
            }
        } else if s.kind == FxKind::GraphicEq {
            graphic_eq(ui, &mut s.p);
        } else if s.kind == FxKind::Vst {
            self.vst_detail(ui, s);
        } else if s.kind == FxKind::Tone {
            // Das Profil selbst wird oben über der Kette gewählt
            let t = &TONES[(s.p[0].round() as usize).min(TONES.len() - 1)];
            ui.label(format!("{}: {}", t.name, t.hint));
            for (v, sp) in s.p.iter_mut().zip(s.kind.specs()).skip(1) {
                param(ui, sp, v);
            }
        } else {
            for (v, sp) in s.p.iter_mut().zip(s.kind.specs()) {
                param(ui, sp, v);
            }
        }

        match s.kind {
            FxKind::Hum => {
                ui.horizontal(|ui| {
                    if ui.button("50 Hz (Europa)").clicked() {
                        s.p[0] = 50.0;
                    }
                    if ui.button("60 Hz (USA)").clicked() {
                        s.p[0] = 60.0;
                    }
                });
            }
            FxKind::Gate => {
                s.p[1] = s.p[1].min(s.p[0]);
                ui.add_space(6.0);
                ui.label("Eingangspegel und Schwellen");
                meter(ui, vec2(ui.available_width().min(560.0), 12.0), level, &[(s.p[0], TEXT), (s.p[1], DIM)]);
                self.calibrate_gate(ui, s, level);
            }
            FxKind::Echo => {
                let echo = self.core.view.lock().unwrap().echo.clone();
                match echo {
                    Some(e) if e.status == ST_WAIT => {
                        ui.label(RichText::new(format!("Die Lautsprecher lassen sich nicht mithören: {}", e.error)).color(RED));
                    }
                    Some(e) => {
                        self.speakers = (self.speakers * 0.86).max(e.peak);
                        ui.label("Hört dein Standard-Wiedergabegerät in Windows mit:");
                        meter(ui, vec2(ui.available_width().min(560.0), 8.0), self.speakers, &[]);
                    }
                    None => {}
                }
                hint(ui, "Die ersten Sekunden lernt der Filter noch. Hörst du dich gerade selbst ab, macht er Pause. Schalte die Echo-Unterdrückung in Discord dann aus, doppelt klingt es schlechter.");
            }
            FxKind::Expander | FxKind::Compressor | FxKind::UpwardCompressor => {
                ui.add_space(6.0);
                ui.label("Eingangspegel und Schwelle");
                meter(ui, vec2(ui.available_width().min(560.0), 12.0), level, &[(s.p[1], TEXT)]);
            }
            _ => {}
        }
        if let Some(v) = sh.meters.lock().unwrap().get(&s.id).map(|m| m.get()) {
            use FxKind::*;
            if matches!(s.kind, Gate | Expander | Compressor | UpwardCompressor | DeEsser | AutoGain | Limiter | Thump | DynEq) {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Regelt gerade {:+.1} dB", if v.abs() < 0.05 { 0.0 } else { v })).color(DIM));
            }
        }
        if remove {
            mic.chain.remove(k);
            self.sel = mic.chain.get(k.min(mic.chain.len().saturating_sub(1))).map_or(Sel::Input, |s| Sel::Fx(s.id));
        }
    }

    /// Misst 3 Sekunden Raumgeräusch und setzt die Schwellen knapp darüber
    fn calibrate_gate(&mut self, ui: &mut Ui, s: &mut FxSlot, level: f32) {
        ui.add_space(6.0);
        match &mut self.calibrate {
            Some((id, t, max)) if *id == s.id => {
                let e = t.elapsed().as_secs_f32();
                // Der Klick selbst soll nicht mitgemessen werden
                if e > 0.5 {
                    *max = max.max(level);
                }
                ui.label(RichText::new(format!("Bitte still sein ... {:.0}", (3.5 - e).max(0.0).ceil())).color(ACCENT));
                if e > 3.5 {
                    let db = crate::dsp::lin_to_db(*max);
                    s.p[0] = (db + 8.0).clamp(-70.0, -15.0);
                    s.p[1] = s.p[0] - 5.0;
                    self.calibrate = None;
                }
            }
            _ => {
                if ui.button("Raum einmessen").on_hover_text("3 Sekunden still sein, die Schwellen werden passend gesetzt").clicked() {
                    self.calibrate = Some((s.id, Instant::now(), 0.0));
                }
            }
        }
    }

    fn vst_detail(&mut self, ui: &mut Ui, s: &mut FxSlot) {
        let slot = s.id;
        let info = self.core.vst.info.lock().unwrap().get(&slot).cloned();
        let path = s.vst.as_ref().map(|v| v.path.clone()).unwrap_or_default();
        ui.horizontal(|ui| {
            if ui.button(if path.is_empty() { "Plugin wählen" } else { "Anderes Plugin" }).clicked() {
                pick(&self.core, "VST2-Plugin wählen", ("VST2-Plugin", &["dll"]), move |c, mut f| {
                    c.send(Cmd::VstPicked { slot, path: f.swap_remove(0) });
                });
            }
            if info.as_ref().is_some_and(|i| i.has_editor) && accent_button(ui, "Bedienfenster öffnen").clicked() {
                self.core.vst.open_editor(slot);
            }
        });
        if !path.is_empty() {
            hint(ui, &path);
        }
        match info {
            Some(i) if !i.error.is_empty() => {
                ui.label(RichText::new(i.error).color(RED));
            }
            Some(i) => {
                ui.label(RichText::new(&i.name).family(bold()));
                if !i.has_editor {
                    for (k, (name, v)) in i.params.iter().enumerate() {
                        let mut x = *v;
                        ui.horizontal(|ui| {
                            if ui.add(egui::Slider::new(&mut x, 0.0..=1.0).text(name)).changed() {
                                self.core.vst.set_param(slot, k, x);
                            }
                        });
                    }
                }
            }
            None if path.is_empty() => {
                hint(ui, "Lade nur Plugins aus Quellen, denen du vertraust: ein Plugin ist ein Programm mit vollen Rechten.");
            }
            None => {}
        }
    }

    // ------------------------------------------------------------ Eingang, Ausgang

    fn input_detail(&mut self, ui: &mut Ui, cfg: &mut Config, i: usize) {
        let m = &mut cfg.mics[i];
        ui.label(RichText::new("Eingang").family(bold()).size(17.0));
        hint(ui, &m.device.name);
        section(ui, "Sprechtaste");
        ui.horizontal(|ui| {
            for (t, n) in [(TalkMode::Open, "Immer offen"), (TalkMode::PushToTalk, "Push-to-Talk"), (TalkMode::PushToMute, "Push-to-Mute")] {
                if chip(ui, n, m.talk == t).clicked() {
                    m.talk = t;
                }
            }
        });
        if m.talk != TalkMode::Open {
            self.key_row(ui, "Taste", &mut m.talk_key, ("talk", m.id));
            if m.talk_key.0.is_empty() {
                ui.label(RichText::new("Ohne Taste bleibt das Mikro bei Push-to-Talk stumm.").color(ACCENT));
            }
        }
        self.key_row(ui, "Stumm an/aus", &mut m.mute_key, ("mute", m.id));
        hint(ui, "Tasten funktionieren überall, auch im Spiel. Zusätzliche Maustasten gehen auch.");
        section(ui, "Signal");
        ui.horizontal(|ui| {
            ui.label("Kanal");
            for (t, n) in [(ChannelPick::Mix, "Beide"), (ChannelPick::Left, "Links"), (ChannelPick::Right, "Rechts")] {
                if chip(ui, n, m.channel == t).clicked() {
                    m.channel = t;
                }
            }
        });
        toggle_row(ui, &mut m.windows_fx, "Windows-Klangverbesserungen zulassen", "Besser aus lassen: Windows filtert sonst zusätzlich und schneidet leise Stellen ab.");
    }

    fn key_row(&mut self, ui: &mut Ui, label: &str, key: &mut Hotkey, salt: (&str, u32)) {
        let id = Id::unique(salt);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(110.0, 28.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, FontId::proportional(14.0), TEXT);
            let active = self.capture.as_ref().is_some_and(|c| c.0 == id);
            if active {
                let cap = self.capture.as_mut().unwrap();
                let mut text = "Taste drücken, Esc bricht ab".to_string();
                match hotkeys::capture(&mut cap.1) {
                    Capture::Done(k) => {
                        *key = k;
                        self.capture = None;
                    }
                    Capture::Cancel => self.capture = None,
                    Capture::Waiting(m) if !m.0.is_empty() => text = hotkeys::label(&m) + " + ...",
                    Capture::Waiting(_) => {}
                }
                ui.label(RichText::new(text).color(ACCENT));
                self.core.capturing_key.store(self.capture.is_some(), Relaxed);
                return;
            }
            let t = if key.0.is_empty() { "Belegen".into() } else { hotkeys::label(key) };
            if ui.button(t).clicked() {
                self.capture = Some((id, vec![], false));
                self.core.capturing_key.store(true, Relaxed);
            }
            if !key.0.is_empty() && icon_button(ui, ic::X, None, "Belegung löschen").clicked() {
                key.0.clear();
            }
        });
    }

    fn output_detail(&mut self, ui: &mut Ui, cfg: &mut Config, i: usize, sh: &StripShared, view: &View) {
        ui.label(RichText::new("Ausgang").family(bold()).size(17.0));
        hint(ui, "Hierhin geht das bearbeitete Signal. Mit mehreren virtuellen Kabeln bekommt jedes Mikro sein eigenes.");
        ui.add_space(8.0);
        let main = view.devs.main_out(&cfg.main_out).map_or("kein Kabel gefunden".to_string(), |d| short_name(&d.name).to_string());
        let m = &mut cfg.mics[i];
        device_combo(ui, "Ziel", ("ziel", m.id), &mut m.output, &view.devs.outputs, &format!("Hauptausgang ({main})"));
        section(ui, "Abhören");
        toggle_row(ui, &mut m.monitor, "Mich selbst hören", "Läuft über das Abhörgerät aus den Einstellungen.");
        param(ui, &ParamSpec { name: "Lautstärke", unit: "dB", min: -40.0, max: 12.0, default: 0.0, log: false }, &mut m.monitor_db);
        section(ui, "Messwerte");
        let run = sh.status.load(Relaxed) == ST_RUN;
        let fx = sh.latency.load(Relaxed) as f32 / 48.0;
        ui.label(format!("Verzögerung durch Effekte: {fx:.0} ms"));
        ui.label(format!("Puffer zwischen den Geräten: etwa {:.0} ms", 20.0 + cfg.safety_ms));
        ui.label(format!("CPU: {:.1} % eines Kerns", if run { sh.cpu.get() * 100.0 } else { 0.0 }));
        if let Some(o) = &view.main {
            ui.label(format!("Aussetzer am Hauptausgang: {}", o.underruns));
        }
    }

    // ------------------------------------------------------------ Soundboard

    fn sounds_page(&mut self, ui: &mut Ui, cfg: &mut Config, view: &View) {
        let drop: Vec<_> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        let drop: Vec<_> = drop
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| AUDIO.contains(&e.to_string_lossy().to_lowercase().as_str())))
            .collect();
        if !drop.is_empty() {
            self.core.send(Cmd::AddSounds(drop));
        }
        if let Some(id) = self.trim {
            match cfg.sounds.iter_mut().find(|s| s.id == id) {
                Some(s) => return self.trim_page(ui, s, view),
                None => self.trim = None,
            }
        }
        ui.horizontal(|ui| {
            ui.heading("Soundboard");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "Sounds hinzufügen").clicked() {
                    pick(&self.core, "Sounds hinzufügen", ("Audio", AUDIO), |c, f| c.send(Cmd::AddSounds(f)));
                }
                if ui.button("Alle stoppen").clicked() {
                    self.core.send(Cmd::StopSound(None));
                }
            });
        });
        if view.devs.main_out(&cfg.main_out).is_none() {
            cable_notice(ui, &self.core);
        }
        let sp = |name, min, max, default| ParamSpec { name, unit: "dB", min, max, default, log: false };
        param(ui, &sp("Lautstärke für andere", -40.0, 12.0, -6.0), &mut cfg.sounds_out_db);
        param(ui, &sp("Lautstärke für mich", -40.0, 12.0, -12.0), &mut cfg.sounds_mon_db);
        param(ui, &sp("Mikro absenken", -40.0, 0.0, 0.0), &mut cfg.duck_db);
        ui.add_space(8.0);
        if cfg.sounds.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label("Noch keine Sounds.");
                hint(ui, "Zieh MP3-, WAV-, OGG-, FLAC- oder M4A-Dateien in dieses Fenster.");
            });
            return;
        }
        let mut remove = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let cols = ((ui.available_width() + 10.0) / 210.0).floor().max(1.0) as usize;
            let w = (ui.available_width() - 10.0 * (cols - 1) as f32) / cols as f32;
            egui::Grid::new("sounds").spacing([10.0, 10.0]).show(ui, |ui| {
                for k in 0..cfg.sounds.len() {
                    if self.sound_tile(ui, &mut cfg.sounds[k], w, view) {
                        remove = Some(k);
                    }
                    if (k + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });
        });
        if let Some(k) = remove {
            self.core.send(Cmd::StopSound(Some(cfg.sounds[k].id)));
            cfg.sounds.remove(k);
        }
    }

    fn sound_tile(&mut self, ui: &mut Ui, s: &mut SoundCfg, w: f32, view: &View) -> bool {
        let mut remove = false;
        let (r, resp) = ui.allocate_exact_size(vec2(w, 74.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &s.name));
        let prog = progress(view, s.id);
        ui.painter().rect_filled(r, 6.0, if resp.hovered() || resp.has_focus() { RAISED } else { PANEL });
        if let Some(p) = prog {
            let b = Rect::from_min_max(pos2(r.left(), r.bottom() - 4.0), pos2(r.left() + r.width() * p, r.bottom()));
            ui.painter().rect_filled(b, 2.0, ACCENT);
        }
        ui.painter().text(pos2(r.left() + 20.0, r.top() + 24.0), Align2::CENTER_CENTER, if prog.is_some() { ic::STOP } else { ic::PLAY }, FontId::new(15.0, icons()), ACCENT);
        text_elided(ui, pos2(r.left() + 38.0, r.top() + 24.0), r.width() - 84.0, &s.name, 14.0, TEXT);
        let (sub, c) = match view.sound_errors.get(&s.id) {
            Some(e) => (e.clone(), RED),
            None => (hotkeys::label(&s.key), DIM),
        };
        text_elided(ui, pos2(r.left() + 38.0, r.top() + 48.0), r.width() - 48.0, &sub, 12.0, c);
        if resp.clicked() {
            self.core.send(if prog.is_some() { Cmd::StopSound(Some(s.id)) } else { Cmd::Play(s.id) });
        }
        let b = Rect::from_center_size(pos2(r.right() - 22.0, r.top() + 24.0), vec2(30.0, 30.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(b).id_salt(("mehr", s.id)));
        let btn = icon_button(&mut c, ic::MORE, None, "Sound bearbeiten");
        egui::Popup::menu(&btn).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_min_width(330.0);
            ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(300.0));
            param(ui, &ParamSpec { name: "Lautstärke", unit: "dB", min: -40.0, max: 12.0, default: 0.0, log: false }, &mut s.gain_db);
            toggle_row(ui, &mut s.looped, "In Schleife abspielen", "");
            self.key_row(ui, "Taste", &mut s.key, ("sound", s.id));
            if ui.button("Zuschneiden und ausblenden").clicked() {
                self.trim = Some(s.id);
                self.core.send(Cmd::Wave(s.id));
                ui.close();
            }
            if ui.button(RichText::new("Aus Soundboard entfernen").color(RED)).clicked() {
                remove = true;
                ui.close();
            }
        });
        remove
    }

    // ------------------------------------------------------------ Einstellungen

    /// Anfang, Ende und Blenden eines Sounds
    fn trim_page(&mut self, ui: &mut Ui, s: &mut SoundCfg, view: &View) {
        ui.horizontal(|ui| {
            ui.heading(format!("{} zuschneiden", s.name));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_button(ui, "Fertig").clicked() {
                    self.trim = None;
                    self.core.send(Cmd::StopSound(Some(s.id)));
                }
            });
        });
        hint(ui, "Zieh die beiden Griffe. Die Datei selbst bleibt unverändert.");
        ui.add_space(8.0);
        let Some(w) = view.wave.as_ref().filter(|w| w.id == s.id && w.path == s.path) else {
            if let Some(e) = view.sound_errors.get(&s.id) {
                ui.label(RichText::new(e).color(RED));
                return;
            }
            ui.spinner();
            return;
        };
        let secs = w.secs.max(0.05);
        let (mut a, mut b) = (s.start, if s.end > 0.0 { s.end.min(secs) } else { secs });
        if a >= b {
            (a, b) = (0.0, secs);
        }
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), Sense::click_and_drag());
        let view_r = r.shrink2(vec2(8.0, 0.0));
        let x_of = |t: f32| view_r.left() + view_r.width() * t / secs;
        if let Some(p) = resp.interact_pointer_pos() {
            let t = ((p.x - view_r.left()) / view_r.width() * secs).clamp(0.0, secs);
            if resp.drag_started() || resp.clicked() {
                self.grip = Some((t - a).abs() > (t - b).abs());
            }
            match self.grip {
                Some(false) => a = t.min(b - 0.05).max(0.0),
                Some(true) => b = t.max(a + 0.05).min(secs),
                None => {}
            }
        }
        if resp.drag_stopped() || resp.clicked() {
            self.grip = None;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        let g = ui.painter().with_clip_rect(r);
        g.rect_filled(r, 6.0, PANEL);
        let n = w.peaks.len() as f32;
        let gain = |t: f32| if s.fade_in > 0.0 { ((t - a) / s.fade_in).min(1.0) } else { 1.0 } * if s.fade_out > 0.0 { ((b - t) / s.fade_out).min(1.0) } else { 1.0 };
        // Eine Säule je zwei Bildpunkte, darin zählt der höchste Wert
        let cols = (view_r.width() / 2.0) as usize;
        for c in 0..cols {
            let (f, l) = ((c as f32 / cols as f32 * n) as usize, ((c + 1) as f32 / cols as f32 * n).ceil() as usize);
            let v = w.peaks[f.min(w.peaks.len() - 1)..l.clamp(f + 1, w.peaks.len())].iter().fold(0f32, |a, v| a.max(*v));
            let t = (c as f32 + 0.5) / cols as f32 * secs;
            let inside = t >= a && t <= b;
            let h = (v * if inside { gain(t).max(0.0) } else { 1.0 } * 84.0).max(0.5);
            let x = x_of(t);
            g.line_segment([pos2(x, r.center().y - h), pos2(x, r.center().y + h)], Stroke::new(1.4, if inside { ACCENT } else { LINE }));
        }
        for x in [x_of(a), x_of(b)] {
            g.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(2.0, TEXT));
            g.rect_filled(Rect::from_center_size(pos2(x, r.center().y), vec2(8.0, 34.0)), 4.0, TEXT);
        }
        if let Some(p) = progress(view, s.id) {
            let x = x_of(a + (b - a) * p);
            g.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, GREEN));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            fn time(v: &mut f32, min: f32, max: f32) -> egui::DragValue<'_> {
                egui::DragValue::new(v).range(min..=max).speed(0.01).fixed_decimals(2).suffix(" s")
            }
            ui.label("Anfang");
            ui.add_sized([84.0, 26.0], time(&mut a, 0.0, b - 0.05));
            ui.add_space(8.0);
            ui.label("Ende");
            ui.add_sized([84.0, 26.0], time(&mut b, a + 0.05, secs));
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Länge {:.2} s von {secs:.2} s", b - a)).color(DIM));
        });
        (s.start, s.end) = (a, if b >= secs - 0.005 { 0.0 } else { b });
        let fade = |name| ParamSpec { name, unit: "s", min: 0.0, max: 5.0, default: 0.0, log: false };
        param(ui, &fade("Einblenden"), &mut s.fade_in);
        param(ui, &fade("Ausblenden"), &mut s.fade_out);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if progress(view, s.id).is_some() {
                if ui.button("Stopp").clicked() {
                    self.core.send(Cmd::StopSound(Some(s.id)));
                }
            } else if ui.button("Anhören").clicked() {
                self.core.send(Cmd::Preview(s.id));
            }
            if ui.button("Wieder ganze Datei").clicked() {
                (s.start, s.end, s.fade_in, s.fade_out) = (0.0, 0.0, 0.0, 0.0);
            }
            hint(ui, "Beim Anhören hörst nur du den Sound.");
        });
    }

    fn copy_row(&mut self, ui: &mut Ui, name: &str, url: String) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(260.0, 28.0), Sense::hover());
            text_elided(ui, r.left_center(), r.width(), name, 14.0, TEXT);
            let done = self.copied.as_ref().is_some_and(|(u, t)| *u == url && t.elapsed().as_secs() < 2);
            if ui.button(if done { "Kopiert" } else { "Adresse kopieren" }).clicked() {
                ui.ctx().copy_text(url.clone());
                self.copied = Some((url, Instant::now()));
            }
        });
    }

    fn remote_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let st = self.core.remote.lock().unwrap().clone();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.heading("Fernbedienung");
            hint(ui, "Mikros stummschalten und Sounds abspielen, ohne das Spiel zu verlassen.");
            if let Some(e) = st.error.as_ref().filter(|_| cfg.remote.phone || cfg.remote.deck) {
                ui.label(RichText::new(e).color(RED));
            }
            section(ui, "Handy");
            if toggle_row(ui, &mut cfg.remote.phone, "Mit dem Handy steuern", "Über dein WLAN, ohne App und ohne Internet.") && cfg.remote.phone_key.is_empty() {
                cfg.remote.phone_key = remote::new_key().unwrap_or_default();
                cfg.remote.phone &= !cfg.remote.phone_key.is_empty();
            }
            if cfg.remote.phone {
                if st.addrs.is_empty() {
                    ui.label(RichText::new("Der PC ist gerade in keinem Heimnetz.").color(ACCENT));
                } else {
                    self.addr = self.addr.min(st.addrs.len() - 1);
                    let url = format!("http://{}:{}/{}/", st.addrs[self.addr], cfg.remote.port, cfg.remote.phone_key);
                    if self.qr.as_ref().is_none_or(|q| q.0 != url) {
                        self.qr = qrcodegen::QrCode::encode_text(&url, qrcodegen::QrCodeEcc::Medium).ok().map(|q| (url.clone(), q));
                    }
                    ui.add_space(4.0);
                    ui.horizontal_top(|ui| {
                        if let Some((_, q)) = &self.qr {
                            let (r, _) = ui.allocate_exact_size(vec2(200.0, 200.0), Sense::hover());
                            ui.painter().rect_filled(r, 6.0, egui::Color32::WHITE);
                            let px = r.width() / (q.size() + 8) as f32;
                            for (x, y) in (0..q.size()).flat_map(|y| (0..q.size()).map(move |x| (x, y))).filter(|(x, y)| q.get_module(*x, *y)) {
                                let at = r.min + vec2((x + 4) as f32, (y + 4) as f32) * px;
                                // Etwas überlappend, sonst bleiben zwischen den Feldern helle Haarlinien
                                ui.painter().rect_filled(Rect::from_min_size(at, vec2(px + 0.3, px + 0.3)), 0.0, egui::Color32::BLACK);
                            }
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label("1. Handy ins selbe WLAN wie den PC bringen.");
                            ui.label("2. Diesen Code mit der Kamera scannen und den Link öffnen.");
                            ui.label("3. Fragt Windows nach der Firewall, den Zugriff zulassen.");
                            ui.add_space(4.0);
                            hint(ui, "Wer den Code hat und in deinem WLAN ist, kann mitsteuern. Zeig ihn also nicht im Stream.");
                            if st.addrs.len() > 1 {
                                ui.add_space(4.0);
                                ui.label("Klappt es nicht? Dann diese Adresse des PCs probieren:");
                                ui.horizontal_wrapped(|ui| {
                                    for (i, a) in st.addrs.iter().enumerate() {
                                        if chip(ui, &a.to_string(), i == self.addr).clicked() {
                                            self.addr = i;
                                        }
                                    }
                                });
                            }
                            ui.add_space(4.0);
                            if ui.button("Neuen Code erzeugen").on_hover_text("Alle bisher verbundenen Handys verlieren den Zugriff.").clicked() {
                                if let Some(k) = remote::new_key() {
                                    cfg.remote.phone_key = k;
                                }
                            }
                        });
                    });
                }
            }
            section(ui, "Stream Deck");
            if toggle_row(ui, &mut cfg.remote.deck, "Mit dem Stream Deck steuern", "Geht auch mit anderen Programmen, die eine Adresse aufrufen können. Nur auf diesem PC.") && cfg.remote.deck_key.is_empty() {
                cfg.remote.deck_key = remote::new_key().unwrap_or_default();
                cfg.remote.deck &= !cfg.remote.deck_key.is_empty();
            }
            if cfg.remote.deck {
                hint(ui, "Zieh im Stream Deck die Aktion \"Website\" auf eine Taste, füg die Adresse ein und stell ein, dass sie im Hintergrund aufgerufen wird.");
                let base = format!("http://127.0.0.1:{}/{}", cfg.remote.port, cfg.remote.deck_key);
                self.copy_row(ui, "Alle Mikros stumm an/aus", format!("{base}/stumm"));
                for m in cfg.mics.iter().filter(|m| m.enabled) {
                    self.copy_row(ui, &format!("{} an/aus", short_name(&m.device.name)), format!("{base}/mikro/{}", m.id));
                }
                self.copy_row(ui, "Alle Sounds stoppen", format!("{base}/stopp"));
                for s in &cfg.sounds {
                    self.copy_row(ui, &format!("Sound: {}", s.name), format!("{base}/sound/{}", s.id));
                }
            }
            if cfg.remote.phone || cfg.remote.deck {
                section(ui, "Erweitert");
                ui.horizontal(|ui| {
                    row_label(ui, "Port");
                    ui.add_sized([84.0, 26.0], egui::DragValue::new(&mut cfg.remote.port).range(1024..=65535).speed(0.0).update_while_editing(false));
                    hint(ui, "Nur ändern, wenn er belegt ist. Danach den Code neu scannen und die Adressen neu kopieren.");
                });
            }
        });
    }

    fn overlay_page(&mut self, ui: &mut Ui, cfg: &mut Config) {
        let o = &mut cfg.overlay;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.heading("Stumm-Anzeige");
            hint(ui, "Zeigt über allen Fenstern, dass dein Mikro stumm ist. Klicks gehen einfach hindurch.");
            ui.add_space(6.0);
            toggle_row(ui, &mut o.on, "Anzeige einschalten", "Geht auch mit Rechtsklick auf das Symbol im Infobereich.");
            self.key_row(ui, "Taste an/aus", &mut o.key, ("anzeige", 0));
            if !o.on {
                self.moving = false;
                return;
            }
            ui.horizontal(|ui| {
                if accent_button(ui, if self.moving { "Fertig" } else { "Frei verschieben" }).clicked() {
                    self.moving ^= true;
                }
                hint(ui, if self.moving { "Zieh die umrahmten Anzeigen mit der Maus, auch auf einen anderen Bildschirm." } else { "Solange diese Seite offen ist, siehst du eine Vorschau." });
            });
            const PARTS: [(&str, &str); 3] = [("Schild", "Symbol mit Text"), ("Symbol", "Nur ein kleiner Kreis mit Mikrofon"), ("Leiste", "Ein farbiger Streifen, zum Beispiel ganz oben")];
            for (k, p) in o.parts.iter_mut().enumerate() {
                ui.push_id(("teil", k), |ui| {
                    ui.add_space(8.0);
                    toggle_row(ui, &mut p.on, PARTS[k].0, PARTS[k].1);
                    if !p.on {
                        return;
                    }
                    ui.horizontal(|ui| {
                        row_label(ui, "Sichtbar");
                        for (w, t) in [(OverlayWhen::Muted, "Solange stumm"), (OverlayWhen::Change, "Kurz beim Umschalten"), (OverlayWhen::Always, "Immer")] {
                            if chip(ui, t, p.when == w).clicked() {
                                p.when = w;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        row_label(ui, "Lage");
                        let bar = k == overlay::BAR;
                        let (l, r, top, low) = if bar { (0.0, 100.0, 0.0, 100.0) } else { (1.0, 99.0, 2.0, 94.0) };
                        let all = [("Oben links", l, top), ("Oben Mitte", 50.0, top), ("Oben rechts", r, top), ("Unten links", l, low), ("Unten Mitte", 50.0, low), ("Unten rechts", r, low)];
                        let full = bar && p.len > 99.9;
                        for (t, x, y) in all.into_iter().filter(|a| !full || a.1 == 50.0) {
                            let t = if full { t.split(' ').next().unwrap() } else { t };
                            if chip(ui, t, (full || (p.x - x).abs() < 0.05) && (p.y - y).abs() < 0.05).clicked() {
                                (p.x, p.y) = (x, y);
                            }
                        }
                    });
                    let pct = |name, min, max, default| ParamSpec { name, unit: "%", min, max, default, log: false };
                    param(ui, &pct(if k == overlay::BAR { "Dicke" } else { "Größe" }, 50.0, 300.0, 100.0), &mut p.size);
                    if k == overlay::BAR {
                        param(ui, &pct("Länge", 5.0, 100.0, 100.0), &mut p.len);
                    }
                });
            }
            section(ui, "Für alle");
            param(ui, &ParamSpec { name: "Deckkraft", unit: "%", min: 20.0, max: 100.0, default: 95.0, log: false }, &mut o.alpha);
            param(ui, &ParamSpec { name: "Dauer beim Umschalten", unit: "s", min: 0.5, max: 10.0, default: 1.5, log: false }, &mut o.secs);
            toggle_row(ui, &mut o.warn, "Warnen, wenn du stumm redest", "Die Anzeige wird orange, im Schild steht \"Du bist stumm!\".");
            toggle_row(ui, &mut o.hide_capture, "In Aufnahmen und Streams verstecken", "Nur du siehst die Anzeige, OBS und Bildschirmfotos nicht.");
            hint(ui, "In Spielen klappt es im Fenster und im randlosen Vollbild. Im exklusiven Vollbild kann das Spiel die Anzeige verdecken.");
        });
    }

    fn settings_page(&mut self, ui: &mut Ui, cfg: &mut Config, view: &View) {
        let mut area = ScrollArea::vertical().auto_shrink(false);
        if self.shot.is_some() && std::env::var("MICTOOL_PAGE").is_ok_and(|p| p == "settings2") {
            area = area.vertical_scroll_offset(560.0);
        }
        area.show(ui, |ui| {
            ui.heading("Einstellungen");
            section(ui, "Audiogeräte");
            let auto = |d: Option<&DevInfo>| d.map_or("nichts gefunden".to_string(), |d| short_name(&d.name).to_string());
            let a = format!("Automatisch ({})", auto(view.devs.main_out(&None)));
            device_combo(ui, "Hauptausgang", ("haupt", 0), &mut cfg.main_out, &view.devs.outputs, &a);
            if view.devs.main_out(&cfg.main_out).is_none() {
                cable_notice(ui, &self.core);
            } else if view.devs.main_out(&cfg.main_out).is_some_and(|d| d.cable) {
                let mic = view.devs.inputs.iter().find(|d| d.cable && d.name.starts_with(crate::cable::NAME));
                hint(ui, &format!("Wähle in Discord, OBS oder im Spiel als Mikrofon \"{}\".", mic.map_or("CABLE Output", |d| d.name.split(" (").next().unwrap())));
                toggle_row(ui, &mut cfg.cable.auto, "VB-CABLE automatisch einrichten", "Benennt das Kabel nach deinem Mikro und schaltet überzählige Geräte ab. Ausschalten stellt alles zurück.");
                if cfg.cable.auto {
                    toggle_row(ui, &mut cfg.cable.default_mic, "Als Standard-Mikrofon in Windows", "Spiele nehmen es dann von selbst. Ohne laufendes MicTool bleibt es stumm.");
                }
            } else {
                ui.label(RichText::new("Das ist kein virtuelles Kabel. Andere Programme hören dich so nicht, und Lautsprecher können pfeifen.").small().color(ACCENT));
            }
            let a = format!("Automatisch ({})", auto(view.devs.monitor_out(&None)));
            device_combo(ui, "Abhörgerät", ("abhoer", 0), &mut cfg.monitor_out, &view.devs.outputs, &a);
            param(ui, &ParamSpec { name: "Sicherheitspuffer", unit: "ms", min: 0.0, max: 80.0, default: 10.0, log: false }, &mut cfg.safety_ms);
            hint(ui, "Höher stellen, wenn es knackst. Niedriger bedeutet weniger Verzögerung.");
            section(ui, "Tasten");
            self.key_row(ui, "Alle stumm", &mut cfg.mute_all_key, ("alle", 0));
            self.key_row(ui, "Sounds stoppen", &mut cfg.stop_sounds_key, ("stopp", 0));
            toggle_row(ui, &mut cfg.mute_beep, "Ton beim Stummschalten", "Nur du hörst ihn, tief für stumm und hoch für offen.");
            section(ui, "Mikro-Wächter");
            let g = &mut cfg.guard;
            toggle_row(ui, &mut g.on, "Bescheid sagen, wenn mit dem Mikro etwas nicht stimmt", "Als Hinweis oben im Bild, auch über dem Spiel.");
            if g.on {
                toggle_row(ui, &mut g.gone, "Verbindung weg", "");
                toggle_row(ui, &mut g.silent, "Es kommt plötzlich gar kein Ton mehr", "Nach 15 Sekunden völliger Stille, zum Beispiel wenn es am Gerät stummgeschaltet ist.");
                toggle_row(ui, &mut g.loud, "Dauernd übersteuert", "");
                toggle_row(ui, &mut g.beep, "Dazu ein Ton", "Nur du hörst ihn.");
                if ui.button("Ausprobieren").clicked() {
                    self.core.send(Cmd::TryAlert);
                }
            }
            self.rules(ui, cfg);
            section(ui, "Start");
            if toggle_row(ui, &mut self.autostart, "Mit Windows starten", "Startet unsichtbar im Infobereich.") {
                core::set_autostart(self.autostart);
                self.autostart = core::autostart();
            }
            toggle_row(ui, &mut cfg.start_hidden, "Immer im Infobereich starten", "Auch wenn du MicTool selbst öffnest.");
            section(ui, "Mikrofone");
            hint(ui, "Neue Mikrofone erscheinen von selbst. Hier entfernst du welche, die nicht mehr angeschlossen sind.");
            let mut gone = None;
            for (k, m) in cfg.mics.iter().enumerate() {
                if crate::devices::find(&view.devs.inputs, &m.device).is_none() {
                    ui.horizontal(|ui| {
                        ui.label(short_name(&m.device.name));
                        if ui.button("Entfernen").clicked() {
                            gone = Some(k);
                        }
                    });
                }
            }
            if let Some(k) = gone {
                cfg.mics.remove(k);
            }
            section(ui, "Sicherung");
            ui.horizontal(|ui| {
                if ui.button("Einstellungen sichern").clicked() {
                    save_as(&self.core);
                }
                if ui.button("Sicherung laden").clicked() {
                    pick(&self.core, "Sicherung laden", ("MicTool-Sicherung", &["json"]), |c, mut f| c.send(Cmd::Restore(f.swap_remove(0))));
                }
                if ui.button("Einstellungsordner öffnen").clicked() {
                    open_url(&self.core.dir.to_string_lossy());
                }
            });
            hint(ui, "Enthält Effekte, Presets, Tasten, Profile und Soundboard. Die Audiodateien selbst sind nicht dabei.");
            self.updates(ui, cfg);
        });
    }

    fn rules(&mut self, ui: &mut Ui, cfg: &mut Config) {
        section(ui, "Profile je Programm");
        hint(ui, "Solange das Programm läuft, gilt sein Klang für alle aktiven Mikros. Laufen mehrere, zählt das oberste.");
        let presets: Vec<String> = builtin_chains().iter().map(|(n, _)| n.to_string()).chain(cfg.chain_presets.iter().map(|p| p.name.clone())).collect();
        let mut gone = None;
        for (k, r) in cfg.rules.iter_mut().enumerate() {
            ui.push_id(("regel", k), |ui| {
                ui.horizontal(|ui| {
                    toggle(ui, &mut r.on, &r.exe);
                    let (b, _) = ui.allocate_exact_size(vec2(170.0, 28.0), Sense::hover());
                    text_elided(ui, b.left_center(), b.width(), crate::apps::title(&r.exe), 14.0, TEXT);
                    ComboBox::from_id_salt("was").width(230.0).selected_text(act_name(&r.act)).show_ui(ui, |ui| {
                        for (k, t) in TONES.iter().enumerate() {
                            ui.selectable_value(&mut r.act, RuleAct::Tone(k), act_name(&RuleAct::Tone(k))).on_hover_text(t.hint);
                        }
                        ui.separator();
                        for n in &presets {
                            let a = RuleAct::Preset(n.clone());
                            let t = act_name(&a);
                            ui.selectable_value(&mut r.act, a, t);
                        }
                    });
                    if icon_button(ui, ic::DEL, None, "Profil entfernen").clicked() {
                        gone = Some(k);
                    }
                    if cfg.rule.as_ref().is_some_and(|a| a.exe == r.exe) {
                        ui.label(RichText::new("aktiv").small().color(GREEN));
                    }
                });
            });
        }
        if let Some(k) = gone {
            cfg.rules.remove(k);
        }
        ui.horizontal(|ui| {
            ui.menu_button("Programm hinzufügen", |ui| {
                ui.set_min_width(240.0);
                if self.apps.0.is_none_or(|t| t.elapsed().as_secs() > 2) {
                    self.apps = (Some(Instant::now()), crate::apps::with_window());
                }
                ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for n in &self.apps.1 {
                        let new = !cfg.rules.iter().any(|r| r.exe == *n);
                        if new && ui.button(crate::apps::title(n)).clicked() {
                            cfg.rules.push(AppRule { on: true, exe: n.clone(), act: RuleAct::Tone(3) });
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui.button("Datei auswählen ...").clicked() {
                    pick(&self.core, "Programm auswählen", ("Programm", &["exe"]), |c, f| {
                        let names: Vec<_> = f.iter().filter_map(|p| Some(p.file_name()?.to_string_lossy().to_lowercase())).collect();
                        c.edit(|c| {
                            for exe in names {
                                if !c.rules.iter().any(|r| r.exe == exe) {
                                    c.rules.push(AppRule { on: true, exe, act: RuleAct::Tone(3) });
                                }
                            }
                        });
                    });
                    ui.close();
                }
            });
        });
    }

    fn updates(&mut self, ui: &mut Ui, cfg: &mut Config) {
        section(ui, "Updates");
        let state = self.core.update.lock().unwrap().clone();
        let possible = update::possible();
        ui.horizontal(|ui| {
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
            use update::State::*;
            match &state {
                Checking => {
                    ui.spinner();
                    ui.label("Suche ...");
                }
                Loading(v) => {
                    ui.spinner();
                    ui.label(format!("Version {v} wird geladen ..."));
                }
                Ready(v) => {
                    if accent_button(ui, &format!("Version {v} installieren")).clicked() {
                        install_update(&self.core);
                    }
                }
                _ if possible => {
                    if ui.button("Nach Updates suchen").clicked() {
                        let c = self.core.clone();
                        std::thread::spawn(move || c.look_for_update());
                    }
                    match &state {
                        Current => ui.label(RichText::new("Du hast die neueste Version.").small().color(GREEN)),
                        Failed(e) => ui.label(RichText::new(e).small().color(ACCENT)),
                        _ => ui.label(""),
                    };
                }
                _ => hint(ui, "Updates gibt es nur in der installierten Fassung."),
            }
        });
        toggle_row(ui, &mut cfg.auto_update, "Automatisch aktualisieren", "Lädt neue Versionen im Hintergrund und spielt sie beim nächsten Start von MicTool ein, nie mittendrin.");
    }

    // ------------------------------------------------------------ Schnellzugriff

    fn flyout_ui(&mut self, ui: &mut Ui, cfg: &mut Config, view: &View) {
        let ctx = ui.ctx().clone();
        let frame = Frame::new().fill(BG).stroke(Stroke::new(1.0, LINE)).inner_margin(Margin::same(14));
        CentralPanel::default().frame(frame).show(ui, |ui| {
            Panel::bottom("fuss").frame(Frame::new().inner_margin(Margin { top: 8, ..Default::default() })).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("MicTool öffnen").clicked() {
                        self.leave(&ctx, Some(UiCmd::Full));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, ic::POWER, None, "MicTool beenden").clicked() {
                            self.leave(&ctx, Some(UiCmd::Quit));
                        }
                    });
                });
            });
            let t = if cfg.mute_all { "Alle Mikros sind stumm" } else { "Alle stummschalten" };
            let b = egui::Button::new(RichText::new(t).color(if cfg.mute_all { ON_ACCENT } else { TEXT })).fill(if cfg.mute_all { RED } else { RAISED });
            if ui.add_sized([ui.available_width(), 38.0], b).clicked() {
                cfg.mute_all = !cfg.mute_all;
                self.core.send(Cmd::Beep(!cfg.mute_all));
            }
            ui.add_space(4.0);
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if !cfg.mics.iter().any(|m| m.enabled) {
                    hint(ui, "Kein Mikrofon aktiv. Schalte im großen Fenster eins ein.");
                }
                for i in 0..cfg.mics.len() {
                    let connected = self.core.strip(cfg.mics[i].id).is_some_and(|s| s.status.load(Relaxed) != ST_WAIT);
                    if cfg.mics[i].enabled && connected {
                        self.fly_mic(ui, cfg, i);
                    }
                }
                if !cfg.sounds.is_empty() {
                    section(ui, "Sounds");
                    ui.horizontal_wrapped(|ui| {
                        for s in &cfg.sounds {
                            let on = progress(view, s.id).is_some();
                            if chip(ui, &s.name, on).clicked() {
                                self.core.send(if on { Cmd::StopSound(Some(s.id)) } else { Cmd::Play(s.id) });
                            }
                        }
                    });
                }
            });
        });
    }

    fn fly_mic(&mut self, ui: &mut Ui, cfg: &mut Config, i: usize) {
        Frame::new().fill(PANEL).corner_radius(6.0).inner_margin(Margin::same(10)).show(ui, |ui| {
            ui.push_id(cfg.mics[i].id, |ui| {
                let m = &mut cfg.mics[i];
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 76.0, 28.0), Sense::hover());
                    text_elided(ui, r.left_center(), r.width(), short_name(&m.device.name), 14.0, TEXT);
                    if icon_button(ui, ic::HEAD, m.monitor.then_some(ACCENT), "Dich selbst hören").clicked() {
                        m.monitor = !m.monitor;
                    }
                    let sym = if m.muted { ic::MIC_OFF } else { ic::MIC };
                    if icon_button(ui, sym, m.muted.then_some(RED), if m.muted { "Freigeben" } else { "Stummschalten" }).clicked() {
                        m.muted = !m.muted;
                        self.core.send(Cmd::Beep(!m.muted));
                    }
                });
                let lv = self.levels.get(&m.id).map_or(0.0, |l| l.1);
                meter(ui, vec2(ui.available_width(), 6.0), lv, &[]);
                toggle_row(ui, &mut m.chain_on, "Effekte", "");
                tone_row(ui, cfg, i);
            });
        });
        ui.add_space(2.0);
    }
}

fn act_name(a: &RuleAct) -> String {
    match a {
        RuleAct::Tone(k) => format!("Klang: {}", TONES[(*k).min(TONES.len() - 1)].name),
        RuleAct::Preset(n) => format!("Preset: {n}"),
    }
}

fn install_update(core: &Arc<Core>) {
    if let Err(e) = update::install(&core.dir, false) {
        core.say(e);
    }
}

fn progress(view: &View, id: u32) -> Option<f32> {
    [&view.main, &view.monitor].into_iter().flatten().flat_map(|s| &s.playing).find(|p| p.0 == id).map(|p| p.1)
}

fn device_combo(ui: &mut Ui, label: &str, salt: (&str, u32), cur: &mut Option<DevRef>, list: &[DevInfo], auto: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(150.0, 28.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, label, FontId::proportional(14.0), TEXT);
        let text = match cur {
            None => auto.to_string(),
            Some(d) if crate::devices::find(list, d).is_none() => format!("{} (nicht angeschlossen)", d.name),
            Some(d) => d.name.clone(),
        };
        ComboBox::from_id_salt(salt).width(380.0).truncate().selected_text(text).show_ui(ui, |ui| {
            if ui.selectable_label(cur.is_none(), auto).clicked() {
                *cur = None;
            }
            for d in list {
                if ui.selectable_label(cur.as_ref().is_some_and(|c| c.id == d.id), &d.name).clicked() {
                    *cur = Some(d.to_ref());
                }
            }
        });
    });
}

fn cable_notice(ui: &mut Ui, core: &Arc<Core>) {
    use crate::cable::Job;
    let job = core.job.lock().unwrap().clone();
    let (title, text) = match &job {
        Job::Idle => ("Es fehlt noch das virtuelle Mikrofon.", "MicTool lädt dafür VB-CABLE von vb-audio.com (Donationware) und richtet es ein. Windows fragt nach Adminrechten."),
        Job::Loading => ("VB-CABLE wird geladen ...", "Dauert nur ein paar Sekunden."),
        Job::Installing => ("VB-CABLE wird installiert ...", "Bestätige die Abfragen von Windows."),
        Job::Restart => ("Fast fertig: Bitte starte den PC neu.", "Danach richtet MicTool alles von selbst ein."),
        Job::Failed(e) => ("Das hat nicht geklappt.", e.as_str()),
    };
    Frame::new().fill(PANEL).stroke(Stroke::new(1.0, ACCENT)).corner_radius(6.0).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(title);
                hint(ui, text);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| match job {
                Job::Idle | Job::Failed(_) => {
                    if accent_button(ui, if job == Job::Idle { "Einrichten" } else { "Noch einmal" }).clicked() {
                        core.install_cable();
                    }
                    if job != Job::Idle && ui.button("Webseite öffnen").clicked() {
                        open_url("https://vb-audio.com/Cable/");
                    }
                }
                Job::Loading | Job::Installing => {
                    ui.spinner();
                }
                Job::Restart => {}
            });
        });
    });
}

