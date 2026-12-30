//! Farben, Schriften und eigene Bedienelemente.

use crate::dsp::{Biquad, lin_to_db};
use crate::model::{Band, BandKind, Config, FxKind, FxSlot, MAX_BANDS, ParamSpec, TONES};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::sync::Arc;

// Farben und Maße wie in FilmTool und AnimeTool, nur mit Gold als Hauptfarbe
pub const BG: Color32 = Color32::from_rgb(14, 14, 16);
/// Schwebende Fläche
pub const PANEL: Color32 = Color32::from_rgb(20, 20, 23);
/// Karte auf einer Fläche
pub const CARD: Color32 = Color32::from_rgb(27, 27, 31);
pub const RAISED: Color32 = Color32::from_rgb(35, 35, 40);
pub const HOVER: Color32 = Color32::from_rgb(45, 45, 51);
/// Gewählter Teil eines Umschalters
pub const PICKED: Color32 = Color32::from_rgb(58, 58, 66);
pub const LINE: Color32 = Color32::from_rgb(37, 37, 41);
pub const TEXT: Color32 = Color32::from_rgb(236, 236, 239);
pub const DIM: Color32 = Color32::from_rgb(162, 162, 172);
const MATT: Color32 = Color32::from_rgb(98, 98, 108);
/// Gefüllte Teile: Haken, Regler
const PRIMARY: Color32 = Color32::from_rgb(214, 134, 0);
/// Gold für Linien und Text
pub const ACCENT: Color32 = Color32::from_rgb(240, 181, 37);
/// Markierte Zeile
pub const TINT: Color32 = Color32::from_rgba_premultiplied(44, 27, 0, 52);
/// Schrift auf hellen Flächen
pub const ON_ACCENT: Color32 = Color32::from_rgb(19, 19, 22);
pub const RED: Color32 = Color32::from_rgb(240, 138, 138);
const RED_BG: Color32 = Color32::from_rgb(90, 34, 38);
const RED_TEXT: Color32 = Color32::from_rgb(255, 217, 217);
pub const GREEN: Color32 = Color32::from_rgb(105, 207, 160);

/// Abstand zwischen den Flächen und zum Fensterrand
pub const GAP: f32 = 12.0;
/// Höhe von Knöpfen und Feldern
pub const CONTROL: f32 = 32.0;
/// Breite der Beschriftung in Formularen
pub const LABEL: f32 = 200.0;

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
    pub const LOAD: &str = "\u{E896}";
    pub const CHECK: &str = "\u{E73E}";
    pub const KEYS: &str = "\u{E765}";
    pub const SHIELD: &str = "\u{EA18}";
    pub const APPS: &str = "\u{E71D}";
    pub const SPEAKER: &str = "\u{E767}";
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
            f.font_data.insert(key.into(), Arc::new(FontData::from_owned(b).tweak(egui::FontTweak {
                // Segoe UI sitzt sonst neben Haken und Symbolen einen Punkt zu tief
                y_offset_factor: if key.starts_with("segoe") { -0.07 } else { 0.0 },
                ..Default::default()
            })));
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
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size = vec2(CONTROL, CONTROL);
        s.spacing.combo_width = 120.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(12);
        v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(110) };
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = RAISED;
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = TINT;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.slider_trailing_fill = true;
        let r = CornerRadius::same(8);
        for (w, fill) in [
            (&mut v.widgets.noninteractive, CARD),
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

/// Symbolknopf. `on` färbt ihn ein.
pub fn icon_button(ui: &mut Ui, sym: &str, on: Option<Color32>, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(CONTROL, CONTROL), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tip));
    let near = resp.hovered() || resp.has_focus();
    let (bg, fg) = match on {
        Some(RED) => (RED_BG, RED_TEXT),
        Some(_) => (TINT, ACCENT),
        None if !ui.is_enabled() => (Color32::TRANSPARENT, MATT),
        None if near => (HOVER, TEXT),
        None => (Color32::TRANSPARENT, DIM),
    };
    ui.painter().rect_filled(r, 8.0, bg);
    focus_ring(ui, r, &resp);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, sym, FontId::new(15.0, icons()), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip)
}

