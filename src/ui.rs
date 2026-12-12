//! User interface: light / dark themes in a clean, Apple-style layout (floating sidebar, inset grouped
//! cards, capsule controls), test panels, guided full run, calibration and report export.
use crate::audio::Tone;
use crate::calib;
use crate::dualsense::{Btn, TriggerEffect, TOUCH_W};
use crate::model::View;
use crate::tests::{Status, TestId};
use crate::{App, CalStep, RumblePattern, StickTest, Tab, Wizard};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use std::cell::Cell;
use std::f32::consts::{PI, TAU};

// ---------------------------------------------------------------- theme

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub side: Color32,
    pub card: Color32,
    pub field: Color32,
    pub stroke: Color32,
    pub sep: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub ok: Color32,
    pub bad: Color32,
    pub warn: Color32,
    pub thumb: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 { Color32::from_rgb(r, g, b) }

pub const DARK: Pal = Pal {
    dark: true,
    bg: rgb(0, 0, 0),
    side: rgb(28, 28, 30),
    card: rgb(28, 28, 30),
    field: rgb(44, 44, 46),
    stroke: rgb(56, 56, 58),
    sep: rgb(48, 48, 52),
    text: rgb(255, 255, 255),
    text2: rgb(152, 152, 159),
    text3: rgb(99, 99, 102),
    accent: rgb(10, 132, 255),
    ok: rgb(48, 209, 88),
    bad: rgb(255, 69, 58),
    warn: rgb(255, 159, 10),
    thumb: rgb(99, 99, 102),
};

pub const LIGHT: Pal = Pal {
    dark: false,
    bg: rgb(242, 242, 247),
    side: rgb(255, 255, 255),
    card: rgb(255, 255, 255),
    field: rgb(232, 232, 237),
    stroke: rgb(216, 216, 222),
    sep: rgb(226, 226, 232),
    text: rgb(0, 0, 0),
    text2: rgb(110, 110, 115),
    text3: rgb(160, 160, 166),
    accent: rgb(0, 122, 255),
    ok: rgb(40, 180, 75),
    bad: rgb(255, 59, 48),
    warn: rgb(240, 140, 0),
    thumb: rgb(255, 255, 255),
};

thread_local! { static PAL: Cell<Pal> = const { Cell::new(DARK) }; }
pub fn pal() -> Pal { PAL.with(|p| p.get()) }

fn semibold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("semibold".into())) }
fn bold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("bold".into())) }

pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let add = |fonts: &mut egui::FontDefinitions, name: &str, data: &'static [u8]| {
        fonts.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_static(data)));
    };
    add(&mut fonts, "inter", include_bytes!("../assets/fonts/Inter-Regular.otf"));
    add(&mut fonts, "inter-sb", include_bytes!("../assets/fonts/Inter-SemiBold.otf"));
    add(&mut fonts, "inter-b", include_bytes!("../assets/fonts/Inter-Bold.otf"));
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "inter".into());
    let mut sb = vec!["inter-sb".to_string()]; sb.extend(fallback.iter().cloned());
    let mut b = vec!["inter-b".to_string()]; b.extend(fallback.iter().cloned());
    fonts.families.insert(FontFamily::Name("semibold".into()), sb);
    fonts.families.insert(FontFamily::Name("bold".into()), b);
    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context, p: Pal) {
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.field;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.override_text_color = None;
    let r = CornerRadius::same(8);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.sep);
    v.widgets.noninteractive.bg_fill = p.card;
    v.widgets.noninteractive.weak_bg_fill = p.card;
    v.widgets.inactive.bg_fill = p.field;
    v.widgets.inactive.weak_bg_fill = p.field;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.hovered.bg_fill = p.field.gamma_multiply(if p.dark { 1.35 } else { 0.94 });
    v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.active.bg_fill = p.accent;
    v.widgets.active.weak_bg_fill = p.accent.gamma_multiply(0.8);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.open.weak_bg_fill = p.field;
    v.slider_trailing_fill = true;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if p.dark { 120 } else { 40 }) };
    v.popup_shadow = v.window_shadow;
    v.window_stroke = Stroke::new(1.0, p.stroke);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.slider_rail_height = 4.0;
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Heading, semibold(22.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(egui::TextStyle::Monospace, FontId::monospace(12.5));
    });
}

fn resolve_theme(app: &mut App, ctx: &egui::Context) -> Pal {
    let dark = match app.theme_pref {
        1 => false,
        2 => true,
        _ => ctx.system_theme().map(|t| t == egui::Theme::Dark).unwrap_or(true),
    };
    let p = if dark { DARK } else { LIGHT };
    if app.applied_dark != Some(dark) {
        apply_theme(ctx, p);
        app.applied_dark = Some(dark);
    }
    PAL.with(|c| c.set(p));
    p
}

// ---------------------------------------------------------------- widgets

#[derive(Clone, Copy, PartialEq)]
enum Kind { Prominent, Tinted, Plain }

/// Capsule button in the system style.
fn pill(ui: &mut egui::Ui, text: &str, kind: Kind, color: Color32) -> egui::Response {
    let p = pal();
    let font = semibold(13.5);
    let (fill, fg) = match kind {
        Kind::Prominent => (color, Color32::WHITE),
        Kind::Tinted => (color.gamma_multiply(if p.dark { 0.24 } else { 0.13 }), color),
        Kind::Plain => (p.field, if color == p.accent { p.text } else { color }),
    };
    let enabled = ui.is_enabled();
    let fg = if enabled { fg } else { fg.gamma_multiply(0.45) };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let size = Vec2::new(galley.size().x + 26.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hov = resp.hovered();
    let press = resp.is_pointer_button_down_on();
    let fill = if press { fill.gamma_multiply(0.8) } else if hov { lighten(fill, if p.dark { 1.18 } else { 0.95 }) } else { fill };
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, CornerRadius::same(15), fill);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    }
    if hov { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    resp
}

fn lighten(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| ((v as f32) * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(f(c.r()), f(c.g()), f(c.b()), c.a())
}

/// iOS-style segmented control. Returns true when the selection changed.
fn segmented(ui: &mut egui::Ui, sel: &mut usize, labels: &[&str], width: f32) -> bool {
    let p = pal();
    let h = 30.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), egui::Sense::hover());
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect_filled(rect, CornerRadius::same(15), p.field);
    let n = labels.len().max(1);
    let w = rect.width() / n as f32;
    let mut changed = false;
    // animated thumb
    let id = ui.scope_id().with(("seg", labels.first().copied().unwrap_or("")));
    let x = ui.ctx().animate_value_with_time(id, *sel as f32, 0.18);
    let thumb = Rect::from_min_size(Pos2::new(rect.left() + x * w + 2.0, rect.top() + 2.0), Vec2::new(w - 4.0, h - 4.0));
    painter.rect_filled(thumb.translate(Vec2::new(0.0, 1.0)), CornerRadius::same(13), Color32::from_black_alpha(if p.dark { 60 } else { 18 }));
    painter.rect_filled(thumb, CornerRadius::same(13), p.thumb);
    for (i, l) in labels.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.left() + i as f32 * w, rect.top()), Vec2::new(w, h));
        let resp = ui.interact(r, id.with(i), egui::Sense::click());
        if resp.clicked() && *sel != i { *sel = i; changed = true; }
        if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        let col = if *sel == i { p.text } else { p.text2 };
        painter.text(r.center(), Align2::CENTER_CENTER, *l, if *sel == i { semibold(13.0) } else { FontId::proportional(13.0) }, col);
    }
    changed
}

/// iOS-style switch.
fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let p = pal();
    let size = Vec2::new(44.0, 26.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() { *on = !*on; resp.mark_changed(); }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let track = egui::lerp(egui::Rgba::from(p.field)..=egui::Rgba::from(p.ok), t);
    ui.painter().rect_filled(rect, CornerRadius::same(13), Color32::from(track));
    let cx = egui::lerp(rect.left() + 13.0..=rect.right() - 13.0, t);
    ui.painter().circle_filled(Pos2::new(cx, rect.center().y + 1.0), 11.0, Color32::from_black_alpha(40));
    ui.painter().circle_filled(Pos2::new(cx, rect.center().y), 11.0, Color32::WHITE);
    resp
}

fn toggle_row(ui: &mut egui::Ui, label: &str, on: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { changed = toggle(ui, on).changed(); });
    });
    changed
}

fn status_chip(ui: &mut egui::Ui, s: Status) {
    let p = pal();
    let (txt, col) = match s {
        Status::Pass => ("Passed", p.ok), Status::Fail => ("Failed", p.bad), Status::Skipped => ("Skipped", p.text2), Status::Pending => ("Pending", p.warn),
    };
    let g = ui.painter().layout_no_wrap(txt.into(), semibold(11.5), col);
    let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x + 16.0, 20.0), egui::Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(10), col.gamma_multiply(if p.dark { 0.22 } else { 0.13 }));
    ui.painter().galley(r.center() - g.size() / 2.0, g, col);
}

/// Vector status marks (check, cross, arrow, ring) so they render the same with any font.
fn mark(painter: &egui::Painter, c: Pos2, s: Status, col: Color32, size: f32) {
    let k = size / 16.0;
    let st = Stroke::new(1.9 * k, col);
    match s {
        Status::Pass => { painter.line_segment([c + Vec2::new(-5.0, 0.5) * k, c + Vec2::new(-1.5, 4.0) * k], st); painter.line_segment([c + Vec2::new(-1.5, 4.0) * k, c + Vec2::new(5.5, -4.0) * k], st); }
        Status::Fail => { painter.line_segment([c + Vec2::new(-4.0, -4.0) * k, c + Vec2::new(4.0, 4.0) * k], st); painter.line_segment([c + Vec2::new(-4.0, 4.0) * k, c + Vec2::new(4.0, -4.0) * k], st); }
        Status::Skipped => {
            painter.line_segment([c + Vec2::new(-5.0, 0.0) * k, c + Vec2::new(4.5, 0.0) * k], st);
            painter.line_segment([c + Vec2::new(1.0, -3.5) * k, c + Vec2::new(4.5, 0.0) * k], st);
            painter.line_segment([c + Vec2::new(1.0, 3.5) * k, c + Vec2::new(4.5, 0.0) * k], st);
        }
        Status::Pending => { painter.circle_stroke(c, 5.0 * k, Stroke::new(1.4 * k, col)); }
    }
}

fn status_col(s: Status) -> Color32 {
    let p = pal();
    match s { Status::Pass => p.ok, Status::Fail => p.bad, Status::Skipped => p.text2, Status::Pending => p.text3 }
}

fn status_mark(ui: &mut egui::Ui, s: Status) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
    mark(ui.painter(), r.center(), s, status_col(s), 16.0);
}

/// "✓ label" / "○ label" line for sub-checks
fn check_line(ui: &mut egui::Ui, ok: bool, text: &str) {
    let p = pal();
    let col = if ok { p.ok } else { p.text2 };
    let g = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(13.5), col);
    let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x + 22.0, 20.0_f32.max(g.size().y)), egui::Sense::hover());
    mark(ui.painter(), Pos2::new(r.left() + 8.0, r.center().y), if ok { Status::Pass } else { Status::Pending }, if ok { p.ok } else { p.text3 }, 14.0);
    ui.painter().galley(Pos2::new(r.left() + 20.0, r.center().y - g.size().y / 2.0), g, col);
}

/// Pass / Fail / Skip for a test.
fn verdict(app: &mut App, ui: &mut egui::Ui, id: TestId) {
    let p = pal();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        status_chip(ui, app.tests.get(id));
        ui.label(RichText::new(short_name(app.kind, id)).font(semibold(13.5)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let st = app.tests.get(id);
            let mut set = None;
            if choice(ui, "Skip", p.text2, st == Status::Skipped).clicked() { set = Some(if st == Status::Skipped { Status::Pending } else { Status::Skipped }); }
            if choice(ui, "Fail", p.bad, st == Status::Fail).clicked() { set = Some(if st == Status::Fail { Status::Pending } else { Status::Fail }); }
            if choice(ui, "Pass", p.ok, st == Status::Pass).clicked() { set = Some(if st == Status::Pass { Status::Pending } else { Status::Pass }); }
            if let Some(ns) = set {
                app.tests.set(id, ns);
                // guided run: answering the step's own test on the page counts the same as the card's buttons
                if ns != Status::Pending && wizard_current(app) == Some(id) { advance(app); }
            }
        });
    });
}

/// The test the guided run is waiting on, if one is running.
fn wizard_current(app: &App) -> Option<TestId> {
    let w = app.wizard.as_ref().filter(|w| !w.finished)?;
    app.tests.ids().get(w.step).copied()
}

/// Pass / Fail / Skip choice: tinted when free, solid with a check mark and an inset shadow once chosen,
/// and a short press animation so every click is visibly acknowledged.
fn choice(ui: &mut egui::Ui, text: &str, color: Color32, selected: bool) -> egui::Response {
    let p = pal();
    let font = semibold(13.5);
    let extra = if selected { 16.0 } else { 0.0 };
    let fg = if selected { Color32::WHITE } else { color };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let size = Vec2::new(galley.size().x + 26.0 + extra, 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let id = resp.id.with("press");
    // read the time first: calling ui.input() inside data_mut() re-locks egui's context and deadlocks the app
    let now = ui.input(|i| i.time);
    if resp.clicked() { ui.ctx().data_mut(|d| d.insert_temp(id, now)); }
    let t0: Option<f64> = ui.ctx().data(|d| d.get_temp(id));
    let since = t0.map(|t| (now - t) as f32).unwrap_or(9.0);
    if since < 0.35 { ui.ctx().request_repaint(); }
    let squash = if since < 0.35 { 1.0 - 0.08 * (1.0 - since / 0.35) } else { 1.0 };
    let r = Rect::from_center_size(rect.center(), rect.size() * squash);
    let fill = if selected { lighten(color, 0.82) } else { color.gamma_multiply(if p.dark { 0.22 } else { 0.12 }) };
    let fill = if resp.is_pointer_button_down_on() { lighten(fill, 0.8) } else if resp.hovered() && !selected { color.gamma_multiply(if p.dark { 0.32 } else { 0.2 }) } else { fill };
    ui.painter().rect_filled(r, CornerRadius::same(15), fill);
    if selected {
        // inset shadow along the top edge: reads as a pressed-in key
        ui.painter().rect_filled(Rect::from_min_size(r.min + Vec2::new(6.0, 1.0), Vec2::new(r.width() - 12.0, 3.0)), CornerRadius::same(2), Color32::from_black_alpha(45));
        mark(ui.painter(), Pos2::new(r.left() + 16.0, r.center().y), Status::Pass, Color32::WHITE, 12.0);
        ui.painter().galley(Pos2::new(r.left() + 26.0, r.center().y - galley.size().y / 2.0), galley, fg);
    } else {
        ui.painter().galley(r.center() - galley.size() / 2.0, galley, fg);
    }
    if since < 0.5 {
        let a = (1.0 - since / 0.5).clamp(0.0, 1.0);
        ui.painter().rect_stroke(r.expand(3.0 * (1.0 - a) + 1.0), CornerRadius::same(17), Stroke::new(2.0, color.gamma_multiply(a)), egui::StrokeKind::Outside);
    }
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    resp
}

fn short_name(kind: crate::dualsense::PadKind, id: TestId) -> &'static str {
    match id {
        TestId::LeftStick => "Left stick", TestId::RightStick => "Right stick",
        TestId::Touchpad => "Touchpad",
        TestId::HapticActuators if kind.xbox() => "Trigger motors",
        TestId::Rumble if kind.xbox() => "Rumble motors",
        TestId::Rumble if kind.switch() => "HD Rumble",
        TestId::MuteLed if kind.switch() => "Home light",
        _ => id.label(kind),
    }
}

/// Apple-style inset grouped section: small header above a rounded card.
fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = pal();
    if !title.is_empty() {
        ui.add_space(2.0);
        ui.horizontal(|ui| { ui.add_space(6.0); ui.label(RichText::new(title.to_uppercase()).font(semibold(11.5)).color(p.text2)); });
    }
    let r = egui::Frame::new().fill(p.card).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::same(14))
        .stroke(if p.dark { Stroke::NONE } else { Stroke::new(1.0, p.sep) })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        }).inner;
    ui.add_space(10.0);
    r
}

/// Section whose card can be folded away from its header (state remembered per title).
fn section_fold(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let p = pal();
    let id = ui.make_persistent_id(("fold", title));
    let mut open: bool = ui.ctx().data_mut(|d| *d.get_persisted_mut_or(id, true));
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), egui::Sense::click());
    let t = ui.ctx().animate_bool_with_time(id.with("a"), open, 0.15);
    let c = Pos2::new(r.left() + 12.0, r.center().y);
    // chevron rotates from right (closed) to down (open)
    let ang = t * PI / 2.0;
    let rot = |v: Vec2| Vec2::new(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos());
    let st = Stroke::new(1.8, p.text2);
    ui.painter().line_segment([c + rot(Vec2::new(-2.0, -4.0)), c + rot(Vec2::new(2.5, 0.0))], st);
    ui.painter().line_segment([c + rot(Vec2::new(2.5, 0.0)), c + rot(Vec2::new(-2.0, 4.0))], st);
    ui.painter().text(Pos2::new(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, title.to_uppercase(), semibold(11.5), if resp.hovered() { p.text } else { p.text2 });
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    if resp.clicked() { open = !open; ui.ctx().data_mut(|d| d.insert_persisted(id, open)); }
    if open { section(ui, "", add); } else { ui.add_space(6.0); }
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(pal().text2)).wrap());
}

fn warn_note(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(13.0).color(pal().warn)).wrap());
}

fn bar(ui: &mut egui::Ui, frac: f32, col: Color32, text: String) {
    let p = pal();
    ui.label(RichText::new(text).size(12.5).color(p.text2));
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(3), p.field);
    let mut f = r; f.set_width(r.width() * frac.clamp(0.0, 1.0));
    if f.width() > 0.5 { ui.painter().rect_filled(f, CornerRadius::same(3), col); }
}

fn kv(ui: &mut egui::Ui, k: &str, v: impl Into<String>) {
    let p = pal();
    ui.horizontal(|ui| {
        ui.label(RichText::new(k).color(p.text2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(v.into()).color(p.text)).truncate());
        });
    });
}

fn hairline(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0, pal().sep));
}

// ---------------------------------------------------------------- 3D backdrop + overlay

pub fn paint_backdrop(painter: &egui::Painter, rect: Rect) {
    let p = pal();
    let (top, bot, spot, shadow_a) = if p.dark {
        (rgb(30, 32, 38), rgb(6, 6, 8), [70u8, 110, 170], 170u8)
    } else {
        (rgb(250, 250, 252), rgb(222, 224, 230), [255u8, 255, 255], 60u8)
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bot);
    mesh.colored_vertex(rect.left_bottom(), bot);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
    let c = rect.center() + Vec2::new(0.0, rect.height() * 0.02);
    let r = rect.width().min(rect.height()) * 0.6;
    for i in 0..18 {
        let k = 1.0 - i as f32 / 18.0;
        painter.circle_filled(c, r * k, Color32::from_rgba_unmultiplied(spot[0], spot[1], spot[2], ((if p.dark { 3.0 } else { 9.0 }) * (1.0 - k) + 1.0) as u8));
    }
    // soft contact shadow under the controller
    let fy = rect.bottom() - rect.height() * 0.1;
    let sc = Pos2::new(rect.center().x, fy);
    let (rx, ry) = (rect.width() * 0.34, rect.height() * 0.04);
    let mut sh = egui::Mesh::default();
    sh.colored_vertex(sc, Color32::from_rgba_unmultiplied(0, 0, 0, shadow_a));
    let n = 72;
    for ring in 1..=2 {
        let (k, a) = if ring == 1 { (0.55, shadow_a * 2 / 3) } else { (1.0, 0u8) };
        for i in 0..n {
            let t = i as f32 / n as f32 * TAU;
            sh.colored_vertex(sc + Vec2::new(t.cos() * rx * k, t.sin() * ry * k), Color32::from_rgba_unmultiplied(0, 0, 0, a));
        }
    }
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        sh.add_triangle(0, 1 + i, 1 + j);
        sh.add_triangle(1 + i, 1 + n as u32 + i, 1 + n as u32 + j);
        sh.add_triangle(1 + i, 1 + n as u32 + j, 1 + j);
    }
    painter.add(egui::Shape::mesh(sh));
}

/// Floating glass capsule behind overlay controls.
fn glass(painter: &egui::Painter, r: Rect, radius: u8) {
    let p = pal();
    painter.rect_filled(r.translate(Vec2::new(0.0, 3.0)).expand(1.0), CornerRadius::same(radius), Color32::from_black_alpha(if p.dark { 70 } else { 22 }));
    let fill = if p.dark { Color32::from_rgba_unmultiplied(44, 44, 48, 200) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 200) };
    painter.rect_filled(r, CornerRadius::same(radius), fill);
    painter.rect_stroke(r, CornerRadius::same(radius), Stroke::new(1.0, if p.dark { Color32::from_white_alpha(28) } else { Color32::from_white_alpha(230) }), egui::StrokeKind::Inside);
}

pub fn viewport_overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let p = pal();
    // view switcher: glass segmented control, top centre
    // narrow viewports: the switcher moves left of centre and shrinks so it never runs under the reset button
    // very narrow: the switcher takes the full top row and the reset button drops below it
    let stacked = rect.width() < 128.0 + 40.0 + 196.0;
    let w = if stacked { (rect.width() - 32.0).min(300.0) } else { (rect.width() - 128.0 - 40.0 - 8.0).min(300.0) };
    let cx = if stacked { rect.center().x } else { rect.center().x.min(rect.right() - 128.0 - 12.0 - (w + 8.0) / 2.0) };
    let bar = Rect::from_center_size(Pos2::new(cx, rect.top() + 34.0), Vec2::new(w + 8.0, 38.0));
    glass(ui.painter(), bar, 19);
    ui.scope_builder(egui::UiBuilder::new().max_rect(bar.shrink2(Vec2::new(4.0, 4.0))), |ui| {
        let mut sel = match app.view { View::Front => 0, View::Rear => 1, View::Free => 2 };
        let free = if w < 260.0 { "Free" } else if app.kind.xbox() { "Free (drag)" } else { "Free (gyro)" };
        if segmented(ui, &mut sel, &["Front", "Rear", free], w) {
            app.view = [View::Front, View::Rear, View::Free][sel];
            app.user_yaw = 0.0; app.user_pitch = 0.0;
            if app.view == View::Free { if let Some(c) = &app.ctrl { c.recenter(); } }
        }
    });
    // reset / recenter, top right
    let rb = if stacked { Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 78.0), Vec2::new(112.0, 38.0)) }
             else { Rect::from_min_size(Pos2::new(rect.right() - 128.0, rect.top() + 15.0), Vec2::new(112.0, 38.0)) };
    glass(ui.painter(), rb, 19);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rb.shrink(4.0)), |ui| {
        ui.centered_and_justified(|ui| {
            let label = if app.view == View::Free { "Recenter" } else { "Reset view" };
            if pill(ui, label, Kind::Plain, p.text).clicked() {
                app.user_yaw = 0.0; app.user_pitch = 0.0; app.zoom = 1.0;
                if let Some(c) = &app.ctrl { c.recenter(); }
            }
        });
    });
    let painter = ui.painter_at(rect);
    let hint = match app.view {
        View::Free if app.kind.xbox() => "Xbox controllers have no motion sensors: drag to turn the model, scroll to zoom",
        View::Free => "Move the controller to rotate the model. Double-click to re-level.",
        _ => "Drag to orbit · scroll to zoom · double-click to reset",
    };
    // the live readout sits bottom right; on a narrow viewport the hint would run into it, so it is dropped
    if rect.width() > 560.0 { painter.text(rect.left_bottom() + Vec2::new(20.0, -18.0), Align2::LEFT_BOTTOM, hint, FontId::proportional(12.5), p.text2); }
    if !app.connected() {
        let r = Rect::from_center_size(rect.center_bottom() + Vec2::new(0.0, -78.0), Vec2::new(420.0, 64.0));
        glass(&painter, r, 18);
        painter.text(r.center() - Vec2::new(0.0, 10.0), Align2::CENTER_CENTER, format!("Connect a {}", app.kind.name()), semibold(17.0), p.text);
        painter.text(r.center() + Vec2::new(0.0, 13.0), Align2::CENTER_CENTER, if app.kind.xbox() { "USB cable, Bluetooth or the Xbox Wireless Adapter" } else if app.kind.ds4() { "Micro-USB cable (all tests) or Bluetooth" } else { "USB-C cable (all tests) or Bluetooth" }, FontId::proportional(13.0), p.text2);
    } else if let Some(b) = app.next_button() {
        if app.tab == Tab::Buttons || (app.tab == Tab::Overview && app.wizard.is_none() && !app.kind.switch()) {
            let txt = format!("Press  {}", btn_name(app.kind, b));
            let g = painter.layout_no_wrap(txt, semibold(16.0), p.accent);
            let r = Rect::from_center_size(rect.center_top() + Vec2::new(0.0, if stacked { 132.0 } else { 86.0 }), g.size() + Vec2::new(32.0, 16.0));
            glass(&painter, r, 17);
            painter.galley(r.center() - g.size() / 2.0, g, p.accent);
        }
    }
    if app.connected() {
        let s = &app.snap;
        let lines: Vec<String> = if app.kind.xbox() {
            vec![
                format!("LT {:>3}   RT {:>3}", s.l2, s.r2),
                format!("L {:>+5.2} {:>+5.2}   R {:>+5.2} {:>+5.2}", s.stick(true).0, -s.stick(true).1, s.stick(false).0, -s.stick(false).1),
            ]
        } else {
            vec![
                if app.kind.switch() { format!("ZL {:>3}   ZR {:>3}", s.l2, s.r2) } else { format!("L2 {:>3}   R2 {:>3}", s.l2, s.r2) },
                format!("Gyro {:>6.0} {:>6.0} {:>6.0} °/s", s.gyro[0], s.gyro[1], s.gyro[2]),
                format!("Accel {:>5.2} {:>5.2} {:>5.2} g", s.accel[0], s.accel[1], s.accel[2]),
            ]
        };
        let n = lines.len();
        for (i, l) in lines.iter().enumerate() {
            painter.text(rect.right_bottom() + Vec2::new(-20.0, -18.0 - 17.0 * (n - 1 - i) as f32), Align2::RIGHT_BOTTOM, l, FontId::monospace(11.5), p.text2);
        }
    }
}

// ---------------------------------------------------------------- layout

