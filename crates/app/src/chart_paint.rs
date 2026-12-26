//! Painting of the chart canvas: grid, series, indicators, drawings, overlays, axes, legend.

use crate::chart_drawings::{draw_drawing, screen_pts};
use crate::chart_geo::*;
use crate::chart_series::draw_plot;
use crate::state::{App, ChartType};
use crate::theme::{fill_from, font, parse_color, with_alpha, Theme};
use crate::ChartZone;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use rchart_core::{
    fmt_pct, fmt_price, fmt_qty, fmt_signed, fmt_utc_datetime, fmt_volume, nice_ticks, ChartPoint,
    Drawing, DrawingKind, Plot, PlotKind, Timeframe, Ts,
};
use std::f32::consts::PI;
use rchart_data::symbol_info;
use crate::chart_input::DRAW_DEFAULT_COLOR;

fn indicator_legend(inst: &crate::state::IndicatorInstance, idx: usize, th: &Theme) -> (String, Color32) {
    let params = inst
        .def
        .params
        .iter()
        .map(|ps| fmt_qty(*inst.params.get(&ps.key).unwrap_or(&ps.default)))
        .collect::<Vec<_>>()
        .join(" ");
    let mut vals: Vec<String> = Vec::new();
    for pl in inst.plots.iter().take(4) {
        if let Some(v) = pl.data.get(idx).copied().flatten() {
            if v.is_finite() {
                vals.push(fmt_axis_num(v));
            }
        }
    }
    let value_txt = if vals.is_empty() { "—".to_string() } else { vals.join("  ") };
    let text = if params.is_empty() {
        format!("{}  {}", inst.def.short_name, value_txt)
    } else {
        format!("{} {}  {}", inst.def.short_name, params, value_txt)
    };
    let slot = inst.plots.first().map(|p| p.color_slot).unwrap_or(0);
    let ci = inst.color_idx(0, slot);
    (text, th.indicator_color(ci))
}

fn draw_crosshair_tooltip(
    app: &App,
    th: &Theme,
    p: &Painter,
    geom: &Geom,
    data: &[rchart_core::Candle],
    hover: Pos2,
) {
    let n = data.len();
    if n == 0 || !geom.plot.contains(hover) {
        return;
    }
    let idx = geom.idx_at(hover.x).round().clamp(0.0, n as f64 - 1.0) as usize;
    let c = data[idx];
    let prev = if idx > 0 { data[idx - 1].close } else { c.open };
    let chg = c.close - prev;
    let pct = if prev != 0.0 { chg / prev * 100.0 } else { 0.0 };
    let chg_col = if chg >= 0.0 { th.p.up } else { th.p.down };

    let mut rows: Vec<(String, String, Color32)> = Vec::new();
    rows.push((fmt_utc_datetime(c.ts), String::new(), th.p.text));
    rows.push(("O".to_string(), fmt_price(c.open, geom.dec), th.p.text_muted));
    rows.push(("H".to_string(), fmt_price(c.high, geom.dec), th.p.text_muted));
    rows.push(("L".to_string(), fmt_price(c.low, geom.dec), th.p.text_muted));
    rows.push(("C".to_string(), fmt_price(c.close, geom.dec), chg_col));
    rows.push(("Vol".to_string(), fmt_volume(c.volume), th.p.text_muted));
    for inst in &app.indicators {
        if !inst.visible {
            continue;
        }
        for (pi, pl) in inst.plots.iter().enumerate() {
            if let Some(v) = pl.data.get(idx).copied().flatten() {
                if v.is_finite() {
                    let name = if inst.def.outputs.len() > 1 {
                        let out = inst.def.outputs.get(pi).map(|o| o.label.as_str()).unwrap_or("");
                        format!("{} {out}", inst.def.short_name)
                    } else {
                        inst.def.short_name.clone()
                    };
                    rows.push((name, fmt_axis_num(v), th.indicator_color(inst.color_idx(pi, pl.color_slot))));
                }
            }
        }
    }
    if rows.len() > 18 {
        rows.truncate(18);
    }

    let label_f = font(11.0, false);
    let value_f = font(11.0, false);
    let label_w = rows
        .iter()
        .map(|(l, _, _)| p.layout_no_wrap(l.clone(), label_f.clone(), th.p.text).size().x)
        .fold(0.0_f32, f32::max);
    let value_w = rows
        .iter()
        .map(|(_, v, _)| p.layout_no_wrap(v.clone(), value_f.clone(), th.p.text).size().x)
        .fold(0.0_f32, f32::max);
    let pad_x = 9.0;
    let pad_y = 7.0;
    let row_h = 16.0;
    let w = label_w + value_w + pad_x * 2.0 + 10.0;
    let h = rows.len() as f32 * row_h + pad_y * 2.0 + 8.0;

    let mut x = hover.x + 16.0;
    let mut y = hover.y - h - 16.0;
    if x + w > geom.plot.right() - 4.0 {
        x = hover.x - w - 16.0;
    }
    if y < geom.plot.top() + 4.0 {
        y = geom.plot.top() + 4.0;
    }
    if y + h > geom.plot.bottom() - 4.0 {
        y = geom.plot.bottom() - h - 4.0;
    }
    let rect = Rect::from_min_max(pos2(x, y), pos2(x + w, y + h));
    p.rect_filled(rect, CornerRadius::same(5), th.p.elevated);
    p.rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0, th.p.border), StrokeKind::Inside);

    let mut yy = rect.top() + pad_y;
    for (i, (l, v, col)) in rows.iter().enumerate() {
        if i == 1 {
            p.line_segment(
                [pos2(rect.left() + pad_x, yy - 4.0), pos2(rect.right() - pad_x, yy - 4.0)],
                Stroke::new(1.0, th.p.border),
            );
            yy += 4.0;
        }
        p.text(pos2(rect.left() + pad_x, yy), Align2::LEFT_CENTER, l, label_f.clone(), th.p.text_muted);
        p.text(pos2(rect.right() - pad_x, yy), Align2::RIGHT_CENTER, v, value_f.clone(), *col);
        yy += row_h;
    }
    let _ = pct;
}