fn focus_ring(ui: &Ui, r: Rect, resp: &Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    }
}

/// Haken zum An- und Ausschalten
pub fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    toggle_sized(ui, on, label, 24.0)
}

fn toggle_sized(ui: &mut Ui, on: &mut bool, label: &str, width: f32) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, label));
    let b = Rect::from_center_size(r.center(), vec2(16.0, 16.0));
    if *on {
        ui.painter().rect_filled(b, 4.0, PRIMARY);
        ui.painter().text(b.center(), Align2::CENTER_CENTER, ic::CHECK, FontId::new(11.0, icons()), Color32::WHITE);
    }
    if !*on || resp.has_focus() {
        let c = if resp.has_focus() { ACCENT } else if resp.hovered() { DIM } else { MATT };
        ui.painter().rect_stroke(b, 4.0, Stroke::new(1.0, c), StrokeKind::Inside);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn toggle_row(ui: &mut Ui, on: &mut bool, label: &str, hint: &str) -> bool {
    let mut c = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        // Schmal, damit der Haken mit den Beschriftungen darüber und darunter fluchtet
        c = toggle_sized(ui, on, label, 16.0).changed();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(3.0);
            // Auch die Beschriftung lässt sich anklicken
            if ui.add(egui::Label::new(label).sense(Sense::click())).clicked() {
                *on = !*on;
                c = true;
            }
            if hint.is_empty() {
                ui.add_space(3.0);
            } else {
                self::hint(ui, hint);
            }
        });
    });
    c
}

/// Der helle Knopf für den nächsten sinnvollen Schritt
pub fn accent_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(text).color(ON_ACCENT).family(bold())).fill(TEXT)).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "Alle stummschalten": hell, solange offen, rot, wenn stumm
pub fn mute_button(ui: &mut Ui, muted: bool, width: f32) -> bool {
    let (t, bg, fg) = if muted { ("Alle freigeben", RED_BG, RED_TEXT) } else { ("Alle stummschalten", TEXT, ON_ACCENT) };
    let b = egui::Button::new(RichText::new(t).color(fg).family(bold())).fill(bg);
    ui.add_sized([width, CONTROL], b)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Auswahl-Chip
pub fn chip(ui: &mut Ui, text: &str, on: bool) -> Response {
    let t = RichText::new(text).color(if on { TEXT } else { DIM });
    ui.add(egui::Button::selectable(on, t).fill(if on { PICKED } else { RAISED }).frame_when_inactive(true)).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Umschalter: mehrere Möglichkeiten in einem Feld, bei Platzmangel mehrzeilig.
/// Je Teil Name, gewählt, Hinweis. Liefert den angeklickten.
pub fn segment(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, items: &[(&str, bool, &str)]) -> Option<usize> {
    let font = FontId::proportional(14.0);
    let g: Vec<_> = items.iter().map(|i| ui.painter().layout_no_wrap(i.0.into(), font.clone(), TEXT)).collect();
    let max = ui.available_width().max(80.0);
    let (mut x, mut y, mut w) = (2.0, 2.0, 0f32);
    let mut at = vec![];
    for t in &g {
        let b = t.size().x + 24.0;
        if x > 2.0 && x + b + 2.0 > max {
            (x, y) = (2.0, y + 30.0);
        }
        at.push(Rect::from_min_size(pos2(x, y), vec2(b, 28.0)));
        w = w.max(x + b + 2.0);
        x += b + 2.0;
    }
    let (r, _) = ui.allocate_exact_size(vec2(w, y + 30.0), Sense::hover());
    ui.painter().rect_filled(r, 8.0, RAISED);
    let id = ui.scope_id().with(salt);
    let mut pick = None;
    for (k, ((name, on, tip), g)) in items.iter().zip(g).enumerate() {
        let b = at[k].translate(r.min.to_vec2());
        let mut resp = ui.interact(b, id.with(k), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *on, name));
        if !tip.is_empty() {
            resp = resp.on_hover_text(*tip);
        }
        if *on {
            ui.painter().rect_filled(b, 6.0, PICKED);
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(b, 6.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
        }
        let c = if *on || resp.hovered() { TEXT } else { DIM };
        ui.painter().galley_with_override_text_color(b.center() - g.size() / 2.0, g, c);
        if resp.clicked() {
            pick = Some(k);
        }
    }
    pick
}

/// Schwebende Fläche mit Inhalt. `pad`: Abstand des Inhalts zur Kante
pub fn panel<R>(ui: &mut Ui, name: &str, r: Rect, pad: Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.painter().rect(r, 18.0, PANEL, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let inner = r.shrink2(pad);
    let mut c = ui.new_child(egui::UiBuilder::new().id_salt(name).max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    c.set_clip_rect(inner.expand(4.0).intersect(ui.clip_rect()));
    add(&mut c)
}

/// Karte über die ganze Breite, mit Überschrift
pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let f = egui::Frame::new().fill(CARD).corner_radius(8.0).inner_margin(egui::Margin::same(16)).outer_margin(egui::Margin { bottom: 4, ..Default::default() });
    let r = f.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !title.is_empty() {
            ui.label(RichText::new(title).family(bold()));
        }
        add(ui)
    });
    r.inner
}

/// Zeile zum Auswählen, die Markierung geht über die ganze Breite
pub fn list_row(ui: &mut Ui, on: bool, sym: &str, name: &str, side: &str, color: Color32) -> (Rect, Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    if on || resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, 8.0, if on { TINT } else { RAISED });
    }
    focus_ring(ui, r, &resp);
    if !sym.is_empty() {
        ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, sym, FontId::new(15.0, icons()), if on { ACCENT } else { DIM });
    }
    let g = ui.painter().layout_no_wrap(name.into(), FontId::proportional(14.0), color);
    let full = r.right() - 36.0 - (r.left() + 40.0);
    let left = full - g.size().x - 12.0;
    text_elided(ui, pos2(r.left() + 40.0, r.center().y), full, name, 14.0, color);
    if !side.is_empty() && left > 30.0 {
        text_elided(ui, pos2(r.left() + 40.0 + g.size().x + 12.0, r.center().y), left, side, 12.0, DIM);
    }
    (r, resp.on_hover_cursor(egui::CursorIcon::PointingHand))
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).small().color(DIM)).wrap());
}

