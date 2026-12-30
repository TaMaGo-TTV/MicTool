//! Farben, Schriften und eigene Bedienelemente.

use crate::dsp::{Biquad, lin_to_db};
use crate::model::{Band, BandKind, Config, FxKind, FxSlot, MAX_BANDS, ParamSpec, TONES};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(22, 23, 25);
pub const PANEL: Color32 = Color32::from_rgb(29, 31, 34);
pub const RAISED: Color32 = Color32::from_rgb(40, 43, 47);
pub const HOVER: Color32 = Color32::from_rgb(52, 56, 61);
pub const LINE: Color32 = Color32::from_rgb(54, 58, 63);
pub const TEXT: Color32 = Color32::from_rgb(230, 231, 233);
pub const DIM: Color32 = Color32::from_rgb(158, 163, 170);
pub const ACCENT: Color32 = Color32::from_rgb(232, 163, 61);
pub const ON_ACCENT: Color32 = Color32::from_rgb(28, 24, 18);
pub const RED: Color32 = Color32::from_rgb(224, 82, 86);
pub const GREEN: Color32 = Color32::from_rgb(88, 186, 141);

/// Zeichen aus "Segoe Fluent Icons" bzw. "Segoe MDL2 Assets" (bei Windows dabei)
pub mod ic {
    pub const MIC: &str = "\u{E720}";
    pub const MIC_OFF: &str = "\u{EC54}";
    pub const HEAD: &str = "\u{E7F6}";
    pub const GEAR: &str = "\u{E713}";
    pub const ADD: &str = "\u{E710}";
    pub const DEL: &str = "\u{E74D}";
    pub const PLAY: &str = "\u{E768}";
    pub const STOP: &str = "\u{E71A}";
    pub const MORE: &str = "\u{E712}";
    pub const REC: &str = "\u{E7C8}";
    pub const MUSIC: &str = "\u{E8D6}";
    pub const SCREEN: &str = "\u{E7F4}";
    pub const PHONE: &str = "\u{E8EA}";
    pub const X: &str = "\u{E711}";
    pub const WARN: &str = "\u{E7BA}";
    pub const GRIP: &str = "\u{E76F}";
    pub const OPEN: &str = "\u{E8A7}";
    pub const POWER: &str = "\u{E7E8}";
}

pub fn bold() -> FontFamily {
    FontFamily::Name("fett".into())
}
pub fn icons() -> FontFamily {
    FontFamily::Name("symbole".into())
}

pub fn setup_style(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let base = f.families[&FontFamily::Proportional].clone();
    let dir = std::env::var("WINDIR").unwrap_or("C:\\Windows".into()) + "\\Fonts\\";
    let mut add = |key: &str, files: &[&str], fam: FontFamily, fallback: &[String]| {
        let mut list = vec![];
        if let Some(b) = files.iter().find_map(|n| std::fs::read(dir.clone() + n).ok()) {
            f.font_data.insert(key.into(), Arc::new(FontData::from_owned(b)));
            list.push(key.to_string());
        }
        list.extend_from_slice(fallback);
        f.families.insert(fam, list);
    };
    add("segoe", &["segoeui.ttf"], FontFamily::Proportional, &base);
    add("segoe-fett", &["seguisb.ttf", "segoeuib.ttf"], bold(), &base);
    add("fluent", &["SegoeIcons.ttf", "segmdl2.ttf"], icons(), &base);
    ctx.set_fonts(f);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles = [
            (Small, FontId::proportional(12.0)),
            (Body, FontId::proportional(14.0)),
            (Button, FontId::proportional(14.0)),
            (Heading, FontId::new(20.0, bold())),
            (Monospace, FontId::monospace(13.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size = vec2(32.0, 28.0);
        s.spacing.combo_width = 120.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = Color32::from_rgb(16, 17, 19);
        v.faint_bg_color = PANEL;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.slider_trailing_fill = true;
        let r = CornerRadius::same(6);
        for (w, fill) in [
            (&mut v.widgets.noninteractive, PANEL),
            (&mut v.widgets.inactive, RAISED),
            (&mut v.widgets.hovered, HOVER),
            (&mut v.widgets.active, HOVER),
            (&mut v.widgets.open, HOVER),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.corner_radius = r;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1.0, TEXT);
            w.expansion = 0.0;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        // Tastaturfokus sichtbar machen
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    });
}

pub fn icon(s: &str, size: f32) -> RichText {
    RichText::new(s).font(FontId::new(size, icons()))
}

/// Runder Symbolknopf. `on` färbt ihn ein.
pub fn icon_button(ui: &mut Ui, sym: &str, on: Option<Color32>, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tip));
    let bg = match on {
        Some(c) => c,
        None if resp.hovered() || resp.has_focus() => HOVER,
        None => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(r, 6.0, bg);
    let fg = if on.is_some() { ON_ACCENT } else if ui.is_enabled() { TEXT } else { LINE };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, sym, FontId::new(15.0, icons()), fg);
    resp.on_hover_text(tip)
}

pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, label));
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let bg = if *on { ACCENT } else { RAISED };
    ui.painter().rect_filled(r, 10.0, bg);
    if !*on || resp.has_focus() {
        ui.painter().rect_stroke(r, 10.0, Stroke::new(1.0, if resp.has_focus() { TEXT } else { LINE }), StrokeKind::Inside);
    }
    let c = pos2(egui::lerp(r.left() + 10.0..=r.right() - 10.0, t), r.center().y);
    ui.painter().circle_filled(c, 6.5, if *on { ON_ACCENT } else { DIM });
    resp
}

pub fn toggle_row(ui: &mut Ui, on: &mut bool, label: &str, hint: &str) -> bool {
    ui.horizontal(|ui| {
        let c = toggle(ui, on, label).changed();
        if hint.is_empty() {
            ui.label(label);
        } else {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(label);
                ui.label(RichText::new(hint).small().color(DIM));
            });
        }
        c
    })
    .inner
}

pub fn accent_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(text).color(ON_ACCENT).family(bold())).fill(ACCENT))
}

/// Auswahl-Chip
pub fn chip(ui: &mut Ui, text: &str, on: bool) -> Response {
    let t = RichText::new(text).color(if on { ON_ACCENT } else { TEXT });
    ui.add(egui::Button::new(t).fill(if on { ACCENT } else { RAISED }))
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(DIM));
}

/// Beschriftung, so breit wie die von `param`
pub fn row_label(ui: &mut Ui, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(150.0, 28.0), Sense::hover());
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(14.0), TEXT);
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).family(bold()).size(15.0));
}

/// Beschriftung, Regler, Zahlenfeld. Doppelklick auf den Namen stellt den Standard wieder her.
pub fn param(ui: &mut Ui, s: &ParamSpec, v: &mut f32) -> bool {
    let before = *v;
    ui.horizontal(|ui| {
        let (r, l) = ui.allocate_exact_size(vec2(150.0, 28.0), Sense::click());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, s.name, FontId::proportional(14.0), TEXT);
        if l.on_hover_text("Doppelklick: Standardwert").double_clicked() {
            *v = s.default;
        }
        ui.spacing_mut().slider_width = (ui.available_width() - 100.0).clamp(80.0, 420.0);
        ui.add(egui::Slider::new(v, s.min..=s.max).logarithmic(s.log).show_value(false).trailing_fill(true));
        let range = s.max - s.min;
        let dec = if range <= 40.0 { 1 } else { 0 };
        let unit = if s.unit.starts_with(':') || s.unit.is_empty() { s.unit.to_string() } else { format!(" {}", s.unit) };
        ui.add_sized([84.0, 26.0], egui::DragValue::new(v).range(s.min..=s.max).speed(range / 400.0).max_decimals(dec).suffix(unit));
    });
    *v != before
}

fn tone_values(cfg: &Config, mic: usize) -> Vec<f32> {
    let c = &cfg.mics[mic].chain;
    c.iter().find(|s| s.kind == FxKind::Tone).map_or_else(|| FxSlot::new(FxKind::Tone).p, |s| if s.enabled { s.p.clone() } else { vec![0.0, s.p[1], s.p[2]] })
}