/// Simple line icons drawn with the painter (no icon font needed).
fn tab_icon(painter: &egui::Painter, c: Pos2, t: Tab, col: Color32) {
    let st = Stroke::new(1.6, col);
    let v = |x: f32, y: f32| c + Vec2::new(x, y);
    match t {
        Tab::Overview => { for (x, y) in [(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] { painter.rect_stroke(Rect::from_center_size(v(x, y), Vec2::splat(6.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle); } }
        Tab::Buttons => { for (x, y) in [(0.0, -5.0), (5.0, 0.0), (0.0, 5.0), (-5.0, 0.0)] { painter.circle_stroke(v(x, y), 2.6, st); } }
        Tab::Sticks => { painter.circle_stroke(c, 7.0, st); painter.circle_filled(v(1.5, -1.5), 3.0, col); }
        Tab::Triggers => {
            let pts = vec![v(-6.0, 7.0), v(-6.0, -2.0), v(-3.0, -7.0), v(6.0, -7.0), v(6.0, 7.0)];
            painter.add(egui::Shape::line(pts, st));
        }
        Tab::Touchpad => { painter.rect_stroke(Rect::from_center_size(c, Vec2::new(16.0, 11.0)), CornerRadius::same(3), st, egui::StrokeKind::Middle); painter.circle_filled(v(2.0, 0.0), 1.8, col); }
        Tab::Motion => {
            let pts: Vec<Pos2> = (0..=20).map(|i| { let a = -0.6 + i as f32 / 20.0 * 4.9; v(a.cos() * 6.5, a.sin() * 6.5) }).collect();
            let end = *pts.last().unwrap();
            painter.add(egui::Shape::line(pts, st));
            painter.line_segment([end, end + Vec2::new(3.5, -1.0)], st);
            painter.line_segment([end, end + Vec2::new(0.5, 3.5)], st);
        }
        Tab::Haptics => { for k in 0..3 { let y = -5.0 + k as f32 * 5.0; let pts: Vec<Pos2> = (0..=12).map(|i| { let x = -7.0 + i as f32 * 14.0 / 12.0; v(x, y + (x * 0.9).sin() * 1.6) }).collect(); painter.add(egui::Shape::line(pts, st)); } }
        Tab::Lights => { painter.circle_stroke(c, 3.6, st); for i in 0..8 { let a = i as f32 / 8.0 * TAU; painter.line_segment([v(a.cos() * 6.0, a.sin() * 6.0), v(a.cos() * 8.0, a.sin() * 8.0)], st); } }
        Tab::Audio => {
            painter.add(egui::Shape::convex_polygon(vec![v(-7.0, -2.5), v(-4.0, -2.5), v(0.0, -6.5), v(0.0, 6.5), v(-4.0, 2.5), v(-7.0, 2.5)], col, Stroke::NONE));
            for r in [4.0f32, 7.5] { let pts: Vec<Pos2> = (0..=10).map(|i| { let a = -0.8 + i as f32 / 10.0 * 1.6; v(a.cos() * r, a.sin() * r) }).collect(); painter.add(egui::Shape::line(pts, st)); }
        }
        Tab::Calibrate => { painter.circle_stroke(c, 5.5, st); for (a, b) in [((0.0, -8.0), (0.0, -3.0)), ((0.0, 3.0), (0.0, 8.0)), ((-8.0, 0.0), (-3.0, 0.0)), ((3.0, 0.0), (8.0, 0.0))] { painter.line_segment([v(a.0, a.1), v(b.0, b.1)], st); } }
        Tab::Report => { painter.rect_stroke(Rect::from_center_size(c, Vec2::new(12.0, 15.0)), CornerRadius::same(2), st, egui::StrokeKind::Middle); for k in 0..3 { let y = -3.5 + k as f32 * 3.5; painter.line_segment([v(-3.0, y), v(3.0, y)], st); } }
        Tab::Raw => { painter.text(c, Align2::CENTER_CENTER, "{ }", semibold(12.0), col); }
    }
}

fn tab_subtitle_for(kind: crate::dualsense::PadKind, t: Tab) -> &'static str {
    if kind.xbox() {
        match t {
            Tab::Buttons => return "Press every button once",
            Tab::Triggers => return "LT and RT travel",
            Tab::Haptics => return "Rumble motors and impulse triggers",
            Tab::Audio => return "Headset output and microphone",
            _ => {}
        }
    }
    if kind.switch() {
        match t {
            Tab::Buttons => return "Press every button once",
            Tab::Triggers => return "ZL and ZR (on/off buttons)",
            Tab::Haptics => return "HD Rumble, left and right",
            Tab::Lights => return "Player lights and Home ring",
            _ => {}
        }
    }
    if kind.ds4() {
        match t {
            Tab::Triggers => return "L2 and R2 travel",
            Tab::Haptics => return "Left and right rumble motors",
            Tab::Lights => return "Lightbar colours",
            Tab::Audio => return "Speaker, headphone jack and headset mic",
            _ => {}
        }
    }
    tab_subtitle(t)
}

fn tab_subtitle(t: Tab) -> &'static str {
    match t {
        Tab::Overview => "Controller details and every test at a glance",
        Tab::Buttons => "Press every button once",
        Tab::Sticks => "Range, circularity and drift",
        Tab::Triggers => "Travel and adaptive resistance",
        Tab::Touchpad => "Coverage, two fingers and click",
        Tab::Motion => "Gyroscope and accelerometer",
        Tab::Haptics => "Rumble and voice-coil actuators",
        Tab::Lights => "Lightbar, player and mute LEDs",
        Tab::Audio => "Speaker, headphone jack and microphones",
        Tab::Calibrate => "Re-centre and re-range the sticks",
        Tab::Report => "Results and export",
        Tab::Raw => "Live input and output data",
    }
}

pub fn draw(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let p = resolve_theme(app, &ctx);
    match app.screen {
        crate::Screen::Splash(t0) => { splash(app, ui, t0); return; }
        crate::Screen::Select => { select_page(app, ui); return; }
        crate::Screen::Contact => { contact_page(app, ui); return; }
        crate::Screen::Tester => {}
    }
    wizard_tick(app);

    // ---- sidebar ----
    egui::Panel::left("sidebar").exact_size(232.0).resizable(false)
        .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin { left: 10, right: 0, top: 10, bottom: 10 }))
        .show(ui, |ui| {
            egui::Frame::new().fill(p.side).corner_radius(CornerRadius::same(18)).inner_margin(egui::Margin::same(14))
                .stroke(if p.dark { Stroke::new(1.0, Color32::from_white_alpha(14)) } else { Stroke::new(1.0, p.sep) })
                .shadow(egui::Shadow { offset: [0, 4], blur: 18, spread: 0, color: Color32::from_black_alpha(if p.dark { 90 } else { 16 }) })
                .show(ui, |ui| {
                    ui.set_min_height(ui.available_height());
                    ui.set_width(ui.available_width());
                    sidebar(app, ui);
                });
        });

    // ---- automatic camera per section ----
    if app.tab != app.last_tab {
        let old = app.last_tab;
        app.last_tab = app.tab;
        match app.tab {
            Tab::Triggers => { app.view = View::Rear; app.user_yaw = 0.0; app.user_pitch = 0.0; app.zoom = 1.0; }
            Tab::Touchpad => { app.view = View::Front; app.user_yaw = 0.0; app.user_pitch = 0.32; app.zoom = 0.68; }
            Tab::Motion => { app.view = View::Free; app.user_yaw = 0.0; app.user_pitch = 0.0; app.zoom = 1.0; if let Some(c) = &app.ctrl { c.recenter(); } }
            _ if matches!(old, Tab::Triggers | Tab::Touchpad | Tab::Motion) => { app.view = View::Front; app.user_yaw = 0.0; app.user_pitch = 0.0; app.zoom = 1.0; }
            _ => {}
        }
    }
    let summary = app.wizard.as_ref().map(|w| w.finished).unwrap_or(false);
    let page = summary || matches!(app.tab, Tab::Calibrate | Tab::Report);
    if page {
        // full-page sections: no 3D model, the whole window for the content
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let full = ui.available_rect_before_wrap();
            ui.painter().rect_filled(full, CornerRadius::ZERO, p.bg);
            let r = full.shrink2(Vec2::new(18.0, 14.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 8.0);
                    if summary { wizard_summary(app, ui); }
                    else if app.tab == Tab::Calibrate { page_calibrate(app, ui); }
                    else { tab_report(app, ui); }
                });
            });
        });
        return;
    }

    // ---- inspector (drag its left edge to resize) ----
    egui::Panel::right("inspector").default_size(480.0).min_size(400.0).max_size(820.0).resizable(true)
        .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin { left: 2, right: 8, top: 14, bottom: 10 }))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let wiz_tab = { let ids = app.tests.ids(); app.wizard.as_ref().filter(|w| !w.finished).and_then(|w| ids.get(w.step).copied()).map(tab_for) };
            if let Some(t) = wiz_tab { app.tab = t; }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let w = ui.available_width() - 6.0;
                ui.set_width(w);
                ui.set_max_width(w);
                if app.wizard.is_some() { wizard_card(app, ui); }
                ui.add_space(4.0);
                ui.horizontal(|ui| { ui.add_space(4.0); ui.label(RichText::new(app.tab.label_for(app.kind)).font(bold(26.0)).color(p.text)); });
                ui.horizontal(|ui| { ui.add_space(4.0); ui.label(RichText::new(tab_subtitle_for(app.kind, app.tab)).color(p.text2)); });
                ui.add_space(10.0);
                match app.tab {
                    Tab::Overview => tab_overview(app, ui),
                    Tab::Buttons => tab_buttons(app, ui),
                    Tab::Sticks => tab_sticks(app, ui),
                    Tab::Triggers => tab_triggers(app, ui),
                    Tab::Touchpad => tab_touchpad(app, ui),
                    Tab::Motion => tab_motion(app, ui),
                    Tab::Haptics => tab_haptics(app, ui),
                    Tab::Lights => tab_lights(app, ui),
                    Tab::Audio => tab_audio(app, ui),
                    Tab::Calibrate => tab_calibrate(app, ui),
                    Tab::Report => tab_report(app, ui),
                    Tab::Raw => tab_raw(app, ui),
                }
            });
        });

    // ---- 3D viewport ----
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let full = ui.available_rect_before_wrap();
        ui.painter().rect_filled(full, CornerRadius::ZERO, p.bg);
        let r = full.shrink(10.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.set_clip_rect(r);
            app.viewport_3d(ui);
        });
        round_corners(ui.painter(), r, 18.0, p.bg);
    });
}

/// Mask the viewport's square corners so it reads as a rounded card.
fn round_corners(painter: &egui::Painter, r: Rect, rad: f32, bg: Color32) {
    for (corner, cen, a0) in [
        (r.left_top(), r.left_top() + Vec2::new(rad, rad), PI),
        (r.right_top(), r.right_top() + Vec2::new(-rad, rad), 1.5 * PI),
        (r.right_bottom(), r.right_bottom() + Vec2::new(-rad, -rad), 0.0),
        (r.left_bottom(), r.left_bottom() + Vec2::new(rad, -rad), 0.5 * PI),
    ] {
        let mut m = egui::Mesh::default();
        m.colored_vertex(corner, bg);
        let n = 12;
        for i in 0..=n { let a = a0 + i as f32 / n as f32 * PI / 2.0; m.colored_vertex(cen + Vec2::new(a.cos(), a.sin()) * rad, bg); }
        for i in 0..n as u32 { m.add_triangle(0, 1 + i, 2 + i); }
        painter.add(egui::Shape::mesh(m));
    }
}

fn sidebar(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Pad Tester").font(bold(22.0)).color(p.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(app.kind.console()).font(semibold(11.5)).color(p.accent));
        });
    });
    ui.add_space(4.0);
    // big sidebar buttons, stacked: Change controller, Contact, then Reset underneath
    let w = ui.available_width();
    let mut slot = |ui: &mut egui::Ui| { let (r, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), egui::Sense::hover()); ui.add_space(2.0); r };
    let r1 = slot(ui);
    if side_button(ui, r1, "‹  Change controller", "change_ctrl", p.accent) { app.go_select(); }
    let r2 = slot(ui);
    if side_button(ui, r2, "Contact  ›", "contact_btn", p.accent) { app.contact_back = app.screen; app.screen = crate::Screen::Contact; }
    let rr = slot(ui);
    if side_button(ui, rr, "↺  Reset all tests", "reset_all_btn", p.bad) {
        app.reset_tests();
        app.wizard = None;
        app.pattern = RumblePattern::None; app.rumble = [0, 0]; app.impulse = [0, 0];
        app.audio.stop_all();
        app.audio_msg.clear();
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let col = if app.connected() { p.ok } else { p.warn };
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, col);
        let txt = match &app.ctrl {
            Some(c) => format!("{} · {}", c.info.name, if c.info.bluetooth { "Bluetooth" } else { "USB" }),
            None if app.demo => "Demo controller".into(),
            None => "Not connected".into(),
        };
        ui.add(egui::Label::new(RichText::new(txt).size(12.5).color(p.text2)).truncate());
    });
    if app.connected() {
        let s = &app.snap;
        ui.horizontal(|ui| {
            let col = if s.battery_level > 30 { p.ok } else if s.battery_level > 10 { p.warn } else { p.bad };
            // battery glyph
            let (r, _) = ui.allocate_exact_size(Vec2::new(26.0, 12.0), egui::Sense::hover());
            let body = Rect::from_min_size(r.min, Vec2::new(22.0, 12.0));
            ui.painter().rect_stroke(body, CornerRadius::same(3), Stroke::new(1.0, p.text2), egui::StrokeKind::Inside);
            ui.painter().rect_filled(Rect::from_min_size(Pos2::new(body.right() + 1.0, body.center().y - 2.5), Vec2::new(2.0, 5.0)), 1.0, p.text2);
            let fill = Rect::from_min_size(body.min + Vec2::splat(2.0), Vec2::new(18.0 * s.battery_level as f32 / 100.0, 8.0));
            ui.painter().rect_filled(fill, CornerRadius::same(1), col);
            ui.label(RichText::new(format!("{}%{}", s.battery_level, if s.charging { " · charging" } else { "" })).size(12.5).color(p.text2));
        });
    }
    ui.add_space(12.0);
    // primary action
    let running = app.wizard.is_some();
    let label = if running { "Stop guided test" } else { "▶  Test everything" };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), egui::Sense::click());
    let fill = if running { p.field } else { p.accent };
    let fill = if resp.hovered() { lighten(fill, if p.dark { 1.15 } else { 0.94 }) } else { fill };
    ui.painter().rect_filled(r, CornerRadius::same(19), fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, label, semibold(14.0), if running { p.text } else { Color32::WHITE });
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    if resp.clicked() {
        if running { app.wizard = None; } else { start_wizard(app); }
    }
    ui.add_space(12.0);
    // rows shrink on short windows so the progress ring, theme and support links below never overlap them
    let shown = Tab::shown(app.kind);
    let n_tabs = shown.len() as f32;
    // progress ring + appearance + support strip, with their spacing; on short windows the appearance picker
    // is dropped (it is also on the controller-select screen) so every tab still fits
    let full_room = ui.available_height() - 222.0;
    let compact = full_room / n_tabs < 30.0;
    let room = (ui.available_height() - if compact { 162.0 } else { 222.0 }).max(60.0);
    let fits = room / n_tabs >= 26.0;
    let row_h = (room / n_tabs).clamp(26.0, 40.0);
    let saved_sp = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut tabs_ui = |ui: &mut egui::Ui| for &t in &shown {
        let sel = app.tab == t;
        let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), egui::Sense::click());
        let r = Rect::from_center_size(row.center(), Vec2::new(row.width(), row_h.min(32.0)));
        if sel {
            ui.painter().rect_filled(r, CornerRadius::same(9), p.accent.gamma_multiply(if p.dark { 0.9 } else { 0.95 }));
        } else if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(9), p.field);
        }
        let fg = if sel { Color32::WHITE } else { p.text };
        let ic = if sel { Color32::WHITE } else { p.accent };
        tab_icon(ui.painter(), r.left_center() + Vec2::new(18.0, 0.0), t, ic);
        ui.painter().text(r.left_center() + Vec2::new(36.0, 0.0), Align2::LEFT_CENTER, t.label_for(app.kind), FontId::proportional(14.0), fg);
        // per-tab test state dot
        let ids: Vec<TestId> = app.tests.ids().into_iter().filter(|id| tab_for(*id) == t).collect();
        if !ids.is_empty() {
            let st: Vec<Status> = ids.iter().map(|id| app.tests.get(*id)).collect();
            let col = if st.iter().any(|s| *s == Status::Fail) { p.bad } else if st.iter().all(|s| *s == Status::Pass) { p.ok } else if st.iter().all(|s| *s != Status::Pending) { p.text2 } else { Color32::TRANSPARENT };
            if col != Color32::TRANSPARENT { ui.painter().circle_filled(r.right_center() - Vec2::new(14.0, 0.0), 4.0, if sel { Color32::WHITE } else { col }); }
        }
        if resp.clicked() && app.wizard.as_ref().map(|w| w.finished).unwrap_or(true) { app.tab = t; }
        if resp.clicked() && app.wizard.as_ref().map(|w| !w.finished).unwrap_or(false) {
            // jump the guided run to this section's first test
            if let Some(i) = app.tests.ids().iter().position(|id| tab_for(*id) == t) { if let Some(w) = app.wizard.as_mut() { w.step = i; w.auto_passed_at = None; } }
        }
        if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    };
    if fits { tabs_ui(ui); } else {
        // very short window: the tab list scrolls instead of running under the bottom block
        let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), room), egui::Sense::hover());
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().id_salt("tabs_scroll").max_height(room).auto_shrink([false, true])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).show(ui, |ui| tabs_ui(ui));
        });
    }
    ui.spacing_mut().item_spacing.y = saved_sp;
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        support_strip(ui);
        ui.add_space(8.0);
        if !compact {
            let mut sel = app.theme_pref as usize;
            if segmented(ui, &mut sel, &["Auto", "Light", "Dark"], ui.available_width()) { app.theme_pref = sel as u8; app.applied_dark = None; }
            ui.label(RichText::new("APPEARANCE").font(semibold(11.0)).color(p.text2));
            ui.add_space(8.0);
        }
        let (pa, f, n) = app.tests.counts();
        let sk = app.tests.skipped();
        // progress ring
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), egui::Sense::hover());
        let c = r.left_center() + Vec2::new(24.0, 0.0);
        ring(ui.painter(), c, 20.0, 4.5, &[(pa as f32 / n as f32, p.ok), (f as f32 / n as f32, p.bad), (sk as f32 / n as f32, p.text3)]);
        ui.painter().text(c, Align2::CENTER_CENTER, format!("{pa}"), semibold(13.0), p.text);
        ui.painter().text(r.left_center() + Vec2::new(54.0, -9.0), Align2::LEFT_CENTER, format!("{pa} of {n} passed"), semibold(13.5), p.text);
        ui.painter().text(r.left_center() + Vec2::new(54.0, 10.0), Align2::LEFT_CENTER, format!("{f} failed · {sk} skipped"), FontId::proportional(12.0), p.text2);
    });
}

fn ring(painter: &egui::Painter, c: Pos2, r: f32, w: f32, parts: &[(f32, Color32)]) {
    let p = pal();
    painter.circle_stroke(c, r, Stroke::new(w, p.field));
    let mut a0 = -PI / 2.0;
    for &(frac, col) in parts {
        if frac <= 0.0 { continue; }
        let a1 = a0 + frac.min(1.0) * TAU;
        let n = ((a1 - a0) / TAU * 64.0).ceil().max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=n).map(|i| { let a = a0 + (a1 - a0) * i as f32 / n as f32; c + Vec2::new(a.cos(), a.sin()) * r }).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(w, col)));
        a0 = a1;
    }
}

fn tab_for(id: TestId) -> Tab {
    match id {
        TestId::Connection | TestId::Battery => Tab::Overview,
        TestId::Buttons => Tab::Buttons,
        TestId::LeftStick | TestId::RightStick => Tab::Sticks,
        TestId::L2 | TestId::R2 | TestId::AdaptiveTriggers => Tab::Triggers,
        TestId::Touchpad => Tab::Touchpad,
        TestId::Motion => Tab::Motion,
        TestId::Rumble | TestId::HapticActuators => Tab::Haptics,
        TestId::Lightbar | TestId::PlayerLeds | TestId::MuteLed => Tab::Lights,
        TestId::Speaker | TestId::HeadphoneJack | TestId::Mics | TestId::HeadsetMic => Tab::Audio,
    }
}

// ---------------------------------------------------------------- guided run

fn start_wizard(app: &mut App) {
    app.reset_tests();
    app.wizard = Some(Wizard { step: 0, finished: false, auto_passed_at: None });
}

fn instructions(kind: crate::dualsense::PadKind, id: TestId) -> &'static str {
    if kind.xbox() {
        match id {
            TestId::Connection => return "Checks the link. Passes on its own once Windows delivers readings at 100 per second or more. Keep this window in front.",
            TestId::Battery => return "Reads the battery level and charging state. Passes on its own when batteries or a battery pack are fitted; a pad with no batteries shows USB power, mark it yourself.",
            TestId::Buttons => return "Press every button once: A, B, X, Y, the D-pad, LB, RB, both stick clicks, View, Menu and the Xbox button (plus the paddles on an Elite). The 3D model shows the next one.",
            TestId::L2 => return "Pull LT all the way, then release it fully.",
            TestId::R2 => return "Pull RT all the way, then release it fully.",
            TestId::Rumble => return "Press \"Left only\" and \"Right only\". Mark Pass if each grip rumbles. Keep this window in front while testing.",
            TestId::HapticActuators => return "Press \"LT motor\" and \"RT motor\" and feel each trigger buzz under your finger. Mark Pass if both work.",
            TestId::HeadphoneJack => return "Plug a headset into the controller (USB or Xbox Wireless Adapter), then play Left ear and Right ear.",
            TestId::HeadsetMic => return "With a headset plugged into the controller, stay quiet for a second, then speak.",
            _ => {}
        }
    }
    if kind.switch() {
        match id {
            TestId::Connection => return "Checks the link and report rate. Passes on its own once reports arrive at 100 Hz or more (USB and Bluetooth both run near 60 to 125 Hz).",
            TestId::Battery => return "Reads the battery level (five steps) and whether it is charging. Passes on its own.",
            TestId::Buttons => return "Press every button once: A, B, X, Y, the D-pad, L, R, ZL, ZR, both stick clicks, minus, plus, Home and Capture. The 3D model shows the next one.",
            TestId::L2 => return "Press ZL fully, then let go. ZL is an on/off button, so it shows either 0 or 100%.",
            TestId::R2 => return "Press ZR fully, then let go. ZR is an on/off button, so it shows either 0 or 100%.",
            TestId::Rumble => return "Press \"Left only\" and \"Right only\". Mark Pass if each grip buzzes.",
            TestId::PlayerLeds => return "Press \"All\" and check all four player lights on the top edge, next to the USB-C port.",
            TestId::MuteLed => return "Set the Home light to full, then off, and check the ring around the Home button lights.",
            _ => {}
        }
    }
    match id {
        TestId::Connection => "Checks the link and report rate. Passes on its own once reports arrive at 100 Hz or more.",
        TestId::Battery => "Reads the battery level and charging state. Passes on its own.",
        TestId::Buttons => "Press every button once, including the PS, Create, Options, mute and touchpad click. The 3D model shows the next one to press.",
        TestId::LeftStick => "Spin the left stick slowly around its edge 2 or 3 times, click it in, then let go and leave it still for a second.",
        TestId::RightStick => "Spin the right stick slowly around its edge 2 or 3 times, click it in, then let go and leave it still for a second.",
        TestId::L2 => "Pull L2 all the way until it clicks, then release it fully.",
        TestId::R2 => "Pull R2 all the way until it clicks, then release it fully.",
        TestId::AdaptiveTriggers => "Press \"Both resistance\", pull each trigger and feel the resistance, then press \"Both vibrate\". Mark Pass if both motors work.",
        TestId::Touchpad => "Slide one finger over the whole touchpad, touch it with two fingers at once, then click it.",
        TestId::Motion => "Turn the controller both ways on every axis, then rest it on each of its 6 sides for a moment.",
        TestId::Rumble => "Press \"Left only\" and \"Right only\". Mark Pass if each side rumbles.",
        TestId::HapticActuators => "Needs USB. Press \"Left actuator\" and \"Right actuator\" and feel each grip buzz.",
        TestId::Lightbar => "Cycle the colours and check both lightbar strips light evenly.",
        TestId::PlayerLeds => "Press \"All\" and check all five player LEDs under the touchpad light.",
        TestId::MuteLed => "Set the mute LED to On, then Pulse, and check it lights orange.",
        TestId::Speaker => "Needs USB. Play the 1 kHz tone and the chime and listen to the controller speaker.",
        TestId::HeadphoneJack => "Plug in headphones, then play Left ear and Right ear.",
        TestId::Mics => "Needs USB. Start the mic test: tap near the left mic hole, then the right one, then talk normally so both mics hear you.",
        TestId::HeadsetMic => "Plug in a headset with a mic, choose Headset jack mic, stay quiet for a second, then speak.",
    }
}

fn wizard_tick(app: &mut App) {
    let ids = app.tests.ids();
    let Some(w) = app.wizard.as_mut() else { return };
    if w.finished { return; }
    let Some(id) = ids.get(w.step).copied() else { w.finished = true; return };
    if app.tests.get(id) == Status::Pass {
        let t = *w.auto_passed_at.get_or_insert_with(std::time::Instant::now);
        if t.elapsed().as_secs_f32() > 1.2 { advance(app); }
    } else {
        w.auto_passed_at = None;
    }
}

fn advance(app: &mut App) {
    let n = app.tests.ids().len();
    if let Some(w) = app.wizard.as_mut() {
        w.step += 1;
        // skip tests already answered on a page (e.g. the right stick marked while on the left stick's step)
        let ids = app.tests.ids();
        while w.step < n && app.tests.get(ids[w.step]) != Status::Pending { w.step += 1; }
        w.auto_passed_at = None;
        if w.step >= n { w.finished = true; app.tab = Tab::Report; }
        // stop anything the last step left running
        app.pattern = RumblePattern::None; app.rumble = [0, 0]; app.impulse = [0, 0];
        app.trig_effect = [TriggerEffect::Off; 2];
        app.audio.stop_all();
    }
}

fn wizard_card(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    let Some(w) = app.wizard.as_ref() else { return };
    let all = app.tests.ids();
    let n = all.len();
    let step = w.step.min(n - 1);
    let id = all[step];
    let st = app.tests.get(id);
    egui::Frame::new().fill(p.accent.gamma_multiply(if p.dark { 0.2 } else { 0.08 })).corner_radius(CornerRadius::same(16))
        .stroke(Stroke::new(1.0, p.accent.gamma_multiply(0.5))).inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("GUIDED TEST · STEP {} OF {n}", step + 1)).font(semibold(11.5)).color(p.accent));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { status_chip(ui, st); });
            });
            // segmented progress
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), egui::Sense::hover());
            let gap = 2.0;
            let sw = (r.width() - gap * (n as f32 - 1.0)) / n as f32;
            for (i, t) in all.iter().enumerate() {
                let s = app.tests.get(*t);
                let col = match s { Status::Pass => p.ok, Status::Fail => p.bad, Status::Skipped => p.text3, Status::Pending => if i == step { p.accent } else { p.field } };
                ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.left() + i as f32 * (sw + gap), r.top()), Vec2::new(sw, 5.0)), CornerRadius::same(2), col);
            }
            ui.add_space(4.0);
            ui.label(RichText::new(id.label(app.kind)).font(semibold(18.0)).color(p.text));
            ui.add(egui::Label::new(RichText::new(instructions(app.kind, id)).color(p.text)).wrap());
            if st == Status::Pass && app.wizard.as_ref().and_then(|w| w.auto_passed_at).is_some() {
                check_line(ui, true, "Passed. Moving on…");
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if step > 0 && pill(ui, "‹ Back", Kind::Plain, p.text).clicked() {
                    if let Some(w) = app.wizard.as_mut() { w.step -= 1; w.auto_passed_at = None; }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    app.wiz_btns.clear();
                    let r = choice(ui, "Pass", p.ok, st == Status::Pass); app.wiz_btns.push(r.rect);
                    if r.clicked() { app.tests.set(id, Status::Pass); advance(app); }
                    let r = choice(ui, "Fail", p.bad, st == Status::Fail); app.wiz_btns.push(r.rect);
                    if r.clicked() { app.tests.set(id, Status::Fail); advance(app); }
                    let r = choice(ui, "Skip", p.text2, st == Status::Skipped); app.wiz_btns.push(r.rect);
                    if r.clicked() { app.tests.set(id, Status::Skipped); advance(app); }
                });
            });
        });
    ui.add_space(12.0);
}

fn wizard_summary(app: &mut App, ui: &mut egui::Ui) { report_page(app, ui, true); }

// ---------------------------------------------------------------- tabs

