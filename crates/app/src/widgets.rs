//! Small immediate-mode widget kit with fully custom painting, used everywhere in the app.
//! Styled after modern trading terminals: borderless icon buttons, flat text tabs,
//! off-white primary text on #131722 panels and a single blue accent.

use crate::icons::{paint_icon, Icon};
use crate::theme::{font, with_alpha, Theme};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Response, Sense, Stroke, Ui,
};
use rchart_data::SymbolInfo;

/// Background for a borderless text/tab button.
pub fn tab_bg(hovered: bool, active: bool, enabled: bool, th: &Theme) -> Color32 {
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

pub fn btn_w(
    ui: &mut Ui,
    label: &str,
    min_w: f32,
    active: bool,
    enabled: bool,
    th: &Theme,
) -> Response {
    btn_ex(ui, label, min_w, 24.0, 11.5, active, enabled, th)
}

pub fn btn_small(ui: &mut Ui, label: &str, active: bool, enabled: bool, th: &Theme) -> Response {
    btn_ex(ui, label, 0.0, 22.0, 11.0, active, enabled, th)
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
        .layout_no_wrap(label.to_owned(), font(size, active), th.p.text_muted);
    let w = (galley.size().x + 16.0).max(min_w);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), sense);
    let hovered = enabled && resp.hovered();
    let bg = if !enabled {
        with_alpha(th.p.panel_alt, 0.5)
    } else if active {
        th.p.selected
    } else if hovered {
        th.p.hover
    } else {
        th.p.panel_alt
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    let fg = if !enabled {
        th.p.text_faint
    } else if active {
        th.p.sel_text
    } else if hovered {
        th.p.text
    } else {
        th.p.text
    };
    let bold = active || hovered;
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font(size, bold),
        fg,
    );
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Flat borderless text button for tab bars / toolbars (TradingView-like).
pub fn text_btn(ui: &mut Ui, label: &str, active: bool, enabled: bool, th: &Theme) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(12.0, active), th.p.text_muted);
    let w = galley.size().x + 16.0;
    let h = 28.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), sense);
    let hovered = enabled && resp.hovered();
    let bg = tab_bg(hovered, active, enabled, th);
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    }
    let fg = if !enabled {
        th.p.text_faint
    } else if active {
        th.p.sel_text
    } else if hovered {
        th.p.text
    } else {
        th.p.text_muted
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font(12.0, active),
        fg,
    );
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
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), sense);
    let hovered = enabled && resp.hovered();
    let (bg, fg) = if !enabled {
        (Color32::TRANSPARENT, th.p.text_faint)
    } else if active {
        (th.p.selected, th.p.accent)
    } else if hovered {
        (th.p.hover, th.p.text)
    } else {
        (Color32::TRANSPARENT, th.p.text_muted)
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    }
    let icon_rect = egui::Rect::from_center_size(rect.center(), vec2(size * 0.56, size * 0.56));
    let bg_knock = if bg == Color32::TRANSPARENT {
        th.p.panel
    } else {
        bg
    };
    paint_icon(
        ui.painter(),
        icon,
        icon_rect,
        fg,
        bg_knock,
        (size * 0.055).clamp(1.2, 1.8),
    );
    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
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
        .layout_no_wrap(label.to_owned(), font(12.0, active), Color32::WHITE);
    let w = galley.size().x + 34.0;
    let h = 26.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), sense);
    let hovered = enabled && resp.hovered();
    let bg = if !enabled {
        Color32::TRANSPARENT
    } else if active {
        th.p.accent
    } else if hovered {
        th.p.hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    }
    let fg = if !enabled {
        th.p.text_faint
    } else if active {
        Color32::WHITE
    } else if hovered {
        th.p.text
    } else {
        th.p.text_muted
    };
    let irect =
        egui::Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(15.0, 15.0));
    paint_icon(
        ui.painter(),
        icon,
        irect,
        fg,
        if bg == Color32::TRANSPARENT {
            th.p.panel
        } else {
            bg
        },
        1.35,
    );
    ui.painter().text(
        pos2(rect.left() + 30.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(12.0, active),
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
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), sense);
    let fill2 = if !enabled {
        Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 70)
    } else if resp.hovered() {
        lighten(fill, 0.10)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill2);
    let tc = if enabled {
        text_color
    } else {
        Color32::from_rgba_unmultiplied(text_color.r(), text_color.g(), text_color.b(), 120)
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font(13.0, true),
        tc,
    );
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
    ui.painter()
        .rect_filled(rect, CornerRadius::same(0), th.p.border);
}

/// Vertical separator inside a horizontal layout.
pub fn vsep(ui: &mut Ui, th: &Theme, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, height), Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [
            pos2(x, rect.center().y - height * 0.30),
            pos2(x, rect.center().y + height * 0.30),
        ],
        Stroke::new(1.0, th.p.border),
    );
}