/// Klangprofil per Klick wählen. Liefert true, wenn sich etwas geändert hat.
pub fn tone_row(ui: &mut Ui, cfg: &mut Config, mic: usize) -> bool {
    let cur = tone_values(cfg, mic)[0].round() as usize;
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        ui.label(RichText::new("Klang").color(DIM));
        for (k, t) in TONES.iter().enumerate() {
            if chip(ui, t.name, k == cur).on_hover_text(t.hint).clicked() {
                pick = Some(k);
            }
        }
    });
    if let Some(k) = pick {
        let s = cfg.tone_mut(mic);
        (s.p[0], s.enabled) = (k as f32, true);
    }
    pick.is_some()
}

/// Stärke des Klangprofils und Gesamtlautstärke
pub fn tone_sliders(ui: &mut Ui, cfg: &mut Config, mic: usize) {
    let mut p = tone_values(cfg, mic);
    let sp = FxKind::Tone.specs();
    let a = p[0] > 0.0 && param(ui, &sp[1], &mut p[1]);
    let b = param(ui, &sp[2], &mut p[2]);
    if a || b {
        let s = cfg.tone_mut(mic);
        (s.p, s.enabled) = (p, true);
    }
}

/// Zehn senkrechte Schieber. Doppelklick auf die Frequenz stellt ein Band auf 0.
pub fn graphic_eq(ui: &mut Ui, p: &mut [f32]) {
    let specs = FxKind::GraphicEq.specs();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (v, s) in p.iter_mut().zip(specs) {
            let flat = v.abs() < 0.05;
            let (r, _) = ui.allocate_exact_size(vec2(48.0, 244.0), Sense::hover());
            ui.painter().text(r.center_top() + vec2(0.0, 8.0), Align2::CENTER_CENTER, if flat { "0".into() } else { format!("{v:+.1}") }, FontId::proportional(12.0), if flat { DIM } else { TEXT });
            let name = Rect::from_center_size(r.center_bottom() - vec2(0.0, 10.0), vec2(50.0, 20.0));
            ui.painter().text(name.center(), Align2::CENTER_CENTER, s.name, FontId::proportional(12.0), TEXT);
            if ui.interact(name, ui.scope_id().with(s.name), Sense::click()).on_hover_text("Doppelklick: auf 0 stellen").double_clicked() {
                *v = 0.0;
            }
            let bar = Rect::from_center_size(r.center(), vec2(ui.spacing().interact_size.y.max(18.0), 196.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(("band", s.name)).max_rect(bar));
            ui.spacing_mut().slider_width = 196.0;
            let r = ui.add(egui::Slider::new(v, s.min..=s.max).vertical().show_value(false).trailing_fill(false).step_by(0.5));
            r.widget_info(|| egui::WidgetInfo::slider(true, *v as f64, format!("{} Hz", s.name)));
        }
    });
    hint(ui, "Frequenzen in Hz, je Band bis zu 12 dB.");
}

/// Einzeiliger Text, der bei Platzmangel mit "…" endet
pub fn text_elided(ui: &Ui, left_center: Pos2, width: f32, text: &str, size: f32, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(10.0));
    let g = ui.painter().layout_job(job);
    ui.painter().galley(left_center - vec2(0.0, g.size().y * 0.5), g, color);
}

/// Pegelanzeige von -60 bis 0 dB
pub fn meter(ui: &mut Ui, size: Vec2, peak: f32, marks: &[(f32, Color32)]) -> Rect {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_meter(ui, r, peak, marks);
    r
}

pub fn paint_meter(ui: &Ui, r: Rect, peak: f32, marks: &[(f32, Color32)]) {
    let x = |db: f32| r.left() + r.width() * ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let p = ui.painter_at(r.expand(3.0));
    p.rect_filled(r, 2.0, Color32::from_rgb(14, 15, 16));
    let db = lin_to_db(peak);
    for (from, to, c) in [(-60.0, -12.0, GREEN), (-12.0, -3.0, ACCENT), (-3.0, 0.0, RED)] {
        if db > from {
            p.rect_filled(Rect::from_x_y_ranges(x(from)..=x(db.min(to)), r.y_range()), 1.0, c);
        }
    }
    for (m, c) in marks {
        p.vline(x(*m), r.expand(3.0).y_range(), Stroke::new(2.0, *c));
    }
}

// ---------------------------------------------------------------- EQ-Kurve

const F_LO: f32 = 20.0;
const F_HI: f32 = 20_000.0;
const DB_SPAN: f32 = 18.0;