fn tab_overview(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    if cfg!(target_os = "linux") {
        warn_note(ui, "Linux beta: the audio tests (speaker, headphones, mics, voice-coil haptics) aren't available yet, and Xbox controllers need Windows. Everything else works, but hasn't been tried on real controllers under Linux yet. Mark anything that can't run here as Skip.");
        ui.add_space(6.0);
    }
    section_fold(ui, "Controller", |ui| {
        let s = app.snap.clone();
        match &app.ctrl {
            Some(c) if c.info.kind.xbox() => {
                let i = &c.info;
                kv(ui, "Model", i.name.clone()); hairline(ui);
                kv(ui, "Connection", if i.bluetooth { "Wireless (Bluetooth or Xbox Wireless Adapter)" } else { "USB" }); hairline(ui);
                kv(ui, "Poll rate", format!("{} Hz", s.report_rate)); hairline(ui);
                kv(ui, "Hardware", i.hardware.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "Windows API", if s.ext_api { "Windows.Gaming.Input + XInput" } else { "XInput only (no paddles, trigger motors or battery %)" });
            }
            Some(c) if c.info.kind.switch() => {
                let i = &c.info;
                kv(ui, "Model", i.name.clone()); hairline(ui);
                kv(ui, "Connection", if i.bluetooth { "Bluetooth" } else { "USB" }); hairline(ui);
                kv(ui, "Report rate", format!("{} Hz", s.report_rate)); hairline(ui);
                kv(ui, "Firmware", i.firmware.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "MAC address", i.mac.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "Serial", i.serial.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "Colours", i.hardware.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "Stick calibration", i.build_date.clone().map(|b| b.trim_start_matches("stick calibration: ").to_string()).unwrap_or("-".into())); hairline(ui);
                kv(ui, "IMU calibration", if i.calibrated { "Read from controller" } else { "Default scale" });
                if i.hardware.as_deref().unwrap_or("").starts_with("Not a genuine") {
                    warn_note(ui, "This controller doesn't identify itself as a Nintendo Pro Controller. Third-party pads often lack HD Rumble, the Home light or motion sensors, so a Fail on those may be the design rather than a fault.");
                }
            }
            Some(c) => {
                let i = &c.info;
                kv(ui, "Model", i.name.clone()); hairline(ui);
                kv(ui, "Connection", if i.bluetooth { "Bluetooth" } else { "USB" }); hairline(ui);
                kv(ui, "Report rate", format!("{} Hz", s.report_rate)); hairline(ui);
                kv(ui, "Firmware", i.firmware.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "Hardware", i.hardware.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "Update version", i.update_version.map(|v| format!("0x{v:04X}")).unwrap_or("-".into())); hairline(ui);
                kv(ui, "Build date", i.build_date.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "MAC address", i.mac.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "Serial", i.serial.clone().unwrap_or("-".into())); hairline(ui);
                kv(ui, "IMU calibration", if i.calibrated { "Read from controller" } else { "Default scale" });
            }
            None if app.demo => {
                kv(ui, "Model", if app.kind.xbox() || app.kind.switch() { format!("{} (simulated)", app.kind.name()) } else { "Demo controller (simulated)".to_string() }); hairline(ui);
                kv(ui, "Connection", "Simulated · USB layout"); hairline(ui);
                kv(ui, "Report rate", format!("{} Hz", s.report_rate)); hairline(ui);
                kv(ui, "Firmware", "n/a in demo"); hairline(ui);
                kv(ui, "MAC address", "n/a in demo");
            }
            None if app.kind.switch() => { note(ui, "No controller connected yet. Plug it in with a USB-C data cable, or pair it over Bluetooth (hold the small sync button on top until the lights run); the tool connects automatically. Close Steam first: its Switch support can hold the controller."); }
            None if app.kind.xbox() => { note(ui, "No controller connected yet. Plug it in with a USB cable, or pair it over Bluetooth or the Xbox Wireless Adapter; the tool connects automatically."); }
            None => { note(ui, "No controller connected yet. Plug it in with a USB-C data cable or pair it over Bluetooth; the tool connects automatically."); }
        }
        if app.connected() {
            hairline(ui);
            kv(ui, "Battery", format!("{}% · {}", s.battery_level, s.battery_status)); hairline(ui);
            if app.kind.switch() {
                kv(ui, "Charging", if s.charging { "Yes" } else { "No" });
            } else if app.kind.xbox() {
                kv(ui, "Headset", if s.headphones { "Plugged in" } else { "Not plugged" });
            } else {
                kv(ui, "Headphones", if s.headphones { "Plugged in" } else { "Not plugged" }); hairline(ui);
                kv(ui, "Headset mic", if s.headset_mic { "Plugged in" } else { "Not plugged" });
            }
        }
    });
    if app.kind.xbox() {
        section_fold(ui, "What Windows can't reach", |ui| {
            note(ui, "Windows only lets apps read an Xbox controller through its gamepad APIs, so a few things can't be tested here:");
            for t in [
                "Firmware version, serial number and MAC address: shown in the Xbox Accessories app, which can also update the firmware.",
                "Stick calibration: Xbox controllers don't accept calibration commands from a PC. Use the Sticks page to measure drift and circularity.",
                "Share button (Series X|S): counted only when Windows exposes it; otherwise check it with Win + G.",
                "Rumble, the trigger motors, the Elite paddles and battery details pause while this window isn't in front. That's a Windows rule for gamepads, not a fault.",
                "Headset audio over Bluetooth: Windows only carries it over USB or the Xbox Wireless Adapter.",
            ] { ui.horizontal_wrapped(|ui| { ui.label(RichText::new("•").color(p.text2)); ui.add(egui::Label::new(RichText::new(t).size(12.5).color(p.text2)).wrap()); }); }
        });
    }
    if app.kind.switch() {
        section_fold(ui, "Not tested here", |ui| {
            for t in [
                "Stick calibration: the Pro Controller stores it itself; re-calibrate on a Switch (System Settings > Controllers and Sensors). This tool reads and uses the stored calibration.",
                "NFC (amiibo) reader: not tested. Reading it means switching the controller's NFC/IR chip into a special mode and loading its firmware routines, which the public notes only partly document; a wrong step can leave the pad needing a reconnect. Test amiibo on a Switch.",
                "There is no audio jack, speaker or microphone on a Pro Controller.",
                "Steam can hold the controller while it runs; close Steam if the tool can't connect.",
            ] { ui.horizontal_wrapped(|ui| { ui.label(RichText::new("•").color(p.text2)); ui.add(egui::Label::new(RichText::new(t).size(12.5).color(p.text2)).wrap()); }); }
        });
    }
    section_fold(ui, "Checklist", |ui| {
        let list = app.tests.status.clone();
        for (k, (id, st)) in list.into_iter().enumerate() {
            if k > 0 { hairline(ui); }
            ui.horizontal(|ui| {
                status_mark(ui, st);
                if ui.add(egui::Label::new(RichText::new(id.label(app.kind)).color(p.text)).sense(egui::Sense::click()).truncate()).clicked() { app.tab = tab_for(id); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let mini = |ui: &mut egui::Ui, t: Status, c: Color32, on: bool| {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(26.0, 22.0), egui::Sense::click());
                        let fill = if on { c } else if resp.hovered() { p.field } else { Color32::TRANSPARENT };
                        ui.painter().rect_filled(r, CornerRadius::same(11), fill);
                        mark(ui.painter(), r.center(), t, if on { Color32::WHITE } else { c.gamma_multiply(0.8) }, 13.0);
                        resp.on_hover_text(match t { Status::Pass => "Pass", Status::Fail => "Fail", _ => "Skip" }).clicked()
                    };
                    if mini(ui, Status::Skipped, p.text2, st == Status::Skipped) { app.tests.set(id, Status::Skipped); }
                    if mini(ui, Status::Fail, p.bad, st == Status::Fail) { app.tests.set(id, Status::Fail); }
                    if mini(ui, Status::Pass, p.ok, st == Status::Pass) { app.tests.set(id, Status::Pass); }
                    if !id.automatic() { ui.label(RichText::new("manual").size(11.0).color(p.text3)); }
                });
            });
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if pill(ui, "Reset all tests", Kind::Tinted, p.bad).clicked() { app.reset_tests(); }
            if pill(ui, "Run guided test", Kind::Tinted, p.accent).clicked() { start_wizard(app); }
        });
    });
}

fn tab_buttons(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    section(ui, "Buttons", |ui| {
        let edge = app.is_edge();
        let mut list: Vec<Btn> = Btn::ALL.iter().copied().filter(|b| app.btn_applies(*b)).collect();
        if app.kind.xbox() {
            // paddles in P1..P4 order
            let rank = |b: &Btn| match b { Btn::BackR => 1, Btn::FnR => 2, Btn::BackL => 3, Btn::FnL => 4, _ => 0 };
            list.sort_by_key(|b| rank(b));
        }
        let done = list.iter().filter(|b| app.btn_seen[b.idx()]).count();
        bar(ui, done as f32 / list.len() as f32, p.ok, format!("{done} of {} buttons registered", list.len()));
        ui.add_space(6.0);
        let cols = 3;
        let w = (ui.available_width() - 8.0 * (cols as f32 - 1.0)) / cols as f32;
        egui::Grid::new("btn_grid").num_columns(cols).spacing([8.0, 8.0]).show(ui, |ui| {
            for (i, b) in list.iter().enumerate() {
                let pressed = app.snap.btn(*b);
                let seen = app.btn_seen[b.idx()];
                let (fill, txt) = if pressed { (p.accent, Color32::WHITE) } else if seen { (p.ok.gamma_multiply(if p.dark { 0.25 } else { 0.15 }), p.ok) } else { (p.field, p.text2) };
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), egui::Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(10), fill);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, btn_name(app.kind, *b), if seen || pressed { semibold(13.0) } else { FontId::proportional(13.0) }, txt);
                if i % cols == cols - 1 { ui.end_row(); }
            }
        });
        ui.add_space(8.0);
        if pill(ui, "Reset", Kind::Plain, p.text).clicked() { app.btn_seen = [false; 23]; app.tests.set(TestId::Buttons, Status::Pending); }
        if app.kind.xbox() {
            note(ui, "Xbox triggers count as pressed once pulled past 30 of 255. If the Xbox button opens the Game Bar instead of registering, turn off \"Open Xbox Game Bar using this button on a controller\" in Windows Settings > Gaming > Xbox Game Bar.");
            if app.kind.elite() && app.ctrl.is_some() && !app.snap.ext_api { warn_note(ui, "The paddles only report through Windows.Gaming.Input, which isn't attached yet (keep this window in front). They're left out of the count until it is."); }
            if app.kind == crate::dualsense::PadKind::XboxSeries && !app.ctrl.as_ref().map(|c| c.info.share).unwrap_or(false) {
                note(ui, "Share button: Windows doesn't pass it to apps through the gamepad APIs on this PC, so it isn't counted. Check it by pressing it in the Xbox Game Bar (Win + G) or on a console.");
            }
            if app.kind == crate::dualsense::PadKind::XboxSeries && app.ctrl.as_ref().map(|c| c.info.share).unwrap_or(false) && !app.snap.latched[Btn::Mute.idx()] {
                note(ui, "Share button: if pressing it takes a screenshot but doesn't light up here, Windows is keeping it for the Xbox Game Bar. Over Bluetooth it is read straight from the controller; on a cable, test it with Win + G or on a console.");
            }
            if app.kind.elite() { note(ui, "The Elite has no Share button: the small button under the Xbox button is the profile switch, which the controller handles itself and Windows doesn't report."); }
            if app.kind.elite() { note(ui, "Elite paddles: test them on the default profile (Elite Series 2: profile light off). A profile that remaps a paddle makes it press another button instead."); }
        }
        else if app.kind.switch() { note(ui, "ZL and ZR are on/off buttons on the Pro Controller (no analogue travel). Capture is the square button left of Home."); }
        else if app.kind.ds4() { note(ui, "The DualShock 4 has no mute button; Share, Options, PS and the touchpad click are all checked."); }
        else if !edge { note(ui, "Edge-only buttons (Fn, back paddles) appear when a DualSense Edge is connected."); }
        else { note(ui, "DualSense Edge: profiles and stick modules are not reported in the input report. Test profile switching by holding Fn + a face button and checking the stick and trigger response change."); }
        hairline(ui);
        verdict(app, ui, TestId::Buttons);
    });
}

// ---- sticks

fn avg_error(st: &StickTest) -> Option<f32> {
    let v: Vec<f32> = st.buckets.iter().copied().filter(|&r| r > 0.7).collect();
    if v.len() < 8 { return None; }
    Some(v.iter().map(|r| (r.min(1.42) - 1.0).abs()).sum::<f32>() / v.len() as f32 * 100.0)
}

fn stick_canvas(ui: &mut egui::Ui, st: &StickTest, cur: (f32, f32), raw: (u8, u8), pressed: bool, view: usize, size: f32, title: &str) {
    let p = pal();
    let (r, _) = ui.allocate_exact_size(Vec2::new(size, size + 22.0), egui::Sense::hover());
    let painter = ui.painter_at(r);
    painter.text(r.center_top() + Vec2::new(0.0, 8.0), Align2::CENTER_CENTER, title, semibold(12.5), p.text2);
    let box_r = Rect::from_min_size(r.min + Vec2::new(0.0, 20.0), Vec2::splat(size));
    painter.rect_filled(box_r, CornerRadius::same(14), p.field);
    let c = box_r.center();
    let rad = size * 0.4;
    let grid = if p.dark { Color32::from_white_alpha(28) } else { Color32::from_black_alpha(22) };
    let dir = |a: f32| Vec2::new(a.cos(), a.sin());
    match view {
        // circularity: one wedge per 5-degree sector, its length the furthest reach; red = past the circle, blue = short of it
        1 => {
            painter.circle_filled(c, rad * 1.18, if p.dark { Color32::from_white_alpha(6) } else { Color32::from_black_alpha(8) });
            for i in 0..72 {
                let rr = st.buckets[i];
                if rr < 0.05 { continue; }
                let a0 = i as f32 / 72.0 * TAU - PI;
                let a1 = (i + 1) as f32 / 72.0 * TAU - PI;
                let e = rr.min(1.42) - 1.0;
                let k = (e.abs() * 6.0).clamp(0.25, 1.0);
                let col = if e > 0.0 { Color32::from_rgba_unmultiplied(255, 80, 110, (150.0 * k + 40.0) as u8) } else { Color32::from_rgba_unmultiplied(90, 130, 255, (150.0 * k + 40.0) as u8) };
                let rr = rr.min(1.18);
                let pts = vec![c, c + dir(a0) * rr * rad, c + dir((a0 + a1) * 0.5) * rr * rad, c + dir(a1) * rr * rad];
                painter.add(egui::Shape::convex_polygon(pts, col, Stroke::new(0.6, col.gamma_multiply(1.4))));
            }
            painter.circle_stroke(c, rad, Stroke::new(1.5, if p.dark { Color32::from_white_alpha(170) } else { Color32::from_black_alpha(120) }));
            painter.circle_filled(c + Vec2::new(cur.0, cur.1) * rad, 4.5, if p.dark { Color32::WHITE } else { rgb(30, 30, 40) });
            let (t1, t2) = match avg_error(st) { Some(e) => ("Avg error".to_string(), format!("{e:.1}%")), None => ("Spin the stick".into(), "slowly".into()) };
            painter.rect_filled(Rect::from_center_size(c, Vec2::new(rad * 0.95, 50.0)), CornerRadius::same(12), Color32::from_black_alpha(110));
            for (dy, txt, f) in [(-11.0, t1, semibold(12.0)), (9.0, t2, bold(22.0))] {
                for o in [Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0), Vec2::new(1.0, -1.0), Vec2::new(-1.0, -1.0)] {
                    painter.text(c + Vec2::new(0.0, dy) + o, Align2::CENTER_CENTER, &txt, f.clone(), Color32::from_black_alpha(110));
                }
                painter.text(c + Vec2::new(0.0, dy), Align2::CENTER_CENTER, &txt, f, Color32::WHITE);
            }
        }
        // 10x zoom on the centre: shows drift and jitter at rest
        2 => {
            let z = 10.0;
            for k in 1..=4 { painter.circle_stroke(c, rad * k as f32 / 4.0 * 1.15, Stroke::new(1.0, grid)); }
            painter.line_segment([c - Vec2::new(rad * 1.2, 0.0), c + Vec2::new(rad * 1.2, 0.0)], Stroke::new(1.0, grid));
            painter.line_segment([c - Vec2::new(0.0, rad * 1.2), c + Vec2::new(0.0, rad * 1.2)], Stroke::new(1.0, grid));
            // pass limit for centre offset (0.06)
            painter.circle_stroke(c, 0.06 * z * rad, Stroke::new(1.5, p.ok.gamma_multiply(0.8)));
            let pts: Vec<Pos2> = st.trace.iter().filter(|(x, y)| x.abs() < 0.12 && y.abs() < 0.12).map(|&(x, y)| c + Vec2::new(x, y) * z * rad).collect();
            for q in &pts { painter.circle_filled(*q, 1.6, p.accent.gamma_multiply(0.45)); }
            if let Some((x, y, _)) = st.center {
                let q = c + Vec2::new(x, y) * z * rad;
                painter.line_segment([q - Vec2::new(6.0, 0.0), q + Vec2::new(6.0, 0.0)], Stroke::new(1.5, p.warn));
                painter.line_segment([q - Vec2::new(0.0, 6.0), q + Vec2::new(0.0, 6.0)], Stroke::new(1.5, p.warn));
            }
            let d = Vec2::new(cur.0, cur.1) * z;
            let q = if d.length() > 1.15 { c + d.normalized() * 1.15 * rad } else { c + d * rad };
            painter.circle_filled(q, 5.0, if pressed { p.text } else { p.accent });
            painter.text(box_r.left_bottom() + Vec2::new(10.0, -10.0), Align2::LEFT_BOTTOM, "10× zoom · green = drift limit", FontId::proportional(11.0), p.text2);
        }
        // values: axes as bars, like a gamepad tester
        3 => {
            let rows = [("X", cur.0, raw.0), ("Y", cur.1, raw.1)];
            for (k, (n, v, rv)) in rows.iter().enumerate() {
                let y = box_r.top() + 40.0 + k as f32 * 70.0;
                painter.text(Pos2::new(box_r.left() + 14.0, y), Align2::LEFT_CENTER, format!("Axis {n}"), semibold(12.5), p.text2);
                painter.text(Pos2::new(box_r.right() - 14.0, y), Align2::RIGHT_CENTER, format!("{v:+.4}"), FontId::monospace(15.0), p.text);
                let tr = Rect::from_min_size(Pos2::new(box_r.left() + 14.0, y + 14.0), Vec2::new(box_r.width() - 28.0, 8.0));
                painter.rect_filled(tr, CornerRadius::same(4), if p.dark { Color32::from_white_alpha(20) } else { Color32::from_black_alpha(18) });
                let mid = tr.center().x;
                let x = mid + v.clamp(-1.0, 1.0) * tr.width() / 2.0;
                painter.rect_filled(Rect::from_x_y_ranges(mid.min(x)..=mid.max(x), tr.y_range()), CornerRadius::same(4), p.accent);
                painter.text(Pos2::new(box_r.left() + 14.0, y + 34.0), Align2::LEFT_CENTER, format!("raw {rv}"), FontId::monospace(11.5), p.text3);
            }
            painter.text(Pos2::new(c.x, box_r.bottom() - 18.0), Align2::CENTER_CENTER, if pressed { "Stick click: pressed" } else { "Stick click: released" }, FontId::proportional(12.0), if pressed { p.accent } else { p.text2 });
        }
        // live: trace, reach outline and position
        _ => {
            painter.circle_stroke(c, rad, Stroke::new(1.0, grid));
            painter.circle_stroke(c, rad * 0.1, Stroke::new(1.0, grid));
            painter.line_segment([c - Vec2::new(rad * 1.15, 0.0), c + Vec2::new(rad * 1.15, 0.0)], Stroke::new(1.0, grid));
            painter.line_segment([c - Vec2::new(0.0, rad * 1.15), c + Vec2::new(0.0, rad * 1.15)], Stroke::new(1.0, grid));
            let pts: Vec<Pos2> = (0..72).map(|i| {
                let a = (i as f32 + 0.5) / 72.0 * TAU - PI;
                c + dir(a) * st.buckets[i].min(1.2) * rad
            }).collect();
            painter.add(egui::Shape::closed_line(pts, Stroke::new(1.5, p.ok)));
            let tr: Vec<Pos2> = st.trace.iter().map(|&(x, y)| c + Vec2::new(x, y) * rad).collect();
            if tr.len() > 1 { painter.add(egui::Shape::line(tr, Stroke::new(1.0, p.accent.gamma_multiply(0.45)))); }
            let dot = c + Vec2::new(cur.0, cur.1) * rad;
            painter.circle_filled(dot, 7.0, if pressed { p.text } else { p.accent });
        }
    }
}

fn tab_sticks(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    section(ui, "", |ui| {
        segmented(ui, &mut app.stick_view, &["Live", "Circularity", "10× zoom", "Values"], ui.available_width());
        ui.add_space(6.0);
        let size = (ui.available_width() - 12.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for i in 0..2 {
                let cur = app.snap.stick(i == 0);
                let raw = if i == 0 { (app.snap.lx, app.snap.ly) } else { (app.snap.rx, app.snap.ry) };
                let pressed = app.snap.btn(if i == 0 { Btn::L3 } else { Btn::R3 });
                stick_canvas(ui, &app.sticks[i], cur, raw, pressed, app.stick_view, size, if i == 0 { "LEFT STICK" } else { "RIGHT STICK" });
            }
        });
        ui.horizontal(|ui| {
            if pill(ui, "Test circularity again", Kind::Tinted, p.accent).clicked() {
                for s in app.sticks.iter_mut() { s.buckets = [0.0; 72]; s.trace.clear(); }
            }
            note(ui, "Spin the sticks slowly around the edge");
        });
    });
    for (i, (name, id)) in [("Left stick", TestId::LeftStick), ("Right stick", TestId::RightStick)].into_iter().enumerate() {
        section(ui, name, |ui| {
            let st = app.sticks[i].clone();
            kv(ui, "Rotation coverage", format!("{:.0}%  (need 95%)", st.coverage() * 100.0)); hairline(ui);
            kv(ui, "Weakest sector reach", format!("{:.2}  (need 0.90)", st.weakest())); hairline(ui);
            kv(ui, "Circularity error (RMS)", st.circularity_error().map(|e| format!("{e:.1}%  (need < 12%)")).unwrap_or("rotate the stick".into())); hairline(ui);
            match st.center {
                Some((x, y, n)) => {
                    let off = (x * x + y * y).sqrt();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Centre offset (drift)").color(p.text2));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{off:.3} · {}", if off < 0.06 { "OK" } else { "DRIFT" })).color(if off < 0.06 { p.ok } else { p.bad }));
                        });
                    });
                    hairline(ui);
                    kv(ui, "Centre noise", format!("{n:.3} · {}", if n < 0.03 { "OK" } else { "NOISY" }));
                }
                None => { kv(ui, "Drift", "let go of the stick for a second"); }
            }
            ui.add_space(6.0);
            // timed drift measurement: pick a length, keep hands off, get the full breakdown
            if let Some(t0) = app.sticks[i].measuring_since {
                let total = app.sticks[i].measure_secs;
                let left = (total - t0.elapsed().as_secs_f32()).max(0.0);
                bar(ui, 1.0 - left / total, p.accent, format!("Measuring drift… hands off · {left:.0} s left"));
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Drift test length").color(p.text2));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let opts = [5.0f32, 10.0, 15.0, 30.0];
                        let mut sel = opts.iter().position(|&o| o == app.sticks[i].measure_secs).unwrap_or(0);
                        if segmented(ui, &mut sel, &["5 s", "10 s", "15 s", "30 s"], 220.0) { app.sticks[i].measure_secs = opts[sel]; }
                    });
                });
            }
            if let Some(d) = st.drift.clone() {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Last drift test · {:.0} s · {} readings", d.secs, d.samples)).font(semibold(12.5)).color(p.text));
                let ok = |good: bool| if good { p.ok } else { p.bad };
                let row = |ui: &mut egui::Ui, k: &str, v: String, c: Color32, hint: &str| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(k).size(12.5).color(p.text2)).on_hover_text(hint);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new(v).size(12.5).monospace().color(c)); });
                    });
                };
                row(ui, "Rest position X / Y", format!("{:+.3} / {:+.3}", d.mean.0, -d.mean.1), p.text, "Where the stick sits when released (0 = dead centre; + is right / up)");
                row(ui, "Offset from centre", format!("{:.3} ({:.1}%) · {}", d.offset, d.offset * 100.0, if d.offset < 0.06 { "OK" } else { "DRIFT" }), ok(d.offset < 0.06), "Needs under 0.060 (6%). Games usually ignore up to 5-10% with a deadzone");
                row(ui, "Jitter (RMS)", format!("{:.3} · {}", d.noise, if d.noise < 0.03 { "OK" } else { "NOISY" }), ok(d.noise < 0.03), "How much the reading shakes while untouched. Needs under 0.030");
                row(ui, "Biggest jump", format!("{:.3}", d.peak), ok(d.peak < 0.08), "Furthest single reading from the rest position. Spikes point to a worn or dirty potentiometer");
                row(ui, "Creep over the test", format!("{:.3}", d.creep), ok(d.creep < 0.02), "How far the rest position wandered from the start to the end of the test");
                row(ui, "Range seen X", format!("{:+.3} … {:+.3}", d.x_range.0, d.x_range.1), p.text2, "Lowest and highest X while untouched");
                row(ui, "Range seen Y", format!("{:+.3} … {:+.3}", -d.y_range.1, -d.y_range.0), p.text2, "Lowest and highest Y while untouched");
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if app.sticks[i].measuring_since.is_some() {
                    if pill(ui, "Stop", Kind::Plain, p.bad).clicked() { app.sticks[i].measuring_since = None; app.sticks[i].center_samples.clear(); }
                }
                else if pill(ui, &format!("Measure drift ({:.0} s)", app.sticks[i].measure_secs), Kind::Tinted, p.accent).clicked() { app.sticks[i].measuring_since = Some(std::time::Instant::now()); app.sticks[i].center_samples.clear(); }
                if pill(ui, "Reset", Kind::Plain, p.text).clicked() { let secs = app.sticks[i].measure_secs; app.sticks[i] = StickTest::default(); app.sticks[i].measure_secs = secs; app.tests.set(id, Status::Pending); }
                if Tab::shown(app.kind).contains(&Tab::Calibrate) && (st.center.map(|(x, y, _)| (x * x + y * y).sqrt() >= 0.06).unwrap_or(false) || st.circularity_error().map(|e| e >= 12.0).unwrap_or(false)) {
                    if pill(ui, "Calibrate…", Kind::Prominent, p.accent).clicked() { app.tab = Tab::Calibrate; }
                }
            });
            hairline(ui);
            verdict(app, ui, id);
        });
    }
}

