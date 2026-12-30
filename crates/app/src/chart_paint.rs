//! Painting of the chart canvas: grid, series, indicators, drawings, overlays, axes, legend.

use crate::chart_drawings::{draw_drawing, screen_pts};
use crate::chart_geo::*;
use crate::chart_input::DRAW_DEFAULT_COLOR;
use crate::chart_series::draw_plot;
use crate::state::{App, ChartType};
use crate::theme::{fill_from, font, parse_color, with_alpha, Theme};
use crate::widgets::{paint_symbol_badge, truncate_to_width};
use crate::ChartZone;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
};
use rchart_core::Candle;
use rchart_core::{
    fmt_pct, fmt_price, fmt_qty, fmt_signed, fmt_utc_datetime, fmt_volume, nice_ticks, ChartPoint,
    Drawing, DrawingKind, Plot, PlotKind, Timeframe, Ts,
};
use rchart_data::symbol_info;
use std::f32::consts::PI;

const DAY_MS: i64 = 86_400_000;

fn weekday_utc(ts: i64) -> i64 {
    (ts.div_euclid(DAY_MS) + 4).rem_euclid(7)
}

fn month_days(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    ((rchart_core::ymd_to_ts(ny, nm, 1) - rchart_core::ymd_to_ts(year, month, 1)) / DAY_MS) as u32
}

fn nth_sunday(year: i32, month: u32, nth: u32) -> u32 {
    let first = rchart_core::ymd_to_ts(year, month, 1);
    let first_sunday_offset = (7 - weekday_utc(first)) % 7;
    1 + first_sunday_offset as u32 + 7 * (nth - 1)
}

fn last_sunday(year: i32, month: u32) -> u32 {
    let last = month_days(year, month);
    let ts = rchart_core::ymd_to_ts(year, month, last);
    last - weekday_utc(ts) as u32
}

fn session_dst_flags(ts: i64) -> (bool, bool) {
    let (year, _, _) = rchart_core::ts_to_ymd(ts);
    let uk_start = rchart_core::ymd_to_ts(year, 3, last_sunday(year, 3)) + 3_600_000;
    let uk_end = rchart_core::ymd_to_ts(year, 10, last_sunday(year, 10)) + 3_600_000;
    // US DST starts at 02:00 EST (07:00 UTC), ends at 02:00 EDT (06:00 UTC).
    let us_start = rchart_core::ymd_to_ts(year, 3, nth_sunday(year, 3, 2)) + 7 * 3_600_000;
    let us_end = rchart_core::ymd_to_ts(year, 11, nth_sunday(year, 11, 1)) + 6 * 3_600_000;
    ((ts >= uk_start && ts < uk_end), (ts >= us_start && ts < us_end))
}

fn market_session_for_candle(ts: i64, include_weekends: bool) -> &'static str {
    let day = ts.div_euclid(DAY_MS);
    let weekday = (day + 4).rem_euclid(7);
    if !include_weekends && (weekday == 0 || weekday == 6) {
        return "WEEKEND";
    }
    let hour = ts.rem_euclid(DAY_MS) / 3_600_000;
    let (uk_dst, us_dst) = session_dst_flags(ts);
    let london_start = if uk_dst { 7 } else { 8 };
    let ny_start = if us_dst { 12 } else { 13 };
    let tokyo = (0..9).contains(&hour);
    let london = (london_start..london_start + 9).contains(&hour);
    let new_york = (ny_start..ny_start + 9).contains(&hour);
    match (tokyo, london, new_york) {
        (true, true, true) => "TOKYO · LONDON · NY",
        (true, true, false) => "TOKYO · LONDON",
        (false, true, true) => "LONDON · NEW YORK",
        (true, false, true) => "TOKYO · NEW YORK",
        (true, false, false) => "TOKYO",
        (false, true, false) => "LONDON",
        (false, false, true) => "NEW YORK",
        _ => "OFF SESSION",
    }
}

fn session_color(label: &str, th: &Theme) -> Color32 {
    if label.contains("NEW YORK") { with_alpha(th.p.accent, 0.92) }
    else if label.contains("LONDON") { with_alpha(th.p.up, 0.92) }
    else if label.contains("TOKYO") { with_alpha(th.p.warning, 0.92) }
    else { th.p.text_faint }
}

fn indicator_legend(
    inst: &crate::state::IndicatorInstance,
    idx: usize,
    th: &Theme,
) -> (String, Color32) {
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
    let value_txt = if vals.is_empty() {
        "—".to_string()
    } else {
        vals.join("  ")
    };
    let text = if params.is_empty() {
        format!("{}  {}", inst.def.short_name, value_txt)
    } else {
        format!("{} {}  {}", inst.def.short_name, params, value_txt)
    };
    let slot = inst.plots.first().map(|p| p.color_slot).unwrap_or(0);
    let ci = inst.color_idx(0, slot);
    (text, th.indicator_color(ci))
}