/// Zieht Bänder direkt in der Kurve. Liefert true bei Änderung.
pub fn eq_graph(ui: &mut Ui, bands: &mut Vec<Band>, sel: &mut usize, spectrum: &[f32]) -> bool {
    let size = vec2(ui.available_width(), 260.0);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(r);
    p.rect_filled(r, 6.0, Color32::from_rgb(16, 17, 19));
    let plot = r.shrink2(vec2(6.0, 14.0));
    let fx = |f: f32| plot.left() + plot.width() * (f / F_LO).ln() / (F_HI / F_LO).ln();
    let xf = |x: f32| F_LO * ((x - plot.left()) / plot.width() * (F_HI / F_LO).ln()).exp();
    let gy = |g: f32| plot.center().y - g / DB_SPAN * plot.height() * 0.5;
    let yg = |y: f32| (plot.center().y - y) / (plot.height() * 0.5) * DB_SPAN;

    let grid = Stroke::new(1.0, Color32::from_rgb(36, 38, 42));
    let small = FontId::proportional(11.0);
    let marks = [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1e3, "1k"), (2e3, "2k"), (5e3, "5k"), (1e4, "10k")];
    for (f, _) in marks {
        p.vline(fx(f), r.y_range(), grid);
    }
    for g in [-12.0, -6.0, 0.0, 6.0, 12.0] {
        p.hline(r.x_range(), gy(g), if g == 0.0 { Stroke::new(1.0, LINE) } else { grid });
        p.text(pos2(r.left() + 4.0, gy(g) - 1.0), Align2::LEFT_BOTTOM, format!("{g:+.0}"), small.clone(), DIM);
    }

    // Live-Spektrum (-90..-10 dB)
    if spectrum.len() > 1 {
        let n = spectrum.len();
        let mut mesh = egui::Mesh::default();
        for (i, v) in spectrum.iter().enumerate() {
            let x = plot.left() + plot.width() * i as f32 / (n - 1) as f32;
            let y = r.bottom() - ((v + 90.0) / 80.0).clamp(0.0, 1.0) * r.height();
            mesh.colored_vertex(pos2(x, y), Color32::from_rgb(38, 62, 54));
            mesh.colored_vertex(pos2(x, r.bottom()), Color32::from_rgb(38, 62, 54));
            if i > 0 {
                let k = i as u32 * 2;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(egui::Shape::mesh(mesh));
    }
    for (f, t) in marks {
        p.text(pos2(fx(f) + 3.0, r.bottom() - 2.0), Align2::LEFT_BOTTOM, t, small.clone(), DIM);
    }

    let before = bands.clone();
    let handle = |b: &Band| pos2(fx(b.freq), gy(if b.kind.has_gain() { b.gain } else { 0.0 }));
    let nearest = |bands: &[Band], at: Pos2| {
        (0..bands.len())
            .map(|i| (i, handle(&bands[i]).distance(at)))
            .filter(|(_, d)| *d < 22.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    let drag_id = resp.id.with("ziehen");
    if resp.drag_started() {
        let hit = ui.input(|i| i.pointer.press_origin()).and_then(|o| nearest(bands, o));
        ui.data_mut(|d| d.insert_temp(drag_id, hit));
        if let Some(i) = hit {
            *sel = i;
        }
    }
    if resp.clicked() {
        if let Some(i) = resp.interact_pointer_pos().and_then(|o| nearest(bands, o)) {
            *sel = i;
        }
    }
    if let (true, Some(pos)) = (resp.dragged(), resp.interact_pointer_pos()) {
        if let Some(b) = ui.data(|d| d.get_temp::<Option<usize>>(drag_id)).flatten().and_then(|i| bands.get_mut(i)) {
            b.freq = xf(pos.x).clamp(F_LO, F_HI);
            if b.kind.has_gain() {
                b.gain = (yg(pos.y).clamp(-DB_SPAN, DB_SPAN) * 10.0).round() / 10.0;
            }
        }
    }
    if resp.double_clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if nearest(bands, pos).is_none() && bands.len() < MAX_BANDS {
                bands.push(Band::new(BandKind::Peak, xf(pos.x).clamp(F_LO, F_HI), yg(pos.y).clamp(-DB_SPAN, DB_SPAN), 1.0));
                *sel = bands.len() - 1;
            }
        }
    }
    if resp.secondary_clicked() {
        if let Some(i) = resp.interact_pointer_pos().and_then(|o| nearest(bands, o)) {
            bands.remove(i);
            *sel = 0;
        }
    }
    if resp.hovered() {
        let s = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta)).y;
        if let Some(b) = bands.get_mut(*sel).filter(|_| s != 0.0) {
            b.q = (b.q * (s * 0.004).exp()).clamp(0.1, 20.0);
        }
        if ui.input(|i| i.pointer.hover_pos()).and_then(|o| nearest(bands, o)).is_some() {
            ui.set_cursor_icon_compat(egui::CursorIcon::Grab);
        }
    }

    let filters: Vec<Biquad> = bands.iter().filter(|b| b.on).map(Biquad::from_band).collect();
    let line: Vec<Pos2> = (0..=240)
        .map(|i| {
            let x = plot.left() + plot.width() * i as f32 / 240.0;
            pos2(x, gy(filters.iter().map(|q| q.mag_db(xf(x))).sum::<f32>().clamp(-40.0, 40.0)))
        })
        .collect();
    p.add(egui::Shape::line(line, Stroke::new(2.0, ACCENT)));
    for (i, b) in bands.iter().enumerate() {
        let c = handle(b);
        let on = i == *sel;
        p.circle(c, if on { 10.0 } else { 8.0 }, if on { ACCENT } else { RAISED }, Stroke::new(1.5, if b.on { ACCENT } else { DIM }));
        p.text(c, Align2::CENTER_CENTER, (i + 1).to_string(), FontId::new(11.0, bold()), if on { ON_ACCENT } else { TEXT });
    }
    *bands != before
}

