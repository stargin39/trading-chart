//! Colour system and egui style integration for RustChart.
//! Dark palette mirrors the classic TradingView dark terminal: #131722 canvas,
//! #2a2e39 borders, #d1d4dc text, #2962ff accent, #26a69a / #ef5350 candles.

use egui::{Color32, Context, FontFamily, FontId, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Debug)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub panel_alt: Color32,
    pub elevated: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub up: Color32,
    pub down: Color32,
    pub warning: Color32,
    pub hover: Color32,
    pub selected: Color32,
    /// Foreground colour on top of a `selected` background.
    pub sel_text: Color32,
    pub chart_bg: Color32,
    pub grid: Color32,
    pub crosshair: Color32,
    pub axis_text: Color32,
    pub tooltip_bg: Color32,
    pub buy: Color32,
    pub sell: Color32,
}

pub fn hex(s: &str) -> Color32 {
    let s = s.trim_start_matches('#');
    let parse = |i: usize| -> u8 {
        s.get(i..i + 2)
            .and_then(|x| u8::from_str_radix(x, 16).ok())
            .unwrap_or(0)
    };
    match s.len() {
        6 => Color32::from_rgb(parse(0), parse(2), parse(4)),
        8 => Color32::from_rgba_unmultiplied(parse(0), parse(2), parse(4), parse(6)),
        _ => Color32::from_rgb(140, 140, 140),
    }
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            bg: hex("#131722"),
            panel: hex("#131722"),
            panel_alt: hex("#1e222d"),
            elevated: hex("#1e222d"),
            border: hex("#2a2e39"),
            text: hex("#d1d4dc"),
            text_muted: hex("#8a8f9c"),
            text_faint: hex("#5d606b"),
            accent: hex("#2962ff"),
            accent_hover: hex("#1e53e5"),
            up: hex("#26a69a"),
            down: hex("#ef5350"),
            warning: hex("#ff9800"),
            hover: hex("#1e222d"),
            selected: hex("#2a2e39"),
            sel_text: hex("#ffffff"),
            chart_bg: hex("#131722"),
            grid: hex("#1e222d"),
            crosshair: hex("#758696"),
            axis_text: hex("#b2b5be"),
            tooltip_bg: hex("#1e222d"),
            buy: hex("#26a69a"),
            sell: hex("#ef5350"),
        }
    }

    pub fn light() -> Self {
        Self {
            bg: hex("#ffffff"),
            panel: hex("#ffffff"),
            panel_alt: hex("#f0f3fa"),
            elevated: hex("#ffffff"),
            border: hex("#e0e3eb"),
            text: hex("#131722"),
            text_muted: hex("#787b86"),
            text_faint: hex("#b2b5be"),
            accent: hex("#2962ff"),
            accent_hover: hex("#1e53e5"),
            up: hex("#26a69a"),
            down: hex("#ef5350"),
            warning: hex("#ff9800"),
            hover: hex("#f0f3fa"),
            selected: hex("#e3effd"),
            sel_text: hex("#2962ff"),
            chart_bg: hex("#ffffff"),
            grid: hex("#f0f3fa"),
            crosshair: hex("#9598a1"),
            axis_text: hex("#787b86"),
            tooltip_bg: hex("#ffffff"),
            buy: hex("#26a69a"),
            sell: hex("#ef5350"),
        }
    }

    pub fn is_dark(&self) -> bool {
        self.panel.r() < 128
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    pub p: Palette,
}

impl Theme {
    pub fn from_mode(mode: ThemeMode) -> Self {
        let p = match mode {
            ThemeMode::Dark => Palette::dark(),
            ThemeMode::Light => Palette::light(),
        };
        Self { mode, p }
    }

    pub fn toggle(&mut self) {
        *self = Self::from_mode(match self.mode {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        });
    }

    pub fn dir_color(&self, up: bool) -> Color32 {
        if up {
            self.p.up
        } else {
            self.p.down
        }
    }

    /// Palette used for indicator plots (TradingView-like plot colours).
    pub fn indicator_palette(&self) -> [Color32; 8] {
        [
            hex("#2962ff"),
            hex("#ff9800"),
            hex("#f23645"),
            hex("#089981"),
            hex("#9c27b0"),
            hex("#f7d154"),
            hex("#00bcd4"),
            hex("#e91e63"),
        ]
    }

    pub fn indicator_color(&self, idx: usize) -> Color32 {
        let pal = self.indicator_palette();
        pal[idx % pal.len()]
    }

    /// Push theme colours into egui's style (text edits, combo boxes, menus, tooltips, windows).
    pub fn apply(&self, ctx: &Context) {
        let p = &self.p;
        let mut style = (*ctx.style()).clone();
        let mut v = match self.mode {
            ThemeMode::Dark => egui::Visuals::dark(),
            ThemeMode::Light => egui::Visuals::light(),
        };
        v.panel_fill = p.panel;
        v.window_fill = p.panel_alt;
        v.window_stroke = Stroke::new(1.0, p.border);
        v.extreme_bg_color = p.panel_alt;
        v.faint_bg_color = p.panel_alt;
        v.code_bg_color = p.panel_alt;
        v.override_text_color = Some(p.text);
        v.hyperlink_color = p.accent;
        v.warn_fg_color = p.warning;
        v.error_fg_color = p.down;
        v.selection.bg_fill = p.accent.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, p.accent);
        v.widgets.noninteractive.bg_fill = p.panel;
        v.widgets.noninteractive.weak_bg_fill = p.panel;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.inactive.bg_fill = p.panel_alt;
        v.widgets.inactive.weak_bg_fill = p.panel_alt;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.hovered.bg_fill = p.hover;
        v.widgets.hovered.weak_bg_fill = p.hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.active.bg_fill = p.selected;
        v.widgets.active.weak_bg_fill = p.selected;
        v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.0, p.sel_text);
        v.widgets.open.bg_fill = p.selected;
        v.widgets.open.weak_bg_fill = p.selected;
        v.window_shadow = egui::epaint::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(if p.is_dark() { 120 } else { 40 }),
        };
        v.popup_shadow = v.window_shadow;
        style.visuals = v;
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.scroll.bar_width = 6.0;
        ctx.set_style(style);
    }
}

pub fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(size, bold_family())
}

/// Blend `fg` over `bg` with the given alpha (0..1).
pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0) as u8)
}

/// Parse a drawing colour string ("#RRGGBB" or "#RRGGBBAA") to Color32.
pub fn parse_color(s: &str) -> Color32 {
    hex(s)
}

/// Colour string with alpha appended for fills.
pub fn fill_from(color: &str, alpha: u8) -> Color32 {
    let c = hex(color);
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}
