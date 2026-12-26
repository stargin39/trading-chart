//! Colour system and egui style integration for RustChart.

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
        s.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0)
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
            bg: hex("#0e1116"),
            panel: hex("#131722"),
            panel_alt: hex("#1c2128"),
            elevated: hex("#1f2430"),
            border: hex("#2a2e39"),
            text: hex("#d1d4dc"),
            text_muted: hex("#8792a1"),
            text_faint: hex("#59606d"),
            accent: hex("#2962ff"),
            accent_hover: hex("#4a78f5"),
            up: hex("#26a69a"),
            down: hex("#ef5350"),
            warning: hex("#ffd60a"),
            hover: hex("#1f2430"),
            selected: hex("#2a4a9e"),
            chart_bg: hex("#0e1116"),
            grid: hex("#22252e"),
            crosshair: hex("#717887"),
            axis_text: hex("#8792a1"),
            tooltip_bg: hex("#1f2430"),
            buy: hex("#26a69a"),
            sell: hex("#ef5350"),
        }
    }

    pub fn light() -> Self {
        Self {
            bg: hex("#f0f3f8"),
            panel: hex("#ffffff"),
            panel_alt: hex("#f7f9fc"),
            elevated: hex("#ffffff"),
            border: hex("#d9dee6"),
            text: hex("#292f38"),
            text_muted: hex("#607080"),
            text_faint: hex("#909db1"),
            accent: hex("#2196f3"),
            accent_hover: hex("#0d8bf2"),
            up: hex("#1b5e20"),
            down: hex("#c62828"),
            warning: hex("#f57c00"),
            hover: hex("#e8eaf6"),
            selected: hex("#c5cae9"),
            chart_bg: hex("#ffffff"),
            grid: hex("#e1e5ea"),
            crosshair: hex("#788499"),
            axis_text: hex("#607080"),
            tooltip_bg: hex("#21242d"),
            buy: hex("#1b5e20"),
            sell: hex("#c62828"),
        }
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
        if up { self.p.up } else { self.p.down }
    }

    /// Palette used for indicator plots (indexed by colour slot).
    pub fn indicator_palette(&self) -> [Color32; 8] {
        [
            hex("#4c8dff"),
            hex("#ff9f43"),
            hex("#f6465d"),
            hex("#1fc7a0"),
            hex("#b388ff"),
            hex("#f7d154"),
            hex("#22d3ee"),
            hex("#ff6fb5"),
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
        v.extreme_bg_color = p.bg;
        v.faint_bg_color = p.panel_alt;
        v.code_bg_color = p.bg;
        v.override_text_color = Some(p.text);
        v.hyperlink_color = p.accent;
        v.warn_fg_color = p.warning;
        v.error_fg_color = p.down;
        v.selection.bg_fill = p.selected;
        v.selection.stroke = Stroke::new(1.0, p.accent);
        v.widgets.noninteractive.bg_fill = p.panel;
        v.widgets.noninteractive.weak_bg_fill = p.panel;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.inactive.bg_fill = p.elevated;
        v.widgets.inactive.weak_bg_fill = p.panel_alt;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.hovered.bg_fill = p.hover;
        v.widgets.hovered.weak_bg_fill = p.hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.active.bg_fill = p.selected;
        v.widgets.active.weak_bg_fill = p.selected;
        v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.open.bg_fill = p.selected;
        v.widgets.open.weak_bg_fill = p.selected;
        v.window_shadow = egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        v.popup_shadow = v.window_shadow;
        style.visuals = v;
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.scroll.bar_width = 8.0;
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