/// Beschriftung, so breit wie die von `param`
pub fn row_label(ui: &mut Ui, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(LABEL, CONTROL), Sense::hover());
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(14.0), DIM);
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).family(bold()));
}

/// Schmaler Balken mit hellem Griff. `log`: gleiche Wege sind gleiche Verhältnisse
pub fn regler(ui: &mut Ui, size: Vec2, v: &mut f32, (min, max): (f32, f32), log: bool, name: &str) -> Response {
    const GRIP: f32 = 14.0;
    let (r, mut resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let up = size.y > size.x;
    let log = log && min > 0.0;
    let range = max - min;
    let part = |v: f32| if log { (v / min).ln() / (max / min).ln() } else { (v - min) / range }.clamp(0.0, 1.0);
    let value = |t: f32| {
        let v = if log { min * (max / min).powf(t) } else { min + t * range };
        // Glatte Werte statt langer Kommazahlen
        let step = if log { 10f32.powf(v.abs().max(1e-6).log10().floor() - 2.0) } else if range <= 5.0 { 0.01 } else if range <= 40.0 { 0.1 } else { 1.0 };
        ((v / step).round() * step).clamp(min, max)
    };
    let before = *v;
    if let Some(p) = resp.interact_pointer_pos() {
        let t = if up { (r.bottom() - p.y - GRIP / 2.0) / (r.height() - GRIP) } else { (p.x - r.left() - GRIP / 2.0) / (r.width() - GRIP) };
        *v = value(t.clamp(0.0, 1.0));
    }
    if resp.has_focus() {
        // Sonst wandert der Fokus mit den Pfeiltasten weiter
        let f = egui::EventFilter { horizontal_arrows: !up, vertical_arrows: up, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, f));
        let (less, more) = if up { (egui::Key::ArrowDown, egui::Key::ArrowUp) } else { (egui::Key::ArrowLeft, egui::Key::ArrowRight) };
        let n = ui.input(|i| i.num_presses(more) as f32 - i.num_presses(less) as f32);
        if n != 0.0 {
            *v = value((part(*v) + n * 0.02).clamp(0.0, 1.0));
        }
    }
    if *v != before {
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), *v as f64, name));
    let t = part(*v);
    let p = ui.painter();
    let c = if up {
        let c = pos2(r.center().x, r.bottom() - GRIP / 2.0 - t * (r.height() - GRIP));
        p.rect_filled(Rect::from_center_size(r.center(), vec2(4.0, r.height())), 2.0, HOVER);
        // Die Mitte ist hier der Nullpunkt
        p.rect_filled(Rect::from_x_y_ranges(c.x - 2.0..=c.x + 2.0, c.y.min(r.center().y)..=c.y.max(r.center().y)), 2.0, PRIMARY);
        c
    } else {
        let c = pos2(r.left() + GRIP / 2.0 + t * (r.width() - GRIP), r.center().y);
        p.rect_filled(Rect::from_center_size(r.center(), vec2(r.width(), 4.0)), 2.0, HOVER);
        p.rect_filled(Rect::from_x_y_ranges(r.left()..=c.x, c.y - 2.0..=c.y + 2.0), 2.0, PRIMARY);
        c
    };
    p.circle_filled(c, GRIP / 2.0, TEXT);
    if resp.has_focus() {
        p.circle_stroke(c, GRIP / 2.0 + 2.0, Stroke::new(1.0, ACCENT));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn number<'a>(s: &ParamSpec, v: &'a mut f32) -> egui::DragValue<'a> {
    let range = s.max - s.min;
    let unit = if s.unit.starts_with(':') || s.unit.is_empty() { s.unit.to_string() } else { format!(" {}", s.unit) };
    egui::DragValue::new(v).range(s.min..=s.max).speed(range / 400.0).max_decimals(if range <= 40.0 { 1 } else { 0 }).suffix(unit).custom_formatter(|v, d| de(egui::emath::format_with_decimals_in_range(v, d))).custom_parser(un_de)
}