fn fmt_signed_abs(v: f64, dec: usize) -> String {
    if v > 0.0 {
        format!("+{}", fmt_price(v, dec))
    } else if v < 0.0 {
        format!("-{}", fmt_price(-v, dec))
    } else {
        fmt_price(0.0, dec)
    }
}

fn fmt_signed_pct(p: f64) -> String {
    format!("{}{:.2}%", if p >= 0.0 { "+" } else { "-" }, p.abs())
}

/// TradingView-style legend anchored to the top-left of the main plot:
/// badge + instrument description + timeframe + venue, then O H L C values of the
/// hovered (or latest) candle and a row of overlay-indicator read-outs.
fn draw_main_legend(
    app: &App,
    th: &Theme,
    p: &Painter,
    geom: &Geom,
    data: &[Candle],
    hover: Option<Pos2>,
    zones: &mut Vec<(Rect, ChartZone)>,
) {
    let n = data.len();
    if n == 0 {
        return;
    }
    let plot = geom.plot;
    let info = symbol_info(&app.symbol);
    let dec = geom.dec;
    let idx = hover
        .filter(|hp| plot.contains(*hp) || geom.subs.iter().any(|sp| sp.rect.contains(*hp)))
        .map(|hp| {
            (geom.idx_at(hp.x.clamp(plot.left(), plot.right())).round() as isize)
                .clamp(0, n as isize - 1) as usize
        })
        .unwrap_or(n - 1);
    let c = data[idx];
    let dir = if c.close >= c.open {
        th.p.up
    } else {
        th.p.down
    };
    let change = c.close - c.open;
    let pct = if c.open != 0.0 {
        change / c.open * 100.0
    } else {
        0.0
    };

    let x0 = plot.left() + 8.0;
    let y1 = plot.top() + 14.0;

    // badge + description + timeframe + venue
    paint_symbol_badge(p, pos2(x0 + 9.0, y1), 9.0, &info);
    let mut x = x0 + 24.0;
    let title = truncate_to_width(
        p,
        &info.description,
        font(12.5, true),
        (plot.width() * 0.45).max(90.0),
    );
    let g = p.layout_no_wrap(title.clone(), font(12.5, true), th.p.text);
    p.text(
        pos2(x, y1),
        Align2::LEFT_CENTER,
        title,
        font(12.5, true),
        th.p.text,
    );
    x += g.size().x + 6.0;
    let suffix = format!("· {} · {}", app.timeframe.label(), info.exchange_tag());
    let gs = p.layout_no_wrap(suffix.clone(), font(11.5, false), th.p.text_muted);
    p.text(
        pos2(x, y1),
        Align2::LEFT_CENTER,
        suffix,
        font(11.5, false),
        th.p.text_muted,
    );
    x += gs.size().x + 12.0;

    // OHLC read-out
    let label_f = font(11.5, false);
    let val_f = font(11.5, false);
    let pieces: [(&str, String); 4] = [
        ("O", fmt_price(c.open, dec)),
        ("H", fmt_price(c.high, dec)),
        ("L", fmt_price(c.low, dec)),
        ("C", fmt_price(c.close, dec)),
    ];
    let chg_txt = format!("{} ({})", fmt_signed_abs(change, dec), fmt_signed_pct(pct));
    let mut needed = 0.0f32;
    for (l, v) in &pieces {
        needed += p
            .layout_no_wrap((*l).to_string(), label_f.clone(), th.p.text)
            .size()
            .x
            + 4.0
            + p.layout_no_wrap(v.clone(), val_f.clone(), th.p.text)
                .size()
                .x
            + 9.0;
    }
    needed += p
        .layout_no_wrap(chg_txt.clone(), val_f.clone(), th.p.text)
        .size()
        .x;
    let inline = x + needed <= plot.right() - 8.0;
    let (ox_start, ohlc_y) = if inline {
        (x, y1)
    } else {
        (x0 + 24.0, y1 + 17.0)
    };
    let mut ox = ox_start;
    for (l, v) in &pieces {
        let gl = p.layout_no_wrap((*l).to_string(), label_f.clone(), th.p.text_muted);
        let w = gl.size().x;
        p.text(
            pos2(ox, ohlc_y),
            Align2::LEFT_CENTER,
            *l,
            label_f.clone(),
            th.p.text_muted,
        );
        ox += w + 4.0;
        let gv = p.layout_no_wrap(v.clone(), val_f.clone(), dir);
        let w = gv.size().x;
        p.text(
            pos2(ox, ohlc_y),
            Align2::LEFT_CENTER,
            v.clone(),
            val_f.clone(),
            dir,
        );
        ox += w + 9.0;
    }
    p.text(
        pos2(ox, ohlc_y),
        Align2::LEFT_CENTER,
        chg_txt,
        val_f.clone(),
        dir,
    );

    // overlay indicator legends (one per row under the quote line)
    let mut ly = if inline { y1 + 18.0 } else { ohlc_y + 18.0 };
    for (ii, inst) in app.indicators.iter().enumerate() {
        if !inst.visible || !inst.def.overlay {
            continue;
        }
        let (text, col) = indicator_legend(inst, idx, th);
        let gl = p.layout_no_wrap(text.clone(), font(11.5, false), col);
        let origin = pos2(x0 + 24.0, ly);
        p.text(origin, Align2::LEFT_CENTER, text, font(11.5, false), col);
        let cy = origin.y;
        let xc = origin.x + gl.size().x + 11.0;
        let x_btn = Rect::from_center_size(pos2(xc, cy), vec2(16.0, 16.0));
        let hov_x = hover.is_some_and(|hp| x_btn.contains(hp));
        let hov_text = hover.is_some_and(|hp| {
            Rect::from_min_size(pos2(origin.x, cy - 8.0), vec2(gl.size().x, 16.0)).contains(hp)
        });
        if hov_x || hov_text {
            let hc = if hov_x {
                th.p.text
            } else {
                with_alpha(col, 0.9)
            };
            if hov_text && !hov_x {
                p.rect_filled(
                    Rect::from_min_size(
                        pos2(origin.x - 3.0, cy - 8.0),
                        vec2(gl.size().x + 6.0, 16.0),
                    ),
                    CornerRadius::same(3),
                    with_alpha(th.p.hover, 0.7),
                );
            }
        }
        let xc_col = if hov_x { th.p.text } else { th.p.text_faint };
        p.line_segment(
            [pos2(xc - 3.0, cy - 3.0), pos2(xc + 3.0, cy + 3.0)],
            Stroke::new(1.2, xc_col),
        );
        p.line_segment(
            [pos2(xc + 3.0, cy - 3.0), pos2(xc - 3.0, cy + 3.0)],
            Stroke::new(1.2, xc_col),
        );
        zones.push((
            Rect::from_min_size(
                pos2(origin.x - 4.0, cy - 9.0),
                vec2(gl.size().x + 8.0, 18.0),
            ),
            ChartZone::IndSettings(ii),
        ));
        zones.push((x_btn, ChartZone::IndRemove(ii)));
        ly += 17.0;
    }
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
    rows.push((
        "O".to_string(),
        fmt_price(c.open, geom.dec),
        th.p.text_muted,
    ));
    rows.push((
        "H".to_string(),
        fmt_price(c.high, geom.dec),
        th.p.text_muted,
    ));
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
                        let out = inst
                            .def
                            .outputs
                            .get(pi)
                            .map(|o| o.label.as_str())
                            .unwrap_or("");
                        format!("{} {out}", inst.def.short_name)
                    } else {
                        inst.def.short_name.clone()
                    };
                    rows.push((
                        name,
                        fmt_axis_num(v),
                        th.indicator_color(inst.color_idx(pi, pl.color_slot)),
                    ));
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
        .map(|(l, _, _)| {
            p.layout_no_wrap(l.clone(), label_f.clone(), th.p.text)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    let value_w = rows
        .iter()
        .map(|(_, v, _)| {
            p.layout_no_wrap(v.clone(), value_f.clone(), th.p.text)
                .size()
                .x
        })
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
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, th.p.border),
        StrokeKind::Inside,
    );

    let mut yy = rect.top() + pad_y;
    for (i, (l, v, col)) in rows.iter().enumerate() {
        if i == 1 {
            p.line_segment(
                [
                    pos2(rect.left() + pad_x, yy - 4.0),
                    pos2(rect.right() - pad_x, yy - 4.0),
                ],
                Stroke::new(1.0, th.p.border),
            );
            yy += 4.0;
        }
        p.text(
            pos2(rect.left() + pad_x, yy),
            Align2::LEFT_CENTER,
            l,
            label_f.clone(),
            th.p.text_muted,
        );
        p.text(
            pos2(rect.right() - pad_x, yy),
            Align2::RIGHT_CENTER,
            v,
            value_f.clone(),
            *col,
        );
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
            p.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(1.0, th.p.grid),
            );
        }
    }
    let price_ticks = nice_ticks(
        geom.pmin,
        geom.pmax,
        ((plot.height() / 46.0) as usize).clamp(2, 12),
    );
    for t in &price_ticks {
        if *t < geom.pmin || *t > geom.pmax {
            continue;
        }
        let y = geom.y(*t);
        if y < plot.top() + 1.0 || y > plot.bottom() - 1.0 {
            continue;
        }
        if app.show_grid {
            p.line_segment(
                [pos2(plot.left(), y), pos2(plot.right(), y)],
                Stroke::new(1.0, th.p.grid),
            );
        }
        p.text(
            pos2(price_axis.left() + 8.0, y),
            Align2::LEFT_CENTER,
            geom.axis_label(*t),
            font(11.0, false),
            th.p.axis_text,
        );
    }

    // ---------------------------------------------------------------- trading days and sessions
    // Draw UTC trading-day boundaries independently of the selected timeframe.
    let first_visible = i0.max(1);
    for i in first_visible..=i1 {
        let previous_day = data[i - 1].ts.div_euclid(DAY_MS);
        let current_day = data[i].ts.div_euclid(DAY_MS);
        if current_day != previous_day {
            let x = geom.x(i as f64) - geom.bar_width * 0.5;
            if x >= plot.left() && x <= plot.right() {
                p.line_segment(
                    [pos2(x, plot.top()), pos2(x, plot.bottom())],
                    Stroke::new(1.0, with_alpha(th.p.axis_text, 0.42)),
                );
                let (year, month, day) = rchart_core::ts_to_ymd(data[i].ts);
                let label = format!("{day:02} {month:02} {year}");
                p.text(
                    pos2((x + 4.0).min(plot.right() - 4.0), plot.top() + 8.0),
                    Align2::LEFT_TOP,
                    label,
                    font(9.0, true),
                    with_alpha(th.p.axis_text, 0.72),
                );
            }
        }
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
                p.add(Shape::convex_polygon(
                    poly,
                    with_alpha(th.p.accent, 0.12),
                    Stroke::NONE,
                ));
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
                p.line_segment(
                    [pos2(x - tick, geom.y(c.open)), pos2(x, geom.y(c.open))],
                    st,
                );
                p.line_segment(
                    [pos2(x, geom.y(c.close)), pos2(x + tick, geom.y(c.close))],
                    st,
                );
            }
        }
        _ => {
            for i in i0..=i1 {
                let c = &data[i];
                let x = geom.x(i as f64);
                let up = c.close >= c.open;
                let col = if up { up_col } else { down_col };
                p.line_segment(
                    [pos2(x, geom.y(c.high)), pos2(x, geom.y(c.low))],
                    Stroke::new(wick_w, col),
                );
                let yo = geom.y(c.open);
                let yc = geom.y(c.close);
                let (top, bot) = if yo <= yc { (yo, yc) } else { (yc, yo) };
                let bot = bot.max(top + 1.0);
                let body =
                    Rect::from_min_max(pos2(x - body_w * 0.5, top), pos2(x + body_w * 0.5, bot));
                if app.chart_type == ChartType::Hollow && up && body_w >= 3.0 {
                    p.rect_filled(body, CornerRadius::same(0), chart_bg);
                    p.rect_stroke(
                        body,
                        CornerRadius::same(0),
                        Stroke::new(1.0, col),
                        StrokeKind::Inside,
                    );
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
    // Intraday session ribbon. Session hours use London/New York DST rules;
    // daily and higher candles intentionally omit this because they cannot
    // represent individual intraday sessions.
    if tf.as_secs() < 86_400 {
        let include_weekends = symbol_info(&app.symbol).is_crypto();
        let ribbon_h = 13.0_f32.min((plot.height() * 0.035).max(0.0));
        if ribbon_h >= 8.0 {
            let ribbon = Rect::from_min_max(
                pos2(plot.left(), plot.bottom() - ribbon_h),
                pos2(plot.right(), plot.bottom()),
            );
            p.rect_filled(ribbon, CornerRadius::same(0), with_alpha(th.p.panel, 0.88));
            let mut start = i0;
            while start <= i1 {
                let label = market_session_for_candle(data[start].ts, include_weekends);
                let mut end = start;
                while end < i1 && market_session_for_candle(data[end + 1].ts, include_weekends) == label {
                    end += 1;
                }
                let left = (geom.x(start as f64) - geom.bar_width * 0.5).max(plot.left());
                let right = (geom.x(end as f64) + geom.bar_width * 0.5).min(plot.right());
                if right - left >= 38.0 && label != "OFF SESSION" && label != "WEEKEND" {
                    let rect = Rect::from_min_max(
                        pos2(left, plot.bottom() - ribbon_h),
                        pos2(right, plot.bottom()),
                    );
                    p.rect_filled(rect, CornerRadius::same(0), with_alpha(session_color(label, th), 0.10));
                    if right - left >= 64.0 {
                        p.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            font(8.5, true),
                            session_color(label, th),
                        );
                    }
                }
                start = end + 1;
            }
            p.line_segment(
                [pos2(plot.left(), plot.bottom() - ribbon_h), pos2(plot.right(), plot.bottom() - ribbon_h)],
                Stroke::new(0.7, with_alpha(th.p.border, 0.8)),
            );
        }
    }

    let mut sub_legend_rows: Vec<(Rect, String, Color32, usize)> = Vec::new();
    for sp in &geom.subs {
        let rect = sp.rect;
        let inst = &app.indicators[sp.idx];
        p.line_segment(
            [
                pos2(area.left(), rect.top()),
                pos2(area.right(), rect.top()),
            ],
            Stroke::new(1.0, th.p.border),
        );
        p.line_segment(
            [
                pos2(rect.right(), rect.top()),
                pos2(rect.right(), rect.bottom()),
            ],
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
                p.line_segment(
                    [pos2(plot.left(), y), pos2(plot.right(), y)],
                    Stroke::new(1.0, th.p.grid),
                );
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
            .map(|hp| {
                (geom.idx_at(hp.x.clamp(plot.left(), plot.right())).round() as isize)
                    .clamp(0, n as isize - 1) as usize
            })
            .unwrap_or(i1);
        let is_vol = inst.def.id == "volume";
        let vol_value = inst
            .plots
            .first()
            .and_then(|pl| pl.data.get(hovered_idx).copied().flatten())
            .unwrap_or(0.0);
        let (text, col) = if is_vol {
            let up = data
                .get(hovered_idx)
                .map(|c| c.close >= c.open)
                .unwrap_or(true);
            (
                format!(
                    "Vol · {}  {}",
                    symbol_info(&app.symbol).base,
                    fmt_volume(vol_value)
                ),
                if up { th.p.up } else { th.p.down },
            )
        } else {
            indicator_legend(inst, hovered_idx, th)
        };
        let g = p.layout_no_wrap(text.clone(), font(11.5, false), col);
        let origin = pos2(rect.left() + 12.0, rect.top() + 8.0);
        let cy = origin.y + g.size().y * 0.5;
        if is_vol {
            // "Vol · BTC" in muted grey, the value in the candle's direction colour
            let prefix = format!("Vol · {}  ", symbol_info(&app.symbol).base);
            let gp = p.layout_no_wrap(prefix.clone(), font(11.5, false), th.p.text_muted);
            p.text(
                origin,
                Align2::LEFT_CENTER,
                prefix,
                font(11.5, false),
                th.p.text_muted,
            );
            p.text(
                pos2(origin.x + gp.size().x, cy),
                Align2::LEFT_CENTER,
                fmt_volume(vol_value),
                font(11.5, false),
                col,
            );
        } else {
            p.text(
                pos2(origin.x, cy),
                Align2::LEFT_CENTER,
                text.clone(),
                font(11.5, false),
                col,
            );
        }
        let x_btn =
            Rect::from_center_size(pos2(origin.x + g.size().x + 12.0, cy), vec2(16.0, 16.0));
        p.line_segment(
            [
                pos2(x_btn.center().x - 3.2, x_btn.center().y - 3.2),
                pos2(x_btn.center().x + 3.2, x_btn.center().y + 3.2),
            ],
            Stroke::new(1.2, th.p.text_faint),
        );
        p.line_segment(
            [
                pos2(x_btn.center().x + 3.2, x_btn.center().y - 3.2),
                pos2(x_btn.center().x - 3.2, x_btn.center().y + 3.2),
            ],
            Stroke::new(1.2, th.p.text_faint),
        );
        zones.push((
            Rect::from_min_size(pos2(origin.x - 4.0, cy - 9.0), vec2(g.size().x + 8.0, 18.0)),
            ChartZone::IndSettings(sp.idx),
        ));
        zones.push((x_btn, ChartZone::IndRemove(sp.idx)));
        sub_legend_rows.push((Rect::from_min_size(origin, g.size()), text, col, sp.idx));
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
        p.text(
            plot.center(),
            Align2::CENTER_CENTER,
            msg,
            font(13.5, false),
            th.p.text_muted,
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
            if let Some(hp) =
                hover.filter(|q| plot.contains(*q) && dr.kind != DrawingKind::TextNote)
            {
                if dr.kind == DrawingKind::Brush {
                    if let Some(lastp) = dr.points.last() {
                        let cur = anchor_from_screen(geom, data, tf, false, hp);
                        let step = tf.as_secs() as f64 * 1000.0;
                        if (cur.ts - lastp.ts).abs() >= step * 0.12 {
                            pts.push(cur);
                        }
                    }
                } else if dr.kind == DrawingKind::Polyline {
                    // Show the next segment from the last committed vertex to the cursor.
                    pts.push(anchor_from_screen(geom, data, tf, app.magnet, hp));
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
        dashed_line(
            p,
            pos2(plot.left(), y),
            pos2(plot.right(), y),
            Stroke::new(1.2, with_alpha(col, 0.85)),
            6.0,
            4.0,
        );
        let txt = format!(
            "Alert  {}  {}",
            a.condition.label(),
            geom.axis_label(a.price)
        );
        let g = p.layout_no_wrap(txt, font(10.5, true), Color32::from_rgb(20, 20, 20));
        let r = Rect::from_min_size(
            pos2(plot.right() - g.size().x - 16.0, y - g.size().y - 4.0),
            g.size() + vec2(10.0, 4.0),
        );
        p.rect_filled(r, CornerRadius::same(3), col);
        p.galley(r.min + vec2(5.0, 2.0), g, Color32::from_rgb(20, 20, 20));
    }

    // ---------------------------------------------------------------- paper positions & orders
    let line_tag = |y: f32, text: String, col: Color32, p: &Painter| {
        let g = p.layout_no_wrap(text, font(10.5, true), Color32::WHITE);
        let r = Rect::from_min_size(
            pos2(plot.left() + 8.0, y - g.size().y - 4.0),
            g.size() + vec2(10.0, 4.0),
        );
        p.rect_filled(r, CornerRadius::same(3), col);
        p.galley(r.min + vec2(5.0, 2.0), g, Color32::WHITE);
    };
    for pos in app
        .paper
        .positions
        .iter()
        .filter(|q| q.symbol == app.symbol)
    {
        let side_long = pos.side == rchart_core::Side::Buy;
        let col = if side_long { th.p.buy } else { th.p.sell };
        let y = geom.y(pos.entry);
        if y > plot.top() && y < plot.bottom() {
            dashed_line(
                p,
                pos2(plot.left(), y),
                pos2(plot.right(), y),
                Stroke::new(1.2, col),
                5.0,
                3.0,
            );
            line_tag(
                y,
                format!(
                    "{} {} @ {}",
                    if side_long { "LONG" } else { "SHORT" },
                    fmt_qty(pos.qty),
                    geom.axis_label(pos.entry)
                ),
                col,
                p,
            );
        }
        if let Some(sl) = pos.stop_loss {
            let y = geom.y(sl);
            if y > plot.top() && y < plot.bottom() {
                dashed_line(
                    p,
                    pos2(plot.left(), y),
                    pos2(plot.right(), y),
                    Stroke::new(1.0, with_alpha(th.p.down, 0.85)),
                    3.0,
                    4.0,
                );
                line_tag(
                    y,
                    format!("SL {}", geom.axis_label(sl)),
                    with_alpha(th.p.down, 0.9),
                    p,
                );
            }
        }
        if let Some(tp) = pos.take_profit {
            let y = geom.y(tp);
            if y > plot.top() && y < plot.bottom() {
                dashed_line(
                    p,
                    pos2(plot.left(), y),
                    pos2(plot.right(), y),
                    Stroke::new(1.0, with_alpha(th.p.up, 0.85)),
                    3.0,
                    4.0,
                );
                line_tag(
                    y,
                    format!("TP {}", geom.axis_label(tp)),
                    with_alpha(th.p.up, 0.9),
                    p,
                );
            }
        }
    }
    for o in app.paper.orders.iter().filter(|q| q.symbol == app.symbol) {
        let y = geom.y(o.price);
        if y > plot.top() && y < plot.bottom() {
            let col = th.p.text_muted;
            dashed_line(
                p,
                pos2(plot.left(), y),
                pos2(plot.right(), y),
                Stroke::new(1.0, col),
                2.0,
                4.0,
            );
            let kind = match o.order_type {
                rchart_core::OrderType::Limit => "Limit",
                rchart_core::OrderType::Stop => "Stop",
                rchart_core::OrderType::Market => "Market",
            };
            line_tag(
                y,
                format!(
                    "{} {} {}",
                    kind,
                    if o.side == rchart_core::Side::Buy {
                        "Buy"
                    } else {
                        "Sell"
                    },
                    geom.axis_label(o.price)
                ),
                col,
                p,
            );
        }
    }

    // ---------------------------------------------------------------- last price line + countdown
    let last_candle = data.last().copied();
    let last_close = app.last_price.or(last_candle.map(|c| c.close));
    if app.show_last_price && n > 0 {
        if let (Some(lp), Some(lc)) = (last_close, last_candle) {
            let y = geom.y(lp);
            let dir_up = lp >= lc.open;
            let col = if app.replay.active {
                th.p.accent
            } else if dir_up {
                th.p.up
            } else {
                th.p.down
            };
            if y >= plot.top() && y <= plot.bottom() {
                dashed_line(
                    p,
                    pos2(plot.left(), y),
                    pos2(plot.right(), y),
                    Stroke::new(1.0, with_alpha(col, 0.75)),
                    4.0,
                    4.0,
                );
                let label = geom.axis_label(lp);
                let r = Rect::from_min_max(
                    pos2(price_axis.left() + 1.0, y - 10.0),
                    pos2(price_axis.right() - 1.0, y + 10.0),
                );
                p.rect_filled(r, CornerRadius::same(3), col);
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    font(11.0, true),
                    Color32::from_rgb(255, 255, 255),
                );
            }
            // countdown to candle close (only on intraday timeframes and when live)
            let step_ms = tf.as_secs() * 1000;
            let now = crate::state::now_ms();
            let remain = if app.replay.active || tf.as_secs() >= 86_400 {
                0
            } else {
                (lc.ts + step_ms - now).max(0)
            };
            if remain > 0 {
                let secs = remain / 1000;
                let cd = format!(
                    "{:02}:{:02}:{:02}",
                    secs / 3600,
                    (secs % 3600) / 60,
                    secs % 60
                );
                let g = p.layout_no_wrap(cd.clone(), font(10.5, false), th.p.text_muted);
                // Keep the countdown in its own full-width axis row. This avoids
                // horizontal collisions with the price tag and tick labels.
                let h = 16.0;
                let gap = 2.0;
                let top = countdown_box_top(y, h, gap, &price_axis);
                let w = (g.size().x + 14.0).min((price_axis.width() - 4.0).max(24.0));
                let cr = top.map(|top| {
                    Rect::from_min_size(pos2(price_axis.center().x - w * 0.5, top), vec2(w, h))
                });
                if let Some(cr) = cr {
                    p.rect_filled(cr, CornerRadius::same(2), th.p.elevated);
                    p.rect_stroke(
                        cr,
                        CornerRadius::same(2),
                        Stroke::new(1.0, th.p.border),
                        StrokeKind::Inside,
                    );
                    p.text(
                        cr.center(),
                        Align2::CENTER_CENTER,
                        cd,
                        font(10.5, false),
                        if th.p.is_dark() {
                            th.p.text
                        } else {
                            with_alpha(col, 0.95)
                        },
                    );
                }
            }
        }
    }

    // ---------------------------------------------------------------- axes frames
    p.line_segment(
        [
            pos2(price_axis.left(), area.top()),
            pos2(price_axis.left(), time_axis.bottom()),
        ],
        Stroke::new(1.0, th.p.border),
    );
    p.line_segment(
        [
            pos2(area.left(), time_axis.top()),
            pos2(area.right(), time_axis.top()),
        ],
        Stroke::new(1.0, th.p.border),
    );
    p.rect_filled(
        Rect::from_min_max(pos2(price_axis.left(), time_axis.top()), time_axis.max),
        CornerRadius::same(0),
        th.p.panel,
    );

    // time axis labels (skip any label that would collide with the previous one,
    // e.g. weekend gaps where two calendar ticks map onto the same candle)
    let mut last_label_right = f32::NEG_INFINITY;
    for (ts, label) in &ticks {
        let x = geom.x(ts_to_index(data, *ts as f64, tf));
        if x < plot.left() + 4.0 || x > plot.right() - 4.0 {
            continue;
        }
        let g = p.layout_no_wrap(label.clone(), font(11.0, false), th.p.axis_text);
        let half = g.size().x * 0.5 + 7.0;
        if x - half < last_label_right {
            continue;
        }
        last_label_right = x + half;
        p.line_segment(
            [pos2(x, time_axis.top()), pos2(x, time_axis.top() + 4.0)],
            Stroke::new(1.0, th.p.border),
        );
        p.text(
            pos2(x, time_axis.center().y + 1.5),
            Align2::CENTER_CENTER,
            label,
            font(11.0, false),
            th.p.axis_text,
        );
    }

    // ---------------------------------------------------------------- replay frontier
    if app.replay.active && n > 0 {
        let x = geom.x((n - 1) as f64) + geom.bar_width * 0.5;
        if x >= plot.left() && x <= plot.right() {
            dashed_line(
                p,
                pos2(x, area.top()),
                pos2(x, area.bottom()),
                Stroke::new(1.2, with_alpha(th.p.accent, 0.8)),
                5.0,
                4.0,
            );
        }
    }

    // ---------------------------------------------------------------- main legend
    draw_main_legend(app, th, p, geom, data, hover, zones);

    // ---------------------------------------------------------------- crosshair
    if let Some(hp) = hover.filter(|q| area.contains(*q)) {
        let ch = th.p.crosshair;
        let ch_stroke = Stroke::new(1.0, with_alpha(ch, 0.8));
        if plot.contains(hp) || price_axis.contains(hp) {
            dashed_line(
                p,
                pos2(plot.left(), hp.y),
                pos2(plot.right(), hp.y),
                ch_stroke,
                3.0,
                3.0,
            );
            let label = geom.axis_label(geom.price_at(hp.y));
            let r = Rect::from_min_max(
                pos2(price_axis.left() + 1.0, hp.y - 10.0),
                pos2(price_axis.right() - 1.0, hp.y + 10.0),
            );
            p.rect_filled(r, CornerRadius::same(3), th.p.elevated);
            p.rect_stroke(
                r,
                CornerRadius::same(3),
                Stroke::new(1.0, th.p.border),
                StrokeKind::Inside,
            );
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                font(11.0, true),
                th.p.text,
            );
        }
        if hp.x >= plot.left() && hp.x <= plot.right() {
            let x = hp.x.clamp(plot.left(), plot.right());
            dashed_line(
                p,
                pos2(x, plot.top()),
                pos2(x, plot.bottom()),
                ch_stroke,
                3.0,
                3.0,
            );
            for sp in &geom.subs {
                if sp.rect.contains(hp) {
                    dashed_line(
                        p,
                        pos2(x, sp.rect.top()),
                        pos2(x, sp.rect.bottom()),
                        ch_stroke,
                        3.0,
                        3.0,
                    );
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
                p.rect_stroke(
                    r,
                    CornerRadius::same(3),
                    Stroke::new(1.0, th.p.border),
                    StrokeKind::Inside,
                );
                p.galley(
                    pos2(
                        r.center().x - g.size().x * 0.5,
                        r.center().y - g.size().y * 0.5,
                    ),
                    g,
                    th.p.text,
                );
            }
        }
        for sp in &geom.subs {
            if sp.rect.contains(hp) {
                let rect = sp.rect;
                let inst = &app.indicators[sp.idx];
                let (lo, hi) = pane_range(inst, i0, i1);
                let v = lo + ((rect.bottom() - hp.y) / rect.height().max(1.0)) as f64 * (hi - lo);
                dashed_line(
                    p,
                    pos2(plot.left(), hp.y),
                    pos2(plot.right(), hp.y),
                    ch_stroke,
                    3.0,
                    3.0,
                );
                let label = fmt_axis_num(v);
                let r = Rect::from_min_max(
                    pos2(price_axis.left() + 1.0, hp.y - 10.0),
                    pos2(price_axis.right() - 1.0, hp.y + 10.0),
                );
                p.rect_filled(r, CornerRadius::same(3), th.p.elevated);
                p.rect_stroke(
                    r,
                    CornerRadius::same(3),
                    Stroke::new(1.0, th.p.border),
                    StrokeKind::Inside,
                );
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    font(11.0, true),
                    th.p.text,
                );
            }
        }
    }

    // ---------------------------------------------------------------- crosshair tooltip
    if let Some(hp) = hover.filter(|q| geom.plot.contains(*q)) {
        draw_crosshair_tooltip(app, th, p, &geom, data, hp);
    }
    if let Some(e) = &app.load_error {
        if !data.is_empty() {
            p.text(
                pos2(plot.right() - 10.0, plot.top() + 14.0),
                Align2::RIGHT_CENTER,
                e.as_str(),
                font(10.5, false),
                th.p.warning,
            );
        }
    }

    let _ = (
        PI,
        fill_from,
        parse_color,
        fmt_volume,
        screen_pts,
        Ts::default,
        Timeframe::M1,
        DrawingKind::Brush,
    );
}

/// Vertical placement of the candle-countdown box in the price axis.
///
/// The box sits below the last-price tag when it still fits in the axis,
/// otherwise above it; `None` when neither fits. The last-price tag occupies
/// the `[y - 10, y + 10]` band, so a returned top never overlaps it.
fn countdown_box_top(y: f32, h: f32, gap: f32, axis: &Rect) -> Option<f32> {
    let below = y + 10.0 + gap;
    let above = y - 10.0 - gap - h;
    if below + h <= axis.bottom() {
        Some(below)
    } else if above >= axis.top() {
        Some(above)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_box_never_overlaps_the_last_price_tag() {
        let axis = Rect::from_min_max(pos2(900.0, 0.0), pos2(950.0, 800.0));
        let (h, gap) = (16.0, 2.0);
        for y in [
            0.0, 5.0, 12.0, 40.0, 100.0, 400.0, 760.0, 790.0, 795.0, 800.0,
        ] {
            if let Some(top) = countdown_box_top(y, h, gap, &axis) {
                let bottom = top + h;
                assert!(
                    bottom <= y - 10.0 - gap || top >= y + 10.0 + gap,
                    "box [{top}, {bottom}] overlaps tag band [{}, {}] for y = {y}",
                    y - 10.0,
                    y + 10.0
                );
                assert!(top >= axis.top() && bottom <= axis.bottom());
            }
        }
        // The regression case: last price near the axis bottom — the fallback
        // must place the box fully above the tag, not overlapping it.
        let y = 785.0;
        let top = countdown_box_top(y, h, gap, &axis).expect("above the tag still fits");
        assert!((top - (y - 10.0 - gap - h)).abs() < 1e-4);
        assert!(top + h <= y - 10.0 - gap);
    }

    #[test]
    fn countdown_box_skipped_when_neither_side_fits() {
        // Axis too small for a box below or above the tag.
        let axis = Rect::from_min_max(pos2(0.0, 50.0), pos2(40.0, 75.0));
        assert_eq!(countdown_box_top(60.0, 16.0, 2.0, &axis), None);
    }
}


#[cfg(test)]
mod session_overlay_tests {
    use super::*;

    #[test]
    fn london_and_new_york_sessions_follow_daylight_saving_time() {
        let jan = rchart_core::ymd_to_ts(2026, 1, 15) + 12 * 3_600_000;
        let jul = rchart_core::ymd_to_ts(2026, 7, 15) + 12 * 3_600_000;
        assert_eq!(market_session_for_candle(jan, false), "LONDON");
        assert_eq!(market_session_for_candle(jul, false), "LONDON · NEW YORK");
    }

    #[test]
    fn session_overlay_marks_weekends_and_asia() {
        let saturday = rchart_core::ymd_to_ts(2026, 1, 17) + 3 * 3_600_000;
        let weekday_asia = rchart_core::ymd_to_ts(2026, 1, 15) + 3 * 3_600_000;
        assert_eq!(market_session_for_candle(saturday, false), "WEEKEND");
        assert_eq!(market_session_for_candle(saturday, true), "TOKYO");
        assert_eq!(market_session_for_candle(weekday_asia, false), "TOKYO");
    }

    #[test]
    fn dst_transition_dates_are_calendar_correct() {
        assert_eq!(last_sunday(2026, 3), 29);
        assert_eq!(last_sunday(2026, 10), 25);
        assert_eq!(nth_sunday(2026, 3, 2), 8);
        assert_eq!(nth_sunday(2026, 11, 1), 1);
    }
}
