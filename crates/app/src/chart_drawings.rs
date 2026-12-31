//! Vector drawing tools: rendering and hit-testing for every DrawingKind.

use crate::chart_geo::{dashed_line, extend_line, point_seg_dist, tag, ts_to_index, Geom};
use crate::theme::{font, parse_color, with_alpha, Theme};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
};
use rchart_core::{
    fib_extension_price, fib_label, fib_price, fmt_pct, fmt_price, fmt_signed, gann_price,
    measure_info, position_risk_reward, Candle, Drawing, DrawingKind, Timeframe, FIB_EXT_LEVELS,
    GANN_RATIOS,
};

/// Hit-test a freehand/polyline path, including the single-point marker used by the renderer.
fn polyline_hit(points: &[Pos2], point: Pos2, tolerance: f32, width: f32) -> bool {
    if points.len() == 1 {
        return (point - points[0]).length() <= tolerance + width.max(1.6);
    }
    points.windows(2).any(|segment| point_seg_dist(point, segment[0], segment[1]) <= tolerance)
}

/// Test the filled ellipse using the same bounds as the renderer, with a
/// small screen-space tolerance for selecting its outline.
fn ellipse_hit(rect: Rect, point: Pos2, tolerance: f32) -> bool {
    let center = rect.center();
    let rx = rect.width() * 0.5;
    let ry = rect.height() * 0.5;
    if rx <= 1e-4 && ry <= 1e-4 {
        return (point - center).length() <= tolerance;
    }
    if rx <= 1e-4 {
        return point_seg_dist(point, pos2(center.x, rect.top()), pos2(center.x, rect.bottom()))
            <= tolerance;
    }
    if ry <= 1e-4 {
        return point_seg_dist(point, pos2(rect.left(), center.y), pos2(rect.right(), center.y))
            <= tolerance;
    }
    let nx = (point.x - center.x).abs() / (rx + tolerance);
    let ny = (point.y - center.y).abs() / (ry + tolerance);
    nx * nx + ny * ny <= 1.0
}

/// Right edge shared by position rendering, selection, and the width handle.
fn position_right_edge(left: f32, right0: f32, plot_right: f32) -> f32 {
    if right0 - left < 24.0 {
        (left + 130.0).min(plot_right)
    } else {
        right0.min(plot_right)
    }
}

/// Screen-space translation that places the channel's second boundary
/// through the third anchor while keeping it parallel to the first two anchors.
fn parallel_channel_offset(a: Pos2, b: Pos2, third: Pos2) -> Option<egui::Vec2> {
    let base = b - a;
    let len_sq = base.length_sq();
    if !len_sq.is_finite() || len_sq <= 1e-6 {
        return None;
    }
    let t = (third - a).dot(base) / len_sq;
    let projection = a + base * t;
    let offset = third - projection;
    (offset.x.is_finite() && offset.y.is_finite()).then_some(offset)
}

pub fn screen_pts(geom: &Geom, data: &[Candle], tf: Timeframe, d: &Drawing) -> Vec<Pos2> {
    d.points
        .iter()
        .map(|cp| pos2(geom.x(ts_to_index(data, cp.ts, tf)), geom.y(cp.price)))
        .collect()
}

/// Keep a position tool's target anchor on the profit side of the entry.
///
/// The target of a Long Position is drawn above the entry and of a Short
/// Position below it (drawing and hit-testing mirror with `abs()` for legacy
/// points). Clamping the dragged price to that side means the stored anchor,
/// the handle circle, the dashed target line and its label can never
/// separate across the entry price.
pub fn clamp_position_target(kind: DrawingKind, entry: f64, target: f64) -> f64 {
    const EPSILON: f64 = 1e-9;
    match kind {
        DrawingKind::LongPosition => target.max(entry + EPSILON),
        DrawingKind::ShortPosition => target.min(entry - EPSILON),
        _ => target,
    }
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


/// Return valid Fibonacci levels in ascending order, without duplicates.
fn configured_fib_levels(settings: &rchart_core::FibonacciSettings) -> Vec<f64> {
    let mut levels: Vec<f64> = settings
        .levels
        .iter()
        .copied()
        .filter(|level| level.is_finite() && (0.0..=1.0).contains(level))
        .collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() <= f64::EPSILON);
    levels
}