fn tab_triggers(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    section(ui, "Travel", |ui| {
        let names = if app.kind.xbox() { ["LT", "RT"] } else if app.kind.switch() { ["ZL", "ZR"] } else { ["L2", "R2"] };
        for (i, (n, id)) in [(names[0], TestId::L2), (names[1], TestId::R2)].into_iter().enumerate() {
            let v = if i == 0 { app.snap.l2 } else { app.snap.r2 };
            if i > 0 { hairline(ui); }
            let click = if app.kind.xbox() || app.kind.switch() { String::new() } else { format!(" · click {}", if app.trig_digital[i] { "yes" } else { "no" }) };
            bar(ui, v as f32 / 255.0, p.accent, format!("{n}  {v}   ·   min {} · max {}{click}",
                if app.trig_min[i] == 255 { 0 } else { app.trig_min[i] }, app.trig_max[i]));
            verdict(app, ui, id);
        }
        note(ui, if app.kind.switch() { "ZL and ZR are on/off buttons on the Pro Controller: they read 0 at rest and 255 when pressed. Pass needs both." }
            else if app.kind.xbox() { "Pass needs 0 at rest and 250+ at full pull. Xbox triggers have no click, so a pull past 30 counts as pressed. Elite: with the trigger locks set to short travel the max drops well below 250; set the locks to full travel for this test." }
            else if app.kind.ds4() { "Pass needs 0 at rest, 250+ at full pull and the digital click." } else { "Pass needs 0 at rest, 250+ at full pull and the digital click. DualSense Edge trigger stops are mechanical: with a stop engaged the max travel drops and the click fires earlier." });
    });
    section_if(app.kind.xbox(), ui, "Impulse triggers", |ui| {
        note(ui, "Each trigger has its own small rumble motor. They are tested on the Rumble page with the main motors.");
        if pill(ui, "Open the Rumble page", Kind::Tinted, p.accent).clicked() { app.tab = Tab::Haptics; }
    });
    section_if(app.kind.dualsense(), ui, "Adaptive triggers", |ui| {
        const MODES: [&str; 5] = ["Off", "Feedback (0x21)", "Weapon click (0x25)", "Vibration (0x26)", "Hard stop (0x21, max)"];
        for i in 0..2 {
            if i > 0 { hairline(ui); }
            ui.label(RichText::new(if i == 0 { "L2 effect" } else { "R2 effect" }).font(semibold(13.5)));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("mode", i)).selected_text(MODES[app.trig_mode[i]]).width(220.0).show_ui(ui, |ui| {
                    for (k, m) in MODES.iter().enumerate() { ui.selectable_value(&mut app.trig_mode[i], k, *m); }
                });
                if pill(ui, "Apply", Kind::Tinted, p.accent).clicked() {
                    let q = app.trig_params[i];
                    let pp = [q[0].min(9) * 26, (q[1].clamp(1, 8) * 32 - 1), q[2]];
                    app.trig_effect[i] = match app.trig_mode[i] {
                        1 => TriggerEffect::Resistance { start: pp[0], force: pp[1] },
                        2 => TriggerEffect::Section { start: pp[0], end: pp[0].saturating_add(80), force: pp[1] },
                        3 => TriggerEffect::Vibration { freq: pp[2].max(5), strength: pp[1], start: pp[0] },
                        4 => TriggerEffect::HardStop { start: pp[0] },
                        _ => TriggerEffect::Off,
                    };
                }
            });
            ui.add(egui::Slider::new(&mut app.trig_params[i][0], 0..=9).text("start zone"));
            ui.add(egui::Slider::new(&mut app.trig_params[i][1], 1..=8).text("strength"));
            if app.trig_mode[i] == 3 { ui.add(egui::Slider::new(&mut app.trig_params[i][2], 5..=120).text("vibration Hz")); }
            note(ui, &format!("Active: {}  ·  trigger status byte 0x{:02X}", app.trig_effect[i].name(), if i == 0 { app.snap.trig_state_l } else { app.snap.trig_state_r }));
        }
        hairline(ui);
        ui.horizontal_wrapped(|ui| {
            if pill(ui, "Both resistance", Kind::Tinted, p.accent).clicked() { app.trig_effect = [TriggerEffect::Resistance { start: 30, force: 220 }; 2]; }
            if pill(ui, "Both vibrate", Kind::Tinted, p.accent).clicked() { app.trig_effect = [TriggerEffect::Vibration { freq: 40, strength: 220, start: 20 }; 2]; }
            if pill(ui, "All off", Kind::Plain, p.text).clicked() { app.trig_effect = [TriggerEffect::Off; 2]; }
        });
        note(ui, &format!("Firmware acknowledged: L2 {} · R2 {}. This proves the command was accepted; confirm the motors by feel.",
            if app.trig_fb_seen[0] { "yes" } else { "not yet" }, if app.trig_fb_seen[1] { "yes" } else { "not yet" }));
        hairline(ui);
        verdict(app, ui, TestId::AdaptiveTriggers);
    });
}

fn tab_touchpad(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    section(ui, "Touchpad", |ui| {
        let w = ui.available_width();
        let h = w * 0.42;
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(r, CornerRadius::same(14), p.field);
        let cw = r.width() / 16.0; let ch = r.height() / 8.0;
        for (y, row) in app.touch.grid.iter().enumerate() {
            for (x, &hit) in row.iter().enumerate() {
                if hit {
                    let cell = Rect::from_min_size(r.min + Vec2::new(x as f32 * cw, y as f32 * ch), Vec2::new(cw, ch)).shrink(1.5);
                    painter.rect_filled(cell, CornerRadius::same(3), p.ok.gamma_multiply(0.35));
                }
            }
        }
        let cols = [p.accent, Color32::from_rgb(255, 55, 160)];
        for i in 0..2 {
            let pts: Vec<Pos2> = app.touch.trails[i].iter().map(|&(u, v)| r.min + Vec2::new(u * r.width(), v * r.height())).collect();
            if pts.len() > 1 { painter.add(egui::Shape::line(pts, Stroke::new(3.0, cols[i].gamma_multiply(0.7)))); }
            let t = app.snap.touches[i];
            if t.active {
                let pos = r.min + Vec2::new(t.x as f32 / TOUCH_W * r.width(), t.y as f32 / app.kind.touch_h() * r.height());
                painter.circle_filled(pos, 14.0, cols[i]);
                painter.text(pos, Align2::CENTER_CENTER, format!("{}", i + 1), semibold(13.0), Color32::WHITE);
            }
        }
        if app.snap.btn(Btn::Touchpad) { painter.rect_stroke(r, CornerRadius::same(14), Stroke::new(3.0, p.accent), egui::StrokeKind::Inside); }
        ui.add_space(4.0);
        for i in 0..2 {
            let t = app.snap.touches[i];
            kv(ui, &format!("Finger {}", i + 1), if t.active { format!("x {:4}  y {:4}  id {}", t.x, t.y, t.id) } else { "-".into() });
        }
        bar(ui, app.touch.coverage(), p.ok, format!("Coverage {:.0}% (need 90%)", app.touch.coverage() * 100.0));
        ui.horizontal(|ui| {
            check_line(ui, app.touch.two_finger, "Two fingers");
            check_line(ui, app.touch.click, "Click");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pill(ui, "Reset", Kind::Plain, p.text).clicked() { app.touch = Default::default(); app.tests.set(TestId::Touchpad, Status::Pending); }
            });
        });
        hairline(ui);
        verdict(app, ui, TestId::Touchpad);
    });
}

fn plot(ui: &mut egui::Ui, title: &str, data: &[[f32; 3]], range: f32) {
    let p = pal();
    let peak = data.iter().flat_map(|v| v.iter()).fold(0.0f32, |m, x| m.max(x.abs()));
    let range = (peak * 1.15).clamp(range * 0.1, range);
    ui.label(RichText::new(format!("{title}   ±{range:.1}")).size(12.5).color(p.text2));
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 110.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(r, CornerRadius::same(10), p.field);
    painter.line_segment([Pos2::new(r.left(), r.center().y), Pos2::new(r.right(), r.center().y)], Stroke::new(1.0, p.sep));
    let cols = [p.bad, p.ok, p.accent];
    for k in 0..3 {
        let n = data.len().max(2);
        let pts: Vec<Pos2> = data.iter().enumerate().map(|(i, v)| {
            Pos2::new(r.left() + i as f32 / (n - 1) as f32 * r.width(), r.center().y - (v[k] / range).clamp(-1.0, 1.0) * r.height() * 0.45)
        }).collect();
        if pts.len() > 1 { painter.add(egui::Shape::line(pts, Stroke::new(1.6, cols[k]))); }
    }
}

fn tab_motion(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    section(ui, "Live sensors", |ui| {
        let g: Vec<[f32; 3]> = app.hist.iter().map(|h| h.0).collect();
        let a: Vec<[f32; 3]> = app.hist.iter().map(|h| h.1).collect();
        plot(ui, "Gyro °/s · red pitch · green yaw · blue roll", &g, 400.0);
        plot(ui, "Accel g · red X · green Y · blue Z", &a, 2.0);
        let s = &app.snap;
        let mag = (s.accel[0].powi(2) + s.accel[1].powi(2) + s.accel[2].powi(2)).sqrt();
        kv(ui, "Gyro °/s", format!("{:+7.1} {:+7.1} {:+7.1}", s.gyro[0], s.gyro[1], s.gyro[2])); hairline(ui);
        kv(ui, "Accel g", format!("{:+.3} {:+.3} {:+.3}  |{:.3}|", s.accel[0], s.accel[1], s.accel[2], mag)); hairline(ui);
        kv(ui, "Raw gyro", format!("{:6} {:6} {:6}", s.gyro_raw[0], s.gyro_raw[1], s.gyro_raw[2])); hairline(ui);
        kv(ui, "Raw accel", format!("{:6} {:6} {:6}", s.accel_raw[0], s.accel_raw[1], s.accel_raw[2])); hairline(ui);
        kv(ui, "Learned gyro bias", format!("{:+.2} {:+.2} {:+.2}", s.orientation.bias[0], s.orientation.bias[1], s.orientation.bias[2]));
    });
    section(ui, "Checks", |ui| {
        for (i, n) in ["Pitch", "Yaw", "Roll"].iter().enumerate() {
            bar(ui, app.gyro_peak[i] / 90.0, if app.gyro_peak[i] > 90.0 { p.ok } else { p.accent }, format!("{n} peak {:.0} °/s (need 90)", app.gyro_peak[i]));
        }
        note(ui, "Turn the pad both ways on every axis:");
        ui.horizontal_wrapped(|ui| {
            for (i, n) in ["Pitch", "Yaw", "Roll"].iter().enumerate() {
                for (d, s) in ["−", "+"].iter().enumerate() {
                    check_line(ui, app.gyro_dir[i][d], &format!("{n} {s}"));
                }
            }
        });
        note(ui, "Rest the pad still on each of its 6 sides:");
        ui.horizontal_wrapped(|ui| {
            for (i, n) in ["+X right side", "−X left side", "+Y face up", "−Y face down", "+Z grips down", "−Z triggers down"].iter().enumerate() {
                check_line(ui, app.accel_face[i], n);
            }
        });
        hairline(ui);
        verdict(app, ui, TestId::Motion);
    });
    section(ui, "Free view", |ui| {
        note(ui, "If the free view turns the wrong way on an axis, flip it here.");
        let mut changed = false;
        changed |= toggle_row(ui, "Invert pitch", &mut app.invert[0]); hairline(ui);
        changed |= toggle_row(ui, "Invert yaw", &mut app.invert[1]); hairline(ui);
        changed |= toggle_row(ui, "Invert roll", &mut app.invert[2]);
        if changed { if let Some(c) = &app.ctrl { c.set_gyro_invert(app.invert); } }
        if pill(ui, "Recenter free view", Kind::Tinted, p.accent).clicked() { if let Some(c) = &app.ctrl { c.recenter(); } app.view = View::Free; }
    });
}

fn tab_haptics(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    section(ui, "Rumble motors", |ui| {
        note(ui, if app.kind.switch() { "HD Rumble: one linear actuator in each grip, driven here at 160 Hz and 320 Hz together. It works over USB and Bluetooth." }
            else if app.kind.xbox() { "Left is the heavy motor, right the light one. Windows only passes vibration to the controller while this window is in front. Every rumble stops on its own after 5 seconds." } else { "Classic rumble works over USB and Bluetooth. Left is the strong motor, right the fine one." });
        ui.add(egui::Slider::new(&mut app.rumble[0], 0..=255).text("Left"));
        ui.add(egui::Slider::new(&mut app.rumble[1], 0..=255).text("Right"));
        ui.horizontal_wrapped(|ui| {
            for (pt, n) in [(RumblePattern::Left, "Left only"), (RumblePattern::Right, "Right only"), (RumblePattern::Alternate, "Alternate"), (RumblePattern::Ramp, "Ramp"), (RumblePattern::Heartbeat, "Heartbeat")] {
                if pill(ui, n, Kind::Tinted, p.accent).clicked() { app.pattern = pt; app.pattern_t0 = std::time::Instant::now(); }
            }
            if pill(ui, "Stop", Kind::Tinted, p.bad).clicked() { app.pattern = RumblePattern::None; app.rumble = [0, 0]; }
        });
        hairline(ui);
        verdict(app, ui, TestId::Rumble);
    });
    section_if(app.kind.xbox(), ui, "Impulse triggers", |ui| {
        note(ui, "The small motors inside LT and RT. Rest a finger on each trigger: you should feel it buzz on its own. It stops by itself after 5 seconds.");
        if app.ctrl.is_some() && !app.snap.ext_api {
            warn_note(ui, "Windows is only giving this app the basic XInput view of the controller, which has no trigger motors. Unplug it and plug it back in, then keep this window in front.");
        }
        ui.add(egui::Slider::new(&mut app.impulse[0], 0..=255).text("LT motor"));
        ui.add(egui::Slider::new(&mut app.impulse[1], 0..=255).text("RT motor"));
        ui.horizontal_wrapped(|ui| {
            for (pt, n) in [(RumblePattern::TrigLeft, "LT motor"), (RumblePattern::TrigRight, "RT motor"), (RumblePattern::TrigAlternate, "Alternate"), (RumblePattern::TrigBoth, "Both pulse"), (RumblePattern::TrigRamp, "Ramp")] {
                if pill(ui, n, Kind::Tinted, p.accent).clicked() { app.pattern = pt; app.pattern_t0 = std::time::Instant::now(); }
            }
            if pill(ui, "Stop", Kind::Plain, p.bad).clicked() { app.pattern = RumblePattern::None; app.impulse = [0, 0]; }
        });
        let o = &app.last_out;
        bar(ui, o.imp_l as f32 / 255.0, p.warn, format!("LT motor {:.0}%", o.imp_l as f32 / 2.55));
        bar(ui, o.imp_r as f32 / 255.0, p.warn, format!("RT motor {:.0}%", o.imp_r as f32 / 2.55));
        let ui_route = crate::xbox::ROUTE_UI.load(std::sync::atomic::Ordering::Relaxed);
        let gi_note = app.snap.vib_note.contains("GameInput");
        let vn = if ui_route && !gi_note { crate::xbox::ui_note() } else { app.snap.vib_note.clone() };
        if !vn.is_empty() { ui.add(egui::Label::new(RichText::new(&vn).size(12.0).color(p.text2)).wrap()); }
        let mut alt = !ui_route;
        if ui.checkbox(&mut alt, "Send from the background thread instead (try this if the motors stay still)").changed() {
            crate::xbox::ROUTE_UI.store(!alt, std::sync::atomic::Ordering::Relaxed);
        }
        hairline(ui);
        verdict(app, ui, TestId::HapticActuators);
    });
    section_if(app.kind.dualsense(), ui, "Voice-coil actuators", |ui| {
        note(ui, "Drives USB audio channels 3 and 4, which feed the left and right actuators directly.");
        if app.ctrl.as_ref().map(|c| c.info.bluetooth).unwrap_or(false) {
            warn_note(ui, &format!("Voice-coil haptics need USB: {} has no audio device for a Bluetooth DualSense.", os_name()));
        }
        let chans = app.audio.out_info.as_ref().map(|i| i.channels).unwrap_or(0);
        if chans < 4 {
            warn_note(ui, &format!("Controller audio output has {chans} channels; 4 are needed. Connect over USB and set the controller to 4-channel (Quadraphonic) in {}.", if cfg!(target_os = "macos") { "Audio MIDI Setup (Configure Speakers)" } else { "Windows Sound settings" }));
            if pill(ui, sound_settings_label(), Kind::Plain, p.text).clicked() { open_sound_settings(); }
        }
        ui.horizontal_wrapped(|ui| {
            let go = |app: &mut App, tone: Tone, mask: u32, dur: f32| {
                app.pattern = RumblePattern::None; app.rumble = [0, 0];
                // make sure the controller is not still in classic-rumble mode, which mutes the actuators' audio input
                if let Some(c) = app.ctrl.as_mut() { c.release_rumble(); }
                if let Err(e) = app.audio.play(tone, mask, 0.9, dur) { app.audio_msg = e; } else { app.audio_msg.clear(); }
            };
            if pill(ui, "Left actuator", Kind::Tinted, p.accent).clicked() { go(app, Tone::Sine(120.0), 0b0100, 1.5); }
            if pill(ui, "Right actuator", Kind::Tinted, p.accent).clicked() { go(app, Tone::Sine(120.0), 0b1000, 1.5); }
            if pill(ui, "Sweep 40–400 Hz", Kind::Tinted, p.accent).clicked() { go(app, Tone::Sweep { from: 40.0, to: 400.0 }, 0b1100, 4.0); }
            if pill(ui, "Pulses", Kind::Tinted, p.accent).clicked() { go(app, Tone::Pulse(160.0), 0b1100, 3.0); }
        });
        audio_errors(app, ui);
        let lv = app.audio.output_levels();
        bar(ui, lv[2], p.warn, format!("Left actuator signal {:.0}%", lv[2] * 100.0));
        bar(ui, lv[3], p.warn, format!("Right actuator signal {:.0}%", lv[3] * 100.0));
        hairline(ui);
        verdict(app, ui, TestId::HapticActuators);
    });
}

fn tab_lights(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    if app.kind.switch() {
        section(ui, "Player lights", |ui| {
            // four green lights on the top edge, left to right = bits 0..3
            app.player_mask &= 0x0f;
            ui.horizontal(|ui| {
                for i in 0..4 {
                    let on = app.player_mask >> i & 1 == 1;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(34.0, 22.0), egui::Sense::click());
                    ui.painter().rect_filled(r.shrink2(Vec2::new(8.0, 7.0)), CornerRadius::same(3), if on { Color32::from_rgb(0x3d, 0xdc, 0x5a) } else { p.field });
                    if resp.clicked() { app.player_mask ^= 1 << i; app.led_sequence = false; }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (m, n) in [(0b0001u8, "P1"), (0b0011, "P2"), (0b0111, "P3"), (0b1111, "All"), (0b0101, "Alternate"), (0, "None")] {
                    if pill(ui, n, Kind::Plain, p.text).clicked() { app.player_mask = m; app.led_sequence = false; }
                }
            });
            toggle_row(ui, "Chase pattern", &mut app.led_sequence);
            note(ui, "Check each of the four lights on the top edge (next to the USB-C port) turns on and off as you click it.");
            hairline(ui);
            verdict(app, ui, TestId::PlayerLeds);
        });
        section(ui, "Home button ring light", |ui| {
            let mut m = match app.home_light { 0 => 0, 1..=6 => 1, 7..=11 => 2, _ => 3 };
            if segmented(ui, &mut m, &["Off", "Dim", "Medium", "Full"], ui.available_width()) { app.home_light = [0u8, 4, 9, 15][m]; }
            if app.snap.btn(Btn::Ps) { ui.label(RichText::new("Home button pressed").color(p.accent)); }
            note(ui, "The ring around the Home button should light at each level. Some third-party Pro-style pads have no Home light; mark Fail only on a genuine Nintendo pad.");
            hairline(ui);
            verdict(app, ui, TestId::MuteLed);
        });
        return;
    }
    section(ui, "Lightbar", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.color_edit_button_srgb(&mut app.lightbar);
            for (c, n) in [([255, 0, 0], "Red"), ([0, 255, 0], "Green"), ([0, 0, 255], "Blue"), ([255, 255, 255], "White"), ([0, 0, 0], "Off")] {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
                let col = if n == "Off" { p.field } else { Color32::from_rgb(c[0], c[1], c[2]) };
                ui.painter().circle_filled(r.center(), 12.0, col);
                ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(1.0, p.stroke));
                if app.lightbar == c && !app.rainbow { ui.painter().circle_stroke(r.center(), 15.0, Stroke::new(2.0, p.accent)); }
                if resp.on_hover_text(n).clicked() { app.lightbar = c; app.rainbow = false; }
            }
        });
        toggle_row(ui, "Cycle all colours", &mut app.rainbow);
        note(ui, if app.kind.ds4() { "Check each colour lights the bar on the top edge evenly, with the glow showing through the touchpad." } else { "Check each colour lights evenly on both strips beside the touchpad." });
        hairline(ui);
        verdict(app, ui, TestId::Lightbar);
    });
    section_if(!app.kind.ds4(), ui, "Player indicator LEDs", |ui| {
        ui.horizontal(|ui| {
            for i in 0..5 {
                let on = app.player_mask >> i & 1 == 1;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(34.0, 22.0), egui::Sense::click());
                ui.painter().rect_filled(r.shrink2(Vec2::new(4.0, 7.0)), CornerRadius::same(4), if on { p.text } else { p.field });
                if resp.clicked() { app.player_mask ^= 1 << i; app.led_sequence = false; }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (m, n) in [(0b00100u8, "P1"), (0b01010, "P2"), (0b10101, "P3"), (0b11011, "P4"), (0b11111, "All"), (0, "None")] {
                if pill(ui, n, Kind::Plain, p.text).clicked() { app.player_mask = m; app.led_sequence = false; }
            }
        });
        toggle_row(ui, "Chase pattern", &mut app.led_sequence);
        let mut b = app.led_bright as usize;
        ui.horizontal(|ui| { ui.label(RichText::new("Brightness").color(p.text2)); });
        if segmented(ui, &mut b, &["High", "Medium", "Low"], ui.available_width()) { app.led_bright = b as u8; }
        hairline(ui);
        verdict(app, ui, TestId::PlayerLeds);
    });
    section_if(!app.kind.ds4(), ui, "Mute button LED", |ui| {
        let mut m = app.mute_mode as usize;
        if segmented(ui, &mut m, &["Off", "On", "Pulse"], ui.available_width()) { app.mute_mode = m as u8; }
        if app.snap.btn(Btn::Mute) { ui.label(RichText::new("Mute button pressed").color(p.accent)); }
        hairline(ui);
        verdict(app, ui, TestId::MuteLed);
    });
}

fn meter(ui: &mut egui::Ui, label: &str, v: f32) {
    let p = pal();
    let db = 20.0 * v.max(1e-5).log10();
    let frac = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let col = if db > -6.0 { p.bad } else if db > -20.0 { p.warn } else { p.ok };
    bar(ui, frac, col, format!("{label}  {db:.0} dBFS"));
}

fn audio_errors(app: &mut App, ui: &mut egui::Ui) {
    let e = app.audio.stream_error.lock().map(|e| e.clone()).unwrap_or_default();
    // an error from before the device was found again (Rescan, headset plugged in) is stale: hide it
    if app.audio_msg.contains("not found") && app.audio.has_output() && app.audio.has_input() { app.audio_msg.clear(); }
    if !app.audio_msg.is_empty() { warn_note(ui, &app.audio_msg.clone()); }
    if !e.is_empty() { warn_note(ui, &e); }
    if !app.audio_msg.is_empty() || !e.is_empty() {
        let p = pal();
        ui.horizontal(|ui| {
            if pill(ui, "Copy error", Kind::Plain, p.text).clicked() {
                let t = [app.audio_msg.clone(), e.clone(), format!("status: {}", app.audio.status)].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n");
                ui.ctx().copy_text(t);
            }
            if pill(ui, "Clear", Kind::Plain, p.text).clicked() {
                app.audio_msg.clear();
                if let Ok(mut x) = app.audio.stream_error.lock() { x.clear(); }
            }
        });
    }
}

/// Smoothed mic meter: the scale starts at the noise gate (-35 dB), so background hiss shows as an empty bar.
fn mic_meter(ui: &mut egui::Ui, label: &str, db: f32, focus: bool) {
    let p = pal();
    let gate = crate::MIC_GATE;
    let frac = ((db - gate) / -gate).clamp(0.0, 1.0);
    let col = if db > -6.0 { p.bad } else if db > -15.0 { p.warn } else { p.ok };
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(if focus { semibold(13.0) } else { egui::FontId::proportional(12.5) }).color(if focus { p.text } else { p.text2 }));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let t = if db <= gate { "quiet".to_string() } else { format!("{db:.0} dB") };
            ui.label(RichText::new(t).monospace().size(12.0).color(p.text2));
        });
    });
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if focus { 12.0 } else { 8.0 }), egui::Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(6), p.field);
    let mut f = r; f.set_width(r.width() * frac);
    if f.width() > 0.5 { ui.painter().rect_filled(f, CornerRadius::same(6), col); }
    if focus { ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.5, p.accent), egui::StrokeKind::Outside); }
    ui.add_space(2.0);
}

/// Guided mic test: mic 1 alone, then mic 2 alone, then both, each with its own result.
fn mic_sequence(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    const NAMES: [&str; 3] = ["Mic 1 (left)", "Mic 2 (right)", "Both mics"];
    ui.add_space(6.0);
    // stepper
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 16.0) / 3.0;
        for (i, name) in NAMES.iter().enumerate() {
            let cur = app.mic_step == i;
            let st = app.mic_res[i];
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), egui::Sense::click());
            let fill = match st { Status::Pass => p.ok.gamma_multiply(0.18), Status::Fail => p.bad.gamma_multiply(0.18), Status::Skipped => p.field, Status::Pending => if cur { p.accent.gamma_multiply(0.18) } else { p.field } };
            ui.painter().rect_filled(r, CornerRadius::same(10), fill);
            if cur && app.mic_step < 3 { ui.painter().rect_stroke(r, CornerRadius::same(10), Stroke::new(1.5, p.accent), egui::StrokeKind::Inside); }
            let lx = r.left() + 16.0;
            match st {
                Status::Pending => { ui.painter().circle_filled(Pos2::new(lx, r.center().y), 9.0, if cur { p.accent } else { p.text3 });
                    ui.painter().text(Pos2::new(lx, r.center().y), egui::Align2::CENTER_CENTER, format!("{}", i + 1), semibold(11.0), Color32::WHITE); }
                s => mark(ui.painter(), Pos2::new(lx, r.center().y), s, match s { Status::Pass => p.ok, Status::Fail => p.bad, _ => p.text2 }, 14.0),
            }
            ui.painter().text(Pos2::new(lx + 14.0, r.center().y), egui::Align2::LEFT_CENTER, *name, semibold(12.5), p.text);
            if resp.clicked() { start_listening(app); app.tests.set(TestId::Mics, Status::Pending); app.mic_goto(i); }
            if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        }
    });
    ui.add_space(6.0);
    let step = app.mic_step;
    if step >= 3 {
        let all = app.mic_res.iter().all(|r| *r == Status::Pass);
        check_line(ui, all, if all { "All three mic checks passed." } else { "Mic test finished. See the results above." });
        if pill(ui, "Run the mic test again", Kind::Tinted, p.accent).clicked() { start_listening(app); app.mic_res = [Status::Pending; 3]; app.tests.set(TestId::Mics, Status::Pending); app.mic_goto(0); }
        return;
    }
    let listening = !app.mic_db.is_empty();
    let two = app.mic_db.len() >= 2 || app.mic_db.is_empty();
    let text = match step {
        0 => "Cover or tap gently near the LEFT mic hole (left of the headphone jack, on the bottom edge). Only Mic 1 should rise.",
        1 => "Now tap gently near the RIGHT mic hole (right of the headphone jack). Only Mic 2 should rise.",
        _ => "Hold the controller in front of you and talk normally. Both bars should move together.",
    };
    egui::Frame::new().fill(p.accent.gamma_multiply(if p.dark { 0.14 } else { 0.07 })).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(format!("Step {} of 3 · {}", step + 1, NAMES[step])).font(semibold(14.0)).color(p.text));
        ui.add(egui::Label::new(RichText::new(text).color(p.text)).wrap());
        if !two && step < 2 { warn_note(ui, if cfg!(target_os = "macos") { "macOS gives one mixed channel, so left and right can't be told apart. Check by ear with Play back, then mark the result." } else { "Windows gives one mixed channel, so left and right can't be told apart. Check by ear with Play back, then mark the result." }); }
        if listening && app.mic_res[step] == Status::Pending {
            // progress of the 0.4 s it has to be held
            let frac = (app.mic_hold / 0.4).clamp(0.0, 1.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), egui::Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(2), p.field);
            let mut f = r; f.set_width(r.width() * frac);
            if f.width() > 0.5 { ui.painter().rect_filled(f, CornerRadius::same(2), p.accent); }
            let best = app.mic_best[step];
            ui.label(RichText::new(format!("Loudest so far: Mic 1 {:.0} dB · Mic 2 {:.0} dB (needs above {:.0} dB{})", best[0].max(-90.0), best[1].max(-90.0), crate::MIC_GATE, if step < 2 { ", 3 dB louder than the other" } else { "" })).size(12.0).color(p.text2));
            ui.ctx().request_repaint();
        }
        if app.mic_res[step] == Status::Pass && app.mic_auto_at.is_some() { check_line(ui, true, "Heard it. Moving on…"); }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if !listening {
                if pill(ui, "Start mic test", Kind::Prominent, p.accent).clicked() { start_listening(app); app.mic_goto(step); }
            } else {
                let ch = match step { 0 => Some(0), 1 => Some(1), _ => None };
                if pill(ui, "Stop", Kind::Plain, p.bad).clicked() { app.audio.stop_mic(); }
                if !app.audio.recording() && pill(ui, "Hear it back", Kind::Plain, p.text).clicked() { play_back(app, ch); }
                if app.audio.recording() { ui.label(RichText::new(format!("Recording {:.1}s", app.audio.recorded_seconds())).size(12.0).color(p.bad)); }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let st = app.mic_res[step];
                let mut go = None;
                if choice(ui, "Pass", p.ok, st == Status::Pass).clicked() { go = Some(Status::Pass); }
                if choice(ui, "Fail", p.bad, st == Status::Fail).clicked() { go = Some(Status::Fail); }
                if choice(ui, "Skip", p.text2, st == Status::Skipped).clicked() { go = Some(Status::Skipped); }
                if let Some(r) = go { app.mic_res[step] = r; app.mic_goto(step + 1); }
            });
        });
    });
}

