//! Vector drawing tools: rendering and hit-testing for every DrawingKind.

use crate::chart_geo::{dashed_line, extend_line, point_seg_dist, tag, ts_to_index, Geom};
use crate::theme::{font, parse_color, with_alpha, Theme};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use rchart_core::{
    fib_label, fib_price, fmt_pct, fmt_price, fmt_signed, measure_info, position_risk_reward,
    Candle, Drawing, DrawingKind, Timeframe, FIB_LEVELS,
};

pub fn screen_pts(geom: &Geom, data: &[Candle], tf: Timeframe, d: &Drawing) -> Vec<Pos2> {
    d.points
        .iter()
        .map(|cp| pos2(geom.x(ts_to_index(data, cp.ts, tf)), geom.y(cp.price)))
        .collect()
}

fn arrow_head(p: &Painter, tip: Pos2, from: Pos2, color: Color32, size: f32) {
    let d = tip - from;
    if d.length() < 1.0 {
        return;
    }
    let dir = d.normalized();
    for ang in [0.42_f32, -0.42_f32] {
        let (s, c) = ang.sin_cos();
        let v = egui::vec2(dir.x * c - dir.y * s, dir.x * s + dir.y * c);
        p.line_segment([tip, tip - v * size], Stroke::new(1.6, color));
    }
}