/// Deutsches Komma und richtiges Minus
pub fn de(s: String) -> String {
    s.replace('.', ",").replace('-', "\u{2212}")
}

/// Eingetippte Zahl, mit Komma oder Punkt und auch mit Einheit dahinter
pub fn un_de(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".").replace('\u{2212}', "-");
    let end = s.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-')).unwrap_or(s.len());
    s[..end].parse().ok()
}

/// Formularzeile: Beschriftung, Regler, Zahlenfeld. Doppelklick auf den Namen stellt den Standard wieder her.
pub fn param(ui: &mut Ui, s: &ParamSpec, v: &mut f32) -> bool {
    let before = *v;
    ui.horizontal(|ui| {
        let (r, l) = ui.allocate_exact_size(vec2(LABEL, CONTROL), Sense::click());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, s.name, FontId::proportional(14.0), DIM);
        if l.on_hover_text("Doppelklick: Standardwert").double_clicked() {
            *v = s.default;
        }
        let w = (ui.available_width() - 100.0).clamp(80.0, 420.0);
        regler(ui, vec2(w, 24.0), v, (s.min, s.max), s.log, s.name);
        ui.add_sized([84.0, CONTROL], number(s, v));
    });
    *v != before
}

/// Dasselbe als Block für mehrere Spalten: oben Name und Zahl, darunter der Regler
pub fn knob(ui: &mut Ui, s: &ParamSpec, v: &mut f32) -> bool {
    let before = *v;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let w = ui.available_width();
        ui.horizontal(|ui| {
            let (r, l) = ui.allocate_exact_size(vec2((w - 92.0).max(40.0), CONTROL), Sense::click());
            text_elided(ui, r.left_center(), r.width(), s.name, 14.0, DIM);
            if l.on_hover_text("Doppelklick: Standardwert").double_clicked() {
                *v = s.default;
            }
            ui.add_sized([84.0, CONTROL], number(s, v));
        });
        regler(ui, vec2(w, 28.0), v, (s.min, s.max), s.log, s.name);
    });
    *v != before
}