fn start_listening(app: &mut App) {
    if app.demo || app.audio.mic_running() { return; }
    if let Err(e) = app.audio.start_mic() { app.audio_msg = e; } else { app.audio_msg.clear(); }
}

/// Button names as printed on each controller.
pub fn btn_name(kind: crate::dualsense::PadKind, b: Btn) -> &'static str {
    if kind.xbox() {
        return match b {
            Btn::Cross => "A", Btn::Circle => "B", Btn::Square => "X", Btn::Triangle => "Y",
            Btn::L1 => "LB", Btn::R1 => "RB", Btn::L2 => "LT (pulled)", Btn::R2 => "RT (pulled)",
            Btn::L3 => "Left stick click", Btn::R3 => "Right stick click",
            Btn::Create => "View", Btn::Options => "Menu", Btn::Ps => "Xbox button", Btn::Mute => "Share",
            Btn::BackR => "P1 (upper right)", Btn::FnR => "P2 (lower right)",
            Btn::BackL => "P3 (upper left)", Btn::FnL => "P4 (lower left)",
            _ => b.label(),
        };
    }
    if kind.switch() {
        return match b {
            Btn::Circle => "A", Btn::Cross => "B", Btn::Triangle => "X", Btn::Square => "Y",
            Btn::L1 => "L", Btn::R1 => "R", Btn::L2 => "ZL", Btn::R2 => "ZR",
            Btn::L3 => "Left stick click", Btn::R3 => "Right stick click",
            Btn::Create => "Minus (-)", Btn::Options => "Plus (+)", Btn::Ps => "Home", Btn::Mute => "Capture",
            _ => b.label(),
        };
    }
    match (kind.ds4(), b) { (true, Btn::Create) => "Share", (true, Btn::Touchpad) => "Touchpad click", _ => b.label() }
}

fn section_if(show: bool, ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) { if show { section(ui, title, add); } }

/// How an output device reads in the device list: Windows calls the DualShock 4's only output "Speakers",
/// but it is the controller's headphone jack.
fn out_label(kind: crate::dualsense::PadKind, name: &str) -> String {
    let n = name.to_lowercase();
    if kind.ds4() && n.contains("wireless controller") { format!("{name} · headphone jack") } else { name.to_string() }
}

fn tab_audio(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    // one part at a time so the page fits without scrolling; the guided run opens the part it is testing
    let wiz_ids = app.tests.ids();
    if let Some(id) = app.wizard.as_ref().filter(|w| !w.finished).and_then(|w| wiz_ids.get(w.step)) {
        let want = match id { TestId::Speaker => Some(0), TestId::HeadphoneJack => Some(1), TestId::Mics | TestId::HeadsetMic => Some(2), _ => None };
        if let Some(w) = want { if app.audio_page_for != Some(*id) { app.audio_page = w; app.audio_page_for = Some(*id); } }
    }
    if app.kind.xbox() {
        // Xbox pads have no speaker or mics of their own: audio is the headset plugged into the controller
        app.mic_source = 2;
        if app.audio_page == 0 { app.audio_page = 1; }
        let mut page = app.audio_page - 1;
        if segmented(ui, &mut page, &["Headset", "Headset mic", "Devices"], ui.available_width()) { app.audio_page = page + 1; }
    } else if app.kind.ds4() {
        // the DualShock 4 has no built-in mics: its USB audio is stereo out (jack, and the speaker if it will take it) and the headset mic
        app.mic_source = 2;
        let mut page = app.audio_page;
        if segmented(ui, &mut page, &["Speaker", "Headphones", "Headset mic", "Devices"], ui.available_width()) { app.audio_page = page; }
    } else {
        let mut page = app.audio_page;
        if segmented(ui, &mut page, &["Speaker", "Headphones", "Microphones", "Devices"], ui.available_width()) { app.audio_page = page; }
    }
    let page = app.audio_page;
    ui.add_space(8.0);
    if page != 3 {
        let found = app.audio.has_output() && app.audio.has_input();
        if !found { warn_note(ui, &format!("{} · see Devices", app.audio.status)); }
    }
    section_if(page == 3, ui, "Audio devices", |ui| {
        let found = app.audio.has_output() && app.audio.has_input();
        ui.add(egui::Label::new(RichText::new(&app.audio.status).color(if found { p.ok } else { p.warn })).wrap());
        if let Some(i) = &app.audio.out_info { kv(ui, "Output", format!("{} · {} ch · {} Hz", out_label(app.kind, &i.name), i.channels, i.rate)); }
        if app.kind.ds4() {
            note(ui, &format!("A PS4 controller has one sound output, and it is the headphone jack. {} names it \"Speakers (Wireless Controller)\", so that is the entry to pick for headphones. There is no separate headphones entry, and that is normal.", os_name()));
        }
        if let Some(i) = &app.audio.in_info { kv(ui, "Input", format!("{} · {} ch · {} Hz", i.name, i.channels, i.rate)); }
        if app.kind.xbox() {
            note(ui, "An Xbox controller only shows up as a sound device while a headset is plugged into it, over USB or the Xbox Wireless Adapter. Over Bluetooth Windows doesn't carry controller headset audio at all.");
        } else if app.ctrl.as_ref().map(|c| c.info.bluetooth).unwrap_or(false) {
            warn_note(ui, &format!("Connected over Bluetooth: {} does not expose the controller's {}. Use a USB cable for the audio tests.", os_name(), if app.kind.ds4() { "headphone jack or headset mic" } else { "speaker, mics or haptics" }));
        }
        ui.horizontal(|ui| {
            if pill(ui, "Rescan", Kind::Tinted, p.accent).clicked() { app.audio.refresh(); app.audio_msg.clear(); }
            if pill(ui, sound_settings_label(), Kind::Plain, p.text).clicked() { open_sound_settings(); }
        });
        // manual choice when detection fails (renamed endpoints, other languages)
        let w = ui.available_width() - 80.0;
        let outs = app.audio.all_outputs.clone();
        let ins = app.audio.all_inputs.clone();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Output").color(p.text2));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let kind = app.kind;
                let cur = app.audio.out_override.clone().map(|n| out_label(kind, &n)).unwrap_or("Automatic".into());
                egui::ComboBox::from_id_salt("out_dev").selected_text(RichText::new(cur)).width(w).truncate().show_ui(ui, |ui| {
                    changed |= ui.selectable_value(&mut app.audio.out_override, None, "Automatic").changed();
                    for n in &outs { changed |= ui.selectable_value(&mut app.audio.out_override, Some(n.clone()), out_label(kind, n)).changed(); }
                });
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Input").color(p.text2));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let cur = app.audio.in_override.clone().unwrap_or("Automatic".into());
                egui::ComboBox::from_id_salt("in_dev").selected_text(RichText::new(cur)).width(w).truncate().show_ui(ui, |ui| {
                    changed |= ui.selectable_value(&mut app.audio.in_override, None, "Automatic").changed();
                    for n in &ins { changed |= ui.selectable_value(&mut app.audio.in_override, Some(n.clone()), n).changed(); }
                });
            });
        });
        if changed { app.audio.refresh(); }
        audio_errors(app, ui);
        egui::CollapsingHeader::new(RichText::new("Diagnostics").color(p.text2)).id_salt("audio_diag").show(ui, |ui| {
            if pill(ui, "Copy diagnostics", Kind::Plain, p.text).clicked() {
                let mut t = format!("status: {}\noutputs: {:?}\ninputs: {:?}\n", app.audio.status, app.audio.all_outputs, app.audio.all_inputs);
                for l in &app.audio.log { t += l; t += "\n"; }
                if let Ok(e) = app.audio.stream_error.lock() { t += &format!("error: {}\n", e); }
                ui.ctx().copy_text(t);
            }
            for l in app.audio.log.iter().rev().take(30) { ui.add(egui::Label::new(RichText::new(l).monospace().size(11.0).color(p.text2)).wrap()); }
        });
    });
    section_if(page == 0, ui, "Speaker", |ui| {
        if app.kind.ds4() {
            note(ui, "Unplug any headphones first. The tone is sent to the controller's USB audio with the speaker volume turned up.");
            warn_note(ui, "Experimental: if you hear nothing, the speaker is probably not broken. A PS4 sends sound to this speaker over its own private Bluetooth audio link, and a computer only gives apps the headset jack, so it can't always reach it. We're working on a fix for this in a future update; for now mark Skip, or test the speaker on a PS4.");
        }
        ui.horizontal_wrapped(|ui| {
            let go = |app: &mut App, tone: Tone, dur: f32| {
                app.route = 3;
                if let Some(c) = app.ctrl.as_mut() { c.force_all(); }
                if let Err(e) = app.audio.play(tone, 0b0011, 0.7, dur) { app.audio_msg = e; } else { app.audio_msg.clear(); }
            };
            if pill(ui, "1 kHz tone", Kind::Tinted, p.accent).clicked() { go(app, Tone::Sine(1000.0), 2.0); }
            if pill(ui, "Sweep", Kind::Tinted, p.accent).clicked() { go(app, Tone::Sweep { from: 200.0, to: 8000.0 }, 5.0); }
            if pill(ui, "Chime", Kind::Tinted, p.accent).clicked() { go(app, Tone::Melody, 2.0); }
            if pill(ui, "Noise", Kind::Tinted, p.accent).clicked() { go(app, Tone::Noise, 2.0); }
        });
        let lv = app.audio.output_levels();
        bar(ui, lv[0].max(lv[1]), p.accent, format!("Signal sent {:.0}%", lv[0].max(lv[1]) * 100.0));
        ui.add(egui::Slider::new(&mut app.volumes[1], 0x3d..=0x64).text("Speaker volume"));
        hairline(ui);
        verdict(app, ui, TestId::Speaker);
    });
    section_if(page == 1, ui, if app.kind.xbox() { "Headset output" } else { "Headphone jack (3.5 mm)" }, |ui| {
        if app.kind.xbox() {
            let hs = app.snap.headphones || app.audio.has_output();
            check_line(ui, hs, if hs { "Headset detected" } else { "Plug a headset into the controller to test its audio" });
            note(ui, if app.kind == crate::dualsense::PadKind::XboxOne { "Original 2013 Xbox One pads have no 3.5 mm jack and need the Xbox Stereo Headset Adapter; later ones have the jack built in." } else { "Uses the controller's 3.5 mm jack. Set the headset volume in Windows Sound settings." });
            if app.ctrl.as_ref().map(|c| c.info.bluetooth).unwrap_or(false) { note(ui, "Wireless: this works through the Xbox Wireless Adapter, not over Bluetooth."); }
        } else {
            check_line(ui, app.snap.headphones, if app.snap.headphones { "Headphones detected" } else { "Plug in headphones to test the jack" });
        }
        if app.kind.ds4() {
            match &app.audio.out_info {
                Some(i) => note(ui, &format!("Plays through {}. On a PS4 controller that is the headphone jack, even though {} calls it Speakers.", i.name, os_name())),
                None => warn_note(ui, "The controller's sound output wasn't found. Connect it with a USB cable, then press Rescan on the Devices page."),
            }
        }
        ui.horizontal_wrapped(|ui| {
            let go = |app: &mut App, mask: u32, tone: Tone| {
                app.route = 0;
                if let Some(c) = app.ctrl.as_mut() { c.force_all(); }
                if let Err(e) = app.audio.play(tone, mask, 0.4, 2.0) { app.audio_msg = e; } else { app.audio_msg.clear(); }
            };
            if pill(ui, "Left ear", Kind::Tinted, p.accent).clicked() { go(app, 0b01, Tone::Sine(660.0)); }
            if pill(ui, "Right ear", Kind::Tinted, p.accent).clicked() { go(app, 0b10, Tone::Sine(880.0)); }
            if pill(ui, "Both", Kind::Tinted, p.accent).clicked() { go(app, 0b11, Tone::Melody); }
        });
        if !app.kind.xbox() { ui.add(egui::Slider::new(&mut app.volumes[0], 0..=0x7f).text("Headphone volume")); }
        hairline(ui);
        verdict(app, ui, TestId::HeadphoneJack);
    });
    section_if(page == 2, ui, if !app.kind.dualsense() { "Headset mic" } else { "Microphones" }, |ui| {
        if app.kind.xbox() { note(ui, "Xbox controllers have no built-in microphones: plug a headset with a mic into the controller."); }
        else if !app.kind.ds4() {
            let mut src = if app.mic_source == 2 { 1 } else { 0 };
            if segmented(ui, &mut src, &["Built-in mic array", "Headset jack mic"], ui.available_width()) { app.mic_source = if src == 1 { 2 } else { 1 }; }
        } else { note(ui, "The DualShock 4 has no built-in microphones: plug a headset with a mic into its jack."); }
        if app.mic_source == 2 && !app.snap.headset_mic && !(app.kind.xbox() && app.audio.has_input()) { warn_note(ui, "No headset mic detected in the jack."); }
        let seq = app.mic_source == 1 && app.mic_step < 3;
        if !seq { ui.horizontal(|ui| {
            if app.audio.mic_running() {
                if pill(ui, "Stop listening", Kind::Tinted, p.bad).clicked() { app.audio.stop_mic(); }
            } else if pill(ui, "Start listening", Kind::Prominent, p.accent).clicked() {
                if let Err(e) = app.audio.start_mic() { app.audio_msg = e; } else { app.audio_msg.clear(); }
            }
            if app.audio.recording() {
                ui.label(RichText::new(format!("Recording… {:.1}s", app.audio.recorded_seconds())).color(p.bad));
            } else if pill(ui, "Record 4 s", Kind::Tinted, p.accent).clicked() {
                if let Err(e) = app.audio.start_recording(4.0) { app.audio_msg = e; }
            }
        }); }
        let peaks = app.audio.mic_peaks();
        let listening = !app.mic_db.is_empty();
        if !listening { note(ui, "Not listening. Press Start listening (or Start mic test below)."); }
        // a mic stream that delivers pure digital silence is almost always Windows' privacy switch for desktop apps
        let silent = !app.demo && app.audio.mic_since.map(|t| t.elapsed().as_secs_f32() > 2.5).unwrap_or(false) && peaks.iter().all(|v| *v < 1e-6);
        if silent {
            if cfg!(target_os = "macos") {
                warn_note(ui, "macOS is sending pure silence. Allow Pad Tester under System Settings > Privacy & Security > Microphone, then press Stop and Start listening. Also make sure the controller's mute button LED is off.");
                if pill(ui, "Open microphone privacy settings", Kind::Tinted, p.warn).clicked() { open_link("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"); }
            } else {
                warn_note(ui, "Windows is sending pure silence. Turn on Settings > Privacy & security > Microphone > \"Let desktop apps access your microphone\", then press Stop and Start listening. Also make sure the controller's mute button LED is off.");
                if pill(ui, "Open microphone privacy settings", Kind::Tinted, p.warn).clicked() {
                    let _ = std::process::Command::new("cmd").args(["/C", "start", "", "ms-settings:privacy-microphone"]).spawn();
                }
            }
        }
        // the DualShock 4's headset mic is a single mono channel: one meter, one playback button
        let dbs: Vec<f32> = if !app.kind.dualsense() && app.mic_db.len() > 1 { vec![app.mic_db.iter().cloned().fold(-120.0f32, f32::max)] } else { app.mic_db.clone() };
        let n = dbs.len();
        for (i, db) in dbs.iter().enumerate() {
            let name = match (n, i) { (1, _) => if !app.kind.dualsense() { "Headset mic".to_string() } else { "Mic".to_string() }, (_, 0) => "Mic 1 (left)".into(), (_, 1) => "Mic 2 (right)".into(), _ => format!("Mic {}", i + 1) };
            let focus = app.mic_source == 1 && match app.mic_step { 0 => i == 0, 1 => i == 1, 2 => i < 2, _ => false };
            mic_meter(ui, &name, *db, focus);
        }
        if app.mic_source == 1 { mic_sequence(app, ui); }
        if app.mic_source == 2 && (app.snap.headset_mic || app.kind.xbox()) {
            note(ui, &format!("Headset mic: stay quiet for the first second, then speak. Floor {:.3} · loudest {:.3} · pass needs speech 12 dB over the floor.", if app.hs_floor >= 1.0 { 0.0 } else { app.hs_floor }, app.hs_peak));
        }
        if !seq { ui.horizontal_wrapped(|ui| {
            // always clickable: with nothing recorded yet it says so instead of sitting greyed out
            ui.label(RichText::new("Last recording:").size(12.5).color(p.text2));
            // on the DualSense, play back through the controller's own speaker (channels 1/2 with the audio path set
            // to the speaker). The PC's default output can be the controller itself, whose 4-channel upmix sends
            // stereo to the haptic actuators (it sounded like the motors), so that is never used for a DualSense.
            let play = play_back;
            if pill(ui, if n == 1 || !app.kind.dualsense() { "Play it back" } else { "Both" }, Kind::Plain, p.text).clicked() { play(app, None); }
            if n != 1 && app.kind.dualsense() {
                if pill(ui, "Mic 1 only", Kind::Plain, p.text).clicked() { play(app, Some(0)); }
                if pill(ui, "Mic 2 only", Kind::Plain, p.text).clicked() { play(app, Some(1)); }
            }
        }); }
        note(ui, if app.kind.dualsense() { "Playback comes out of the controller's speaker (listening stops while it plays, so it can't feed back). Unplug headphones first." } else { "Playback uses the PC speakers to avoid feedback." });
        if !app.kind.xbox() { ui.add(egui::Slider::new(&mut app.volumes[2], 0..=0x40).text("Mic gain")); }
        audio_errors(app, ui);
        hairline(ui);
        if app.kind.dualsense() { verdict(app, ui, TestId::Mics); hairline(ui); }
        verdict(app, ui, TestId::HeadsetMic);
    });
}

// ---- calibration

fn cal_run(app: &mut App, f: impl FnOnce(&crate::dualsense::Controller, &mut Vec<String>) -> Result<(), String>) -> bool {
    let Some(c) = app.ctrl.as_ref() else { app.cal.msg = "No controller".into(); app.cal.ok = false; return false };
    match f(c, &mut app.cal.log) {
        Ok(()) => true,
        Err(e) => {
            app.cal.msg = format!("Stopped: {e}");
            app.cal.ok = false;
            app.cal.log.push(format!("error: {e}"));
            if app.cal.permanent && calib::nvs_lock(c, &mut app.cal.log).is_err() {
                app.cal.msg += " · Warning: the controller's storage may still be unlocked. Unplug the controller and hold PS for 10 s to restart it.";
            }
            app.cal.step = CalStep::Idle;
            false
        }
    }
}

fn cal_snapshot_before(app: &mut App) {
    for i in 0..2 {
        let s = &app.sticks[i];
        app.cal.before[i] = (s.circularity_error(), s.center.map(|(x, y, _)| (x * x + y * y).sqrt()));
    }
    app.cal.before_sticks = app.sticks.to_vec();
    app.cal.cmp = [false; 2];
}

fn cal_finish(app: &mut App, kind: &'static str) {
    app.cal.step = CalStep::Idle;
    app.cal.ok = true;
    app.cal.done_kind = kind;
    if app.cal.permanent {
        // written to the controller; storage stays open until Save (or leaving the tab) locks it
        app.cal.unsaved = true;
        app.cal.msg = format!("{kind} calibration done. Press Save in the Storage box to lock it into the controller (it saves automatically when you leave this page).");
    } else {
        app.cal.msg = format!("{kind} calibration done (temporary: it is undone when the controller turns off). Re-test the sticks below to compare.");
    }
    // fresh measurements for the after-values
    app.sticks = [StickTest::default(), StickTest::default()];
    app.tests.set(TestId::LeftStick, Status::Pending);
    app.tests.set(TestId::RightStick, Status::Pending);
}

/// Lock the controller's storage after a permanent calibration, then read the lock state back.
pub fn cal_save(app: &mut App) -> bool {
    let Some(c) = app.ctrl.as_ref() else { return false };
    if !c.is_alive() { return false; }
    let mut log = std::mem::take(&mut app.cal.log);
    // the controller takes a moment to commit the lock: an immediate status read still says "unlocked"
    // (that's why the old Save reported a failure, then "Saved" on unplug). Poll for up to ~2 s, re-sending the lock once.
    let r = (|| {
        calib::nvs_lock(c, &mut log)?;
        let mut st = calib::Nvs::Unlocked;
        for i in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            st = calib::nvs_status(c, &mut log)?;
            if st != calib::Nvs::Unlocked { break; }
            if i == 5 { calib::nvs_lock(c, &mut log)?; }
        }
        Ok::<_, String>(st)
    })();
    app.cal.log = log;
    match r {
        Ok(st @ (calib::Nvs::Locked | calib::Nvs::Unknown(_))) => {
            let sure = matches!(st, calib::Nvs::Locked);
            app.cal.unsaved = false;
            app.cal.nvs = if sure { "Locked (normal)".into() } else { "Saved (lock state unconfirmed)".into() };
            if app.cal.ok { app.cal.msg = format!("{} calibration saved to the controller{}. Re-test the sticks below to compare.", app.cal.done_kind, if sure { "" } else { " (the controller didn't confirm its storage lock; turn it off and on to be sure)" }); }
            true
        }
        Ok(calib::Nvs::Unlocked) => { app.cal.msg = "Save failed: the controller still reports its storage unlocked. Press Save again, or unplug it and hold the home button for 10 s.".into(); false }
        Err(e) => { app.cal.msg = format!("Save failed: {e}"); app.cal.log.push(format!("save error: {e}")); false }
    }
}

/// Called when leaving the Calibrate page, changing controller or closing: never leave a permanent result unlocked.
pub fn cal_autosave(app: &mut App) {
    if app.cal.unsaved && app.cal.step == CalStep::Idle { cal_save(app); }
}