pub fn draw_drawing(
    painter: &Painter,
    geom: &Geom,
    data: &[Candle],
    tf: Timeframe,
    d: &Drawing,
    selected: bool,
    th: &Theme,
) {
    if !d.visible || d.points.is_empty() {
        return;
    }
    let sp = screen_pts(geom, data, tf, d);
    if sp.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
        return;
    }
    let color = parse_color(&d.color);
    let fill = d
        .fill_color
        .as_ref()
        .map(|s| parse_color(s))
        .unwrap_or_else(|| with_alpha(color, 0.14));
    let w = d.width.max(1.0);
    let stroke = Stroke::new(w, color);
    let p = painter.with_clip_rect(geom.plot.expand(1.0));
    let plot = geom.plot;
    let dec = geom.dec;

    match d.kind {
        DrawingKind::TrendLine => {
            if sp.len() >= 2 {
                p.line_segment([sp[0], sp[1]], stroke);
            }
        }
        DrawingKind::Ray | DrawingKind::ExtendedLine => {
            if sp.len() >= 2 {
                let both = d.kind == DrawingKind::ExtendedLine;
                let (a, b) = extend_line(plot, sp[0], sp[1], both);
                p.line_segment([a, b], stroke);
            }
        }
        DrawingKind::HorizontalLine => {
            let y = sp[0].y;
            p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], stroke);
            if y >= plot.top() && y <= plot.bottom() {
                let txt = fmt_price(d.points[0].price, dec);
                tag(&p, pos2(plot.right() - 6.0, y - 12.0), Align2::RIGHT_CENTER, &txt, 10.5, true, th.p.chart_bg, color, vec2(5.0, 2.0));
            }
        }
        DrawingKind::VerticalLine => {
            let x = sp[0].x;
            p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], stroke);
            if x >= plot.left() && x <= plot.right() {
                let txt = rchart_core::fmt_utc_datetime(d.points[0].ts as i64);
                tag(&p, pos2(x + 5.0, plot.top() + 12.0), Align2::LEFT_CENTER, &txt, 10.0, false, th.p.text, th.p.tooltip_bg, vec2(5.0, 2.0));
            }
        }
        DrawingKind::ParallelChannel => {
            if sp.len() >= 3 {
                let dy = geom.y(d.points[2].price) - geom.y(d.points[0].price);
                let (a0, a1) = extend_line(plot, sp[0], sp[1], true);
                let (b0, b1) = (a0 + vec2(0.0, dy), a1 + vec2(0.0, dy));
                p.add(Shape::convex_polygon(vec![a0, a1, b1, b0], fill, Stroke::NONE));
                p.line_segment([a0, a1], stroke);
                p.line_segment([b0, b1], stroke);
            }
        }
        DrawingKind::Pitchfork => {
            if sp.len() >= 3 {
                let mid = sp[1] + (sp[2] - sp[1]) * 0.5;
                let dir = mid - sp[0];
                if dir.length_sq() > 1e-6 {
                    // Median line through sp[0] toward midpoint of sp[1]-sp[2]
                    let (m0, m1) = extend_line(plot, sp[0], mid, true);
                    p.line_segment([m0, m1], stroke);
                    // Parallel lines through sp[1] and sp[2]
                    let (u0, u1) = extend_line(plot, sp[1], sp[1] + dir, true);
                    let (l0, l1) = extend_line(plot, sp[2], sp[2] + dir, true);
                    p.line_segment([u0, u1], stroke);
                    p.line_segment([l0, l1], stroke);
                }
            }
        }
        DrawingKind::Rectangle => {
            if sp.len() >= 2 {
                let r = Rect::from_two_pos(sp[0], sp[1]);
                p.rect_filled(r, CornerRadius::same(0), fill);
                p.rect_stroke(r, CornerRadius::same(0), stroke, StrokeKind::Inside);
            }
        }
        DrawingKind::Ellipse => {
            if sp.len() >= 2 {
                let r = Rect::from_two_pos(sp[0], sp[1]);
                let c = r.center();
                let (rx, ry) = (r.width() * 0.5, r.height() * 0.5);
                let pts: Vec<Pos2> = (0..48)
                    .map(|i| {
                        let a = i as f32 * std::f32::consts::TAU / 48.0;
                        pos2(c.x + a.cos() * rx, c.y + a.sin() * ry)
                    })
                    .collect();
                p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
                p.add(Shape::closed_line(pts, stroke));
            }
        }
        DrawingKind::FibRetracement => {
            if sp.len() >= 2 {
                let (p0, p1) = (d.points[0], d.points[1]);
                let (l, r) = (sp[0].x.min(sp[1].x), sp[0].x.max(sp[1].x));
                for win in FIB_LEVELS.windows(2) {
                    let ya = geom.y(fib_price(p0.price, p1.price, win[0]));
                    let yb = geom.y(fib_price(p0.price, p1.price, win[1]));
                    p.rect_filled(
                        Rect::from_min_max(pos2(l, ya.min(yb)), pos2(r, ya.max(yb))),
                        CornerRadius::same(0),
                        with_alpha(color, 0.06),
                    );
                }
                for lvl in FIB_LEVELS {
                    let price = fib_price(p0.price, p1.price, lvl);
                    let y = geom.y(price);
                    p.line_segment([pos2(l, y), pos2(r, y)], Stroke::new(1.0, color));
                    let txt = format!("{}  {}", fib_label(lvl), fmt_price(price, dec));
                    p.text(pos2(l + 4.0, y - 2.0), Align2::LEFT_BOTTOM, txt, font(10.5, false), color);
                }
            }
        }
        DrawingKind::TextNote => {
            let txt = if d.text.trim().is_empty() { "Text" } else { d.text.as_str() };
            let pos = sp[0];
            let g = p.layout_no_wrap(txt.to_owned(), font(13.0, true), color);
            let r = Rect::from_min_size(pos2(pos.x - 4.0, pos.y - g.size().y * 0.5 - 3.0), g.size() + vec2(8.0, 6.0));
            if selected {
                p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, with_alpha(color, 0.55)), StrokeKind::Inside);
            }
            p.galley(pos2(pos.x, pos.y - g.size().y * 0.5), g, color);
        }
        DrawingKind::Arrow => {
            if sp.len() >= 2 {
                p.line_segment([sp[0], sp[1]], stroke);
                arrow_head(&p, sp[1], sp[0], color, 12.0);
            }
        }
        DrawingKind::Measure => {
            if sp.len() >= 2 {
                let (dp, pct) = measure_info(d.points[0], d.points[1]);
                let col = if dp >= 0.0 { th.p.up } else { th.p.down };
                let r = Rect::from_two_pos(sp[0], sp[1]);
                p.rect_filled(r, CornerRadius::same(0), with_alpha(col, 0.10));
                p.rect_stroke(r, CornerRadius::same(0), Stroke::new(1.0, with_alpha(col, 0.55)), StrokeKind::Inside);
                p.line_segment([sp[0], sp[1]], Stroke::new(1.2, col));
                let label = format!("{}  ({})", fmt_signed(dp, dec), fmt_pct(pct));
                let mid = pos2((sp[0].x + sp[1].x) * 0.5, (sp[0].y + sp[1].y) * 0.5);
                tag(&p, mid, Align2::CENTER_CENTER, &label, 11.5, true, th.p.chart_bg, with_alpha(col, 0.95), vec2(6.0, 3.0));
            }
        }
        DrawingKind::LongPosition | DrawingKind::ShortPosition => {
            if sp.len() >= 2 {
                let (p0, p1) = (d.points[0], d.points[1]);
                let (risk_ps, reward_ps) = position_risk_reward(p0, p1);
                let (x0, x1) = (sp[0].x, sp[1].x);
                let (l, r0) = (x0.min(x1), x0.max(x1));
                let r = if r0 - l < 24.0 { (l + 130.0).min(plot.right()) } else { r0.min(plot.right()) };
                let entry_y = geom.y(p0.price);
                let stop_y = geom.y(p1.price);
                let target_price = if d.kind == DrawingKind::LongPosition { p0.price + reward_ps } else { p0.price - reward_ps };
                let target_y = geom.y(target_price);
                let (py0, py1) = (entry_y.min(target_y), entry_y.max(target_y));
                p.rect_filled(Rect::from_min_max(pos2(l, py0), pos2(r, py1)), CornerRadius::same(0), with_alpha(th.p.up, 0.15));
                let (sy0, sy1) = (entry_y.min(stop_y), entry_y.max(stop_y));
                p.rect_filled(Rect::from_min_max(pos2(l, sy0), pos2(r, sy1)), CornerRadius::same(0), with_alpha(th.p.down, 0.15));
                p.line_segment([pos2(l, entry_y), pos2(r, entry_y)], Stroke::new(w.max(1.4), color));
                dashed_line(&p, pos2(l, target_y), pos2(r, target_y), Stroke::new(1.0, with_alpha(th.p.up, 0.9)), 4.0, 3.0);
                dashed_line(&p, pos2(l, stop_y), pos2(r, stop_y), Stroke::new(1.0, with_alpha(th.p.down, 0.9)), 4.0, 3.0);
                let risk_pct = if p0.price > 0.0 { risk_ps / p0.price * 100.0 } else { 0.0 };
                let reward_pct = if p0.price > 0.0 { reward_ps / p0.price * 100.0 } else { 0.0 };
                p.text(pos2(l + 6.0, entry_y - 4.0), Align2::LEFT_BOTTOM, format!("Entry {}", fmt_price(p0.price, dec)), font(10.5, true), th.p.text);
                p.text(pos2(l + 6.0, target_y - 4.0), Align2::LEFT_BOTTOM, format!("Target {} (+{})", fmt_price(target_price, dec), fmt_pct(reward_pct)), font(10.5, false), th.p.up);
                p.text(pos2(l + 6.0, stop_y + 4.0), Align2::LEFT_TOP, format!("Stop {} (-{})", fmt_price(p1.price, dec), fmt_pct(risk_pct)), font(10.5, false), th.p.down);
                let rr_y = (entry_y + target_y) * 0.5;
                p.text(pos2((l + r) * 0.5, rr_y), Align2::CENTER_CENTER, "Risk / Reward  1 : 2", font(10.0, true), th.p.text);
                if (r - l) > 150.0 {
                    p.text(pos2(l + 6.0, rr_y), Align2::LEFT_CENTER, "Profit", font(10.0, false), with_alpha(th.p.up, 0.9));
                }
            }
        }
        DrawingKind::Brush => {
            if sp.len() >= 2 {
                p.add(Shape::line(sp.clone(), Stroke::new(w.max(1.6), color)));
            } else if sp.len() == 1 {
                p.circle_filled(sp[0], w.max(1.6), color);
            }
        }
    }

    if selected {
        let handle_fill = Color32::from_rgb(255, 255, 255);
        for q in &sp {
            p.circle_filled(*q, 4.6, handle_fill);
            p.circle_stroke(*q, 4.6, Stroke::new(1.6, color));
        }
    }
}