/// Thin vertical divider without allocating much horizontal space.
pub fn divider(ui: &mut Ui, th: &Theme, height: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [
            pos2(x, rect.center().y - height * 0.30),
            pos2(x, rect.center().y + height * 0.30),
        ],
        Stroke::new(1.0, th.p.border),
    );
}

pub fn swatch(ui: &mut Ui, color: Color32, selected: bool, th: &Theme, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    ui.painter()
        .circle_filled(rect.center(), size * 0.36, color);
    if selected {
        ui.painter()
            .circle_stroke(rect.center(), size * 0.46, Stroke::new(1.6, th.p.text));
    } else if resp.hovered() {
        ui.painter().circle_stroke(
            rect.center(),
            size * 0.46,
            Stroke::new(1.2, th.p.text_muted),
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// A styled single-line text field. Returns the egui Response.
pub fn text_field(ui: &mut Ui, value: &mut String, hint: &str, width: f32, th: &Theme) -> Response {
    let frame = egui::Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(9, 6));
    frame
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(egui::RichText::new(hint).color(th.p.text_faint))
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
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font(10.0, true), fg);
    let (rect, _) = ui.allocate_exact_size(vec2(galley.size().x + 12.0, 17.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font(10.0, true),
        fg,
    );
}

/// Text label helper that avoids egui's default body sizing.
pub fn label(ui: &mut Ui, text: &str, size: f32, bold: bool, color: Color32) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(font(size, bold))
                .color(color),
        )
        .selectable(false),
    );
}

/// Shorten `text` with an ellipsis so it fits within `max_w` pixels at `font_id`.
pub fn truncate_to_width(p: &egui::Painter, text: &str, font_id: FontId, max_w: f32) -> String {
    if max_w <= 0.0 {
        return String::new();
    }
    if p.layout_no_wrap(text.to_owned(), font_id.clone(), Color32::WHITE)
        .size()
        .x
        <= max_w
    {
        return text.to_owned();
    }
    let mut out: Vec<char> = text.chars().collect();
    while !out.is_empty() {
        out.pop();
        let candidate = format!("{}…", out.iter().collect::<String>().trim_end());
        if p.layout_no_wrap(candidate.clone(), font_id.clone(), Color32::WHITE)
            .size()
            .x
            <= max_w
        {
            return candidate;
        }
    }
    "…".to_string()
}

/// Round instrument badge colour + monogram, shared by watchlist, search, legend and details.
pub fn badge_colors(info: &SymbolInfo) -> (Color32, String) {
    let src = info.ticker();
    let mut h: u64 = 1469598103934665603;
    for b in src.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    let palette: &[u32] = match info.class.as_str() {
        "stocks" => &[0x3a4152, 0x364457, 0x4a4034, 0x2f4038, 0x43394e, 0x37474f],
        "forex" => &[0x1e88e5, 0x1976d2, 0x00897b, 0x3949ab, 0x0288d1],
        "indices" => &[0x7e57c2, 0x5e35b1, 0x6a4fbf],
        "commodities" => &[0xc9971c, 0xb8860b, 0x8d7b4a, 0x607d8b],
        _ => &[
            0xf7931a, 0x627eea, 0x26a69a, 0xab47bc, 0x29b6f6, 0xef5350, 0xffb300, 0x8d6e63,
        ],
    };
    let c = palette[(h as usize) % palette.len()];
    let col = Color32::from_rgb(
        ((c >> 16) & 0xff) as u8,
        ((c >> 8) & 0xff) as u8,
        (c & 0xff) as u8,
    );
    let mut letters: String = src
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_ascii_uppercase();
    if letters.is_empty() {
        letters = "?".to_string();
    }
    (col, letters)
}

/// Paint the circular instrument avatar used across panels.
pub fn paint_symbol_badge(p: &egui::Painter, center: egui::Pos2, radius: f32, info: &SymbolInfo) {
    let (col, letters) = badge_colors(info);
    p.circle_filled(center, radius, col);
    p.text(
        center,
        Align2::CENTER_CENTER,
        letters,
        font((radius * 0.78).max(7.5), true),
        Color32::from_rgb(255, 255, 255),
    );
}

/// Small painted chevron (down-pointing caret) used by selectors and section headers.
pub fn paint_chevron_down(
    p: &egui::Painter,
    center: egui::Pos2,
    half_w: f32,
    color: Color32,
    stroke_w: f32,
) {
    let s = Stroke::new(stroke_w, color);
    let h = half_w * 0.55;
    p.line_segment(
        [
            pos2(center.x - half_w, center.y - h * 0.5),
            pos2(center.x, center.y + h * 0.75),
        ],
        s,
    );
    p.line_segment(
        [
            pos2(center.x + half_w, center.y - h * 0.5),
            pos2(center.x, center.y + h * 0.75),
        ],
        s,
    );
}