fn tab_calibrate(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    let usb = app.ctrl.as_ref().map(|c| !c.info.bluetooth).unwrap_or(false);
    let edge = app.is_edge();
    let busy = app.cal.step != CalStep::Idle;
    section(ui, "Before you start", |ui| {
        note(ui, "Calibration rewrites the stick centre and range stored inside the controller, the same way the PlayStation factory tools do. Use it when a stick drifts or reads badly off-circle.");
        if app.demo && app.ctrl.is_none() { warn_note(ui, "Not available in demo mode."); }
        else if app.ctrl.is_none() { warn_note(ui, if app.kind.ds4() { "Connect the DualShock 4 with a micro-USB data cable." } else { "Connect a controller with a USB-C data cable." }); }
        else if !usb { warn_note(ui, if app.kind.ds4() { "Calibration needs a USB connection. Plug in a micro-USB data cable." } else { "Calibration needs a USB connection. Plug in a USB-C data cable." }); }
        if app.kind.ds4() {
            note(ui, "DualShock 4: uses the same factory calibration commands as the open-source DualShock Calibration tools. Genuine Sony controllers only; most third-party clones refuse these commands, and the tool stops safely if they do.");
            if app.ctrl.as_ref().map(|c| c.info.name.contains("adapter")).unwrap_or(false) { warn_note(ui, "The Sony wireless adapter can't pass calibration commands through. Plug the controller in with a cable."); }
        }
        if edge { warn_note(ui, "DualSense Edge: the commands are the same, but the Edge stores calibration with each stick module. Re-run it after swapping a module."); }
        note(ui, if app.kind.ds4() { "Close Steam and DS4Windows first, they can interfere." } else { "Close Steam, DS4Windows and DualSenseX first, they can interfere. If the controller refuses a step, update its firmware on a PS5 or with Sony's PC updater and try again." });
    });
    let can = usb && !busy;
    section(ui, "Centre", |ui| {
        note(ui, "Fixes drift: teaches the controller where the sticks rest.");
        match app.cal.step {
            CalStep::Countdown(t0) => {
                let left = 3.0 - t0.elapsed().as_secs_f32();
                ui.label(RichText::new(format!("Hands off… sampling in {:.0}", left.max(0.0).ceil())).font(semibold(14.0)).color(p.accent));
                if pill(ui, "Cancel", Kind::Plain, p.text).clicked() { cal_cancel(app); }
            }
            CalStep::Center { n } if app.cal.four_step => {
                const DIRS: [&str; 4] = ["top-left", "top-right", "bottom-left", "bottom-right"];
                ui.label(RichText::new(format!("Step {} of 4", n + 1)).font(semibold(14.0)).color(p.accent));
                ui.add(egui::Label::new(RichText::new(format!("Push both sticks to the {} corner, let them spring back, keep hands off, then press Sample.", DIRS[n.min(3)]))).wrap());
                ui.horizontal(|ui| {
                    if pill(ui, "Sample", Kind::Prominent, p.accent).clicked() && cal_run(app, calib::center_sample) {
                        app.cal.flash = Some(std::time::Instant::now());
                        if n + 1 >= 4 { if cal_run(app, calib::center_end) { cal_finish(app, "Centre"); } }
                        else { app.cal.step = CalStep::Center { n: n + 1 }; }
                    }
                    if pill(ui, "Cancel", Kind::Plain, p.text).clicked() { cal_cancel(app); }
                });
            }
            _ => {
                let mut four = app.cal.four_step as usize;
                ui.add_enabled_ui(!busy, |ui| { if segmented(ui, &mut four, &["Quick", "Four-step (more accurate)"], ui.available_width()) { app.cal.four_step = four == 1; } });
                ui.add_enabled_ui(can, |ui| {
                    if pill(ui, "Start centre calibration", Kind::Prominent, p.accent).clicked() {
                        cal_snapshot_before(app);
                        app.cal.log.push("--- centre calibration".into());
                        let perm = app.cal.permanent;
                        let ok = (!perm || cal_run(app, calib::nvs_unlock)) && cal_run(app, calib::center_begin);
                        if ok {
                            app.cal.msg.clear();
                            app.cal.step = if app.cal.four_step { CalStep::Center { n: 0 } } else { CalStep::Countdown(std::time::Instant::now()) };
                        }
                    }
                });
                note(ui, "Leave both sticks untouched while it runs.");
            }
        }
    });
    section(ui, "Range", |ui| {
        note(ui, "Fixes a stick that can't reach the edge or reads off-circle: teaches the controller the full travel.");
        if app.cal.step == CalStep::Range {
            ui.label(RichText::new("Rotate both sticks slowly around their full edge, 3 or 4 times each, then press Finish.").font(semibold(13.5)).color(p.accent));
            ui.horizontal(|ui| {
                if pill(ui, "Finish", Kind::Prominent, p.accent).clicked() && cal_run(app, calib::range_end) { cal_finish(app, "Range"); }
                if pill(ui, "Cancel", Kind::Plain, p.text).clicked() { cal_cancel(app); }
            });
        } else {
            ui.add_enabled_ui(can, |ui| {
                if pill(ui, "Start range calibration", Kind::Prominent, p.accent).clicked() {
                    cal_snapshot_before(app);
                    app.cal.log.push("--- range calibration".into());
                    let perm = app.cal.permanent;
                    if (!perm || cal_run(app, calib::nvs_unlock)) && cal_run(app, calib::range_begin) {
                        app.cal.step = CalStep::Range; app.cal.msg.clear();
                        for s in app.sticks.iter_mut() { s.buckets = [0.0; 72]; s.trace.clear(); }
                    }
                }
            });
        }
    });
    section(ui, "Storage", |ui| {
        let mut perm = app.cal.permanent;
        ui.add_enabled_ui(!busy && !app.cal.unsaved, |ui| {
            if toggle_row(ui, "Save permanently to the controller", &mut perm) {
                if perm { app.cal.permanent = true; app.cal.confirm_permanent = false; } else { app.cal.confirm_permanent = true; }
            }
        });
        if app.cal.confirm_permanent && app.cal.permanent {
            egui::Frame::new().fill(p.warn.gamma_multiply(if p.dark { 0.18 } else { 0.1 })).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new("Temporary mode keeps the new calibration only until the controller turns off. Use it to try a result before saving.").color(p.text)).wrap());
                ui.horizontal(|ui| {
                    if pill(ui, "Use temporary", Kind::Prominent, p.warn).clicked() { app.cal.permanent = false; app.cal.confirm_permanent = false; }
                    if pill(ui, "Keep saving on", Kind::Plain, p.text).clicked() { app.cal.confirm_permanent = false; }
                });
            });
        }
        note(ui, if app.cal.permanent { "On (default): the result is written to the controller's memory and kept after it turns off." } else { "Temporary: the result lasts until the controller turns off." });
        ui.horizontal_wrapped(|ui| {
            let can_save = app.cal.unsaved && app.ctrl.is_some() && !busy;
            ui.add_enabled_ui(can_save, |ui| {
                if pill(ui, "Save to controller", Kind::Prominent, p.accent).clicked() { cal_save(app); }
            });
            let (txt, col) = if app.cal.unsaved { ("Not saved yet", p.warn) }
                else if app.cal.ok && app.cal.permanent { ("Saved", p.ok) }
                else if app.cal.ok { ("Temporary result", p.text2) }
                else { ("Nothing to save yet", p.text2) };
            ui.label(RichText::new(txt).font(semibold(13.0)).color(col));
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(can, |ui| {
                if pill(ui, "Check storage lock", Kind::Plain, p.text).clicked() {
                    let mut log = std::mem::take(&mut app.cal.log);
                    app.cal.nvs = match app.ctrl.as_ref().map(|c| calib::nvs_status(c, &mut log)) {
                        Some(Ok(calib::Nvs::Locked)) => "Locked (normal)".into(),
                        Some(Ok(calib::Nvs::Unlocked)) => "Unlocked".into(),
                        Some(Ok(calib::Nvs::Unknown(v))) => format!("Unrecognised answer 0x{v:08X}"),
                        Some(Err(e)) => format!("Error: {e}"),
                        None => "-".into(),
                    };
                    app.cal.log = log;
                }
            });
            if !app.cal.nvs.is_empty() { ui.label(RichText::new(&app.cal.nvs).color(p.text2)); }
        });
    });
    if !app.cal.msg.is_empty() {
        let col = if app.cal.ok { p.ok } else { p.bad };
        section(ui, "Result", |ui| {
            ui.add(egui::Label::new(RichText::new(&app.cal.msg).color(col)).wrap());
            if app.cal.ok {
                ui.add_space(4.0);
                egui::Grid::new("cal_cmp").num_columns(3).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label(""); ui.label(RichText::new("Before").color(p.text2)); ui.label(RichText::new("Now").color(p.text2)); ui.end_row();
                    for i in 0..2 {
                        let n = if i == 0 { "Left" } else { "Right" };
                        let s = &app.sticks[i];
                        let f = |v: Option<f32>, suffix: &str, d: usize| v.map(|x| format!("{x:.d$}{suffix}")).unwrap_or("-".into());
                        ui.label(format!("{n} circularity")); ui.label(f(app.cal.before[i].0, "%", 1)); ui.label(f(s.circularity_error(), "%", 1)); ui.end_row();
                        ui.label(format!("{n} drift")); ui.label(f(app.cal.before[i].1, "", 3)); ui.label(f(s.center.map(|(x, y, _)| (x * x + y * y).sqrt()), "", 3)); ui.end_row();
                    }
                });
                // suggested in-game deadzone from the measured rest position and noise
                let dz: Vec<String> = (0..2).map(|i| match app.sticks[i].center {
                    Some((x, y, n)) => format!("{:.0}%", (((x * x + y * y).sqrt() + 3.0 * n) * 100.0 + 2.0).ceil()),
                    None => "-".into(),
                }).collect();
                kv(ui, "Suggested in-game deadzone", format!("L {} · R {}", dz[0], dz[1]));
                ui.horizontal(|ui| {
                    if pill(ui, "Check circularity", Kind::Tinted, p.accent).clicked() { app.tab = Tab::Sticks; app.stick_view = 1; }
                    if pill(ui, "Check drift (10×)", Kind::Tinted, p.accent).clicked() { app.tab = Tab::Sticks; app.stick_view = 2; }
                });
            }
        });
    }
    section(ui, "", |ui| {
        egui::CollapsingHeader::new(RichText::new("Command log").color(p.text2)).id_salt("cal_log").show(ui, |ui| {
            if app.cal.log.is_empty() { note(ui, "Nothing sent yet."); }
            for l in app.cal.log.iter().rev().take(40) { ui.label(RichText::new(l).monospace().size(11.5).color(p.text2)); }
        });
    });
}

/// Runs the timed part of quick centre calibration (called every frame).
fn cal_tick(app: &mut App) {
    if let CalStep::Countdown(t0) = app.cal.step {
        if t0.elapsed().as_secs_f32() >= 3.0 {
            app.cal.flash = Some(std::time::Instant::now());
            if cal_run(app, calib::center_sample) && cal_run(app, calib::center_end) { cal_finish(app, "Centre"); }
        }
    }
}

fn page_calibrate(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    cal_tick(app);
    ui.label(RichText::new("Calibrate").font(bold(28.0)).color(p.text));
    ui.label(RichText::new(tab_subtitle(Tab::Calibrate)).color(p.text2));
    ui.add_space(10.0);
    let w = ui.available_width();
    let left_w = (w * 0.42).clamp(380.0, 520.0);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(left_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(left_w);
            tab_calibrate(app, ui);
        });
        ui.add_space(14.0);
        let rw = ui.available_width();
        ui.allocate_ui_with_layout(Vec2::new(rw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(rw);
            section(ui, "Live view", |ui| cal_visual(app, ui));
        });
    });
}

/// Big animated guide: what to do with the sticks right now, plus live circularity during range calibration.
fn cal_visual(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    let step = app.cal.step;
    let t = ui.input(|i| i.time) as f32;
    ui.ctx().request_repaint();
    let (title, sub): (String, String) = match step {
        CalStep::Idle => ("Sticks right now".into(), "Circularity and position. Start a calibration on the left.".into()),
        CalStep::Countdown(t0) => (format!("Hands off · {:.0}", (3.0 - t0.elapsed().as_secs_f32()).max(0.0).ceil()), "Let both sticks rest in the middle".into()),
        CalStep::Center { n } => {
            const D: [&str; 4] = ["top-left", "top-right", "bottom-left", "bottom-right"];
            (format!("Step {} of 4 · push to the {} corner", n + 1, D[n.min(3)]), "Push both sticks fully into the corner, let them snap back, then press Sample".into())
        }
        CalStep::Range => ("Rotate both sticks around the edge".into(), "Slow full circles, 3 or 4 each way. Wedges fill in as you go; aim for 100% coverage".into()),
    };
    ui.label(RichText::new(title).font(semibold(20.0)).color(p.text));
    ui.label(RichText::new(sub).color(p.text2));
    ui.add_space(8.0);
    // before/after compare: Left or Right turns both boxes into that stick's before and after
    let can_cmp = step == CalStep::Idle && app.cal.ok && app.cal.before_sticks.len() == 2;
    if !can_cmp { app.cal.cmp = [false; 2]; }
    if can_cmp {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Before / after:").color(p.text2));
            for (k, n) in [(0usize, "Left stick"), (1, "Right stick")] {
                if choice(ui, n, p.accent, app.cal.cmp[k]).clicked() { let on = !app.cal.cmp[k]; app.cal.cmp = [false; 2]; app.cal.cmp[k] = on; }
            }
        });
        let showing = app.cal.cmp.iter().position(|&b| b);
        ui.label(RichText::new(match showing {
            Some(0) => "Showing the left stick: before calibration (left box) and after (right box). Turn both off to see live.",
            Some(_) => "Showing the right stick: before calibration (left box) and after (right box). Turn both off to see live.",
            None => "Live view. Press Left stick or Right stick to compare before and after; turn both off to see live.",
        }).size(12.5).color(if showing.is_some() { p.accent } else { p.text2 }));
        ui.add_space(6.0);
    }
    let cmp = app.cal.cmp.iter().position(|&b| b);
    let size = ((ui.available_width() - 16.0) / 2.0).min(360.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        for i in 0..2 {
            if let Some(k) = cmp {
                // box 0 = before, box 1 = after (live readings of the same stick)
                let side = if k == 0 { "LEFT" } else { "RIGHT" };
                let st = if i == 0 { &app.cal.before_sticks[k] } else { &app.sticks[k] };
                let (cur, raw) = if i == 0 { ((0.0, 0.0), (128u8, 128u8)) } else { (app.snap.stick(k == 0), if k == 0 { (app.snap.lx, app.snap.ly) } else { (app.snap.rx, app.snap.ry) }) };
                let circ = st.circularity_error().map(|c| format!("{c:.1}%")).unwrap_or("-".into());
                let drift = st.center.map(|(x, y, _)| format!("{:.3}", (x * x + y * y).sqrt())).unwrap_or("-".into());
                let title = format!("{side} · {} · circ {circ} · drift {drift}", if i == 0 { "BEFORE" } else { "AFTER" });
                let (r, _) = ui.allocate_exact_size(Vec2::new(size, size + 22.0), egui::Sense::hover());
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
                stick_canvas(&mut child, st, cur, raw, false, 1, size, &title);
                continue;
            }
            let cur = app.snap.stick(i == 0);
            let raw = if i == 0 { (app.snap.lx, app.snap.ly) } else { (app.snap.rx, app.snap.ry) };
            let view = match step { CalStep::Range | CalStep::Idle => 1, _ => 0 };
            let (r, _) = ui.allocate_exact_size(Vec2::new(size, size + 22.0), egui::Sense::hover());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
            stick_canvas(&mut child, &app.sticks[i], cur, raw, false, view, size, if i == 0 { "LEFT STICK" } else { "RIGHT STICK" });
            let painter = ui.painter_at(r);
            let c = Pos2::new(r.center().x, r.top() + 20.0 + size / 2.0);
            let rad = size * 0.4;
            match step {
                CalStep::Center { n } => {
                    // ghost stick: out to the corner, hold, snap back, rest
                    let corner = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(-1.0, 1.0), Vec2::new(1.0, 1.0)][n.min(3)].normalized();
                    let ph = (t % 2.2) / 2.2;
                    let k = if ph < 0.3 { ph / 0.3 } else if ph < 0.5 { 1.0 } else if ph < 0.58 { 1.0 - (ph - 0.5) / 0.08 } else { 0.0 };
                    let k = k * k * (3.0 - 2.0 * k);
                    painter.circle_stroke(c, rad * 1.02, Stroke::new(1.5, p.accent.gamma_multiply(0.5)));
                    let tip = c + corner * rad * 0.98;
                    painter.arrow(c + corner * rad * 0.25, corner * rad * 0.62, Stroke::new(3.0, p.accent.gamma_multiply(0.55)));
                    painter.circle_filled(c + corner * rad * k, 16.0, p.accent.gamma_multiply(0.35));
                    painter.circle_stroke(c + corner * rad * k, 16.0, Stroke::new(2.0, p.accent));
                    painter.circle_stroke(tip, 6.0, Stroke::new(1.5, p.accent));
                    if ph >= 0.58 { painter.text(c + Vec2::new(0.0, rad * 0.55), Align2::CENTER_CENTER, "let go", semibold(13.0), p.accent); }
                }
                CalStep::Countdown(t0) => {
                    let frac = (t0.elapsed().as_secs_f32() / 3.0).clamp(0.0, 1.0);
                    ring(&painter, c, rad * 0.75, 6.0, &[(frac, p.accent)]);
                    let pulse = 0.5 + 0.5 * (t * 5.0).sin();
                    painter.circle_stroke(c, rad * (0.2 + 0.05 * pulse), Stroke::new(2.0, p.ok));
                }
                CalStep::Range => {
                    // coverage ring around the circularity view
                    let cov = app.sticks[i].coverage();
                    ring(&painter, c, rad * 1.12, 5.0, &[(cov, if cov >= 0.95 { p.ok } else { p.warn })]);
                    painter.text(Pos2::new(r.right() - 10.0, r.top() + 32.0), Align2::RIGHT_TOP, format!("coverage {:.0}%", cov * 100.0), semibold(12.5), if cov >= 0.95 { p.ok } else { p.warn });
                }
                CalStep::Idle => {}
            }
            if let Some(f) = app.cal.flash {
                let a = 1.0 - f.elapsed().as_secs_f32() / 1.2;
                if a > 0.0 {
                    painter.circle_stroke(c, rad * (1.0 + 0.3 * (1.0 - a)), Stroke::new(4.0, p.ok.gamma_multiply(a)));
                    painter.text(c - Vec2::new(0.0, rad * 0.6), Align2::CENTER_CENTER, "Sampled", semibold(16.0), p.ok.gamma_multiply(a));
                }
            }
        }
    });
    if step == CalStep::Idle && !app.cal.msg.is_empty() && app.cal.ok {
        note(ui, "Compare: press Left stick or Right stick above the boxes to see that stick before and after calibration. The Result card on the left lists the numbers.");
    }
}

fn cal_cancel(app: &mut App) {
    if app.cal.permanent {
        if let Some(c) = app.ctrl.as_ref() { if calib::nvs_lock(c, &mut app.cal.log).is_err() { app.cal.log.push("warning: storage lock failed".into()); } }
    }
    app.cal.step = CalStep::Idle;
    app.cal.ok = false;
    app.cal.msg = "Cancelled. The controller may hold a half-finished calibration until it is turned off; turn it off and on again to discard it.".into();
}

fn tab_report(app: &mut App, ui: &mut egui::Ui) { report_page(app, ui, false); }

/// One-screen report: verdict and measurements on the left, all 19 results on the right.
fn report_page(app: &mut App, ui: &mut egui::Ui, guided: bool) {
    let p = pal();
    let (pa, f, n) = app.tests.counts();
    let sk = app.tests.skipped();
    let pend = n - pa - f - sk;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(if guided { "Test report" } else { "Report" }).font(bold(28.0)).color(p.text));
            ui.label(RichText::new(now_local()).color(p.text2));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if guided && pill(ui, "Done", Kind::Plain, p.text).clicked() { app.wizard = None; app.tab = Tab::Overview; }
            if pill(ui, if guided { "Run again" } else { "Run guided test" }, Kind::Tinted, p.accent).clicked() { start_wizard(app); }
            if pill(ui, "Save report", Kind::Prominent, p.accent).clicked() {
                match save_report(app) { Ok(Some(p)) => app.report_msg = format!("Saved to {p}"), Ok(None) => {}, Err(e) => app.report_msg = format!("Could not save: {e}") }
            }
        });
    });
    if !app.report_msg.is_empty() {
        let msg = app.report_msg.clone();
        ui.horizontal(|ui| {
            note(ui, &msg);
            if let Some(path) = msg.strip_prefix("Saved to ") {
                if ui.add(egui::Label::new(RichText::new("Open").size(12.5).color(p.accent)).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { open_link(path); }
            }
        });
    }
    ui.add_space(8.0);
    let w = ui.available_width();
    let left_w = (w * 0.4).clamp(320.0, 460.0);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(left_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(left_w);
            section(ui, "", |ui| {
                let (txt, col) = if f > 0 { ("Needs attention", p.bad) } else if pa == n { ("Everything passed", p.ok) } else if pend == 0 { ("Passed with skips", p.warn) } else { ("Incomplete", p.warn) };
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(70.0), egui::Sense::hover());
                    ring(ui.painter(), r.center(), 29.0, 7.0, &[(pa as f32 / n as f32, p.ok), (f as f32 / n as f32, p.bad), (sk as f32 / n as f32, p.text3)]);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{}%", pa * 100 / n), semibold(15.0), p.text);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(txt).font(semibold(20.0)).color(col));
                        ui.label(RichText::new(format!("{pa} passed · {f} failed · {sk} skipped{}", if pend > 0 { format!(" · {pend} not run") } else { String::new() })).color(p.text2));
                    });
                });
            });
            section(ui, "Measurements", |ui| {
                for (i, nm) in ["Left stick", "Right stick"].iter().enumerate() {
                    let s = &app.sticks[i];
                    kv(ui, nm, format!("circ. {} · drift {}", s.circularity_error().map(|e| format!("{e:.1}%")).unwrap_or("-".into()),
                        s.center.map(|c| format!("{:.3}", (c.0 * c.0 + c.1 * c.1).sqrt())).unwrap_or("-".into())));
                    hairline(ui);
                }
                if app.kind.xbox() {
                    kv(ui, "Triggers", format!("LT max {} · RT max {}", app.trig_max[0], app.trig_max[1])); hairline(ui);
                } else {
                    kv(ui, "Triggers", format!("L2 max {} · R2 max {}", app.trig_max[0], app.trig_max[1])); hairline(ui);
                    kv(ui, "Touchpad coverage", format!("{:.0}%", app.touch.coverage() * 100.0)); hairline(ui);
                    kv(ui, "Gyro / accel", format!("{} of 6 axes · {} of 6 sides", app.gyro_dir.iter().flatten().filter(|&&b| b).count(), app.accel_face.iter().filter(|&&b| b).count())); hairline(ui);
                }
                kv(ui, "Battery", format!("{}% · {}", app.snap.battery_level, app.snap.battery_status));
                if !app.cal.msg.is_empty() && app.cal.ok { hairline(ui); kv(ui, "Calibration", format!("{} ({})", app.cal.done_kind, if app.cal.unsaved { "not saved yet" } else if app.cal.permanent { "saved" } else { "temporary" })); }
            });
        });
        ui.add_space(14.0);
        let rw = ui.available_width();
        ui.allocate_ui_with_layout(Vec2::new(rw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(rw);
            section(ui, "Results", |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (k, (id, st)) in app.tests.status.clone().into_iter().enumerate() {
                    if k > 0 { hairline(ui); }
                    ui.horizontal(|ui| {
                        ui.set_height(24.0);
                        status_mark(ui, st);
                        if ui.add(egui::Label::new(RichText::new(id.label(app.kind)).color(p.text)).sense(egui::Sense::click()).truncate()).clicked() {
                            app.wizard = None; app.tab = tab_for(id);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| status_chip(ui, st));
                    });
                }
            });
        });
    });
}

fn tab_raw(app: &mut App, ui: &mut egui::Ui) {
    section(ui, "Input report", |ui| {
        let s = &app.snap;
        kv(ui, "Report ID", s.raw.first().map(|v| format!("0x{v:02X}")).unwrap_or("-".into())); hairline(ui);
        kv(ui, "Bluetooth CRC errors", s.crc_errors.to_string()); hairline(ui);
        kv(ui, "Length", format!("{} bytes", s.raw.len())); hairline(ui);
        kv(ui, "Reports received", format!("{}", s.report_count)); hairline(ui);
        kv(ui, "Rate", format!("{} Hz", s.report_rate)); hairline(ui);
        kv(ui, "Sequence", format!("{}", s.seq)); hairline(ui);
        kv(ui, "Sensor timestamp", format!("{}", s.sensor_ts));
        ui.add_space(4.0);
        for (row, chunk) in s.raw.chunks(16).enumerate() {
            let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02X}")).collect();
            ui.label(RichText::new(format!("{:02X}: {}", row * 16, hex.join(" "))).monospace().size(11.5));
        }
    });
    section(ui, "Output state", |ui| {
        let o = &app.last_out;
        kv(ui, "Motors L/R", format!("{} / {}", o.motor_left, o.motor_right)); hairline(ui);
        kv(ui, "Lightbar", format!("{:?}", o.lightbar)); hairline(ui);
        kv(ui, "Player LEDs", format!("{:05b}", o.player_leds)); hairline(ui);
        kv(ui, "Mute LED", format!("{}", o.mute_led)); hairline(ui);
        kv(ui, "Trigger L", format!("{:02X?}", o.trig_l.bytes())); hairline(ui);
        kv(ui, "Trigger R", format!("{:02X?}", o.trig_r.bytes())); hairline(ui);
        kv(ui, "Audio path / mic", format!("{} / {}", o.output_path, o.mic_select));
    });
}

// ---------------- report ----------------
/// The report in every format Pad Tester can save.
struct ReportOut { json: String, html: String, title: String, sub: String, summary: String, verdicts: Vec<(String, Status)>, measures: Vec<(String, String)> }

fn build_report(app: &App) -> ReportOut {
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let info = app.ctrl.as_ref().map(|c| c.info.clone()).unwrap_or_default();
    let tests: Vec<serde_json::Value> = app.tests.status.iter().map(|(id, st)| serde_json::json!({"test": id.label(app.kind), "status": format!("{st:?}")})).collect();
    let json = serde_json::json!({
        "tool": "Pad Tester for PC", "timestamp_unix": ts,
        "controller": { "model": info.name, "bluetooth": info.bluetooth, "mac": info.mac, "firmware": info.firmware, "hardware": info.hardware, "build_date": info.build_date, "serial": info.serial },
        "battery": app.snap.battery_level, "report_rate_hz": app.snap.report_rate,
        "sticks": { "left_circularity_err_pct": app.sticks[0].circularity_error(), "right_circularity_err_pct": app.sticks[1].circularity_error(),
                    "left_avg_err_pct": avg_error(&app.sticks[0]), "right_avg_err_pct": avg_error(&app.sticks[1]),
                    "left_center": app.sticks[0].center.map(|c| [c.0, c.1, c.2]), "right_center": app.sticks[1].center.map(|c| [c.0, c.1, c.2]) },
        "calibration": { "last": app.cal.done_kind, "permanent": app.cal.permanent, "saved": app.cal.permanent && app.cal.ok && !app.cal.unsaved, "message": app.cal.msg },
        "triggers": { "l2_min": app.trig_min[0], "l2_max": app.trig_max[0], "r2_min": app.trig_min[1], "r2_max": app.trig_max[1] },
        "touchpad_coverage": app.touch.coverage(),
        "update_version": info.update_version.map(|v| format!("0x{v:04X}")),
        "local_time": now_local(),
        "sticks_detail": ([0usize, 1].iter().map(|&i| { let s = &app.sticks[i]; serde_json::json!({
            "coverage": s.coverage(), "weakest_sector": s.weakest(), "raw_min": [s.raw_min.0, s.raw_min.1], "raw_max": [s.raw_max.0, s.raw_max.1] }) }).collect::<Vec<_>>()),
        "motion": { "gyro_peak_dps": app.gyro_peak, "gyro_both_directions": app.gyro_dir, "accel_faces": app.accel_face, "gyro_bias": app.snap.orientation.bias },
        "audio": { "output_channels": app.audio.out_info.as_ref().map(|i| i.channels), "mic_peaks_seen": app.mic_seen, "mic_separation": app.mic_solo },
        "touchpad": { "two_finger": app.touch.two_finger, "click": app.touch.click },
        "tests": tests,
    });
    let verdicts: Vec<(String, Status)> = app.tests.status.iter().map(|(id, st)| (id.label(app.kind).to_string(), *st)).collect();
    let mut rows = String::new();
    for (id, st) in &app.tests.status {
        let (c, t) = match st { Status::Pass => ("#28b44b", "PASS"), Status::Fail => ("#ff3b30", "FAIL"), Status::Skipped => ("#8e8e93", "SKIP"), Status::Pending => ("#f08c00", "PENDING") };
        rows += &format!("<tr><td>{}</td><td><span class=chip style='color:{c};background:{c}22'>{t}</span></td></tr>", id.label(app.kind));
    }
    let f = |v: Option<f32>| v.map(|x| format!("{x:.1}%")).unwrap_or("-".into());
    let ctr = |c: Option<(f32, f32, f32)>| c.map(|c| format!("offset {:.3}, noise {:.3}", (c.0 * c.0 + c.1 * c.1).sqrt(), c.2)).unwrap_or("not measured".into());
    let mut det = String::new();
    let mut measures: Vec<(String, String)> = Vec::new();
    let mut row = |k: &str, v: String| { det += &format!("<tr><td>{k}</td><td>{v}</td></tr>"); measures.push((k.to_string(), v)); };
    row("Report rate", format!("{} Hz", app.snap.report_rate));
    row("Battery", format!("{}% ({})", app.snap.battery_level, app.snap.battery_status));
    row("Hardware / update version", format!("{} / {}", info.hardware.clone().unwrap_or("-".into()), info.update_version.map(|v| format!("0x{v:04X}")).unwrap_or("-".into())));
    for (i, n) in ["Left stick", "Right stick"].iter().enumerate() {
        let s = &app.sticks[i];
        row(n, format!("circularity error {} (avg {}) · coverage {:.0}% · weakest sector {:.2} · centre {} · range x {:.2}..{:.2}, y {:.2}..{:.2}",
            f(s.circularity_error()), f(avg_error(s)), s.coverage() * 100.0, s.weakest(), ctr(s.center), s.raw_min.0, s.raw_max.0, s.raw_min.1, s.raw_max.1));
    }
    if !app.cal.msg.is_empty() { row("Calibration", app.cal.msg.clone()); }
    let tn = if app.kind.xbox() { ["LT", "RT"] } else if app.kind.switch() { ["ZL", "ZR"] } else { ["L2", "R2"] };
    row("Triggers", format!("{} {}..{} · {} {}..{}", tn[0], if app.trig_min[0] == 255 { 0 } else { app.trig_min[0] }, app.trig_max[0], tn[1], if app.trig_min[1] == 255 { 0 } else { app.trig_min[1] }, app.trig_max[1]));
    if !app.kind.xbox() {
    row("Touchpad", format!("coverage {:.0}% · two fingers {} · click {}", app.touch.coverage() * 100.0, app.touch.two_finger, app.touch.click));
    row("Gyro", format!("peaks {:.0} / {:.0} / {:.0} deg/s · bias {:+.2} {:+.2} {:+.2}", app.gyro_peak[0], app.gyro_peak[1], app.gyro_peak[2], app.snap.orientation.bias[0], app.snap.orientation.bias[1], app.snap.orientation.bias[2]));
    row("Accelerometer faces", format!("{} of 6", app.accel_face.iter().filter(|&&x| x).count()));
    }
    row("Audio", format!("output channels {} · mic separation L {} R {}", app.audio.out_info.as_ref().map(|i| i.channels.to_string()).unwrap_or("-".into()), app.mic_solo[0], app.mic_solo[1]));
    let (pa, fl, n) = app.tests.counts();
    let html = format!("<!doctype html><meta charset=utf-8><title>Pad Tester report</title><style>body{{font-family:-apple-system,'Segoe UI',Inter,Arial;margin:0;background:#f2f2f7;color:#111}}main{{max-width:860px;margin:40px auto;padding:0 20px}}h1{{font-size:32px;margin:0}}.sub{{color:#6e6e73;margin:6px 0 24px}}.card{{background:#fff;border-radius:16px;padding:6px 18px;margin:0 0 18px;box-shadow:0 1px 3px #0001}}table{{width:100%;border-collapse:collapse}}td{{padding:10px 4px;border-bottom:1px solid #e5e5ea}}tr:last-child td{{border:0}}h2{{font-size:13px;text-transform:uppercase;color:#6e6e73;margin:24px 8px 8px}}.chip{{border-radius:10px;padding:2px 10px;font-weight:600;font-size:12px}}.big{{font-size:22px;font-weight:700}}</style>\
        <main><h1>Pad Tester report</h1><p class=sub>{} · {} · {} · MAC {} · firmware {} · battery {}%</p><div class=card><p class=big>{pa} of {n} passed · {fl} failed · {} skipped</p></div><h2>Verdicts</h2><div class=card><table>{rows}</table></div><h2>Measurements</h2><div class=card><table>{det}</table></div></main>",
        now_local(), info.name, if info.bluetooth { if info.kind.xbox() { "Wireless" } else { "Bluetooth" } } else { "USB" }, info.mac.clone().unwrap_or("-".into()), info.firmware.clone().unwrap_or("-".into()), app.snap.battery_level, app.tests.skipped());
    let sub = format!("{} · {} · {} · MAC {} · firmware {} · battery {}%",
        now_local(), info.name, if info.bluetooth { if info.kind.xbox() { "Wireless" } else { "Bluetooth" } } else { "USB" }, info.mac.clone().unwrap_or("-".into()), info.firmware.clone().unwrap_or("-".into()), app.snap.battery_level);
    let summary = format!("{pa} of {n} passed · {fl} failed · {} skipped", app.tests.skipped());
    ReportOut { json: serde_json::to_string_pretty(&json).unwrap(), html, title: "Pad Tester report".into(), sub, summary, verdicts, measures }
}