/// Regler in Spalten nebeneinander, bei wenig Platz untereinander
pub fn knobs<'a>(ui: &mut Ui, most: usize, list: impl IntoIterator<Item = (&'a ParamSpec, &'a mut f32)>) -> bool {
    let n = (((ui.available_width() + 24.0) / 214.0) as usize).clamp(1, most);
    let mut changed = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.columns(n, |c| {
            for (k, (s, v)) in list.into_iter().enumerate() {
                c[k % n].spacing_mut().item_spacing.x = 8.0;
                changed |= knob(&mut c[k % n], s, v);
            }
        });
    });
    changed
}

fn tone_values(cfg: &Config, mic: usize) -> Vec<f32> {
    let c = &cfg.mics[mic].chain;
    c.iter().find(|s| s.kind == FxKind::Tone).map_or_else(|| FxSlot::new(FxKind::Tone).p, |s| if s.enabled { s.p.clone() } else { vec![0.0, s.p[1], s.p[2]] })
}

/// Klangprofil per Klick wählen. Liefert true, wenn sich etwas geändert hat.
pub fn tone_row(ui: &mut Ui, cfg: &mut Config, mic: usize) -> bool {
    let cur = tone_values(cfg, mic)[0].round() as usize;
    let items: Vec<_> = TONES.iter().enumerate().map(|(k, t)| (t.name, k == cur, t.hint)).collect();
    let pick = segment(ui, "klang", &items);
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
            ui.painter().text(r.center_top() + vec2(0.0, 8.0), Align2::CENTER_CENTER, if flat { "0".into() } else { de(format!("{v:+.1}")) }, FontId::proportional(12.0), if flat { DIM } else { TEXT });
            let name = Rect::from_center_size(r.center_bottom() - vec2(0.0, 10.0), vec2(50.0, 20.0));
            ui.painter().text(name.center(), Align2::CENTER_CENTER, s.name, FontId::proportional(12.0), TEXT);
            if ui.interact(name, ui.scope_id().with(s.name), Sense::click()).on_hover_text("Doppelklick: auf 0 stellen").double_clicked() {
                *v = 0.0;
            }
            let bar = Rect::from_center_size(r.center(), vec2(24.0, 196.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(("band", s.name)).max_rect(bar));
            regler(&mut ui, bar.size(), v, (s.min, s.max), false, &format!("{} Hz", s.name));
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
    let round = r.height() / 2.0;
    p.rect_filled(r, round, PICKED.gamma_multiply(0.8));
    let db = lin_to_db(peak);
    for (from, to, c) in [(-60.0, -12.0, GREEN), (-12.0, -3.0, ACCENT), (-3.0, 0.0, RED)] {
        if db > from {
            p.rect_filled(Rect::from_x_y_ranges(x(from)..=x(db.min(to)), r.y_range()), if db <= to && from == -60.0 { round } else { 1.0 }, c);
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
pub fn eq_graph(ui: &mut Ui, bands: &mut Vec<Band>, sel: &mut usize, spectrum: &[f32], height: f32) -> bool {
    let size = vec2(ui.available_width(), height);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(r);
    p.rect_filled(r, 8.0, Color32::from_rgb(16, 16, 19));
    let plot = r.shrink2(vec2(6.0, 14.0));
    let fx = |f: f32| plot.left() + plot.width() * (f / F_LO).ln() / (F_HI / F_LO).ln();
    let xf = |x: f32| F_LO * ((x - plot.left()) / plot.width() * (F_HI / F_LO).ln()).exp();
    let gy = |g: f32| plot.center().y - g / DB_SPAN * plot.height() * 0.5;
    let yg = |y: f32| (plot.center().y - y) / (plot.height() * 0.5) * DB_SPAN;

    let grid = Stroke::new(1.0, Color32::from_rgb(28, 28, 32));
    let small = FontId::proportional(11.0);
    let marks = [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1e3, "1k"), (2e3, "2k"), (5e3, "5k"), (1e4, "10k")];
    for (f, _) in marks {
        p.vline(fx(f), r.y_range(), grid);
    }
    for g in [-12.0, -6.0, 0.0, 6.0, 12.0] {
        p.hline(r.x_range(), gy(g), if g == 0.0 { Stroke::new(1.0, HOVER) } else { grid });
    }

    // Live-Spektrum (-90..-10 dB)
    if spectrum.len() > 1 {
        let n = spectrum.len();
        let mut mesh = egui::Mesh::default();
        for (i, v) in spectrum.iter().enumerate() {
            let x = plot.left() + plot.width() * i as f32 / (n - 1) as f32;
            let y = r.bottom() - ((v + 90.0) / 80.0).clamp(0.0, 1.0) * r.height();
            mesh.colored_vertex(pos2(x, y), Color32::from_rgb(51, 51, 59));
            mesh.colored_vertex(pos2(x, r.bottom()), Color32::from_rgb(51, 51, 59));
            if i > 0 {
                let k = i as u32 * 2;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(egui::Shape::mesh(mesh));
    }
    for g in [-12.0, -6.0, 0.0, 6.0, 12.0] {
        p.text(pos2(r.left() + 4.0, gy(g) - 1.0), Align2::LEFT_BOTTOM, if g == 0.0 { "0".into() } else { de(format!("{g:+.0}")) }, small.clone(), DIM);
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
        p.circle(c, if on { 10.0 } else { 8.0 }, if on { ACCENT } else { CARD }, Stroke::new(1.5, if b.on { ACCENT } else { DIM }));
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

    /// Ein Bild zeichnen, mit den angegebenen Mausereignissen
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut Ui)) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))), events, ..Default::default() };
        let _ = ctx.run_ui(input, |ui| add(ui));
    }

    fn click(ctx: &egui::Context, pos: Pos2, add: &mut dyn FnMut(&mut Ui)) {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, vec![], add);
        frame(ctx, vec![egui::Event::PointerMoved(pos)], add);
        frame(ctx, vec![button(true)], add);
        frame(ctx, vec![button(false)], add);
    }

    #[test]
    fn controls_react_to_clicks() {
        let ctx = egui::Context::default();
        setup_style(&ctx);
        // Der Haken schaltet über das Kästchen und über den Text
        let mut on = false;
        for x in [8.0, 60.0] {
            click(&ctx, pos2(x, 12.0), &mut |ui| {
                toggle_row(ui, &mut on, "Ein langer Name", "");
            });
        }
        assert!(!on, "zweimal umgeschaltet");
        click(&ctx, pos2(60.0, 12.0), &mut |ui| {
            toggle_row(ui, &mut on, "Ein langer Name", "");
        });
        assert!(on);
        // Umschalter, auch wenn er in die zweite Zeile umbricht
        let mut picked = None;
        let names = ["Eins und mehr", "Zwei und mehr", "Drei und mehr"].map(|n| (n, false, ""));
        for (pos, want) in [(pos2(20.0, 16.0), 0), (pos2(20.0, 46.0), 2)] {
            click(&ctx, pos, &mut |ui| {
                ui.set_max_width(260.0);
                picked = segment(ui, "test", &names).or(picked);
            });
            assert_eq!(picked, Some(want));
        }
        // Regler: Mitte, beide Enden, logarithmisch
        for (x, log, want) in [(100.0, false, 50.0), (2.0, false, 1.0), (199.0, false, 100.0), (100.0, true, 10.0)] {
            let mut v = 30.0;
            click(&ctx, pos2(x, 12.0), &mut |ui| {
                regler(ui, vec2(200.0, 24.0), &mut v, (1.0, 100.0), log, "Test");
            });
            assert!((v - want).abs() <= 1.0, "{x} {log}: {v}");
        }
    }

    #[test]
    fn german_numbers() {
        assert_eq!(de("-2.5".into()), "\u{2212}2,5");
        for (t, v) in [("\u{2212}2,5 dB", Some(-2.5)), ("-3.5", Some(-3.5)), ("12", Some(12.0)), ("3,2 :1", Some(3.2)), ("abc", None)] {
            assert_eq!(un_de(t), v, "{t}");
        }
    }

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