/// Hit-test drawings (topmost first). Returns the drawing id and, when the pointer is over
/// a resize handle of the selected drawing, the anchor index.
#[allow(clippy::too_many_arguments)]
pub fn hit_drawing(
    geom: &Geom,
    data: &[Candle],
    tf: Timeframe,
    drawings: &[Drawing],
    selected: Option<u64>,
    hide: bool,
    p: Pos2,
) -> Option<(u64, Option<usize>)> {
    if hide {
        return None;
    }
    if let Some(sel) = selected {
        if let Some(d) = drawings.iter().find(|d| d.id == sel && d.visible && !d.locked) {
            let sp = screen_pts(geom, data, tf, d);
            for (i, q) in sp.iter().enumerate() {
                if (p - *q).length() <= 8.0 {
                    return Some((d.id, Some(i)));
                }
            }
        }
    }
    let plot = geom.plot;
    for d in drawings.iter().rev() {
        if !d.visible || d.points.is_empty() {
            continue;
        }
        let sp = screen_pts(geom, data, tf, d);
        if sp.len() < d.kind.anchor_count().min(sp.len()).max(1) && d.kind != DrawingKind::Brush {
            continue;
        }
        let hit = match d.kind {
            DrawingKind::TrendLine | DrawingKind::Arrow | DrawingKind::Measure => {
                sp.len() >= 2 && point_seg_dist(p, sp[0], sp[1]) <= 7.0
                    || (d.kind == DrawingKind::Measure && sp.len() >= 2 && Rect::from_two_pos(sp[0], sp[1]).expand(3.0).contains(p) && (sp[0].y - p.y).abs() < 8.0)
            }
            DrawingKind::Ray | DrawingKind::ExtendedLine => {
                if sp.len() >= 2 {
                    let (a, b) = extend_line(plot, sp[0], sp[1], d.kind == DrawingKind::ExtendedLine);
                    point_seg_dist(p, a, b) <= 7.0
                } else {
                    false
                }
            }
            DrawingKind::HorizontalLine => (p.y - sp[0].y).abs() <= 6.0 && plot.x_range().contains(p.x),
            DrawingKind::VerticalLine => (p.x - sp[0].x).abs() <= 6.0 && plot.y_range().contains(p.y),
            DrawingKind::ParallelChannel => {
                if sp.len() >= 3 {
                    let dy = geom.y(d.points[2].price) - geom.y(d.points[0].price);
                    let (a0, a1) = extend_line(plot, sp[0], sp[1], true);
                    let (b0, b1) = (a0 + vec2(0.0, dy), a1 + vec2(0.0, dy));
                    point_seg_dist(p, a0, a1) <= 7.0 || point_seg_dist(p, b0, b1) <= 7.0
                } else {
                    false
                }
            }
            DrawingKind::Pitchfork => {
                if sp.len() >= 3 {
                    let mid = sp[1] + (sp[2] - sp[1]) * 0.5;
                    let dir = mid - sp[0];
                    if dir.length_sq() > 1e-6 {
                        let (m0, m1) = extend_line(plot, sp[0], mid, true);
                        let (u0, u1) = extend_line(plot, sp[1], sp[1] + dir, true);
                        let (l0, l1) = extend_line(plot, sp[2], sp[2] + dir, true);
                        point_seg_dist(p, m0, m1) <= 7.0
                            || point_seg_dist(p, u0, u1) <= 7.0
                            || point_seg_dist(p, l0, l1) <= 7.0
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            DrawingKind::Rectangle | DrawingKind::Ellipse => {
                sp.len() >= 2 && Rect::from_two_pos(sp[0], sp[1]).expand(4.0).contains(p)
            }
            DrawingKind::FibRetracement => {
                sp.len() >= 2 && Rect::from_two_pos(sp[0], sp[1]).expand(6.0).contains(p)
            }
            DrawingKind::TextNote => {
                let w = (d.text.chars().count().max(4) as f32) * 7.6 + 10.0;
                Rect::from_center_size(sp[0], vec2(w, 22.0)).contains(p)
            }
            DrawingKind::LongPosition | DrawingKind::ShortPosition => {
                if sp.len() >= 2 {
                    let (_, reward_ps) = position_risk_reward(d.points[0], d.points[1]);
                    let target = if d.kind == DrawingKind::LongPosition {
                        d.points[0].price + reward_ps
                    } else {
                        d.points[0].price - reward_ps
                    };
                    let y_t = geom.y(target);
                    let y_s = geom.y(d.points[1].price);
                    let y_e = geom.y(d.points[0].price);
                    let (l, r) = (sp[0].x.min(sp[1].x), sp[0].x.max(sp[1].x).max(sp[0].x + 130.0));
                    let (t, b) = (y_e.min(y_s).min(y_t), y_e.max(y_s).max(y_t));
                    Rect::from_min_max(pos2(l, t), pos2(r, b)).contains(p)
                } else {
                    false
                }
            }
            DrawingKind::Brush => sp.windows(2).any(|w| point_seg_dist(p, w[0], w[1]) <= 7.0),
        };
        if hit {
            return Some((d.id, None));
        }
    }
    None
}