trait CursorCompat {
    fn set_cursor_icon_compat(&self, c: egui::CursorIcon);
}
impl CursorCompat for Ui {
    fn set_cursor_icon_compat(&self, c: egui::CursorIcon) {
        self.ctx().output_mut(|o| o.cursor_icon = c);
    }
}

/// FFT des Abgriffs, auf 160 logarithmische Stufen verteilt und geglättet
pub struct Spectrum {
    fft: Arc<dyn rustfft::Fft<f32>>,
    pub bins: Vec<f32>,
}

impl Default for Spectrum {
    fn default() -> Self {
        Spectrum { fft: rustfft::FftPlanner::new().plan_fft_forward(crate::engine::TAP), bins: vec![-120.0; 160] }
    }
}

impl Spectrum {
    pub fn update(&mut self, x: &[f32]) {
        use rustfft::num_complex::Complex;
        let n = x.len();
        let mut b: Vec<Complex<f32>> = x
            .iter()
            .enumerate()
            .map(|(i, v)| Complex::new(v * (0.5 - 0.5 * (i as f32 / n as f32 * std::f32::consts::TAU).cos()), 0.0))
            .collect();
        self.fft.process(&mut b);
        let m = self.bins.len();
        let f = |i: f32| F_LO * (F_HI / F_LO).powf(i / (m - 1) as f32) * n as f32 / crate::dsp::SR;
        for i in 0..m {
            let (a, z) = (f(i as f32 - 0.5), f(i as f32 + 0.5));
            let (a, z) = (a.floor().max(1.0) as usize, (z.ceil() as usize).min(n / 2));
            let pow = b[a..z.max(a + 1)].iter().map(|c| c.norm_sqr()).fold(0f32, f32::max);
            let db = 10.0 * (pow * 16.0 / (n * n) as f32).max(1e-12).log10();
            let old = self.bins[i];
            self.bins[i] = old + (db - old) * if db > old { 0.5 } else { 0.12 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_finds_the_tone() {
        let mut s = Spectrum::default();
        let x = crate::dsp::tests::sine(1000.0, 0.5, crate::engine::TAP);
        (0..30).for_each(|_| s.update(&x));
        let top = (0..160).max_by(|a, b| s.bins[*a].total_cmp(&s.bins[*b])).unwrap();
        let hz = F_LO * (F_HI / F_LO).powf(top as f32 / 159.0);
        assert!((hz / 1000.0 - 1.0).abs() < 0.05, "{hz}");
        assert!((s.bins[top] + 6.0).abs() < 1.5, "{}", s.bins[top]);
    }
}
