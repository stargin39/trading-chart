//! Small immediate-mode widget kit with fully custom painting, used everywhere in the app.

use crate::icons::{paint_icon, Icon};
use crate::theme::{font, Theme};
use egui::{
    vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Response, Sense, Stroke, StrokeKind,
    Ui,
};

fn bg_for(hovered: bool, active: bool, enabled: bool, th: &Theme) -> Color32 {
    if !enabled {
        Color32::TRANSPARENT
    } else if active {
        th.p.selected
    } else if hovered {
        th.p.hover
    } else {
        Color32::TRANSPARENT
    }
}

/// Text button sized to its label. TradingView style: thin border, small text, muted until active/hover.
pub fn btn(ui: &mut Ui, label: &str, active: bool, enabled: bool, th: &Theme) -> Response {
    btn_ex(ui, label, 0.0, 24.0, 11.5, active, enabled, th)
}

pub fn btn_w(ui: &mut Ui, label: &str, min_w: f32, active: bool, enabled: bool, th: &Theme) -> Response {
    btn_ex(ui, label, min_w, 24.0, 11.5, active, enabled, th)
}

pub fn btn_small(ui: &mut Ui, label: &str, active: bool, enabled: bool, th: &Theme) -> Response {
    btn_ex(ui, label, 0.0, 22.0, 10.5, active, enabled, th)
}

pub fn btn_ex(
    ui: &mut Ui,
    label: &str,
    min_w: f32,
    h: f32,
    size: f32,
    active: bool,
    enabled: bool,
    th: &Theme,
) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(size, false), th.p.text_muted);
    let w = (galley.size().x + 16.0).max(min_w);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), sense);
    let hovered = enabled && resp.hovered();
    let active_bg = if active {
        th.p.selected
    } else if hovered {
        th.p.hover
    } else {
        Color32::TRANSPARENT
    };
    if active_bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(3), active_bg);
    }
    ui.painter().rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0, th.p.border), StrokeKind::Inside);
    let fg = if !enabled {
        th.p.text_faint
    } else if active {
        th.p.text
    } else if hovered {
        th.p.text
    } else {
        th.p.text_muted
    };
    let bold = active || hovered;
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, font(size, bold), fg);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn icon_btn(
    ui: &mut Ui,
    icon: Icon,
    tip: &str,
    active: bool,
    enabled: bool,
    th: &Theme,
    size: f32,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), sense);
    let hovered = enabled && resp.hovered();
    let active_bg = if active {
        th.p.selected
    } else if hovered {
        th.p.hover
    } else {
        Color32::TRANSPARENT
    };
    if active_bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(3), active_bg);
    }
    ui.painter().rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0, th.p.border), StrokeKind::Inside);
    let fg = if !enabled {
        th.p.text_faint
    } else if active {
        th.p.accent
    } else if hovered {
        th.p.text
    } else {
        th.p.text_muted
    };
    let icon_rect = egui::Rect::from_center_size(rect.center(), vec2(size * 0.60, size * 0.60));
    let bg_knock = if icon == Icon::Moon {
        if active { th.p.selected } else if hovered { th.p.hover } else { th.p.panel }
    } else {
        th.p.panel
    };
    paint_icon(ui.painter(), icon, icon_rect, fg, bg_knock, (size * 0.055).clamp(1.2, 1.8));
    let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
    if !tip.is_empty() {
        resp.on_hover_text(tip)
    } else {
        resp
    }
}

pub fn icon_text_btn(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    active: bool,
    enabled: bool,
    th: &Theme,
) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(12.5, active), Color32::WHITE);
    let w = galley.size().x + 36.0;
    let h = 27.0;
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), sense);
    let hovered = enabled && resp.hovered();
    let bg = bg_for(hovered, active, enabled, th);
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    }
    let fg = if !enabled {
        th.p.text_faint
    } else if active {
        th.p.text
    } else {
        th.p.text_muted
    };
    let irect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 15.0, rect.center().y),
        vec2(15.0, 15.0),
    );
    paint_icon(ui.painter(), icon, irect, fg, th.p.panel, 1.35);
    ui.painter().text(
        egui::pos2(rect.left() + 27.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(12.5, active),
        fg,
    );
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Solid filled call-to-action button (e.g. "Place order", "Create alert").
pub fn btn_primary(
    ui: &mut Ui,
    label: &str,
    fill: Color32,
    text_color: Color32,
    width: f32,
    height: f32,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), sense);
    let fill2 = if !enabled {
        Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 70)
    } else if resp.hovered() {
        lighten(fill, 0.10)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), fill2);
    let tc = if enabled { text_color } else { Color32::from_rgba_unmultiplied(text_color.r(), text_color.g(), text_color.b(), 120) };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font(13.0, true), tc);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn lighten(c: Color32, t: f32) -> Color32 {
    let f = |v: u8| -> u8 { (v as f32 + (255.0 - v as f32) * t) as u8 };
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

pub fn hsep(ui: &mut Ui, th: &Theme) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(0), th.p.border);
}

/// Vertical separator inside a horizontal layout.
pub fn vsep(ui: &mut Ui, th: &Theme, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, height), Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [egui::pos2(x, rect.center().y - height * 0.32), egui::pos2(x, rect.center().y + height * 0.32)],
        Stroke::new(1.0, th.p.border),
    );
}

pub fn swatch(ui: &mut Ui, color: Color32, selected: bool, th: &Theme, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    ui.painter().circle_filled(rect.center(), size * 0.36, color);
    if selected {
        ui.painter().circle_stroke(rect.center(), size * 0.46, Stroke::new(1.6, th.p.text));
    } else if resp.hovered() {
        ui.painter().circle_stroke(rect.center(), size * 0.46, Stroke::new(1.2, th.p.text_muted));
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// A styled single-line text field. Returns the egui Response.
pub fn text_field(ui: &mut Ui, value: &mut String, hint: &str, width: f32, th: &Theme) -> Response {
    let frame = egui::Frame::new()
        .fill(th.p.bg)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(8, 5));
    frame
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(hint)
                    .desired_width(width)
                    .frame(false)
                    .font(FontId::proportional(13.0))
                    .text_color(th.p.text),
            )
        })
        .inner
}

/// Tiny pill label (e.g. "LIVE", "PAPER", "OVERLAY").
pub fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font(10.0, true), fg);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 12.0, 17.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font(10.0, true), fg);
}

/// Text label helper that avoids egui's default body sizing.
pub fn label(ui: &mut Ui, text: &str, size: f32, bold: bool, color: Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text).font(font(size, bold)).color(color)).selectable(false));
}