impl ReportOut {
    fn text(&self) -> String {
        let mut t = format!("{}\n{}\n\n{}\n\nVERDICTS\n", self.title, self.sub, self.summary);
        for (k, st) in &self.verdicts { t += &format!("  {:<34} {}\n", k, status_word(*st)); }
        t += "\nMEASUREMENTS\n";
        for (k, v) in &self.measures { t += &format!("  {k}: {v}\n"); }
        t
    }
    /// A small self-contained PDF (A4, built-in Helvetica fonts), no extra libraries.
    fn pdf(&self) -> Vec<u8> {
        let mut pdf = Pdf::new();
        pdf.text(&self.title, 22.0, true, (0.07, 0.07, 0.08));
        pdf.gap(4.0);
        pdf.wrap(&self.sub, 10.0, false, (0.43, 0.43, 0.45));
        pdf.gap(10.0);
        pdf.text(&self.summary, 14.0, true, (0.07, 0.07, 0.08));
        pdf.gap(14.0);
        pdf.text("VERDICTS", 9.5, true, (0.43, 0.43, 0.45));
        pdf.gap(3.0);
        for (k, st) in &self.verdicts {
            let c = match st { Status::Pass => (0.16, 0.71, 0.29), Status::Fail => (1.0, 0.23, 0.19), Status::Skipped => (0.56, 0.56, 0.58), Status::Pending => (0.94, 0.55, 0.0) };
            pdf.pair(k, status_word(*st), 10.5, c);
        }
        pdf.gap(14.0);
        pdf.text("MEASUREMENTS", 9.5, true, (0.43, 0.43, 0.45));
        pdf.gap(3.0);
        for (k, v) in &self.measures {
            pdf.text(k, 10.5, true, (0.07, 0.07, 0.08));
            pdf.wrap(v, 9.5, false, (0.25, 0.25, 0.27));
            pdf.gap(5.0);
        }
        pdf.finish()
    }
}

fn status_word(st: Status) -> &'static str { match st { Status::Pass => "PASS", Status::Fail => "FAIL", Status::Skipped => "SKIP", Status::Pending => "PENDING" } }

/// Minimal PDF writer: text only, Helvetica / Helvetica-Bold, WinAnsi, A4 pages.
struct Pdf { pages: Vec<String>, cur: String, y: f32 }
impl Pdf {
    const W: f32 = 595.0; const H: f32 = 842.0; const M: f32 = 50.0;
    fn new() -> Self { Pdf { pages: vec![], cur: String::new(), y: Self::H - Self::M } }
    fn enc(s: &str) -> String {
        let mut o = String::new();
        for ch in s.chars() {
            let b: u32 = match ch { '\u{2013}' | '\u{2014}' => 0x96, '\u{2018}' | '\u{2019}' => 0x27, '\u{201C}' | '\u{201D}' => 0x22, c if (c as u32) < 256 => c as u32, _ => '?' as u32 };
            match b { 0x28 | 0x29 | 0x5C => { o.push('\\'); o.push(char::from_u32(b).unwrap()); } 0x20..=0x7E => o.push(char::from_u32(b).unwrap()), _ => o += &format!("\\{:03o}", b) }
        }
        o
    }
    /// approximate Helvetica advance (em) for wrapping
    fn width(s: &str, size: f32, bold: bool) -> f32 {
        s.chars().map(|c| match c { 'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' => 0.26, ' ' | 'f' | 't' | 'r' | '(' | ')' | '-' => 0.33, 'm' | 'w' | 'M' | 'W' => 0.85, c if c.is_ascii_uppercase() || c.is_ascii_digit() => 0.64, _ => 0.53 }).sum::<f32>() * size * if bold { 1.06 } else { 1.0 }
    }
    fn need(&mut self, h: f32) { if self.y - h < Self::M { self.page(); } }
    fn gap(&mut self, h: f32) { self.y -= h; }
    fn page(&mut self) { self.pages.push(std::mem::take(&mut self.cur)); self.y = Self::H - Self::M; }
    fn put(&mut self, x: f32, s: &str, size: f32, bold: bool, c: (f32, f32, f32)) {
        self.cur += &format!("BT /{} {size} Tf {:.3} {:.3} {:.3} rg {x:.1} {:.1} Td ({}) Tj ET\n", if bold { "F2" } else { "F1" }, c.0, c.1, c.2, self.y, Self::enc(s));
    }
    fn text(&mut self, s: &str, size: f32, bold: bool, c: (f32, f32, f32)) { self.need(size * 1.3); self.y -= size; self.put(Self::M, s, size, bold, c); self.y -= size * 0.3; }
    fn wrap(&mut self, s: &str, size: f32, bold: bool, c: (f32, f32, f32)) {
        let maxw = Self::W - 2.0 * Self::M;
        let mut line = String::new();
        for word in s.split(' ') {
            let t = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if Self::width(&t, size, bold) > maxw && !line.is_empty() { self.text(&line, size, bold, c); line = word.to_string(); } else { line = t; }
        }
        if !line.is_empty() { self.text(&line, size, bold, c); }
    }
    fn pair(&mut self, k: &str, v: &str, size: f32, c: (f32, f32, f32)) {
        self.need(size * 1.7); self.y -= size * 1.2;
        self.put(Self::M, k, size, false, (0.07, 0.07, 0.08));
        self.put(Self::W - Self::M - 70.0, v, size, true, c);
        self.cur += &format!("0.9 0.9 0.92 RG 0.5 w {} {:.1} m {} {:.1} l S\n", Self::M, self.y - 5.0, Self::W - Self::M, self.y - 5.0);
        self.y -= size * 0.5;
    }
    fn finish(mut self) -> Vec<u8> {
        if !self.cur.is_empty() || self.pages.is_empty() { self.page(); }
        let n = self.pages.len();
        // objects: 1 catalog, 2 pages, 3 F1, 4 F2, then per page: page obj, content obj
        let mut objs: Vec<String> = vec![];
        objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 5 + 2 * i)).collect();
        objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")));
        objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into());
        objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into());
        for (i, c) in self.pages.iter().enumerate() {
            let footer = format!("BT /F1 8 Tf 0.56 0.56 0.58 rg {} 30 Td (Pad Tester  \\267  page {} of {n}) Tj ET\n", Self::M, i + 1);
            let body = format!("{c}{footer}");
            objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>", Self::W, Self::H, 6 + 2 * i));
            objs.push(format!("<< /Length {} >>\nstream\n{body}endstream", body.len()));
        }
        let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offs = vec![];
        for (i, o) in objs.iter().enumerate() { offs.push(out.len()); out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes()); }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offs { out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes()); }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }
}

/// "Save report": a Save As dialog (PDF by default; HTML, text or JSON also offered). Returns the saved path,
/// or Ok(None) if the user cancelled.
fn save_report(app: &App) -> Result<Option<String>, String> {
    let r = build_report(app);
    let name = format!("Pad Tester report {} {}", app.ctrl.as_ref().map(|c| c.info.name.clone()).unwrap_or_else(|| app.kind.name().to_string()), now_local().get(..10).unwrap_or(""))
        .replace(['/', '\\', ':', '|', '*', '?', '"', '<', '>'], "-");
    #[cfg(any(windows, target_os = "macos"))]
    let path = {
        let start = dirs_documents();
        let mut d = rfd::FileDialog::new().set_title("Save report").set_file_name(format!("{name}.pdf"))
            .add_filter("PDF document", &["pdf"]).add_filter("Web page (HTML)", &["html"]).add_filter("Text file", &["txt"]).add_filter("Data (JSON)", &["json"]);
        if let Some(s) = start { d = d.set_directory(s); }
        match d.save_file() { Some(p) => p, None => return Ok(None) }
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let path = {
        let dir = std::env::current_exe().map_err(|e| e.to_string())?.parent().ok_or("no dir")?.join("PadTester Reports");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        dir.join(format!("{name}.pdf"))
    };
    let mut path = path;
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    let bytes = match ext.as_str() {
        "html" | "htm" => r.html.into_bytes(),
        "txt" => r.text().into_bytes(),
        "json" => r.json.into_bytes(),
        "pdf" => r.pdf(),
        _ => { path.set_extension("pdf"); r.pdf() }
    };
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

#[cfg(any(windows, target_os = "macos"))]
fn dirs_documents() -> Option<std::path::PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let d = std::path::PathBuf::from(home).join("Documents");
    d.is_dir().then_some(d)
}

/// Human-readable UTC timestamp (no timezone database needed)
fn now_local() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, rem) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153; let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC", rem / 3600, rem % 3600 / 60, rem % 60)
}

// ---------------- PNG + icon ----------------
pub fn save_png(path: &str, img: &egui::ColorImage) -> std::io::Result<()> {
    let (w, h) = (img.size()[0] as u32, img.size()[1] as u32);
    let mut raw = Vec::with_capacity((w * 4 + 1) as usize * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        for x in 0..w as usize { let c = img.pixels()[y * w as usize + x]; raw.extend_from_slice(&[c.r(), c.g(), c.b(), 255]); }
    }
    let mut z = vec![0x78, 0x01];
    for (i, chunk) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        let len = chunk.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(chunk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw { a = (a + x as u32) % 65521; b = (b + a) % 65521; }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &d in data { c ^= d as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }; } }
        !c
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |t: &[u8], d: &[u8]| {
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut td = t.to_vec(); td.extend_from_slice(d);
        out.extend_from_slice(&td);
        out.extend_from_slice(&crc(&td).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes()); ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    std::fs::write(path, out)
}

pub fn app_icon() -> egui::IconData {
    // the HTT mark on the blue rounded square (same art as the exe's embedded icon, assets/icon/)
    egui::IconData { rgba: include_bytes!("../assets/icon/icon128.rgba").to_vec(), width: 128, height: 128 }
}


// ---------------------------------------------------------------- start screens

/// Loading screen: the HTT mark with a spinning ring around it, then the controller picker.
/// The HTT logo split into its parts (file, and the part's box in the 481x579 source image).
const LOGO_PARTS: [(&str, [f32; 4]); 6] = [
    ("ring", [37.0, 38.0, 433.0, 433.0]),
    ("flower", [88.0, 85.0, 385.0, 372.0]),
    ("bar", [165.0, 230.0, 311.0, 247.0]),
    ("h", [32.0, 444.0, 157.0, 539.0]),
    ("t1", [178.0, 445.0, 302.0, 539.0]),
    ("t2", [319.0, 445.0, 443.0, 539.0]),
];
const LOGO_SIZE: [f32; 2] = [481.0, 579.0];
const LOGO_RING_C: [f32; 2] = [235.0, 235.5];
const LOGO_RING_R: f32 = 198.0;
/// the letters sit a little lower than in the source art, leaving room for the loading light around the ring
const LETTER_DROP: f32 = 48.0;

fn decode_png(bytes: &[u8]) -> egui::ColorImage {
    let mut raw = three_d_asset::io::RawAssets::new();
    raw.insert("x.png", bytes.to_vec());
    match raw.deserialize::<three_d_asset::Texture2D>("x.png") {
        Ok(t) => match t.data {
            three_d_asset::TextureData::RgbaU8(px) => egui::ColorImage::from_rgba_unmultiplied([t.width as usize, t.height as usize], &px.concat()),
            three_d_asset::TextureData::RgbU8(px) => egui::ColorImage::from_rgb([t.width as usize, t.height as usize], &px.concat()),
            _ => egui::ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
        },
        Err(_) => egui::ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
    }
}

fn logo_textures(app: &mut App, ctx: &egui::Context) {
    if !app.logo_tex.is_empty() { return; }
    let bytes: [&[u8]; 6] = [
        include_bytes!("../assets/logo/ring.png"), include_bytes!("../assets/logo/flower.png"), include_bytes!("../assets/logo/bar.png"),
        include_bytes!("../assets/logo/h.png"), include_bytes!("../assets/logo/t1.png"), include_bytes!("../assets/logo/t2.png"),
    ];
    for (i, b) in bytes.iter().enumerate() {
        app.logo_tex.push(ctx.load_texture(format!("logo{i}"), decode_png(b), egui::TextureOptions::LINEAR));
    }
}

/// One logo part as a textured quad: scaled (sx, sy, which also fakes a turn about the vertical/horizontal axis),
/// rotated in the screen plane, with a lit top edge and a darker bottom edge so the face reads as a raised surface.
#[allow(clippy::too_many_arguments)]
fn logo_quad(painter: &egui::Painter, tex: egui::TextureId, c: Pos2, half: Vec2, sx: f32, sy: f32, rot: f32, top: Color32, bottom: Color32) {
    let (s, co) = rot.sin_cos();
    let tf = |dx: f32, dy: f32| { let x = dx * half.x * sx; let y = dy * half.y * sy; c + Vec2::new(x * co - y * s, x * s + y * co) };
    let mut m = egui::Mesh::with_texture(tex);
    let v = |pos: Pos2, uv: Pos2, col: Color32| egui::epaint::Vertex { pos, uv, color: col };
    m.vertices.push(v(tf(-1.0, -1.0), Pos2::new(0.0, 0.0), top));
    m.vertices.push(v(tf(1.0, -1.0), Pos2::new(1.0, 0.0), top));
    m.vertices.push(v(tf(1.0, 1.0), Pos2::new(1.0, 1.0), bottom));
    m.vertices.push(v(tf(-1.0, 1.0), Pos2::new(0.0, 1.0), bottom));
    m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(m));
}

fn ease_out_cubic(x: f32) -> f32 { let x = x.clamp(0.0, 1.0); 1.0 - (1.0 - x).powi(3) }
fn ease_out_back(x: f32) -> f32 { let x = x.clamp(0.0, 1.0); let c1 = 1.70158; let c3 = c1 + 1.0; 1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2) }

/// Splash: the HTT logo assembles itself in slightly-3D parts while the blue loading light circles the ring.
fn splash(app: &mut App, ui: &mut egui::Ui, t0: std::time::Instant) {
    let p = pal();
    let frozen = std::env::var("PADTESTER_SPLASH_T").ok().and_then(|v| v.parse::<f32>().ok());
    let t = frozen.unwrap_or_else(|| t0.elapsed().as_secs_f32());
    const END: f32 = 3.6;
    logo_textures(app, ui.ctx());
    // the picker's pictures load while the logo builds
    if t > 0.25 { pad_textures(app, ui.ctx()); }
    if frozen.is_none() && t > END { app.screen = crate::Screen::Select; }
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let full = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(full, CornerRadius::ZERO, p.bg);
        let fade = (t / 0.25).clamp(0.0, 1.0) * (1.0 - ((t - (END - 0.4)) / 0.4).clamp(0.0, 1.0));
        let a = |c: Color32, k: f32| c.gamma_multiply((fade * k).clamp(0.0, 1.0));
        // logo box: about half the window height
        let scale = ((full.height() * 0.46) / LOGO_SIZE[1]).min(full.width() * 0.4 / LOGO_SIZE[0]).min(0.7);
        let origin = full.center() - Vec2::new(LOGO_SIZE[0], LOGO_SIZE[1] + LETTER_DROP + 90.0) * scale / 2.0 - Vec2::new(0.0, 10.0);
        let at = |x: f32, y: f32| origin + Vec2::new(x, y) * scale;
        let (face_top, face_bot, side) = if p.dark {
            (Color32::from_rgb(250, 251, 253), Color32::from_rgb(196, 202, 212), Color32::from_rgb(52, 58, 70))
        } else {
            (Color32::from_rgb(40, 44, 52), Color32::from_rgb(10, 11, 14), Color32::from_rgb(160, 168, 182))
        };
        let ring_c = at(LOGO_RING_C[0], LOGO_RING_C[1]);
        // soft blue glow behind the ring that grows in
        let glow = ease_out_cubic(t / 1.2);
        painter.circle_filled(ring_c, (LOGO_RING_R + 30.0) * scale, a(p.accent.gamma_multiply(if p.dark { 0.10 } else { 0.07 }), glow));
        // per-part motion: (alpha, sx, sy, rotation, offset)
        let motion = |i: usize| -> (f32, f32, f32, f32, Vec2) {
            match i {
                0 => { // ring flips in about its vertical axis
                    let k = (t - 0.05) / 1.0;
                    let ang = (1.0 - ease_out_cubic(k)) * PI * 2.5;
                    let s = 0.75 + 0.25 * ease_out_cubic(k);
                    ((k * 4.0).clamp(0.0, 1.0), ang.cos() * s, s, 0.0, Vec2::ZERO)
                }
                1 => { // flower spins up from the centre
                    let k = (t - 0.35) / 1.05;
                    let s = ease_out_back(k).max(0.0);
                    ((k * 3.0).clamp(0.0, 1.0), s, s, -(1.0 - ease_out_cubic(k)) * PI * 1.6, Vec2::ZERO)
                }
                2 => { // centre bar snaps across
                    let k = (t - 1.15) / 0.45;
                    ((k * 3.0).clamp(0.0, 1.0), ease_out_back(k).max(0.0), 1.0, 0.0, Vec2::ZERO)
                }
                _ => { // letters tumble up into place one after another
                    let k = (t - 1.35 - 0.13 * (i - 3) as f32) / 0.55;
                    let e = ease_out_back(k);
                    ((k * 3.0).clamp(0.0, 1.0), 1.0, e.max(0.0), 0.0, Vec2::new(0.0, LETTER_DROP + (1.0 - e) * 60.0))
                }
            }
        };
        let depth = 7;
        for (i, (_, bx)) in LOGO_PARTS.iter().enumerate() {
            let Some(tex) = app.logo_tex.get(i) else { continue };
            let (al, sx, sy, rot, off) = motion(i);
            if al <= 0.0 { continue; }
            let c = at((bx[0] + bx[2]) / 2.0, (bx[1] + bx[3]) / 2.0) + off * scale;
            let half = Vec2::new(bx[2] - bx[0], bx[3] - bx[1]) * scale / 2.0;
            // extrusion: stacked copies stepping down-right give the part a thickness
            for d in (1..=depth).rev() {
                let o = Vec2::new(0.45, 0.9) * d as f32 * (scale / 0.5).max(0.6);
                let shade = side.gamma_multiply(1.0 - d as f32 / (depth as f32 * 2.2));
                logo_quad(painter, tex.id(), c + o, half, sx, sy, rot, a(shade, al), a(shade, al));
            }
            logo_quad(painter, tex.id(), c, half, sx, sy, rot, a(face_top, al), a(face_bot, al));
        }
        // the blue loading light circling the ring
        let r = (LOGO_RING_R + 20.0) * scale;
        let start = t * 4.2 - PI / 2.0;
        let len = 0.55 + 0.35 * (t * 2.6).sin();
        let n = 40;
        let arc = |w: f32| -> Vec<Pos2> { let _ = w; (0..=n).map(|i| { let ang = start + len * i as f32 / n as f32 * PI; ring_c + Vec2::new(ang.cos(), ang.sin()) * r }).collect() };
        painter.circle_stroke(ring_c, r, Stroke::new(3.0, a(p.field, 1.0)));
        painter.add(egui::Shape::line(arc(0.0), Stroke::new(12.0, a(p.accent.gamma_multiply(0.18), 1.0))));
        painter.add(egui::Shape::line(arc(0.0), Stroke::new(4.5, a(p.accent, 1.0))));
        let head = start + len * PI;
        painter.circle_filled(ring_c + Vec2::new(head.cos(), head.sin()) * r, 4.5, a(Color32::from_rgb(170, 215, 255), 1.0));
        // name + status under the logo
        let text_k = ((t - 1.9) / 0.5).clamp(0.0, 1.0);
        let below = at(LOGO_SIZE[0] / 2.0, LOGO_SIZE[1] + LETTER_DROP) + Vec2::new(0.0, 18.0);
        painter.text(below, Align2::CENTER_TOP, "Pad Tester", semibold(18.0), a(p.text, text_k));
        painter.text(below + Vec2::new(0.0, 26.0), Align2::CENTER_TOP, "Loading…", FontId::proportional(13.0), a(p.text2, text_k));
        if frozen.is_none() && ui.input(|i| i.pointer.any_click() || i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) && t > 0.6 { app.screen = crate::Screen::Select; }
    });
    ui.ctx().request_repaint();
}


/// The operating system's name as shown in hints.
fn os_name() -> &'static str { if cfg!(target_os = "macos") { "macOS" } else if cfg!(target_os = "linux") { "Linux" } else { "Windows" } }
/// Open the system's sound settings (Windows Sound control panel, or Audio MIDI Setup on a Mac).
fn open_sound_settings() {
    if cfg!(target_os = "macos") { let _ = std::process::Command::new("open").args(["-a", "Audio MIDI Setup"]).spawn(); }
    else { let _ = std::process::Command::new("control").arg("mmsys.cpl").spawn(); }
}
fn sound_settings_label() -> &'static str { if cfg!(target_os = "macos") { "Open Audio MIDI Setup" } else { "Open Windows Sound settings" } }

pub const COFFEE_URL: &str = "https://buymeacoffee.com/httme";
pub const PAYPAL_URL: &str = "https://paypal.me/ginghtt";

/// Open a web link in the user's browser (no console window flashes up on Windows).
pub fn open_link(url: &str) {
    // ShellExecuteW takes long links (a filled-in email can be several KB); rundll32 url.dll may cut them short
    #[cfg(windows)]
    unsafe {
        use windows::core::PCWSTR;
        let w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let r = windows::Win32::UI::Shell::ShellExecuteW(None, PCWSTR(op.as_ptr()), PCWSTR(w.as_ptr()), PCWSTR::null(), PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
        if (r.0 as isize) <= 32 { let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn(); }
    }
    #[cfg(target_os = "macos")]
    { let _ = std::process::Command::new("open").arg(url).spawn(); }
    #[cfg(not(any(windows, target_os = "macos")))]
    { let _ = std::process::Command::new("xdg-open").arg(url).spawn(); }
}

/// A small steaming cup, drawn so it doesn't depend on an emoji font.
fn cup_icon(painter: &egui::Painter, c: Pos2, s: f32, col: Color32) {
    let body = Rect::from_min_max(Pos2::new(c.x - 0.42 * s, c.y - 0.12 * s), Pos2::new(c.x + 0.28 * s, c.y + 0.42 * s));
    painter.rect_filled(body, CornerRadius { nw: 1, ne: 1, sw: (0.22 * s) as u8, se: (0.22 * s) as u8 }, col);
    painter.circle_stroke(Pos2::new(body.right() + 0.05 * s, c.y + 0.1 * s), 0.14 * s, Stroke::new(0.09 * s, col));
    for dx in [-0.22f32, 0.0, 0.2] {
        let x = c.x - 0.07 * s + dx * s;
        let pts: Vec<Pos2> = (0..7).map(|k| { let t = k as f32 / 6.0; Pos2::new(x + (t * 6.0).sin() * 0.05 * s, c.y - 0.2 * s - t * 0.3 * s) }).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(0.06 * s, col.gamma_multiply(0.7))));
    }
}

/// A brand-coloured link button. Returns true when clicked (the link is already opened).
fn link_button(ui: &mut egui::Ui, rect: Rect, id: &str, label: &str, fill: Color32, text: Color32, url: &str, cup: bool) -> bool {
    let resp = ui.interact(rect, egui::Id::new(("link", id)), egui::Sense::click());
    let hov = ui.ctx().animate_bool(resp.id, resp.hovered());
    let r = rect.translate(Vec2::new(0.0, -1.5 * hov));
    ui.painter().rect_filled(r, CornerRadius::same((r.height() / 2.0) as u8), if hov > 0.5 { fill.gamma_multiply(0.92) } else { fill });
    let g = ui.painter().layout_no_wrap(label.to_string(), semibold(12.5), text);
    let icon_w = if cup { 21.0 } else { 0.0 };
    let x0 = r.center().x - (g.size().x + icon_w) / 2.0;
    if cup { cup_icon(ui.painter(), Pos2::new(x0 + 7.0, r.center().y + 1.0), 15.0, text); }
    ui.painter().galley(Pos2::new(x0 + icon_w, r.center().y - g.size().y / 2.0), g, text);
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    let resp = resp.on_hover_text(url);
    if resp.clicked() { open_link(url); true } else { false }
}

const COFFEE_YELLOW: Color32 = Color32::from_rgb(0xFF, 0xDD, 0x00);
const PAYPAL_BLUE: Color32 = Color32::from_rgb(0x00, 0x70, 0xBA);