pub fn draw_drawing(
    painter: &Painter,
    geom: &Geom,
    data: &[Candle],
    tf: Timeframe,
    d: &Drawing,
    selected: bool,
    measure_settings: &rchart_core::MeasureSettings,
    fibonacci_settings: &rchart_core::FibonacciSettings,
    th: &Theme,
) {
    if !d.visible
        || (if d.kind.is_polyline() {
            d.points.is_empty()
        } else {
            d.points.len() < d.kind.anchor_count()
        })
    {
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
                tag(
                    &p,
                    pos2(plot.right() - 6.0, y - 12.0),
                    Align2::RIGHT_CENTER,
                    &txt,
                    10.5,
                    true,
                    th.p.chart_bg,
                    color,
                    vec2(5.0, 2.0),
                );
            }
        }
        DrawingKind::HorizontalRay => {
            let y = sp[0].y;
            let x0 = sp[0].x.max(plot.left() - 2.0);
            p.line_segment([pos2(x0, y), pos2(plot.right() + 2.0, y)], stroke);
            if y >= plot.top()
                && y <= plot.bottom()
                && sp[0].x >= plot.left() - 2.0
                && sp[0].x <= plot.right()
            {
                p.circle_filled(pos2(sp[0].x, y), 3.6, color);
                let txt = fmt_price(d.points[0].price, dec);
                tag(
                    &p,
                    pos2(plot.right() - 6.0, y - 12.0),
                    Align2::RIGHT_CENTER,
                    &txt,
                    10.5,
                    true,
                    th.p.chart_bg,
                    color,
                    vec2(5.0, 2.0),
                );
            }
        }
        DrawingKind::VerticalLine => {
            let x = sp[0].x;
            p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], stroke);
            if x >= plot.left() && x <= plot.right() {
                let txt = rchart_core::fmt_utc_datetime(d.points[0].ts as i64);
                tag(
                    &p,
                    pos2(x + 5.0, plot.top() + 12.0),
                    Align2::LEFT_CENTER,
                    &txt,
                    10.0,
                    false,
                    th.p.text,
                    th.p.tooltip_bg,
                    vec2(5.0, 2.0),
                );
            }
        }
        DrawingKind::Triangle => {
            if sp.len() >= 3 {
                p.add(Shape::convex_polygon(
                    vec![sp[0], sp[1], sp[2]],
                    fill,
                    Stroke::NONE,
                ));
                p.add(Shape::closed_line(vec![sp[0], sp[1], sp[2]], stroke));
            }
        }
        DrawingKind::FibExtension => {
            if sp.len() >= 3 {
                let (p0, p1, p2) = (d.points[0], d.points[1], d.points[2]);
                let l = sp[0].x.min(sp[1].x).min(sp[2].x);
                let r = sp[0].x.max(sp[1].x).max(sp[2].x);
                let ys: Vec<(f64, f32)> = FIB_EXT_LEVELS
                    .iter()
                    .map(|lv| {
                        (
                            *lv,
                            geom.y(fib_extension_price(p0.price, p1.price, p2.price, *lv)),
                        )
                    })
                    .collect();
                for win in ys.windows(2) {
                    p.rect_filled(
                        Rect::from_min_max(
                            pos2(l, win[0].1.min(win[1].1)),
                            pos2(r, win[0].1.max(win[1].1)),
                        ),
                        CornerRadius::same(0),
                        with_alpha(color, 0.05),
                    );
                }
                // projection legs p0 -> p1 -> p2
                p.line_segment([sp[0], sp[1]], Stroke::new(1.0, with_alpha(color, 0.6)));
                p.line_segment([sp[1], sp[2]], Stroke::new(1.0, with_alpha(color, 0.6)));
                for (lv, y) in &ys {
                    p.line_segment([pos2(l, *y), pos2(r, *y)], Stroke::new(1.0, color));
                    let txt = format!(
                        "{}  {}",
                        fib_label(*lv),
                        fmt_price(fib_extension_price(p0.price, p1.price, p2.price, *lv), dec)
                    );
                    p.text(
                        pos2(l + 4.0, y - 2.0),
                        Align2::LEFT_BOTTOM,
                        txt,
                        font(10.5, false),
                        color,
                    );
                }
            }
        }
        DrawingKind::ParallelChannel => {
            if sp.len() >= 3 {
                if let Some(offset) = parallel_channel_offset(sp[0], sp[1], sp[2]) {
                    let (a0, a1) = extend_line(plot, sp[0], sp[1], true);
                    let (b0, b1) = (a0 + offset, a1 + offset);
                    p.add(Shape::convex_polygon(
                        vec![a0, a1, b1, b0],
                        fill,
                        Stroke::NONE,
                    ));
                    p.line_segment([a0, a1], stroke);
                    p.line_segment([b0, b1], stroke);
                }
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
        DrawingKind::FibChannel => {
            if sp.len() >= 2 {
                let (p0, p1) = (d.points[0], d.points[1]);
                let (x0, x1) = (sp[0].x, sp[1].x);
                let dx = p1.price - p0.price;
                let (l, r0) = (x0.min(x1), x0.max(x1));
                let r = if fibonacci_settings.extend_right {
                    plot.right()
                } else {
                    r0
                };
                let levels = configured_fib_levels(fibonacci_settings);
                let screen_y_at = |x: f32, ya: f32, yb: f32| {
                    let span = x1 - x0;
                    if span.abs() <= f32::EPSILON {
                        ya
                    } else {
                        ya + (yb - ya) * ((x - x0) / span)
                    }
                };
                // Filled band between the first and last configured levels.
                if let (Some(first), Some(last)) = (levels.first(), levels.last()) {
                    let a0 = geom.y(p0.price + dx * first);
                    let a1 = geom.y(p1.price + dx * first);
                    let b0 = geom.y(p0.price + dx * last);
                    let b1 = geom.y(p1.price + dx * last);
                    p.add(Shape::convex_polygon(
                        vec![
                            pos2(l, screen_y_at(l, a0, a1)),
                            pos2(r, screen_y_at(r, a0, a1)),
                            pos2(r, screen_y_at(r, b0, b1)),
                            pos2(l, screen_y_at(l, b0, b1)),
                        ],
                        fill,
                        Stroke::NONE,
                    ));
                }
                // Parallel retracement lines offset from the p0->p1 baseline.
                for lvl in levels {
                    let off = dx * lvl;
                    let ya = geom.y(p0.price + off);
                    let yb = geom.y(p1.price + off);
                    let left_y = screen_y_at(l, ya, yb);
                    let right_y = screen_y_at(r, ya, yb);
                    p.line_segment([pos2(l, left_y), pos2(r, right_y)], Stroke::new(1.0, color));
                    if fibonacci_settings.show_prices {
                        let price = p0.price + off;
                        let txt = format!("{}  {}", fib_label(lvl), fmt_price(price, dec));
                        p.text(
                            pos2(l + 4.0, left_y.min(right_y) - 2.0),
                            Align2::LEFT_BOTTOM,
                            txt,
                            font(10.5, false),
                            color,
                        );
                    }
                }
                // baseline
                p.line_segment([sp[0], sp[1]], Stroke::new(w * 0.9, color));
            }
        }
        DrawingKind::GannFan => {
            if sp.len() >= 2 {
                let (p0, p1) = (d.points[0], d.points[1]);
                let origin = sp[0];
                let end_x = sp[1].x + (sp[1].x - sp[0].x) * 0.5;
                for (i, &ratio) in GANN_RATIOS.iter().enumerate() {
                    let price = gann_price(p0.price, p1.price, ratio);
                    let y = geom.y(price);
                    let is_main = i == 0;
                    p.line_segment(
                        [origin, pos2(end_x, y)],
                        Stroke::new(
                            if is_main { w * 0.9 } else { 1.0 },
                            if is_main {
                                color
                            } else {
                                with_alpha(color, 0.75)
                            },
                        ),
                    );
                    if is_main {
                        let txt = format!("1x1  {}", fmt_price(price, dec));
                        p.text(
                            pos2(origin.x + 5.0, y - 2.0),
                            Align2::LEFT_BOTTOM,
                            txt,
                            font(10.0, true),
                            color,
                        );
                    }
                }
                p.circle_filled(origin, 3.2, color);
                let txt = format!("{}\n1x1", fmt_price(p0.price, dec));
                p.text(
                    pos2(origin.x + 6.0, origin.y - 4.0),
                    Align2::LEFT_TOP,
                    txt,
                    font(10.0, false),
                    color,
                );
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
                let l = sp[0].x.min(sp[1].x);
                let r = if fibonacci_settings.extend_right {
                    geom.plot.right()
                } else {
                    sp[0].x.max(sp[1].x)
                };
                let levels = configured_fib_levels(fibonacci_settings);
                for win in levels.windows(2) {
                    let ya = geom.y(fib_price(p0.price, p1.price, win[0]));
                    let yb = geom.y(fib_price(p0.price, p1.price, win[1]));
                    p.rect_filled(
                        Rect::from_min_max(pos2(l, ya.min(yb)), pos2(r, ya.max(yb))),
                        CornerRadius::same(0),
                        with_alpha(color, 0.06),
                    );
                }
                for lvl in levels {
                    let price = fib_price(p0.price, p1.price, lvl);
                    let y = geom.y(price);
                    p.line_segment([pos2(l, y), pos2(r, y)], Stroke::new(1.0, color));
                    if fibonacci_settings.show_prices {
                        let txt = format!("{}  {}", fib_label(lvl), fmt_price(price, dec));
                        p.text(
                            pos2(l + 4.0, y - 2.0),
                            Align2::LEFT_BOTTOM,
                            txt,
                            font(10.5, false),
                            color,
                        );
                    }
                }
            }
        }
        DrawingKind::TextNote => {
            let txt = if d.text.trim().is_empty() {
                "Text"
            } else {
                d.text.as_str()
            };
            let pos = sp[0];
            let g = p.layout_no_wrap(txt.to_owned(), font(13.0, true), color);
            let r = Rect::from_min_size(
                pos2(pos.x - 4.0, pos.y - g.size().y * 0.5 - 3.0),
                g.size() + vec2(8.0, 6.0),
            );
            if selected {
                p.rect_stroke(
                    r,
                    CornerRadius::same(3),
                    Stroke::new(1.0, with_alpha(color, 0.55)),
                    StrokeKind::Inside,
                );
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
                p.rect_stroke(
                    r,
                    CornerRadius::same(0),
                    Stroke::new(1.0, with_alpha(col, 0.55)),
                    StrokeKind::Inside,
                );
                p.line_segment([sp[0], sp[1]], Stroke::new(1.2, col));
                let mut details = Vec::with_capacity(3);
                if measure_settings.show_price_delta {
                    details.push(fmt_signed(dp, dec));
                }
                if measure_settings.show_percent {
                    details.push(format!("({})", fmt_pct(pct)));
                }
                if measure_settings.show_bar_count {
                    let first = ts_to_index(data, d.points[0].ts, tf);
                    let last = ts_to_index(data, d.points[1].ts, tf);
                    if first.is_finite() && last.is_finite() {
                        details.push(format!("{:.0} bars", (last - first).abs().round()));
                    }
                }
                if !details.is_empty() {
                    let label = details.join("  ");
                    let mid = pos2((sp[0].x + sp[1].x) * 0.5, (sp[0].y + sp[1].y) * 0.5);
                    tag(
                        &p,
                        mid,
                        Align2::CENTER_CENTER,
                        &label,
                        11.5,
                        true,
                        th.p.chart_bg,
                        with_alpha(col, 0.95),
                        vec2(6.0, 3.0),
                    );
                }
            }
        }
        DrawingKind::LongPosition | DrawingKind::ShortPosition => {
            if sp.len() >= 2 {
                let (p0, p1) = (d.points[0], d.points[1]);
                let (risk_ps, _) = position_risk_reward(p0, p1);
                let reward_ps = if d.points.len() >= 3 {
                    (d.points[2].price - p0.price).abs()
                } else {
                    risk_ps * 2.0
                };
                let (x0, x1) = (sp[0].x, sp[1].x);
                let (l, r0) = (x0.min(x1), x0.max(x1));
                let r = position_right_edge(l, r0, plot.right());
                let entry_y = geom.y(p0.price);
                let stop_y = geom.y(p1.price);
                let target_price = if d.kind == DrawingKind::LongPosition {
                    p0.price + reward_ps
                } else {
                    p0.price - reward_ps
                };
                let target_y = geom.y(target_price);
                let (py0, py1) = (entry_y.min(target_y), entry_y.max(target_y));
                p.rect_filled(
                    Rect::from_min_max(pos2(l, py0), pos2(r, py1)),
                    CornerRadius::same(0),
                    with_alpha(th.p.up, 0.15),
                );
                let (sy0, sy1) = (entry_y.min(stop_y), entry_y.max(stop_y));
                p.rect_filled(
                    Rect::from_min_max(pos2(l, sy0), pos2(r, sy1)),
                    CornerRadius::same(0),
                    with_alpha(th.p.down, 0.15),
                );
                p.line_segment(
                    [pos2(l, entry_y), pos2(r, entry_y)],
                    Stroke::new(w.max(1.4), color),
                );
                dashed_line(
                    &p,
                    pos2(l, target_y),
                    pos2(r, target_y),
                    Stroke::new(1.0, with_alpha(th.p.up, 0.9)),
                    4.0,
                    3.0,
                );
                dashed_line(
                    &p,
                    pos2(l, stop_y),
                    pos2(r, stop_y),
                    Stroke::new(1.0, with_alpha(th.p.down, 0.9)),
                    4.0,
                    3.0,
                );
                let risk_pct = if p0.price > 0.0 {
                    risk_ps / p0.price * 100.0
                } else {
                    0.0
                };
                let reward_pct = if p0.price > 0.0 {
                    reward_ps / p0.price * 100.0
                } else {
                    0.0
                };
                p.text(
                    pos2(l + 6.0, entry_y - 4.0),
                    Align2::LEFT_BOTTOM,
                    format!("Entry {}", fmt_price(p0.price, dec)),
                    font(10.5, true),
                    th.p.text,
                );
                p.text(
                    pos2(l + 6.0, target_y - 4.0),
                    Align2::LEFT_BOTTOM,
                    format!(
                        "Target {} (+{:.2}%)",
                        fmt_price(target_price, dec),
                        reward_pct.abs()
                    ),
                    font(10.5, false),
                    th.p.up,
                );
                p.text(
                    pos2(l + 6.0, stop_y + 4.0),
                    Align2::LEFT_TOP,
                    format!("Stop {} (-{:.2}%)", fmt_price(p1.price, dec), risk_pct.abs()),
                    font(10.5, false),
                    th.p.down,
                );
                let rr_y = (entry_y + target_y) * 0.5;
                p.text(
                    pos2((l + r) * 0.5, rr_y),
                    Align2::CENTER_CENTER,
                    format!("Risk / Reward  1 : {:.1}", reward_ps / risk_ps.max(1e-12)),
                    font(10.0, true),
                    th.p.text,
                );
                if (r - l) > 150.0 {
                    p.text(
                        pos2(l + 6.0, rr_y),
                        Align2::LEFT_CENTER,
                        "Profit",
                        font(10.0, false),
                        with_alpha(th.p.up, 0.9),
                    );
                }
            }
        }
        DrawingKind::Brush | DrawingKind::Polyline => {
            if sp.len() >= 2 {
                p.add(Shape::line(sp.clone(), Stroke::new(w.max(1.6), color)));
            } else if sp.len() == 1 {
                p.circle_filled(sp[0], w.max(1.6), color);
            }
        }
    }

    if selected {
        let handle_fill = Color32::from_rgb(255, 255, 255);
        let is_position = matches!(
            d.kind,
            DrawingKind::LongPosition | DrawingKind::ShortPosition
        );
        let handle_count = if is_position { sp.len().min(3) } else { sp.len() };
        for q in sp.iter().take(handle_count) {
            p.circle_filled(*q, 4.6, handle_fill);
            p.circle_stroke(*q, 4.6, Stroke::new(1.6, color));
        }
        if is_position && sp.len() >= 2 {
            let left = sp[0].x.min(sp[1].x);
            let right0 = sp[0].x.max(sp[1].x);
            let right = position_right_edge(left, right0, plot.right());
            let q = pos2(right, sp[0].y);
            p.rect_filled(
                Rect::from_center_size(q, vec2(9.0, 9.0)),
                CornerRadius::same(1),
                handle_fill,
            );
            p.rect_stroke(
                Rect::from_center_size(q, vec2(9.0, 9.0)),
                CornerRadius::same(1),
                Stroke::new(1.6, color),
                StrokeKind::Inside,
            );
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
    fibonacci_settings: &rchart_core::FibonacciSettings,
    p: Pos2,
) -> Option<(u64, Option<usize>)> {
    if hide {
        return None;
    }
    if let Some(sel) = selected {
        if let Some(d) = drawings
            .iter()
            .find(|d| d.id == sel && d.visible && !d.locked)
        {
            let sp = screen_pts(geom, data, tf, d);
            let is_position = matches!(
                d.kind,
                DrawingKind::LongPosition | DrawingKind::ShortPosition
            );
            let handle_count = if is_position { sp.len().min(3) } else { sp.len() };
            for (i, q) in sp.iter().take(handle_count).enumerate() {
                // Position target rendering uses the absolute reward distance and
                // mirrors it to the correct profit side. Use that same screen
                // coordinate for its handle, including legacy drawings whose
                // stored target anchor is on the wrong side of the entry.
                let handle_pos = if is_position && i == 2 && d.points.len() >= 3 {
                    let reward = (d.points[2].price - d.points[0].price).abs();
                    let target = if d.kind == DrawingKind::LongPosition {
                        d.points[0].price + reward
                    } else {
                        d.points[0].price - reward
                    };
                    pos2(q.x, geom.y(target))
                } else {
                    *q
                };
                if (p - handle_pos).length() <= 8.0 {
                    return Some((d.id, Some(i)));
                }
            }
            if is_position && sp.len() >= 2 {
                let left = sp[0].x.min(sp[1].x);
                let right0 = sp[0].x.max(sp[1].x);
                let right = position_right_edge(left, right0, geom.plot.right());
                if (p - pos2(right, sp[0].y)).length() <= 9.0 {
                    return Some((d.id, Some(3)));
                }
            }
        }
    }
    let plot = geom.plot;
    for d in drawings.iter().rev() {
        if !d.visible
            || (if d.kind.is_polyline() {
                d.points.is_empty()
            } else {
                d.points.len() < d.kind.anchor_count()
            })
        {
            continue;
        }
        let sp = screen_pts(geom, data, tf, d);
        if if d.kind.is_polyline() {
            sp.is_empty()
        } else {
            sp.len() < d.kind.anchor_count()
        } {
            continue;
        }
        let hit = match d.kind {
            DrawingKind::TrendLine | DrawingKind::Arrow | DrawingKind::Measure => {
                sp.len() >= 2 && point_seg_dist(p, sp[0], sp[1]) <= 7.0
                    || (d.kind == DrawingKind::Measure
                        && sp.len() >= 2
                        && Rect::from_two_pos(sp[0], sp[1]).expand(3.0).contains(p)
                        && (sp[0].y - p.y).abs() < 8.0)
            }
            DrawingKind::Ray | DrawingKind::ExtendedLine => {
                if sp.len() >= 2 {
                    let (a, b) =
                        extend_line(plot, sp[0], sp[1], d.kind == DrawingKind::ExtendedLine);
                    point_seg_dist(p, a, b) <= 7.0
                } else {
                    false
                }
            }
            DrawingKind::HorizontalLine => {
                (p.y - sp[0].y).abs() <= 6.0 && plot.x_range().contains(p.x)
            }
            DrawingKind::HorizontalRay => {
                (p.y - sp[0].y).abs() <= 6.0 && p.x >= sp[0].x - 4.0 && p.x <= plot.right() + 2.0
            }
            DrawingKind::VerticalLine => {
                (p.x - sp[0].x).abs() <= 6.0 && plot.y_range().contains(p.y)
            }
            DrawingKind::Triangle => {
                if sp.len() >= 3 {
                    let (a, b, c) = (sp[0], sp[1], sp[2]);
                    let edge = point_seg_dist(p, a, b) <= 7.0
                        || point_seg_dist(p, b, c) <= 7.0
                        || point_seg_dist(p, c, a) <= 7.0;
                    let s1 = (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y);
                    let s2 = (p.x - c.x) * (b.y - c.y) - (b.x - c.x) * (p.y - c.y);
                    let s3 = (p.x - a.x) * (c.y - a.y) - (c.x - a.x) * (p.y - a.y);
                    let inside = (s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0)
                        || (s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0);
                    edge || inside
                } else {
                    false
                }
            }
            DrawingKind::FibExtension => {
                if sp.len() >= 3 {
                    let (p0, p1, p2) = (d.points[0], d.points[1], d.points[2]);
                    let l = sp[0].x.min(sp[1].x).min(sp[2].x);
                    let r = sp[0].x.max(sp[1].x).max(sp[2].x);
                    // Match the visible geometry: the two projection legs and
                    // each horizontal Fibonacci extension level. The previous
                    // bounding-box test selected large empty areas between them.
                    point_seg_dist(p, sp[0], sp[1]) <= 7.0
                        || point_seg_dist(p, sp[1], sp[2]) <= 7.0
                        || FIB_EXT_LEVELS.iter().any(|level| {
                            let price = fib_extension_price(p0.price, p1.price, p2.price, *level);
                            let y = geom.y(price);
                            point_seg_dist(p, pos2(l, y), pos2(r, y)) <= 7.0
                        })
                } else {
                    false
                }
            }
            DrawingKind::ParallelChannel => {
                if sp.len() >= 3 {
                    if let Some(offset) = parallel_channel_offset(sp[0], sp[1], sp[2]) {
                        let (a0, a1) = extend_line(plot, sp[0], sp[1], true);
                        let (b0, b1) = (a0 + offset, a1 + offset);
                        point_seg_dist(p, a0, a1) <= 7.0
                            || point_seg_dist(p, b0, b1) <= 7.0
                    } else {
                        false
                    }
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
            DrawingKind::Rectangle => {
                sp.len() >= 2 && Rect::from_two_pos(sp[0], sp[1]).expand(4.0).contains(p)
            }
            DrawingKind::Ellipse => {
                sp.len() >= 2 && ellipse_hit(Rect::from_two_pos(sp[0], sp[1]), p, 4.0)
            }
            DrawingKind::FibRetracement => {
                if sp.len() >= 2 {
                    let (p0, p1) = (d.points[0], d.points[1]);
                    let l = sp[0].x.min(sp[1].x);
                    let r = if fibonacci_settings.extend_right {
                        geom.plot.right()
                    } else {
                        sp[0].x.max(sp[1].x)
                    };
                    sp.iter().any(|q| (*q - p).length() <= 9.0)
                        || configured_fib_levels(fibonacci_settings).iter().any(|level| {
                            let y = geom.y(fib_price(p0.price, p1.price, *level));
                            point_seg_dist(p, pos2(l, y), pos2(r, y)) <= 7.0
                        })
                } else {
                    false
                }
            }
            DrawingKind::FibChannel => {
                if sp.len() >= 2 {
                    let (p0, p1) = (d.points[0], d.points[1]);
                    let (x0, x1) = (sp[0].x, sp[1].x);
                    let l = x0.min(x1);
                    let r = if fibonacci_settings.extend_right {
                        geom.plot.right()
                    } else {
                        x0.max(x1)
                    };
                    let delta = p1.price - p0.price;
                    let screen_y_at = |x: f32, ya: f32, yb: f32| {
                        let span = x1 - x0;
                        if span.abs() <= f32::EPSILON {
                            ya
                        } else {
                            ya + (yb - ya) * ((x - x0) / span)
                        }
                    };
                    sp.iter().any(|q| (*q - p).length() <= 9.0)
                        // The baseline is rendered independently of configured
                        // levels, so it must remain selectable even when level 0
                        // is removed from the Fibonacci settings.
                        || point_seg_dist(p, sp[0], sp[1]) <= 7.0
                        || configured_fib_levels(fibonacci_settings).iter().any(|level| {
                            let offset = delta * level;
                            let ya = geom.y(p0.price + offset);
                            let yb = geom.y(p1.price + offset);
                            point_seg_dist(
                                p,
                                pos2(l, screen_y_at(l, ya, yb)),
                                pos2(r, screen_y_at(r, ya, yb)),
                            ) <= 7.0
                        })
                } else {
                    false
                }
            }
            DrawingKind::GannFan => {
                if sp.len() >= 2 {
                    let (p0, p1) = (d.points[0], d.points[1]);
                    let origin = sp[0];
                    let end_x = sp[1].x + (sp[1].x - sp[0].x) * 0.5;
                    sp.iter().any(|q| (*q - p).length() <= 9.0)
                        || GANN_RATIOS.iter().any(|ratio| {
                            let price = gann_price(p0.price, p1.price, *ratio);
                            point_seg_dist(p, origin, pos2(end_x, geom.y(price))) <= 7.0
                        })
                } else {
                    false
                }
            }
            DrawingKind::TextNote => {
                let w = (d.text.chars().count().max(4) as f32) * 7.6 + 10.0;
                Rect::from_center_size(sp[0], vec2(w, 22.0)).contains(p)
            }
            DrawingKind::LongPosition | DrawingKind::ShortPosition => {
                if sp.len() >= 2 {
                    let (_, default_reward) = position_risk_reward(d.points[0], d.points[1]);
                    // Keep legacy 3-anchor drawings editable; new position drawings
                    // use two anchors and derive a 2R target.
                    let reward_ps = d
                        .points
                        .get(2)
                        .map(|target| (target.price - d.points[0].price).abs())
                        .unwrap_or(default_reward);
                    let target = if d.kind == DrawingKind::LongPosition {
                        d.points[0].price + reward_ps
                    } else {
                        d.points[0].price - reward_ps
                    };
                    let y_t = geom.y(target);
                    let y_s = geom.y(d.points[1].price);
                    let y_e = geom.y(d.points[0].price);
                    let l = sp[0].x.min(sp[1].x);
                    let right0 = sp[0].x.max(sp[1].x);
                    let r = position_right_edge(l, right0, plot.right());
                    let (t, b) = (y_e.min(y_s).min(y_t), y_e.max(y_s).max(y_t));
                    Rect::from_min_max(pos2(l, t), pos2(r, b)).contains(p)
                } else {
                    false
                }
            }
            DrawingKind::Brush | DrawingKind::Polyline => polyline_hit(&sp, p, 7.0, d.width),
        };
        if hit {
            return Some((d.id, None));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fibonacci_levels_are_sorted_filtered_and_deduplicated() {
        let settings = rchart_core::FibonacciSettings {
            levels: vec![0.618, 0.0, 0.5, 0.5, 1.0, -0.2, 1.2, f64::NAN],
            ..Default::default()
        };
        assert_eq!(configured_fib_levels(&settings), vec![0.0, 0.5, 0.618, 1.0]);
    }

    #[test]
    fn empty_fibonacci_levels_disable_level_geometry() {
        let settings = rchart_core::FibonacciSettings {
            levels: Vec::new(),
            ..Default::default()
        };
        assert!(configured_fib_levels(&settings).is_empty());
    }

    #[test]
    fn single_point_freehand_marker_is_selectable() {
        let point = pos2(40.0, 60.0);
        assert!(polyline_hit(&[point], pos2(48.0, 60.0), 7.0, 2.0));
        assert!(!polyline_hit(&[point], pos2(60.0, 60.0), 7.0, 2.0));
    }

    #[test]
    fn position_right_edge_matches_rendering_for_reversed_and_narrow_anchors() {
        // Narrow drawings use the same 130 px minimum width regardless of
        // which anchor is leftmost, and never extend past the plot edge.
        assert_eq!(position_right_edge(100.0, 110.0, 500.0), 230.0);
        assert_eq!(position_right_edge(100.0, 110.0, 180.0), 180.0);
        // Wide drawings retain their actual right anchor.
        assert_eq!(position_right_edge(100.0, 180.0, 500.0), 180.0);
        // Reversed anchors still use the sorted left/right bounds.
        assert_eq!(position_right_edge(100.0, 220.0, 500.0), 220.0);
    }

    #[test]
    fn ellipse_hit_rejects_empty_bounding_box_corners() {
        let bounds = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 60.0));
        assert!(ellipse_hit(bounds, pos2(50.0, 30.0), 4.0));
        assert!(ellipse_hit(bounds, pos2(50.0, 0.0), 4.0));
        assert!(!ellipse_hit(bounds, pos2(2.0, 2.0), 4.0));
    }

    #[test]
    fn ellipse_hit_handles_degenerate_bounds() {
        let vertical = Rect::from_min_max(pos2(10.0, 0.0), pos2(10.0, 40.0));
        assert!(ellipse_hit(vertical, pos2(12.0, 20.0), 4.0));
        assert!(!ellipse_hit(vertical, pos2(30.0, 20.0), 4.0));
    }

    #[test]
    fn parallel_channel_offset_uses_the_full_perpendicular_vector() {
        let a = pos2(10.0, 10.0);
        let b = pos2(30.0, 20.0);
        // This point is 10 px perpendicular to the baseline and not
        // vertically aligned with either baseline anchor.
        let third = pos2(20.0, 30.0);
        let offset = parallel_channel_offset(a, b, third).unwrap();
        let base = b - a;
        assert!((offset.dot(base)).abs() < 1e-4);
        let projection = a + base * ((third - a).dot(base) / base.length_sq());
        assert!((projection + offset - third).length() < 1e-4);
        assert!(offset.x.abs() > 1.0);
        assert!(offset.y.abs() > 1.0);
    }

    #[test]
    fn parallel_channel_rejects_degenerate_baseline() {
        assert!(parallel_channel_offset(pos2(4.0, 4.0), pos2(4.0, 4.0), pos2(8.0, 9.0)).is_none());
    }

    #[test]
    fn position_target_stays_on_the_profit_side_of_entry() {
        // A long target dragged across entry is clamped just above it.
        assert_eq!(
            clamp_position_target(DrawingKind::LongPosition, 100.0, 99.0),
            100.0 + 1e-9
        );
        assert_eq!(
            clamp_position_target(DrawingKind::LongPosition, 100.0, 104.0),
            104.0
        );
        // A short target dragged across entry is clamped just below it.
        assert_eq!(
            clamp_position_target(DrawingKind::ShortPosition, 100.0, 101.0),
            100.0 - 1e-9
        );
        assert_eq!(
            clamp_position_target(DrawingKind::ShortPosition, 100.0, 96.0),
            96.0
        );
        // Other kinds are untouched.
        assert_eq!(
            clamp_position_target(DrawingKind::TrendLine, 100.0, 99.0),
            99.0
        );
    }
}
