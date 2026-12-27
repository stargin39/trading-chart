//! Hand-drawn vector icons (original, rendered with egui shapes) so the app has no
//! external icon assets and no emoji-font dependency.

use egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Crosshair,
    TrendLine,
    Ray,
    ExtendedLine,
    HorizontalLine,
    HorizontalRay,
    VerticalLine,
    Channel,
    Pitchfork,
    Rectangle,
    Ellipse,
    Triangle,
    Fib,
    FibExtension,
    FibChannel,
    GannFan,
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
    Calculator,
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

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Paint `icon` centred inside `rect`. `color` is the glyph colour; `bg` is used for
/// knocked-out details (e.g. the crescent moon).
pub fn paint_icon(painter: &Painter, icon: Icon, rect: Rect, color: Color32, bg: Color32, sw: f32) {
    let r = rect.width().min(rect.height());
    let c = rect.center();
    let p = |x: f32, y: f32| -> Pos2 {
        pos2(
            rect.left() + x * rect.width(),
            rect.top() + y * rect.height(),
        )
    };
    let sw = sw.max(1.0);
    let stroke = Stroke::new(sw, color);
    let thin = Stroke::new((sw * 0.8).max(1.0), alpha(color, 0.72));
    let line = |a: Pos2, b: Pos2| painter.line_segment([a, b], stroke);
    let thin_line = |a: Pos2, b: Pos2| painter.line_segment([a, b], thin);
    let circle = |center: Pos2, rad: f32, s: Stroke| painter.circle_stroke(center, rad, s);
    let dot = |center: Pos2, rad: f32| painter.circle_filled(center, rad, color);
    let handle = |center: Pos2, rad: f32| {
        painter.circle_filled(center, rad, bg);
        painter.circle_stroke(center, rad, Stroke::new(sw, color));
    };
    let filled_head = |tip: Pos2, from: Pos2, size: f32| {
        let d = tip - from;
        if d.length() < 1.0 {
            return;
        }
        let dir = d.normalized();
        let perp = vec2(-dir.y, dir.x);
        let base = tip - dir * size;
        painter.add(Shape::convex_polygon(
            vec![tip, base + perp * size * 0.52, base - perp * size * 0.52],
            color,
            Stroke::NONE,
        ));
    };

    match icon {
        Icon::Crosshair => {
            let rad = r * 0.21;
            circle(c, rad, stroke);
            line(p(0.5, 0.05), p(0.5, 0.5 - 0.21));
            line(p(0.5, 0.5 + 0.21), p(0.5, 0.95));
            line(p(0.05, 0.5), p(0.5 - 0.21, 0.5));
            line(p(0.5 + 0.21, 0.5), p(0.95, 0.5));
            dot(c, r * 0.055);
        }
        Icon::TrendLine => {
            let a = p(0.16, 0.84);
            let b = p(0.84, 0.16);
            line(a, b);
            handle(a, r * 0.095);
            handle(b, r * 0.095);
        }
        Icon::Ray => {
            let a = p(0.14, 0.86);
            let b = p(0.93, 0.14);
            line(a, b);
            filled_head(b, a, r * 0.30);
            handle(a, r * 0.095);
        }
        Icon::ExtendedLine => {
            let a = p(0.08, 0.90);
            let b = p(0.92, 0.10);
            line(a, b);
            let la = p(0.33, 0.65);
            let lb = p(0.67, 0.35);
            handle(la, r * 0.085);
            handle(lb, r * 0.085);
        }
        Icon::HorizontalLine => {
            line(p(0.06, 0.5), p(0.94, 0.5));
            handle(c, r * 0.13);
            thin_line(p(0.06, 0.44), p(0.06, 0.56));
            thin_line(p(0.94, 0.44), p(0.94, 0.56));
        }
        Icon::HorizontalRay => {
            line(p(0.08, 0.5), p(0.94, 0.5));
            handle(p(0.18, 0.5), r * 0.12);
            thin_line(p(0.86, 0.40), p(0.95, 0.5));
            thin_line(p(0.86, 0.60), p(0.95, 0.5));
        }
        Icon::VerticalLine => {
            line(p(0.5, 0.06), p(0.5, 0.94));
            handle(c, r * 0.13);
            thin_line(p(0.44, 0.06), p(0.56, 0.06));
            thin_line(p(0.44, 0.94), p(0.56, 0.94));
        }
        Icon::Channel => {
            let a0 = p(0.09, 0.66);
            let a1 = p(0.64, 0.10);
            let b0 = p(0.36, 0.90);
            let b1 = p(0.91, 0.34);
            painter.add(Shape::convex_polygon(
                vec![a0, a1, b1, b0],
                alpha(color, 0.14),
                Stroke::NONE,
            ));
            line(a0, a1);
            line(b0, b1);
            handle(a0, r * 0.085);
            handle(a1, r * 0.085);
            handle(b0, r * 0.085);
            handle(b1, r * 0.085);
            thin_line(p(0.26, 0.79), p(0.74, 0.21));
        }
        Icon::Pitchfork => {
            let hub = p(0.20, 0.50);
            let t0 = p(0.92, 0.14);
            let t1 = p(0.92, 0.50);
            let t2 = p(0.92, 0.86);
            line(hub, t0);
            line(hub, t1);
            line(hub, t2);
            handle(hub, r * 0.10);
            thin_line(p(0.56, 0.26), p(0.56, 0.34));
            thin_line(p(0.56, 0.66), p(0.56, 0.74));
        }
        Icon::Rectangle => {
            let rr = Rect::from_min_max(p(0.15, 0.26), p(0.85, 0.74));
            painter.rect_filled(rr, CornerRadius::same(1), alpha(color, 0.14));
            painter.rect_stroke(rr, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            handle(p(0.15, 0.26), r * 0.085);
            handle(p(0.85, 0.74), r * 0.085);
        }
        Icon::Ellipse => {
            let pts = arc_points(c, r * 0.38, r * 0.28, 0.0, std::f32::consts::TAU, 40);
            painter.add(Shape::convex_polygon(
                pts.clone(),
                alpha(color, 0.14),
                Stroke::NONE,
            ));
            painter.add(Shape::closed_line(pts, stroke));
            handle(p(c.x + r * 0.38, c.y), r * 0.085);
            handle(p(c.x - r * 0.38, c.y), r * 0.085);
        }
        Icon::Triangle => {
            let a = p(0.50, 0.14);
            let b = p(0.88, 0.82);
            let cc = p(0.12, 0.82);
            painter.add(Shape::convex_polygon(
                vec![a, b, cc],
                alpha(color, 0.14),
                Stroke::NONE,
            ));
            painter.add(Shape::closed_line(vec![a, b, cc], stroke));
            handle(a, r * 0.095);
            handle(b, r * 0.095);
            handle(cc, r * 0.095);
        }
        Icon::Fib => {
            for y in [0.18f32, 0.34, 0.50, 0.66, 0.82] {
                thin_line(p(0.10, y), p(0.90, y));
            }
            line(p(0.14, 0.18), p(0.86, 0.82));
            handle(p(0.14, 0.18), r * 0.085);
            handle(p(0.86, 0.82), r * 0.085);
        }
        Icon::FibExtension => {
            thin_line(p(0.10, 0.22), p(0.70, 0.22));
            thin_line(p(0.10, 0.50), p(0.92, 0.50));
            thin_line(p(0.10, 0.78), p(0.80, 0.78));
            line(p(0.26, 0.16), p(0.26, 0.86));
            handle(p(0.26, 0.16), r * 0.085);
            handle(p(0.26, 0.50), r * 0.085);
            handle(p(0.26, 0.86), r * 0.085);
        }
        Icon::FibChannel => {
            let a = p(0.16, 0.84);
            let b = p(0.84, 0.16);
            let ab = b - a;
            line(a, b);
            for t in [0.25f32, 0.50, 0.75] {
                thin_line(a + ab * t, a + ab * (t + 0.14));
            }
            handle(a, r * 0.085);
            handle(b, r * 0.085);
        }
        Icon::GannFan => {
            let o = p(0.14, 0.86);
            let tip = p(0.86, 0.14);
            handle(o, r * 0.095);
            line(o, tip);
            for k in 1..5 {
                let y = o.y + (tip.y - o.y) * (k as f32 / 5.0);
                line(o, pos2(tip.x, y));
            }
            thin_line(pos2(tip.x, o.y), pos2(tip.x, tip.y));
        }
        Icon::Text => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "T",
                crate::theme::font(r * 0.98, true),
                color,
            );
        }
        Icon::Arrow => {
            let a = p(0.14, 0.86);
            let tip = p(0.88, 0.12);
            let d = tip - a;
            let base = tip - d.normalized() * r * 0.30;
            line(a, base);
            filled_head(tip, a, r * 0.34);
            handle(a, r * 0.095);
            handle(base, r * 0.095);
        }
        Icon::Measure => {
            line(p(0.10, 0.50), p(0.90, 0.50));
            line(p(0.10, 0.30), p(0.10, 0.70));
            line(p(0.90, 0.30), p(0.90, 0.70));
            line(p(0.28, 0.38), p(0.28, 0.62));
            line(p(0.50, 0.32), p(0.50, 0.68));
            line(p(0.72, 0.38), p(0.72, 0.62));
            handle(p(0.10, 0.50), r * 0.085);
            handle(p(0.90, 0.50), r * 0.085);
        }
        Icon::Long => {
            // TradingView-inspired long-position glyph: reward above entry, risk below.
            let reward = Rect::from_min_max(p(0.28, 0.10), p(0.78, 0.48));
            let risk = Rect::from_min_max(p(0.28, 0.52), p(0.78, 0.90));
            painter.rect_filled(reward, CornerRadius::same(1), alpha(color, 0.20));
            painter.rect_filled(risk, CornerRadius::same(1), alpha(color, 0.08));
            painter.rect_stroke(reward, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(risk, CornerRadius::same(1), thin, egui::StrokeKind::Middle);
            line(p(0.12, 0.50), p(0.90, 0.50));
            line(p(0.50, 0.84), p(0.50, 0.18));
            filled_head(p(0.50, 0.12), p(0.50, 0.32), r * 0.18);
            handle(p(0.28, 0.50), r * 0.045);
            handle(p(0.78, 0.50), r * 0.045);
        }
        Icon::Short => {
            // Mirrored short-position glyph: risk above entry, reward below.
            let risk = Rect::from_min_max(p(0.28, 0.10), p(0.78, 0.48));
            let reward = Rect::from_min_max(p(0.28, 0.52), p(0.78, 0.90));
            painter.rect_filled(risk, CornerRadius::same(1), alpha(color, 0.08));
            painter.rect_filled(reward, CornerRadius::same(1), alpha(color, 0.20));
            painter.rect_stroke(risk, CornerRadius::same(1), thin, egui::StrokeKind::Middle);
            painter.rect_stroke(reward, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            line(p(0.12, 0.50), p(0.90, 0.50));
            line(p(0.50, 0.16), p(0.50, 0.82));
            filled_head(p(0.50, 0.90), p(0.50, 0.70), r * 0.18);
            handle(p(0.28, 0.50), r * 0.045);
            handle(p(0.78, 0.50), r * 0.045);
        }
        Icon::Brush => {
            // Smooth paint stroke with brush tip.
            let mut pts: Vec<Pos2> = Vec::with_capacity(15);
            let (p0, p1, p2, p3) = (p(0.14, 0.74), p(0.32, 0.10), p(0.60, 0.94), p(0.88, 0.28));
            for i in 0..=14 {
                let t = i as f32 / 14.0;
                let u = 1.0 - t;
                let x = u * u * u * p0.x
                    + 3.0 * u * u * t * p1.x
                    + 3.0 * u * t * t * p2.x
                    + t * t * t * p3.x;
                let y = u * u * u * p0.y
                    + 3.0 * u * u * t * p1.y
                    + 3.0 * u * t * t * p2.y
                    + t * t * t * p3.y;
                pts.push(pos2(x, y));
            }
            painter.add(Shape::line(pts, Stroke::new(sw * 1.4, color)));
            dot(p(0.88, 0.28), r * 0.10);
        }
        Icon::Magnet | Icon::MagnetOff => {
            // Horseshoe magnet opening downward.
            let cc = pos2(c.x, rect.top() + 0.46 * rect.height());
            let arc = arc_points(
                cc,
                r * 0.27,
                r * 0.26,
                std::f32::consts::PI,
                std::f32::consts::TAU,
                20,
            );
            painter.add(Shape::line(arc, Stroke::new(sw * 1.25, color)));
            line(p(0.23, 0.46), p(0.23, 0.80));
            line(p(0.77, 0.46), p(0.77, 0.80));
            let tip = Stroke::new(
                sw * 2.4,
                if icon == Icon::Magnet {
                    color
                } else {
                    alpha(color, 0.50)
                },
            );
            painter.line_segment([p(0.23, 0.70), p(0.23, 0.82)], tip);
            painter.line_segment([p(0.77, 0.70), p(0.77, 0.82)], tip);
            if icon == Icon::MagnetOff {
                line(p(0.12, 0.88), p(0.88, 0.12));
            }
        }
        Icon::Lock | Icon::Unlock => {
            let body = Rect::from_min_max(p(0.24, 0.46), p(0.76, 0.86));
            painter.rect_filled(body, CornerRadius::same(2), alpha(color, 0.14));
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            let shackle = if icon == Icon::Lock {
                arc_points(
                    pos2(c.x, rect.top() + 0.48 * rect.height()),
                    r * 0.17,
                    r * 0.20,
                    std::f32::consts::PI,
                    std::f32::consts::TAU,
                    16,
                )
            } else {
                let mut pts = arc_points(
                    pos2(
                        rect.left() + 0.34 * rect.width(),
                        rect.top() + 0.48 * rect.height(),
                    ),
                    r * 0.17,
                    r * 0.20,
                    std::f32::consts::PI,
                    std::f32::consts::TAU,
                    16,
                );
                pts.insert(0, p(0.17, 0.48));
                pts
            };
            painter.add(Shape::line(shackle, stroke));
            painter.circle_filled(c + vec2(0.0, r * 0.08), r * 0.07, color);
        }
        Icon::Eye | Icon::EyeOff => {
            let a = arc_points(
                c,
                r * 0.44,
                r * 0.30,
                std::f32::consts::PI + 0.42,
                std::f32::consts::TAU - 0.42,
                18,
            );
            let b = arc_points(c, r * 0.44, r * 0.30, 0.42, std::f32::consts::PI - 0.42, 18);
            painter.add(Shape::line(a, stroke));
            painter.add(Shape::line(b, stroke));
            if icon == Icon::Eye {
                circle(c, r * 0.16, stroke);
                painter.circle_filled(c, r * 0.075, color);
            } else {
                painter.circle_stroke(c, r * 0.12, thin);
                line(p(0.12, 0.88), p(0.88, 0.12));
            }
        }
        Icon::Trash | Icon::TrashAll => {
            line(p(0.14, 0.24), p(0.86, 0.24));
            line(p(0.38, 0.24), p(0.42, 0.12));
            line(p(0.62, 0.24), p(0.58, 0.12));
            line(p(0.42, 0.12), p(0.58, 0.12));
            let can = Rect::from_min_max(p(0.24, 0.30), p(0.76, 0.88));
            painter.rect_stroke(can, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            line(p(0.41, 0.42), p(0.41, 0.74));
            line(p(0.59, 0.42), p(0.59, 0.74));
            if icon == Icon::TrashAll {
                let slash = Stroke::new(sw, Color32::from_rgba_unmultiplied(234, 57, 67, 255));
                painter.line_segment([p(0.08, 0.12), p(0.92, 0.94)], slash);
            }
        }
        Icon::Undo | Icon::Redo => {
            let mirror = icon == Icon::Redo;
            let mx = |x: f32| if mirror { 1.0 - x } else { x };
            let pts = arc_points(
                pos2(
                    rect.left() + 0.52 * rect.width(),
                    rect.top() + 0.56 * rect.height(),
                ),
                r * 0.28,
                r * 0.26,
                -std::f32::consts::FRAC_PI_2 * 0.3,
                std::f32::consts::PI * 0.9,
                16,
            );
            let pts: Vec<Pos2> = pts
                .into_iter()
                .map(|q| {
                    pos2(
                        rect.left() + mx((q.x - rect.left()) / rect.width()) * rect.width(),
                        q.y,
                    )
                })
                .collect();
            painter.add(Shape::line(pts, stroke));
            let tip = p(mx(0.24), 0.26);
            line(tip, p(mx(0.24), 0.52));
            line(tip, p(mx(0.46), 0.39));
        }
        Icon::Camera => {
            let body = Rect::from_min_max(p(0.10, 0.30), p(0.90, 0.80));
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            let bump = Rect::from_min_max(p(0.34, 0.18), p(0.62, 0.32));
            painter.rect_stroke(
                bump,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
            circle(c + vec2(0.0, r * 0.05), r * 0.14, stroke);
        }
        Icon::Settings => {
            circle(c, r * 0.15, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment(
                    [c + d * r * 0.26, c + d * r * 0.40],
                    Stroke::new(sw * 1.5, color),
                );
            }
        }
        Icon::Moon => {
            painter.circle_filled(c, r * 0.36, color);
            painter.circle_filled(c + vec2(r * 0.17, -r * 0.12), r * 0.31, bg);
        }
        Icon::Sun => {
            circle(c, r * 0.17, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([c + d * r * 0.27, c + d * r * 0.42], stroke);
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
            painter.rect_stroke(
                body,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
            line(p(0.64, 0.18), p(0.64, 0.82));
            let fill = Rect::from_min_max(p(0.64, 0.18), p(0.88, 0.82));
            painter.rect_filled(fill, CornerRadius::same(1), alpha(color, 0.28));
        }
        Icon::Fullscreen => {
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = p(0.5 + sx * 0.34, 0.5 + sy * 0.34);
                painter.line_segment([corner, corner - vec2(sx * r * 0.20, 0.0)], stroke);
                painter.line_segment([corner, corner - vec2(0.0, sy * r * 0.20)], stroke);
            }
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(0.3, 0.2), p(0.3, 0.8), p(0.8, 0.5)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            painter.rect_filled(
                Rect::from_min_max(p(0.28, 0.22), p(0.42, 0.78)),
                CornerRadius::same(1),
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(p(0.58, 0.22), p(0.72, 0.78)),
                CornerRadius::same(1),
                color,
            );
        }
        Icon::StepForward => {
            painter.add(Shape::convex_polygon(
                vec![p(0.22, 0.22), p(0.22, 0.78), p(0.66, 0.5)],
                color,
                Stroke::NONE,
            ));
            painter.rect_filled(
                Rect::from_min_max(p(0.70, 0.22), p(0.80, 0.78)),
                CornerRadius::same(1),
                color,
            );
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
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "?",
                crate::theme::font(r * 0.58, true),
                color,
            );
        }
        Icon::Paper => {
            let body = Rect::from_min_max(p(0.10, 0.26), p(0.90, 0.74));
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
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
        Icon::Calculator => {
            let body = Rect::from_min_max(p(0.20, 0.08), p(0.80, 0.92));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, egui::StrokeKind::Middle);
            let display = Rect::from_min_max(p(0.30, 0.18), p(0.70, 0.36));
            painter.rect_filled(display, CornerRadius::same(1), alpha(color, 0.18));
            painter.rect_stroke(display, CornerRadius::same(1), thin, egui::StrokeKind::Middle);
            for (x, y) in [(0.34,0.52),(0.50,0.52),(0.66,0.52),(0.34,0.70),(0.50,0.70),(0.66,0.70)] {
                painter.circle_filled(p(x,y), r * 0.035, color);
            }
        }
        Icon::Save => {
            let body = Rect::from_min_max(p(0.16, 0.16), p(0.84, 0.84));
            painter.rect_stroke(
                body,
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Middle,
            );
            let slot = Rect::from_min_max(p(0.32, 0.16), p(0.68, 0.40));
            painter.rect_filled(slot, CornerRadius::same(1), alpha(color, 0.22));
            painter.rect_stroke(
                slot,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
            let door = Rect::from_min_max(p(0.30, 0.54), p(0.70, 0.84));
            painter.rect_stroke(
                door,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
        }
    }
}

/// RustChart brand mark: rounded tile with three candlesticks.
pub fn paint_logo(painter: &Painter, rect: Rect, accent: Color32, up: Color32, down: Color32) {
    painter.rect_filled(rect, CornerRadius::same(7), accent);
    let r = rect.width().min(rect.height());
    let p = |x: f32, y: f32| -> Pos2 {
        pos2(
            rect.left() + x * rect.width(),
            rect.top() + y * rect.height(),
        )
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
        painter.rect_filled(body, CornerRadius::same(1), white);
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
