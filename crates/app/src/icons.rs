//! Hand-drawn vector icons (original, rendered with egui shapes) so the app has no
//! external icon assets and no emoji-font dependency.

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Crosshair,
    TrendLine,
    Ray,
    ExtendedLine,
    HorizontalLine,
    VerticalLine,
    Channel,
    Pitchfork,
    Rectangle,
    Ellipse,
    Fib,
    Text,
    Arrow,
    Measure,
    Long,
    Short,
    Brush,
    Magnet,
    Lock,
    Unlock,
    Eye,
    EyeOff,
    Trash,
    Undo,
    Redo,
    Camera,
    Settings,
    Moon,
    Sun,
    Search,
    Star,
    StarFilled,
    Plus,
    Close,
    PanelRight,
    Fullscreen,
    Play,
    Pause,
    StepForward,
    Replay,
    Bell,
    Help,
    Paper,
    Dot,
    TrashAll,
    Target,
    MagnetOff,
    Save,
}

fn arc_points(center: Pos2, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let t = a0 + (a1 - a0) * (i as f32 / n as f32);
            pos2(center.x + t.cos() * rx, center.y + t.sin() * ry)
        })
        .collect()
}

/// Paint `icon` centred inside `rect`. `color` is the glyph colour; `bg` is used for
/// knocked-out details (e.g. the crescent moon).
pub fn paint_icon(painter: &Painter, icon: Icon, rect: Rect, color: Color32, bg: Color32, sw: f32) {
    let r = rect.width().min(rect.height());
    let c = rect.center();
    let p = |x: f32, y: f32| -> Pos2 {
        pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height())
    };
    let stroke = Stroke::new(sw.max(1.0), color);
    let line = |a: Pos2, b: Pos2| painter.line_segment([a, b], stroke);
    let circle = |center: Pos2, rad: f32, s: Stroke| painter.circle_stroke(center, rad, s);

    match icon {
        Icon::Crosshair => {
            let rad = r * 0.22;
            circle(c, rad, stroke);
            line(p(0.5, 0.06), p(0.5, 0.5 - 0.22));
            line(p(0.5, 0.5 + 0.22), p(0.5, 0.94));
            line(p(0.06, 0.5), p(0.5 - 0.22, 0.5));
            line(p(0.5 + 0.22, 0.5), p(0.94, 0.5));
        }
        Icon::TrendLine => {
            let a = p(0.16, 0.80);
            let b = p(0.84, 0.22);
            line(a, b);
            painter.circle_filled(a, r * 0.075, color);
            painter.circle_filled(b, r * 0.075, color);
        }
        Icon::Ray => {
            let a = p(0.16, 0.80);
            let b = p(0.80, 0.26);
            line(a, b);
            painter.circle_filled(a, r * 0.075, color);
            line(b, p(0.66, 0.25));
            line(b, p(0.80, 0.42));
        }
        Icon::ExtendedLine => {
            line(p(0.10, 0.86), p(0.90, 0.14));
            painter.circle_filled(p(0.36, 0.63), r * 0.07, color);
            painter.circle_filled(p(0.64, 0.37), r * 0.07, color);
        }
        Icon::HorizontalLine => {
            line(p(0.10, 0.5), p(0.90, 0.5));
            painter.circle_filled(c, r * 0.11, color);
        }
        Icon::VerticalLine => {
            line(p(0.5, 0.10), p(0.5, 0.90));
            painter.circle_filled(c, r * 0.11, color);
        }
        Icon::Channel => {
            line(p(0.14, 0.66), p(0.62, 0.18));
            line(p(0.38, 0.84), p(0.86, 0.36));
            // light hatch to suggest the channel body
            let hatch = Stroke::new((sw * 0.8).max(1.0), Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110));
            painter.line_segment([p(0.28, 0.62), p(0.62, 0.62)], hatch);
            painter.line_segment([p(0.40, 0.46), p(0.74, 0.46)], hatch);
        }
        Icon::Pitchfork => {
            line(p(0.20, 0.80), p(0.28, 0.30));
            line(p(0.50, 0.80), p(0.50, 0.30));
            line(p(0.80, 0.80), p(0.72, 0.30));
            line(p(0.20, 0.80), p(0.80, 0.80));
        }
        Icon::Rectangle => {
            let rr = Rect::from_min_max(p(0.16, 0.26), p(0.84, 0.74));
            painter.rect_stroke(rr, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
        }
        Icon::Ellipse => {
            let pts = arc_points(c, r * 0.34, r * 0.30, 0.0, std::f32::consts::TAU, 36);
            painter.add(Shape::closed_line(pts, stroke));
        }
        Icon::Fib => {
            for (i, y) in [0.20f32, 0.40, 0.60, 0.80].iter().enumerate() {
                let right = if i % 2 == 0 { 0.86 } else { 0.74 };
                line(p(0.14, *y), p(right, *y));
            }
            line(p(0.14, 0.20), p(0.14, 0.80));
        }
        Icon::Text => {
            line(p(0.22, 0.22), p(0.78, 0.22));
            line(p(0.5, 0.22), p(0.5, 0.80));
            line(p(0.38, 0.80), p(0.62, 0.80));
        }
        Icon::Arrow => {
            line(p(0.20, 0.80), p(0.80, 0.24));
            line(p(0.80, 0.24), p(0.56, 0.24));
            line(p(0.80, 0.24), p(0.80, 0.48));
        }
        Icon::Measure => {
            line(p(0.16, 0.5), p(0.84, 0.5));
            line(p(0.16, 0.34), p(0.16, 0.66));
            line(p(0.84, 0.34), p(0.84, 0.66));
            line(p(0.36, 0.42), p(0.36, 0.58));
            line(p(0.52, 0.42), p(0.52, 0.58));
            line(p(0.68, 0.42), p(0.68, 0.58));
        }
        Icon::Long => {
            let rr = Rect::from_min_max(p(0.36, 0.18), p(0.86, 0.66));
            painter.rect_stroke(rr, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            line(p(0.16, 0.86), p(0.36, 0.66));
            line(p(0.36, 0.66), p(0.36, 0.86));
            line(p(0.36, 0.66), p(0.16, 0.66));
        }
        Icon::Short => {
            let rr = Rect::from_min_max(p(0.14, 0.34), p(0.64, 0.82));
            painter.rect_stroke(rr, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            line(p(0.64, 0.34), p(0.86, 0.14));
            line(p(0.86, 0.14), p(0.86, 0.36));
            line(p(0.86, 0.14), p(0.64, 0.14));
        }
        Icon::Brush => {
            let pts = arc_points(pos2(c.x - r * 0.12, c.y), r * 0.28, r * 0.26, 2.2, 6.4, 16);
            painter.add(Shape::line(pts, stroke));
            line(p(0.70, 0.22), p(0.86, 0.38));
            line(p(0.52, 0.70), p(0.78, 0.30));
        }
        Icon::Magnet | Icon::MagnetOff => {
            let pts = arc_points(pos2(c.x, c.y - r * 0.04), r * 0.28, r * 0.28, 0.0, std::f32::consts::PI, 18);
            painter.add(Shape::line(pts, stroke));
            line(p(0.22, 0.46), p(0.22, 0.78));
            line(p(0.78, 0.46), p(0.78, 0.78));
            if icon == Icon::Magnet {
                let tip = Stroke::new(sw * 2.2, color);
                painter.line_segment([p(0.22, 0.78), p(0.22, 0.68)], tip);
                painter.line_segment([p(0.78, 0.78), p(0.78, 0.68)], tip);
            } else {
                line(p(0.14, 0.86), p(0.86, 0.14));
            }
        }
        Icon::Lock | Icon::Unlock => {
            let body = Rect::from_min_max(p(0.24, 0.46), p(0.76, 0.86));
            painter.rect_stroke(body, egui::CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            let shackle = if icon == Icon::Lock {
                arc_points(pos2(c.x, rect.top() + 0.48 * rect.height()), r * 0.17, r * 0.20, std::f32::consts::PI, std::f32::consts::TAU, 14)
            } else {
                let mut pts = arc_points(pos2(rect.left() + 0.33 * rect.width(), rect.top() + 0.48 * rect.height()), r * 0.17, r * 0.20, std::f32::consts::PI, std::f32::consts::TAU, 14);
                pts.insert(0, p(0.16, 0.48));
                pts
            };
            painter.add(Shape::line(shackle, stroke));
            painter.circle_filled(c, r * 0.06, color);
        }
        Icon::Eye | Icon::EyeOff => {
            let upper = arc_points(pos2(c.x, c.y + r * 0.20), r * 0.40, r * 0.36, -std::f32::consts::FRAC_PI_2 - 0.9, -std::f32::consts::FRAC_PI_2 + 0.9 + std::f32::consts::PI - 0.0001 + 0.9 - 0.9 + 0.0, 18);
            // simpler: draw two arcs forming an almond
            let a = arc_points(c, r * 0.42, r * 0.28, std::f32::consts::PI + 0.5, std::f32::consts::TAU - 0.5, 16);
            let b = arc_points(c, r * 0.42, r * 0.28, 0.5, std::f32::consts::PI - 0.5, 16);
            let _ = upper;
            painter.add(Shape::line(a, stroke));
            painter.add(Shape::line(b, stroke));
            if icon == Icon::Eye {
                circle(c, r * 0.11, stroke);
                painter.circle_filled(c, r * 0.05, color);
            } else {
                line(p(0.14, 0.84), p(0.86, 0.16));
            }
        }
        Icon::Trash | Icon::TrashAll => {
            line(p(0.16, 0.26), p(0.84, 0.26));
            line(p(0.38, 0.26), p(0.42, 0.16));
            line(p(0.62, 0.26), p(0.58, 0.16));
            line(p(0.42, 0.16), p(0.58, 0.16));
            let can = Rect::from_min_max(p(0.24, 0.30), p(0.76, 0.86));
            painter.rect_stroke(can, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            line(p(0.42, 0.40), p(0.42, 0.74));
            line(p(0.58, 0.40), p(0.58, 0.74));
            if icon == Icon::TrashAll {
                line(p(0.08, 0.14), p(0.92, 0.92));
            }
        }
        Icon::Undo | Icon::Redo => {
            let mirror = icon == Icon::Redo;
            let mx = |x: f32| if mirror { 1.0 - x } else { x };
            let pts = arc_points(pos2(rect.left() + 0.52 * rect.width(), rect.top() + 0.58 * rect.height()), r * 0.28, r * 0.26, -std::f32::consts::FRAC_PI_2 * 0.2, std::f32::consts::PI * 0.95, 16);
            let pts: Vec<Pos2> = pts.into_iter().map(|q| pos2(rect.left() + mx((q.x - rect.left()) / rect.width()) * rect.width(), q.y)).collect();
            painter.add(Shape::line(pts, stroke));
            let tip = p(mx(0.24), 0.34);
            line(tip, p(mx(0.24), 0.58));
            line(tip, p(mx(0.46), 0.46));
        }
        Icon::Camera => {
            let body = Rect::from_min_max(p(0.12, 0.30), p(0.88, 0.80));
            painter.rect_stroke(body, egui::CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            let bump = Rect::from_min_max(p(0.34, 0.20), p(0.62, 0.32));
            painter.rect_stroke(bump, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            circle(c, r * 0.14, stroke);
        }
        Icon::Settings => {
            circle(c, r * 0.17, stroke);
            circle(c, r * 0.33, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([c + d * r * 0.33, c + d * r * 0.42], stroke);
            }
        }
        Icon::Moon => {
            painter.circle_filled(c, r * 0.34, color);
            painter.circle_filled(c + vec2(r * 0.16, -r * 0.12), r * 0.30, bg);
        }
        Icon::Sun => {
            circle(c, r * 0.17, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([c + d * r * 0.26, c + d * r * 0.40], stroke);
            }
        }
        Icon::Search => {
            let cc = p(0.44, 0.44);
            circle(cc, r * 0.25, stroke);
            line(p(0.62, 0.62), p(0.86, 0.86));
        }
        Icon::Star | Icon::StarFilled => {
            let mut pts = Vec::with_capacity(10);
            let center = p(0.5, 0.52);
            for i in 0..10 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let rad = if i % 2 == 0 { r * 0.38 } else { r * 0.17 };
                pts.push(center + vec2(a.cos(), a.sin()) * rad);
            }
            if icon == Icon::StarFilled {
                painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            } else {
                painter.add(Shape::closed_line(pts, stroke));
            }
        }
        Icon::Plus => {
            line(p(0.5, 0.2), p(0.5, 0.8));
            line(p(0.2, 0.5), p(0.8, 0.5));
        }
        Icon::Close => {
            line(p(0.22, 0.22), p(0.78, 0.78));
            line(p(0.78, 0.22), p(0.22, 0.78));
        }
        Icon::PanelRight => {
            let body = Rect::from_min_max(p(0.12, 0.18), p(0.88, 0.82));
            painter.rect_stroke(body, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            line(p(0.64, 0.18), p(0.64, 0.82));
            let fill = Rect::from_min_max(p(0.64, 0.18), p(0.88, 0.82));
            painter.rect_filled(fill, egui::CornerRadius::same(1), Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 70));
        }
        Icon::Fullscreen => {
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = p(0.5 + sx * 0.32, 0.5 + sy * 0.32);
                painter.line_segment([corner, corner - vec2(sx * r * 0.18, 0.0)], stroke);
                painter.line_segment([corner, corner - vec2(0.0, sy * r * 0.18)], stroke);
            }
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(vec![p(0.3, 0.2), p(0.3, 0.8), p(0.8, 0.5)], color, Stroke::NONE));
        }
        Icon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(0.28, 0.22), p(0.42, 0.78)), egui::CornerRadius::same(1), color);
            painter.rect_filled(Rect::from_min_max(p(0.58, 0.22), p(0.72, 0.78)), egui::CornerRadius::same(1), color);
        }
        Icon::StepForward => {
            painter.add(Shape::convex_polygon(vec![p(0.22, 0.22), p(0.22, 0.78), p(0.66, 0.5)], color, Stroke::NONE));
            painter.rect_filled(Rect::from_min_max(p(0.70, 0.22), p(0.80, 0.78)), egui::CornerRadius::same(1), color);
        }
        Icon::Replay => {
            let pts = arc_points(c, r * 0.30, r * 0.30, -0.4, std::f32::consts::TAU - 0.9, 26);
            painter.add(Shape::line(pts, stroke));
            let tip = p(0.74, 0.26);
            line(tip, p(0.60, 0.24));
            line(tip, p(0.74, 0.40));
        }
        Icon::Bell => {
            let pts = vec![
                p(0.22, 0.72),
                p(0.28, 0.62),
                p(0.30, 0.44),
                p(0.38, 0.28),
                p(0.5, 0.20),
                p(0.62, 0.28),
                p(0.70, 0.44),
                p(0.72, 0.62),
                p(0.78, 0.72),
            ];
            painter.add(Shape::closed_line(pts, stroke));
            painter.circle_filled(p(0.5, 0.83), r * 0.07, color);
        }
        Icon::Help => {
            circle(c, r * 0.36, stroke);
            painter.text(c, egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(r * 0.55), color);
        }
        Icon::Paper => {
            let body = Rect::from_min_max(p(0.10, 0.26), p(0.90, 0.74));
            painter.rect_stroke(body, egui::CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            circle(c, r * 0.14, stroke);
            line(p(0.22, 0.40), p(0.34, 0.40));
            line(p(0.22, 0.60), p(0.34, 0.60));
        }
        Icon::Dot => {
            painter.circle_filled(c, r * 0.22, color);
        }
        Icon::Target => {
            circle(c, r * 0.32, stroke);
            circle(c, r * 0.14, stroke);
            painter.circle_filled(c, r * 0.05, color);
        }
        Icon::Save => {
            let body = Rect::from_min_max(p(0.16, 0.16), p(0.84, 0.84));
            painter.rect_stroke(body, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            let slot = Rect::from_min_max(p(0.32, 0.16), p(0.68, 0.40));
            painter.rect_stroke(slot, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            let door = Rect::from_min_max(p(0.30, 0.54), p(0.70, 0.84));
            painter.rect_stroke(door, egui::CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
        }
    }
}

/// RustChart brand mark: rounded tile with three candlesticks.
pub fn paint_logo(painter: &Painter, rect: Rect, accent: Color32, up: Color32, down: Color32) {
    painter.rect_filled(rect, egui::CornerRadius::same(7), accent);
    let r = rect.width().min(rect.height());
    let p = |x: f32, y: f32| -> Pos2 {
        pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height())
    };
    let white = Color32::from_rgb(255, 255, 255);
    let wick = Stroke::new((r * 0.055).max(1.0), white);
    // three candles of different heights
    for (cx, lo, hi, body_lo, body_hi) in [
        (0.28f32, 0.62f32, 0.84f32, 0.68f32, 0.80f32),
        (0.52f32, 0.34f32, 0.70f32, 0.40f32, 0.62f32),
        (0.74f32, 0.16f32, 0.52f32, 0.22f32, 0.44f32),
    ] {
        painter.line_segment([p(cx, lo), p(cx, hi)], wick);
        let body = Rect::from_min_max(p(cx - 0.065, body_lo), p(cx + 0.065, body_hi));
        painter.rect_filled(body, egui::CornerRadius::same(1), white);
    }
    let _ = (up, down);
}

/// Tooltip helper text for an icon button.
pub fn icon_tooltip(icon: Icon) -> &'static str {
    match icon {
        Icon::Camera => "Take a snapshot (PNG)",
        Icon::Settings => "Chart settings",
        Icon::Moon | Icon::Sun => "Toggle light / dark theme",
        Icon::Fullscreen => "Toggle fullscreen",
        Icon::PanelRight => "Toggle watchlist sidebar",
        Icon::Save => "Save layout",
        Icon::Help => "Keyboard shortcuts",
        _ => "",
    }
}