/// "Find this software useful?" card with the Buy Me a Coffee and PayPal links (select screen, top right).
fn support_card(ui: &mut egui::Ui, rect: Rect) {
    let p = pal();
    ui.painter().rect_filled(rect, CornerRadius::same(16), p.side);
    ui.painter().rect_stroke(rect, CornerRadius::same(16), Stroke::new(1.0, if p.dark { Color32::from_white_alpha(14) } else { p.sep }), egui::StrokeKind::Inside);
    let l = rect.left() + 16.0;
    ui.painter().text(Pos2::new(l, rect.top() + 14.0), Align2::LEFT_TOP, "Find this software useful?", bold(14.5), p.text);
    ui.painter().text(Pos2::new(l, rect.top() + 35.0), Align2::LEFT_TOP, "Buy me a coffee to fuel future updates", FontId::proportional(12.5), p.text2);
    let bw = (rect.width() - 32.0 - 8.0) / 2.0;
    let by = rect.bottom() - 14.0 - 30.0;
    link_button(ui, Rect::from_min_size(Pos2::new(l, by), Vec2::new(bw, 30.0)), "bmc", "Buy me a coffee", COFFEE_YELLOW, Color32::from_rgb(0x1a, 0x1a, 0x1a), COFFEE_URL, true);
    link_button(ui, Rect::from_min_size(Pos2::new(l + bw + 8.0, by), Vec2::new(bw, 30.0)), "pp", "PayPal @ginghtt", PAYPAL_BLUE, Color32::WHITE, PAYPAL_URL, false);
}

/// Compact version for the bottom of every tester's sidebar.
fn support_strip(ui: &mut egui::Ui) {
    let p = pal();
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 78.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(12), COFFEE_YELLOW.gamma_multiply(if p.dark { 0.13 } else { 0.24 }));
    cup_icon(ui.painter(), Pos2::new(rect.left() + 21.0, rect.top() + 22.0), 17.0, p.text);
    ui.painter().text(Pos2::new(rect.left() + 38.0, rect.top() + 11.0), Align2::LEFT_TOP, "Buy me a coffee", semibold(12.5), p.text);
    ui.painter().text(Pos2::new(rect.left() + 38.0, rect.top() + 27.0), Align2::LEFT_TOP, "to fuel future updates", FontId::proportional(11.5), p.text2);
    let bw = (w - 24.0 - 6.0) / 2.0;
    let y = rect.bottom() - 10.0 - 24.0;
    link_button(ui, Rect::from_min_size(Pos2::new(rect.left() + 12.0, y), Vec2::new(bw, 24.0)), "bmc_s", "Coffee", COFFEE_YELLOW, Color32::from_rgb(0x1a, 0x1a, 0x1a), COFFEE_URL, false);
    link_button(ui, Rect::from_min_size(Pos2::new(rect.left() + 18.0 + bw, y), Vec2::new(bw, 24.0)), "pp_s", "PayPal", PAYPAL_BLUE, Color32::WHITE, PAYPAL_URL, false);
}

const PADS: [(&str, &str, &str, bool); 6] = [
    ("PS5", "DualSense", "ps5", true),
    ("PS4", "DualShock 4", "ps4", true),
    ("Xbox Series X|S", "Xbox Wireless Controller", "xsx", true),
    ("Xbox One", "Xbox One Wireless Controller", "xone", true),
    ("Xbox Elite 1/2", "Elite Series 1 & Series 2", "elite", true),
    ("Switch Pro", "Nintendo Switch Pro Controller", "pro", true),
];

fn pad_textures(app: &mut App, ctx: &egui::Context) {
    if !app.pad_tex.is_empty() { return; }
    let bytes: [&[u8]; 6] = [
        include_bytes!("../assets/pads/ps5.png"), include_bytes!("../assets/pads/ps4.png"), include_bytes!("../assets/pads/xsx.png"),
        include_bytes!("../assets/pads/xone.png"), include_bytes!("../assets/pads/elite.png"), include_bytes!("../assets/pads/pro.png"),
    ];
    for (i, b) in bytes.iter().enumerate() {
        let mut raw = three_d_asset::io::RawAssets::new();
        raw.insert("pad.png", b.to_vec());
        let img = match raw.deserialize::<three_d_asset::Texture2D>("pad.png") {
            Ok(t) => match t.data {
                three_d_asset::TextureData::RgbaU8(px) => egui::ColorImage::from_rgba_unmultiplied([t.width as usize, t.height as usize], &px.concat()),
                three_d_asset::TextureData::RgbU8(px) => egui::ColorImage::from_rgb([t.width as usize, t.height as usize], &px.concat()),
                _ => egui::ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
            },
            Err(_) => egui::ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
        };
        app.pad_tex.push(ctx.load_texture(format!("pad{i}"), img, egui::TextureOptions::LINEAR));
    }
}

/// Controller picker: one card per controller. PS5 and PS4 open the tester, the rest say "Coming soon".
fn select_page(app: &mut App, ui: &mut egui::Ui) {
    let p = pal();
    pad_textures(app, ui.ctx());
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, CornerRadius::ZERO, p.bg);
        // header
        let top = full.top() + (full.height() * 0.06).max(24.0);
        ui.painter().circle_stroke(Pos2::new(full.left() + 46.0, top + 18.0), 18.0, Stroke::new(2.5, p.accent));
        ui.painter().text(Pos2::new(full.left() + 46.0, top + 18.0), Align2::CENTER_CENTER, "HTT", bold(12.0), p.text);
        ui.painter().text(Pos2::new(full.left() + 74.0, top + 18.0), Align2::LEFT_CENTER, "Pad Tester", semibold(15.0), p.text2);
        // on narrower windows the support card would reach the centred title: drop the title below it
        let sw_ = 330.0f32.min(full.width() * 0.34);
        let crowded = full.right() - sw_ - 24.0 < full.center().x + 230.0;
        let title_y = if crowded { (full.top() + 132.0).max(top + 64.0) } else { top + 64.0 };
        ui.painter().text(Pos2::new(full.center().x, title_y), Align2::CENTER_TOP, "Select your controller", bold(34.0), p.text);
        ui.painter().text(Pos2::new(full.center().x, title_y + 48.0), Align2::CENTER_TOP, "Choose the controller you want to test. You can switch at any time from the sidebar.", FontId::proportional(14.5), p.text2);
        // support links, top right
        let sw = 330.0f32.min(full.width() * 0.34);
        support_card(ui, Rect::from_min_size(Pos2::new(full.right() - sw - 24.0, full.top() + 20.0), Vec2::new(sw, 100.0)));
        // cards: two rows of 3; sized to fit the window without scrolling
        let gap = 18.0;
        let area_top = title_y + 96.0;
        let avail_h = full.bottom() - area_top - 70.0;
        let max_w = (full.width() - 80.0 - gap * 2.0) / 3.0;
        let card_w = max_w.min((avail_h - gap) / 2.0 / 0.86).min(360.0).max(180.0);
        let card_h = card_w * 0.86;
        let row_w = |n: f32| n * card_w + (n - 1.0) * gap;
        let t = ui.input(|i| i.time) as f32;
        for (i, (console, model, _, ready)) in PADS.iter().enumerate() {
            let (row, col, n) = if i < 3 { (0.0, i as f32, 3.0) } else { (1.0, (i - 3) as f32, 3.0) };
            let x0 = full.center().x - row_w(n) / 2.0 + col * (card_w + gap);
            let y0 = area_top + row * (card_h + gap);
            let rect = Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(card_w, card_h));
            let resp = ui.interact(rect, egui::Id::new(("padcard", i)), egui::Sense::click());
            let hov = ui.ctx().animate_bool(resp.id, resp.hovered());
            let lift = hov * 4.0;
            let r = rect.translate(Vec2::new(0.0, -lift));
            // Xbox pads are read through Windows-only APIs
            let ready = &(*ready && (i < 2 || i > 4 || cfg!(windows) || app.demo));
            let soon_open = app.coming_soon == Some(i);
            let sh = egui::Shadow { offset: [0, (6.0 + 6.0 * hov) as i8], blur: (16.0 + 14.0 * hov) as u8, spread: 0, color: Color32::from_black_alpha(if p.dark { 90 } else { (14.0 + 16.0 * hov) as u8 }) };
            ui.painter().add(sh.as_shape(r, CornerRadius::same(22)));
            ui.painter().rect_filled(r, CornerRadius::same(22), p.side);
            ui.painter().rect_stroke(r, CornerRadius::same(22), Stroke::new(if hov > 0.5 { 1.5 } else { 1.0 }, if hov > 0.5 { p.accent.gamma_multiply(0.7) } else if p.dark { Color32::from_white_alpha(14) } else { p.sep }), egui::StrokeKind::Inside);
            // picture
            if let Some(tex) = app.pad_tex.get(i) {
                let [tw, th] = tex.size();
                let box_ = Rect::from_min_max(r.min + Vec2::new(18.0, 16.0), Pos2::new(r.right() - 18.0, r.top() + card_h * 0.64));
                let s = (box_.width() / tw as f32).min(box_.height() / th as f32) * (1.0 + 0.03 * hov);
                let size = Vec2::new(tw as f32, th as f32) * s;
                let img_r = Rect::from_center_size(box_.center(), size);
                // floor shadow
                ui.painter().add(egui::Shape::ellipse_filled(Pos2::new(img_r.center().x, img_r.bottom() + 2.0), Vec2::new(size.x * 0.38, 7.0), Color32::from_black_alpha(if p.dark { 70 } else { 26 })));
                let tint = if *ready { Color32::WHITE } else { Color32::from_white_alpha(if p.dark { 190 } else { 215 }) };
                ui.painter().image(tex.id(), img_r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
            }
            // name + state
            let ty = r.top() + card_h * 0.70;
            let fs = (card_w * 0.062).clamp(16.0, 20.0);
            ui.painter().text(Pos2::new(r.left() + 22.0, ty), Align2::LEFT_TOP, *console, bold(fs), p.text);
            ui.painter().text(Pos2::new(r.left() + 22.0, ty + fs + 7.0), Align2::LEFT_TOP, *model, FontId::proportional((fs * 0.65).max(12.0)), p.text2);
            let (chip, col) = if *ready { ("Ready", p.ok) } else if (2..5).contains(&i) { ("Windows only", p.text2) } else { ("Coming soon", p.text2) };
            let g = ui.painter().layout_no_wrap(chip.to_string(), semibold(11.5), col);
            // the state chip sits in the card's top-right corner so long names never run into it
            let cr = Rect::from_min_size(Pos2::new(r.right() - 14.0 - g.size().x - 18.0, r.top() + 14.0), Vec2::new(g.size().x + 18.0, 22.0));
            ui.painter().rect_filled(cr, CornerRadius::same(11), p.side);
            ui.painter().rect_filled(cr, CornerRadius::same(11), col.gamma_multiply(if p.dark { 0.22 } else { 0.13 }));
            ui.painter().galley(cr.center() - g.size() / 2.0, g, col);
            if *ready && hov > 0.5 {
                ui.painter().text(Pos2::new(r.right() - 22.0, r.bottom() - 18.0), Align2::RIGHT_BOTTOM, "Open tester ›", semibold(12.5), p.accent);
            }
            if soon_open {
                // the "coming soon" field slides up inside the card
                let k = ui.ctx().animate_bool(egui::Id::new(("soon", i)), true);
                let fr = Rect::from_min_max(Pos2::new(r.left() + 12.0, r.bottom() - 12.0 - 46.0 * k), Pos2::new(r.right() - 12.0, r.bottom() - 12.0));
                ui.painter().rect_filled(fr, CornerRadius::same(12), p.accent.gamma_multiply(if p.dark { 0.25 } else { 0.12 }));
                if k > 0.6 {
                    ui.painter().text(fr.center(), Align2::CENTER_CENTER, if (2..5).contains(&i) { format!("{console} testing runs on Windows only") } else { format!("{console} support is coming soon") }, semibold(13.0), p.accent);
                }
            }
            if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
            if resp.clicked() {
                use crate::dualsense::PadKind;
                match i {
                    0 => app.set_kind(PadKind::DualSense), 1 => app.set_kind(PadKind::DualShock4),
                    2 if *ready => app.set_kind(PadKind::XboxSeries), 3 if *ready => app.set_kind(PadKind::XboxOne), 4 if *ready => app.set_kind(PadKind::XboxElite), 5 => app.set_kind(PadKind::SwitchPro),
                    _ => app.coming_soon = if soon_open { None } else { Some(i) },
                }
            }
        }
        let _ = t;
        // footer: contact
        contact_link(app, ui, Rect::from_min_size(Pos2::new(full.left() + 30.0, full.bottom() - 46.0), Vec2::new(370.0, 30.0)), "Contact  ·  Suggestions  ·  Donate a model  ·  Report a bug", Align2::CENTER_CENTER);
        // footer: theme
        let fw = 210.0;
        let fr = Rect::from_min_size(Pos2::new(full.right() - fw - 24.0, full.bottom() - 46.0), Vec2::new(fw, 30.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(fr), |ui| {
            let mut sel = app.theme_pref as usize;
            if segmented(ui, &mut sel, &["Auto", "Light", "Dark"], fw) { app.theme_pref = sel as u8; app.applied_dark = None; }
        });
    });
}

// ---------------------------------------------------------------- contact page

/// Play the last mic recording back. On the DualSense it comes out of the controller's own speaker (channels 1/2
/// with the audio path set to the speaker): the PC's default output can be the controller itself, whose 4-channel
/// upmix sends stereo to the haptic actuators (it sounded like the motors). Other pads use the PC speakers.
fn play_back(app: &mut App, ch: Option<usize>) {
    let r = if app.kind.dualsense() {
        app.route = 3;
        if let Some(c) = app.ctrl.as_mut() { c.force_all(); }
        app.audio.play_recording_on_pad(ch)
    } else { app.audio.play_recording(ch) };
    if let Err(e) = r { app.audio_msg = e; } else { app.audio_msg.clear(); }
}

fn contact_field(ui: &mut egui::Ui, label: &str, hint: &str, text: &mut String, lines: usize) {
    let p = pal();
    ui.label(RichText::new(label).font(semibold(12.5)).color(p.text));
    ui.add_space(3.0);
    let te = if lines > 1 { egui::TextEdit::multiline(text).desired_rows(lines) } else { egui::TextEdit::singleline(text) };
    egui::Frame::new().fill(p.field).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| {
        ui.add(te.hint_text(RichText::new(hint).color(p.text2.gamma_multiply(0.8))).frame(egui::Frame::NONE).desired_width(ui.available_width()).font(FontId::proportional(13.5)).text_color(p.text));
    });
    ui.add_space(10.0);
}

/// Details added to a bug report so problems can be reproduced.
fn contact_sysinfo(app: &App) -> String {
    let mut s = format!("Pad Tester version: {}\nSystem: {} ({})\nController tester: {}\n", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH, app.kind.name());
    match &app.ctrl {
        Some(c) => {
            s += &format!("Connected: {} over {}\n", c.info.name, if c.info.bluetooth { "Bluetooth" } else { "USB" });
            if let Some(f) = &c.info.firmware { s += &format!("Firmware: {f}\n"); }
            if let Some(h) = &c.info.hardware { s += &format!("Hardware: {h}\n"); }
        }
        None => s += &format!("Connected: no ({})\n", app.conn_msg),
    }
    s
}

fn contact_page(app: &mut App, ui: &mut egui::Ui) {
    use crate::contact::*;
    let p = pal();
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, CornerRadius::ZERO, p.bg);
        let col_w = 720.0f32.min(full.width() - 48.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(22.0);
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - col_w) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    // back link
                    let back = match app.contact_back { crate::Screen::Tester => "‹ Back to the tester", _ => "‹ Back to controllers" };
                    let (br, bresp) = ui.allocate_exact_size(Vec2::new(180.0, 20.0), egui::Sense::click());
                    ui.painter().text(br.left_center(), Align2::LEFT_CENTER, back, FontId::proportional(13.0), if bresp.hovered() { p.accent } else { p.text2 });
                    if bresp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
                    if bresp.clicked() || (ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.memory(|m| m.focused().is_none())) { app.screen = app.contact_back; }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Contact").font(bold(30.0)).color(p.text));
                    ui.add_space(2.0);
                    note(ui, "Got an idea, a 3D model to share or a problem to report? Fill in a form and it opens as a ready-written email in Gmail, Outlook or your own email app. Nothing is sent until you press Send there.");
                    ui.add_space(14.0);
                    let mut kind = app.contact.kind;
                    if segmented(ui, &mut kind, &["Suggestion", "Donate a model", "Bug report"], col_w) { app.contact.kind = kind; app.contact.sent_note.clear(); }
                    ui.add_space(14.0);
                    let f = &mut app.contact;
                    let (title, intro) = match f.kind {
                        0 => ("Suggestion box", "Tell me what would make Pad Tester better: a controller to add, a test that's missing, or anything that's confusing."),
                        1 => ("Donate a model", "Have a clean 3D model of a controller (FBX, GLB, OBJ or Blender)? Share a download link, or attach the files to the email once it opens. Separate parts for buttons, sticks and triggers help the most."),
                        _ => ("Bug report", "Something not working? Describe what you saw and how to make it happen again. Your system details are added for you."),
                    };
                    section(ui, title, |ui| {
                        note(ui, intro);
                        ui.add_space(12.0);
                        match f.kind {
                            0 => {
                                contact_field(ui, "Title (optional)", "e.g. Add a Joy-Con tester", &mut f.title, 1);
                                contact_field(ui, "Your suggestion *", "What would you like to see?", &mut f.body, 6);
                            }
                            1 => {
                                contact_field(ui, "Controller *", "e.g. 8BitDo Ultimate, PS3 DualShock 3", &mut f.model, 1);
                                contact_field(ui, "Download link", "Google Drive, Dropbox, Sketchfab... (or attach the files to the email)", &mut f.link, 1);
                                contact_field(ui, "Notes", "File format, which parts are separate, who made it...", &mut f.body, 4);
                                ui.horizontal(|ui| {
                                    toggle(ui, &mut f.rights);
                                    ui.add_space(6.0);
                                    ui.add(egui::Label::new(RichText::new("I made this model, or its licence lets it be used in Pad Tester").size(13.0).color(p.text)).wrap());
                                });
                                ui.add_space(10.0);
                            }
                            _ => {
                                contact_field(ui, "Short title", "e.g. Right stick shows drift on Bluetooth", &mut f.title, 1);
                                contact_field(ui, "What happened? *", "What did you expect, and what did you see?", &mut f.body, 5);
                                contact_field(ui, "Steps to make it happen", "1. Connect the controller over USB\n2. Open the Sticks page\n3. ...", &mut f.steps, 4);
                                ui.horizontal(|ui| {
                                    toggle(ui, &mut f.sysinfo);
                                    ui.add_space(6.0);
                                    ui.label(RichText::new("Include system and controller details").size(13.0).color(p.text));
                                });
                            }
                        }
                    });
                    let sys = contact_sysinfo(app);
                    let f = &mut app.contact;
                    if f.kind == 2 && f.sysinfo {
                        section(ui, "Details that will be added", |ui| {
                            ui.label(RichText::new(sys.trim_end()).font(FontId::monospace(12.0)).color(p.text2));
                        });
                    }
                    section(ui, "Your details (optional)", |ui| {
                        note(ui, "So I can reply or credit you. Your email app already sends your address, so these are only needed if you want a different name or reply address.");
                        ui.add_space(10.0);
                        ui.columns(2, |c| {
                            contact_field(&mut c[0], "Name", "Your name", &mut f.name, 1);
                            contact_field(&mut c[1], "Reply email", "you@example.com", &mut f.email, 1);
                        });
                    });
                    // send
                    let valid = f.valid();
                    let (subject, body) = f.compose(&sys);
                    section(ui, "Send", |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("To:").size(13.0).color(p.text2));
                            ui.label(RichText::new(CONTACT_EMAIL).font(semibold(13.0)).color(p.text));
                            if ui.add(egui::Label::new(RichText::new("Copy").size(12.5).color(p.accent)).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                ui.ctx().copy_text(CONTACT_EMAIL.into());
                                f.sent_note = "Email address copied.".into();
                            }
                        });
                        ui.add_space(10.0);
                        ui.add_enabled_ui(valid.is_ok(), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                if pill(ui, "Send with Gmail", Kind::Prominent, Color32::from_rgb(0xD9, 0x30, 0x25)).on_hover_text("Opens Gmail in your browser with the email filled in").clicked() {
                                    open_link(&gmail_url(&subject, &body));
                                    f.sent_note = "Gmail opened in your browser. Check the email and press Send there.".into();
                                }
                                if pill(ui, "Outlook", Kind::Prominent, Color32::from_rgb(0x0F, 0x6C, 0xBD)).on_hover_text("Opens Outlook on the web with the email filled in").clicked() {
                                    open_link(&outlook_url(&subject, &body));
                                    f.sent_note = "Outlook opened in your browser. Check the email and press Send there.".into();
                                }
                                let app_label = if cfg!(target_os = "macos") { "Apple Mail" } else { "Other email app" };
                                if pill(ui, app_label, Kind::Plain, p.accent).on_hover_text("Opens your computer's default email app").clicked() {
                                    open_mail_app(&subject, &body);
                                    f.sent_note = format!("{} opened. Check the email and press Send there.", if cfg!(target_os = "macos") { "Apple Mail" } else { "Your email app" });
                                }
                                if pill(ui, "Copy message", Kind::Plain, p.accent).on_hover_text("Copies the subject and message so you can paste them anywhere").clicked() {
                                    ui.ctx().copy_text(format!("To: {CONTACT_EMAIL}\nSubject: {subject}\n\n{body}"));
                                    f.sent_note = "Message copied. Paste it into any email to the address above.".into();
                                }
                            });
                        });
                        ui.add_space(8.0);
                        if f.kind == 1 { note(ui, "Got files rather than a link? Attach them in the email after it opens."); ui.add_space(4.0); }
                        if mailto_url(&subject, &body).contains("shortened") { warn_note(ui, "This message is long, so the email may be shortened. Copy message always keeps all of it."); ui.add_space(4.0); }
                        match valid {
                            Err(e) => note(ui, e),
                            Ok(()) if !f.sent_note.is_empty() => { ui.label(RichText::new(&f.sent_note).size(13.0).color(p.ok)); }
                            Ok(()) => note(ui, "Gmail and Outlook open in your web browser; sign in there if asked. Not using either? Pick your email app or copy the message."),
                        }
                        if !f.sent_note.is_empty() && valid.is_err() { ui.label(RichText::new(&f.sent_note).size(13.0).color(p.ok)); }
                    });
                    ui.add_space(30.0);
                });
            });
        });
    });
}

/// Full-width tinted sidebar button (Change controller / Contact / Reset).
fn side_button(ui: &mut egui::Ui, rect: Rect, label: &str, id: &str, color: Color32) -> bool {
    let p = pal();
    let resp = ui.interact(rect, egui::Id::new(id), egui::Sense::click());
    let a = if resp.hovered() { if p.dark { 0.38 } else { 0.24 } } else if p.dark { 0.22 } else { 0.12 };
    ui.painter().rect_filled(rect, CornerRadius::same(10), color.gamma_multiply(a));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, semibold(14.0), color);
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    resp.clicked()
}

/// Small "Contact" text link used in the sidebar and picker footer.
fn contact_link(app: &mut App, ui: &mut egui::Ui, rect: Rect, label: &str, align: Align2) {
    let p = pal();
    let resp = ui.interact(rect, egui::Id::new(("contact_link", label)), egui::Sense::click());
    if align == Align2::CENTER_CENTER {
        // capsule style (picker footer)
        ui.painter().rect_filled(rect, CornerRadius::same((rect.height() / 2.0) as u8), if resp.hovered() { p.accent.gamma_multiply(if p.dark { 0.3 } else { 0.16 }) } else { p.field });
    }
    let pos = match align { Align2::RIGHT_CENTER => rect.right_center(), Align2::CENTER_CENTER => rect.center(), _ => rect.left_center() };
    ui.painter().text(pos, align, label, FontId::proportional(12.5), if resp.hovered() { p.accent } else { p.text2 });
    if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    if resp.clicked() { app.contact_back = app.screen; app.screen = crate::Screen::Contact; }
}

#[cfg(test)]
mod report_tests {
    use super::*;
    #[test]
    fn pdf_is_well_formed() {
        let r = ReportOut { json: "{}".into(), html: String::new(), title: "Pad Tester report".into(),
            sub: "2026-12-07 10:00:00 UTC · DualSense · USB · MAC aa:bb · firmware 0x1 · battery 80%".into(), summary: "10 of 12 passed · 1 failed · 1 skipped".into(),
            verdicts: (0..60).map(|i| (format!("Test (number) {i}"), if i % 7 == 0 { Status::Fail } else { Status::Pass })).collect(),
            measures: vec![("Left stick".into(), "circularity error 4.6% (avg 3.1%) · coverage 100% · weakest sector 0.90 · centre offset 0.014, noise 0.006 · range x -1.00..1.00, y -1.00..1.00 ".repeat(3))] };
        let b = r.pdf();
        assert!(b.starts_with(b"%PDF-1.4"));
        let s = String::from_utf8_lossy(&b);
        assert!(s.contains("/Count 2"), "60 rows should need two pages");
        // xref offsets point at "N 0 obj"
        let xref_at: usize = s.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        let table = &s[xref_at..];
        for (i, line) in table.lines().skip(3).take_while(|l| l.ends_with(" n ")).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(s[off..].starts_with(&format!("{} 0 obj", i + 1)), "object {} offset", i + 1);
        }
        if let Ok(p) = std::env::var("PADTESTER_PDF_OUT") { std::fs::write(p, &b).unwrap(); }
    }
}

/// One-time question (Windows, first launch): add Pad Tester to the Desktop and Start menu?
pub fn shortcut_prompt(app: &mut App, ctx: &egui::Context) {
    // the app's light/dark theme isn't set up yet on this first screen: apply it, and draw the card in its colours
    let p = resolve_theme(app, ctx);
    let frame = egui::Frame::new().fill(p.card).stroke(egui::Stroke::new(1.0, p.stroke)).corner_radius(16).inner_margin(22);
    let r = egui::Modal::new(egui::Id::new("shortcut_prompt")).frame(frame).show(ctx, |ui| {
        ui.set_width(420.0);
        let tex = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new("app_icon_tex"))).unwrap_or_else(|| {
            let ic = app_icon();
            let t = ui.ctx().load_texture("app_icon", egui::ColorImage::from_rgba_unmultiplied([ic.width as usize, ic.height as usize], &ic.rgba), egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("app_icon_tex"), t.clone()));
            t
        });
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(&tex).fit_to_exact_size(Vec2::splat(56.0)));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("Welcome to Pad Tester").font(bold(20.0)).color(p.text));
                ui.label(RichText::new("Set up shortcuts (one time)").color(p.text2));
            });
        });
        ui.add_space(6.0);
        let step = |ui: &mut egui::Ui, n: &str, head: &str, body: &str| {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(n).font(bold(15.0)).color(p.accent));
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(RichText::new(head).font(bold(14.0)).color(p.text)).wrap());
                    if !body.is_empty() { ui.add(egui::Label::new(RichText::new(body).size(12.5).color(p.text2)).wrap()); }
                });
            });
            ui.add_space(6.0);
        };
        step(ui, "1", "Move the .exe out of Downloads into its own folder.", "The shortcuts open the app from where the file is, so they break if it's moved later.");
        step(ui, "2", "Close Pad Tester and run the .exe again from that folder.", "");
        step(ui, "3", "Add shortcuts.", "Puts Pad Tester on your Desktop and in the Start menu, with the HTT icon.");
        ui.add(egui::Label::new(RichText::new("Or skip, and just run the .exe each time.").size(12.5).color(p.text2)).wrap());
        ui.add_space(10.0);
        let mut choice = None;
        ui.horizontal(|ui| {
            if pill(ui, "Add shortcuts", Kind::Prominent, p.accent).clicked() { choice = Some(true); }
            if pill(ui, "Skip", Kind::Plain, p.text).clicked() { choice = Some(false); }
            if pill(ui, "Close", Kind::Plain, p.text).clicked() { ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close); }
        });
        choice
    });
    if let Some(yes) = r.inner { crate::shortcut::answer(yes); app.shortcut_ask = false; }
    else if r.should_close() { crate::shortcut::answer(false); app.shortcut_ask = false; }
}
