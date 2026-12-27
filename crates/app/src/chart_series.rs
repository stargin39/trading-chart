//! Drawing indicator plot series (lines, areas, histograms, dots) on any pane.

use crate::theme::with_alpha;
use egui::{pos2, Color32, CornerRadius, Painter, Pos2, Shape, Stroke};
use rchart_core::{Plot, PlotKind};

#[allow(clippy::too_many_arguments)]
pub fn draw_plot<FX: Fn(usize) -> f32, FY: Fn(f64) -> f32>(
    painter: &Painter,
    plot: &Plot,
    x_of: FX,
    y_of: FY,
    i0: usize,
    i1: usize,
    color: Color32,
    hist_up: Color32,
    hist_down: Color32,
    zero_y: f32,
    bottom_y: f32,
    bar_width: f32,
) {
    let len = plot.data.len();
    if len == 0 || i1 >= len && i0 >= len {
        return;
    }
    let end = i1.min(len - 1);
    if i0 > end {
        return;
    }
    match plot.kind {
        PlotKind::Line => {
            draw_line_segments(painter, plot, &x_of, &y_of, i0, end, color, 1.6, None);
        }
        PlotKind::Area => {
            draw_line_segments(
                painter,
                plot,
                &x_of,
                &y_of,
                i0,
                end,
                color,
                1.5,
                Some(bottom_y),
            );
        }
        PlotKind::Dots => {
            let r = (bar_width * 0.20).clamp(1.4, 3.0);
            for i in i0..=end {
                if let Some(v) = plot.data[i] {
                    if v.is_finite() {
                        painter.circle_filled(pos2(x_of(i), y_of(v)), r, color);
                    }
                }
            }
        }
        PlotKind::Histogram => {
            let half = (bar_width * 0.31).clamp(0.6, 9.0);
            for i in i0..=end {
                if let Some(v) = plot.data[i] {
                    if !v.is_finite() {
                        continue;
                    }
                    let x = x_of(i);
                    let y = y_of(v);
                    let top = y.min(zero_y);
                    let bot = y.max(zero_y).max(top + 0.8);
                    let col = if v >= 0.0 { hist_up } else { hist_down };
                    painter.rect_filled(
                        egui::Rect::from_min_max(pos2(x - half, top), pos2(x + half, bot)),
                        CornerRadius::same(0),
                        col,
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line_segments<FX: Fn(usize) -> f32, FY: Fn(f64) -> f32>(
    painter: &Painter,
    plot: &Plot,
    x_of: &FX,
    y_of: &FY,
    i0: usize,
    end: usize,
    color: Color32,
    width: f32,
    area_to: Option<f32>,
) {
    let stroke = Stroke::new(width, color);
    let mut cur: Vec<Pos2> = Vec::new();
    let flush = |pts: &mut Vec<Pos2>| {
        if pts.len() >= 2 {
            if let Some(base) = area_to {
                let first = pts[0];
                let last = *pts.last().unwrap();
                let mut poly = pts.clone();
                poly.push(pos2(last.x, base));
                poly.push(pos2(first.x, base));
                painter.add(Shape::convex_polygon(
                    poly,
                    with_alpha(color, 0.11),
                    Stroke::NONE,
                ));
            }
            painter.add(Shape::line(pts.clone(), stroke));
        } else if pts.len() == 1 {
            painter.circle_filled(pts[0], width * 0.9, color);
        }
        pts.clear();
    };
    for i in i0..=end {
        match plot.data.get(i).copied().flatten() {
            Some(v) if v.is_finite() => cur.push(pos2(x_of(i), y_of(v))),
            _ => flush(&mut cur),
        }
    }
    flush(&mut cur);
}