pub fn paint(
    app: &App,
    th: &Theme,
    p: &Painter,
    geom: &Geom,
    data: &[rchart_core::Candle],
    hover: Option<Pos2>,
    zones: &mut Vec<(Rect, ChartZone)>,
) {
    let area = geom.area;
    let plot = geom.plot;
    let price_axis = geom.price_axis;
    let time_axis = geom.time_axis;
    let tf = app.timeframe;
    let dec = geom.dec;
    let n = data.len();
    let (i0, i1) = geom.visible_indices();
    let ticks = time_ticks(geom, data, tf);
    let body_w = (geom.bar_width * 0.70).clamp(1.0, 26.0);
    let wick_w = (geom.bar_width * 0.12).clamp(1.0, 2.2);
    let up_col = th.p.up;
    let down_col = th.p.down;
    let chart_bg = th.p.chart_bg;

    if n == 0 {
        return;
    }

    // ---------------------------------------------------------------- main grid
    for (ts, _) in &ticks {
        let x = geom.x(ts_to_index(data, *ts as f64, tf));
        if x < plot.left() || x > plot.right() {
            continue;
        }
        if app.show_grid {
            p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, th.p.grid));
        }
    }
    let price_ticks = nice_ticks(geom.pmin, geom.pmax, ((plot.height() / 46.0) as usize).clamp(2, 12));
    for t in &price_ticks {
        if *t < geom.pmin || *t > geom.pmax {
            continue;
        }
        let y = geom.y(*t);
        if y < plot.top() + 1.0 || y > plot.bottom() - 1.0 {
            continue;
        }
        if app.show_grid {
            p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, th.p.grid));
        }
        p.text(
            pos2(price_axis.left() + 8.0, y),
            Align2::LEFT_CENTER,
            geom.axis_label(*t),
            font(11.0, false),
            th.p.axis_text,
        );
    }

    // ---------------------------------------------------------------- main series
    match app.chart_type {
        ChartType::Line | ChartType::Area => {
            let pts: Vec<Pos2> = (i0..=i1)
                .map(|i| pos2(geom.x(i as f64), geom.y(data[i].close)))
                .collect();
            if app.chart_type == ChartType::Area && pts.len() >= 2 {
                let mut poly = pts.clone();
                poly.push(pos2(geom.x(i1 as f64), plot.bottom()));
                poly.push(pos2(geom.x(i0 as f64), plot.bottom()));
                p.add(Shape::convex_polygon(poly, with_alpha(th.p.accent, 0.12), Stroke::NONE));
            }
            if pts.len() >= 2 {
                p.add(Shape::line(pts, Stroke::new(1.7, th.p.accent)));
            } else if pts.len() == 1 {
                p.circle_filled(pts[0], 2.2, th.p.accent);
            }
        }
        ChartType::Bars => {
            let st_w = wick_w.max(1.2);
            for i in i0..=i1 {
                let c = &data[i];
                let x = geom.x(i as f64);
                let up = c.close >= c.open;
                let col = if up { up_col } else { down_col };
                let st = Stroke::new(st_w, col);
                p.line_segment([pos2(x, geom.y(c.high)), pos2(x, geom.y(c.low))], st);
                let tick = (body_w * 0.55).max(2.0);
                p.line_segment([pos2(x - tick, geom.y(c.open)), pos2(x, geom.y(c.open))], st);
                p.line_segment([pos2(x, geom.y(c.close)), pos2(x + tick, geom.y(c.close))], st);
            }
        }
        _ => {
            for i in i0..=i1 {
                let c = &data[i];
                let x = geom.x(i as f64);
                let up = c.close >= c.open;
                let col = if up { up_col } else { down_col };
                p.line_segment([pos2(x, geom.y(c.high)), pos2(x, geom.y(c.low))], Stroke::new(wick_w, col));
                let yo = geom.y(c.open);
                let yc = geom.y(c.close);
                let (top, bot) = if yo <= yc { (yo, yc) } else { (yc, yo) };
                let bot = bot.max(top + 1.0);
                let body = Rect::from_min_max(pos2(x - body_w * 0.5, top), pos2(x + body_w * 0.5, bot));
                if app.chart_type == ChartType::Hollow && up && body_w >= 3.0 {
                    p.rect_filled(body, CornerRadius::same(0), chart_bg);
                    p.rect_stroke(body, CornerRadius::same(0), Stroke::new(1.0, col), StrokeKind::Inside);
                } else {
                    p.rect_filled(body, CornerRadius::same(0), col);
                }
            }
        }
    }

    // ---------------------------------------------------------------- overlay indicators
    for inst in &app.indicators {
        if !inst.visible || !inst.def.overlay {
            continue;
        }
        for (pi, pl) in inst.plots.iter().enumerate() {
            let col = th.indicator_color(inst.color_idx(pi, pl.color_slot));
            let zero_y = geom.y(0.0).clamp(plot.top(), plot.bottom());
            draw_plot(
                p,
                pl,
                |i| geom.x(i as f64),
                |v| geom.y(v),
                i0,
                i1,
                col,
                with_alpha(col, 0.7),
                with_alpha(col, 0.7),
                zero_y,
                plot.bottom(),
                geom.bar_width,
            );
        }
    }

    // ---------------------------------------------------------------- sub panes
    let mut sub_legend_rows: Vec<(Rect, String, Color32, usize)> = Vec::new();
    for sp in &geom.subs {
        let rect = sp.rect;
        let inst = &app.indicators[sp.idx];
        p.line_segment(
            [pos2(area.left(), rect.top()), pos2(area.right(), rect.top())],
            Stroke::new(1.0, th.p.border),
        );
        p.line_segment(
            [pos2(rect.right(), rect.top()), pos2(rect.right(), rect.bottom())],
            Stroke::new(1.0, th.p.border),
        );
        let (lo, hi) = pane_range(inst, i0, i1);
        let y_of = move |v: f64| -> f32 {
            rect.bottom() - ((v - lo) / (hi - lo).max(1e-12)) as f32 * rect.height()
        };
        for t in nice_ticks(lo, hi, 4) {
            if t < lo || t > hi {
                continue;
            }
            let y = y_of(t);
            if y < rect.top() + 1.0 || y > rect.bottom() - 1.0 {
                continue;
            }
            if app.show_grid {
                p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, th.p.grid));
            }
            p.text(
                pos2(price_axis.left() + 8.0, y),
                Align2::LEFT_CENTER,
                fmt_axis_num(t),
                font(11.0, false),
                th.p.axis_text,
            );
        }
        for h in &inst.def.hlines {
            if *h < lo || *h > hi {
                continue;
            }
            let y = y_of(*h);
            dashed_line(
                p,
                pos2(plot.left(), y),
                pos2(plot.right(), y),
                Stroke::new(1.0, with_alpha(th.p.text_faint, 0.85)),
                3.0,
                4.0,
            );
        }
        for (pi, pl) in inst.plots.iter().enumerate() {
            let col = th.indicator_color(inst.color_idx(pi, pl.color_slot));
            let zero_y = y_of(0.0).clamp(rect.top(), rect.bottom());
            draw_plot(
                p,
                pl,
                |i| geom.x(i as f64),
                y_of,
                i0,
                i1,
                col,
                with_alpha(up_col, 0.62),
                with_alpha(down_col, 0.62),
                zero_y,
                rect.bottom(),
                geom.bar_width,
            );
        }

        // pane legend
        let hovered_idx = hover
            .filter(|hp| plot.contains(*hp) || rect.contains(*hp))
            .map(|hp| (geom.idx_at(hp.x.clamp(plot.left(), plot.right())).round() as isize).clamp(0, n as isize - 1) as usize)
            .unwrap_or(i1);
        let (text, col) = indicator_legend(inst, hovered_idx, th);
        let g = p.layout_no_wrap(text.clone(), font(11.5, true), col);
        let origin = pos2(rect.left() + 10.0, rect.top() + 7.0);
        let bg_rect = Rect::from_min_size(origin - vec2(5.0, 2.0), g.size() + vec2(40.0, 4.0));
        p.rect_filled(bg_rect, CornerRadius::same(4), with_alpha(th.p.chart_bg, 0.72));
        p.galley(origin, g.clone(), col);
        let x_btn = Rect::from_center_size(pos2(origin.x + g.size().x + 16.0, origin.y + g.size().y * 0.5), vec2(18.0, 18.0));
        p.line_segment([pos2(x_btn.center().x - 3.5, x_btn.center().y - 3.5), pos2(x_btn.center().x + 3.5, x_btn.center().y + 3.5)], Stroke::new(1.3, th.p.text_muted));
        p.line_segment([pos2(x_btn.center().x + 3.5, x_btn.center().y - 3.5), pos2(x_btn.center().x - 3.5, x_btn.center().y + 3.5)], Stroke::new(1.3, th.p.text_muted));
        zones.push((Rect::from_min_size(origin - vec2(5.0, 2.0), g.size() + vec2(6.0, 4.0)), ChartZone::IndSettings(sp.idx)));
        zones.push((x_btn, ChartZone::IndRemove(sp.idx)));
        sub_legend_rows.push((bg_rect, text, col, sp.idx));
    }

    // ---------------------------------------------------------------- sub-pane dividers (drag handles)
    for div in &geom.dividers {
        p.rect_filled(*div, CornerRadius::same(0), th.p.border);
        let mid = div.center();
        let gh = Stroke::new(1.0, th.p.text_muted);
        p.line_segment([pos2(mid.x - 6.0, mid.y), pos2(mid.x + 6.0, mid.y)], gh);
    }

    // ---------------------------------------------------------------- empty / loading state
    if data.is_empty() {
        let msg = match (&app.load_error, app.loading) {
            (Some(e), _) => format!("Could not load {} {}\n{e}\nCheck your connection — cached charts may still be available.", app.symbol, tf.label()),
            (None, true) => format!("Loading {} {} …", app.symbol, tf.label()),
            (None, false) => format!("No data for {} {}", app.symbol, tf.label()),
        };
        p.text(plot.center(), Align2::CENTER_CENTER, msg, font(13.5, false), th.p.text_muted);
    }

    // ---------------------------------------------------------------- watermark
    if n > 0 {
        let info = symbol_info(&app.symbol);
        let wm = format!("{}  ·  {}", info.pair_label(), tf.label());
        p.text(
            pos2((plot.left() + plot.right()) * 0.5, (plot.top() + plot.bottom()) * 0.5),
            Align2::CENTER_CENTER,
            &wm,
            font(44.0, true),
            with_alpha(th.p.text, 0.045),
        );
    }

    // ---------------------------------------------------------------- drawings
    if !app.hide_drawings {
        for d in &app.drawings.drawings {
            if !d.visible {
                continue;
            }
            let sel = app.selected == Some(d.id);
            draw_drawing(p, geom, data, tf, d, sel, th);
        }
        // draft preview under construction
        if let Some(dr) = &app.draft {
            let mut pts = dr.points.clone();
            if let Some(hp) = hover.filter(|q| plot.contains(*q) && dr.kind != DrawingKind::TextNote) {
                if dr.kind == DrawingKind::Brush {
                    if let Some(lastp) = dr.points.last() {
                        let cur = anchor_from_screen(geom, data, tf, false, hp);
                        let step = tf.as_secs() as f64 * 1000.0;
                        if (cur.ts - lastp.ts).abs() >= step * 0.12 {
                            pts.push(cur);
                        }
                    }
                } else {
                    let cur = anchor_from_screen(geom, data, tf, app.magnet, hp);
                    let need = dr.kind.anchor_count();
                    if pts.len() < need {
                        pts.push(cur);
                    } else if pts.len() == need && need >= 2 {
                        // dragging / moving the last anchor
                        let last = pts.len() - 1;
                        pts[last] = cur;
                    }
                }
            }
            if pts.len() >= 1 {
                let mut tmp = Drawing::new(0, dr.kind, pts, DRAW_DEFAULT_COLOR);
                tmp.fill_color = Some("#4c8dff22".to_string());
                draw_drawing(p, geom, data, tf, &tmp, false, th);
            }
        }
    }

    // ---------------------------------------------------------------- alerts
    for a in &app.alerts {
        if a.symbol != app.symbol || !a.enabled || a.triggered {
            continue;
        }
        let y = geom.y(a.price);
        if y < plot.top() + 4.0 || y > plot.bottom() - 4.0 {
            continue;
        }
        let col = th.p.warning;
        dashed_line(p, pos2(plot.left(), y), pos2(plot.right(), y), Stroke::new(1.2, with_alpha(col, 0.85)), 6.0, 4.0);
        let txt = format!("Alert  {}  {}", a.condition.label(), geom.axis_label(a.price));
        let g = p.layout_no_wrap(txt, font(10.5, true), Color32::from_rgb(20, 20, 20));
        let r = Rect::from_min_size(pos2(plot.right() - g.size().x - 16.0, y - g.size().y - 4.0), g.size() + vec2(10.0, 4.0));
        p.rect_filled(r, CornerRadius::same(3), col);
        p.galley(r.min + vec2(5.0, 2.0), g, Color32::from_rgb(20, 20, 20));
    }

    // ---------------------------------------------------------------- paper positions & orders
    let line_tag = |y: f32, text: String, col: Color32, p: &Painter| {
        let g = p.layout_no_wrap(text, font(10.5, true), Color32::WHITE);
        let r = Rect::from_min_size(pos2(plot.left() + 8.0, y - g.size().y - 4.0), g.size() + vec2(10.0, 4.0));
        p.rect_filled(r, CornerRadius::same(3), col);
        p.galley(r.min + vec2(5.0, 2.0), g, Color32::WHITE);
    };
    for pos in app.paper.positions.iter().filter(|q| q.symbol == app.symbol) {
        let side_long = pos.side == rchart_core::Side::Buy;
        let col = if side_long { th.p.buy } else { th.p.sell };
        let y = geom.y(pos.entry);
        if y > plot.top() && y < plot.bottom() {
            dashed_line(p, pos2(plot.left(), y), pos2(plot.right(), y), Stroke::new(1.2, col), 5.0, 3.0);
            line_tag(y, format!("{} {} @ {}", if side_long { "LONG" } else { "SHORT" }, fmt_qty(pos.qty), geom.axis_label(pos.entry)), col, p);
        }
        if let Some(sl) = pos.stop_loss {
            let y = geom.y(sl);
            if y > plot.top() && y < plot.bottom() {
                dashed_line(p, pos2(plot.left(), y), pos2(plot.right(), y), Stroke::new(1.0, with_alpha(th.p.down, 0.85)), 3.0, 4.0);
                line_tag(y, format!("SL {}", geom.axis_label(sl)), with_alpha(th.p.down, 0.9), p);
            }
        }
        if let Some(tp) = pos.take_profit {
            let y = geom.y(tp);
            if y > plot.top() && y < plot.bottom() {
                dashed_line(p, pos2(plot.left(), y), pos2(plot.right(), y), Stroke::new(1.0, with_alpha(th.p.up, 0.85)), 3.0, 4.0);
                line_tag(y, format!("TP {}", geom.axis_label(tp)), with_alpha(th.p.up, 0.9), p);
            }
        }
    }
    for o in app.paper.orders.iter().filter(|q| q.symbol == app.symbol) {
        let y = geom.y(o.price);
        if y > plot.top() && y < plot.bottom() {
            let col = th.p.text_muted;
            dashed_line(p, pos2(plot.left(), y), pos2(plot.right(), y), Stroke::new(1.0, col), 2.0, 4.0);
            let kind = match o.order_type {
                rchart_core::OrderType::Limit => "Limit",
                rchart_core::OrderType::Stop => "Stop",
                rchart_core::OrderType::Market => "Market",
            };
            line_tag(y, format!("{} {} {}", kind, if o.side == rchart_core::Side::Buy { "Buy" } else { "Sell" }, geom.axis_label(o.price)), col, p);
        }
    }

    // ---------------------------------------------------------------- last price line + countdown
    let last_candle = data.last().copied();
    let last_close = app.last_price.or(last_candle.map(|c| c.close));
    if app.show_last_price && n > 0 {
        if let (Some(lp), Some(lc)) = (last_close, last_candle) {
            let y = geom.y(lp);
            let dir_up = lp >= lc.open;
            let col = if app.replay.active { th.p.accent } else if dir_up { th.p.up } else { th.p.down };
            if y >= plot.top() && y <= plot.bottom() {
                dashed_line(p, pos2(plot.left(), y), pos2(plot.right(), y), Stroke::new(1.0, with_alpha(col, 0.75)), 4.0, 4.0);
                let label = geom.axis_label(lp);
                let r = Rect::from_min_max(pos2(price_axis.left() + 1.0, y - 10.0), pos2(price_axis.right() - 1.0, y + 10.0));
                p.rect_filled(r, CornerRadius::same(3), col);
                p.text(r.center(), Align2::CENTER_CENTER, label, font(11.0, true), Color32::from_rgb(255, 255, 255));
            }
            // countdown to candle close (only on intraday timeframes and when live)
            let step_ms = tf.as_secs() * 1000;
            let now = crate::state::now_ms();
            if !app.replay.active && tf.as_secs() < 86_400 {
                let close_at = lc.ts + step_ms;
                let remain = (close_at - now).max(0);
                let secs = remain / 1000;
                let cd = format!("{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60);
                let g = p.layout_no_wrap(cd, font(11.0, false), th.p.text_muted);
                p.galley(pos2(price_axis.right() - g.size().x - 8.0, plot.top() + 8.0), g, th.p.text_muted);
            }
        }
    }

    // ---------------------------------------------------------------- axes frames
    p.line_segment([pos2(price_axis.left(), area.top()), pos2(price_axis.left(), time_axis.bottom())], Stroke::new(1.0, th.p.border));
    p.line_segment([pos2(area.left(), time_axis.top()), pos2(area.right(), time_axis.top())], Stroke::new(1.0, th.p.border));
    p.rect_filled(Rect::from_min_max(pos2(price_axis.left(), time_axis.top()), time_axis.max), CornerRadius::same(0), th.p.panel);

    // time axis labels
    for (ts, label) in &ticks {
        let x = geom.x(ts_to_index(data, *ts as f64, tf));
        if x < plot.left() + 4.0 || x > plot.right() - 4.0 {
            continue;
        }
        p.line_segment([pos2(x, time_axis.top()), pos2(x, time_axis.top() + 4.0)], Stroke::new(1.0, th.p.border));
        p.text(pos2(x, time_axis.center().y + 1.5), Align2::CENTER_CENTER, label, font(11.0, false), th.p.axis_text);
    }

    // ---------------------------------------------------------------- replay frontier
    if app.replay.active && n > 0 {
        let x = geom.x((n - 1) as f64) + geom.bar_width * 0.5;
        if x >= plot.left() && x <= plot.right() {
            dashed_line(p, pos2(x, area.top()), pos2(x, area.bottom()), Stroke::new(1.2, with_alpha(th.p.accent, 0.8)), 5.0, 4.0);
        }
    }

    // ---------------------------------------------------------------- crosshair
    if let Some(hp) = hover.filter(|q| area.contains(*q)) {
        let ch = th.p.crosshair;
        let ch_stroke = Stroke::new(1.0, with_alpha(ch, 0.8));
        if plot.contains(hp) || price_axis.contains(hp) {
            dashed_line(p, pos2(plot.left(), hp.y), pos2(plot.right(), hp.y), ch_stroke, 3.0, 3.0);
            let label = geom.axis_label(geom.price_at(hp.y));
            let r = Rect::from_min_max(pos2(price_axis.left() + 1.0, hp.y - 10.0), pos2(price_axis.right() - 1.0, hp.y + 10.0));
            p.rect_filled(r, CornerRadius::same(3), th.p.elevated);
            p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, th.p.border), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, label, font(11.0, true), th.p.text);
        }
        if hp.x >= plot.left() && hp.x <= plot.right() {
            let x = hp.x.clamp(plot.left(), plot.right());
            dashed_line(p, pos2(x, plot.top()), pos2(x, plot.bottom()), ch_stroke, 3.0, 3.0);
            for sp in &geom.subs {
                if sp.rect.contains(hp) {
                    dashed_line(p, pos2(x, sp.rect.top()), pos2(x, sp.rect.bottom()), ch_stroke, 3.0, 3.0);
                }
            }
            if n > 0 {
                let idx = geom.idx_at(x).clamp(0.0, (n - 1) as f64);
                let ts = index_to_ts(data, idx, tf);
                let label = fmt_utc_datetime(ts as i64);
                let g = p.layout_no_wrap(label, font(11.0, true), th.p.text);
                let w = g.size().x + 16.0;
                let cx = x.clamp(time_axis.left() + w * 0.5, time_axis.right() - w * 0.5);
                let r = Rect::from_center_size(pos2(cx, time_axis.center().y), vec2(w, 20.0));
                p.rect_filled(r, CornerRadius::same(3), th.p.elevated);
                p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, th.p.border), StrokeKind::Inside);
                p.galley(pos2(r.center().x - g.size().x * 0.5, r.center().y - g.size().y * 0.5), g, th.p.text);
            }
        }
        for sp in &geom.subs {
            if sp.rect.contains(hp) {
                let rect = sp.rect;
                let inst = &app.indicators[sp.idx];
                let (lo, hi) = pane_range(inst, i0, i1);
                let v = lo + ((rect.bottom() - hp.y) / rect.height().max(1.0)) as f64 * (hi - lo);
                dashed_line(p, pos2(plot.left(), hp.y), pos2(plot.right(), hp.y), ch_stroke, 3.0, 3.0);
                let label = fmt_axis_num(v);
                let r = Rect::from_min_max(pos2(price_axis.left() + 1.0, hp.y - 10.0), pos2(price_axis.right() - 1.0, hp.y + 10.0));
                p.rect_filled(r, CornerRadius::same(3), th.p.elevated);
                p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, th.p.border), StrokeKind::Inside);
                p.text(r.center(), Align2::CENTER_CENTER, label, font(11.0, true), th.p.text);
            }
        }
    }

    // ---------------------------------------------------------------- crosshair tooltip
    if let Some(hp) = hover.filter(|q| geom.plot.contains(*q)) {
        draw_crosshair_tooltip(app, th, p, &geom, data, hp);
    }
    if let Some(e) = &app.load_error {
        if !data.is_empty() {
            p.text(pos2(plot.right() - 10.0, plot.top() + 14.0), Align2::RIGHT_CENTER, e.as_str(), font(10.5, false), th.p.warning);
        }
    }

    let _ = (PI, fill_from, parse_color, fmt_volume, screen_pts, Ts::default, Timeframe::M1, DrawingKind::Brush);
}
