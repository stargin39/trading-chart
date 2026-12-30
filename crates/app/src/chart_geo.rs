//! Chart geometry, coordinate transforms, time ticks and small 2D helpers.

use crate::state::IndicatorInstance;
use crate::theme::font;
use egui::{pos2, Align2, Color32, Painter, Pos2, Rect, Stroke};
use rchart_core::{
    fmt_pct, fmt_price, fmt_price_auto, fmt_signed, fmt_utc_date, fmt_utc_time, ts_to_ymd,
    ymd_to_ts, Candle, ChartPoint, Timeframe, Ts,
};
use rchart_data::symbol_info;

#[derive(Clone, Debug)]
pub struct SubPane {
    pub idx: usize,
    pub rect: Rect,
}

#[derive(Clone)]
pub struct Geom {
    pub area: Rect,
    pub plot: Rect,
    pub price_axis: Rect,
    pub time_axis: Rect,
    pub subs: Vec<SubPane>,
    pub dividers: Vec<Rect>,
    pub bar_width: f32,
    pub right_edge: f64,
    pub n: usize,
    pub pmin: f64,
    pub pmax: f64,
    pub log: bool,
    pub dec: usize,
    pub pct: bool,
    pub base_price: f64,
}

impl Geom {
    pub fn x(&self, idx: f64) -> f32 {
        self.plot.right() - ((self.right_edge - idx) as f32) * self.bar_width
    }
    pub fn idx_at(&self, x: f32) -> f64 {
        self.right_edge - ((self.plot.right() - x) / self.bar_width) as f64
    }
    pub fn y(&self, price: f64) -> f32 {
        let t = if self.log && self.pmin > 0.0 && self.pmax > self.pmin {
            let p = price.max(1e-12);
            ((p.ln() - self.pmin.ln()) / (self.pmax.ln() - self.pmin.ln())) as f32
        } else if self.pmax > self.pmin {
            ((price - self.pmin) / (self.pmax - self.pmin)) as f32
        } else {
            0.5
        };
        self.plot.bottom() - t * self.plot.height()
    }
    pub fn price_at(&self, y: f32) -> f64 {
        let t = ((self.plot.bottom() - y) / self.plot.height().max(1.0)) as f64;
        if self.log && self.pmin > 0.0 && self.pmax > self.pmin {
            (self.pmin.ln() + t * (self.pmax.ln() - self.pmin.ln())).exp()
        } else {
            self.pmin + t * (self.pmax - self.pmin)
        }
    }
    /// Label shown on the price axis for a numeric price (price or percent mode).
    pub fn axis_label(&self, price: f64) -> String {
        if self.pct && self.base_price > 0.0 {
            format!(
                "{}%",
                fmt_signed((price / self.base_price - 1.0) * 100.0, 2)
            )
        } else {
            fmt_price(price, self.dec)
        }
    }
    /// Candles intersecting the plot horizontally, clamped to the data range.
    pub fn visible_indices(&self) -> (usize, usize) {
        if self.n == 0 {
            return (0, 0);
        }
        let left = self.idx_at(self.plot.left()).floor().max(0.0) as usize;
        let right = (self.right_edge.ceil().max(0.0) as usize).min(self.n - 1);
        let i0 = left.min(self.n - 1);
        (i0, right.max(i0))
    }
}

pub fn symbol_decimals(symbol: &str) -> usize {
    symbol_info(symbol).price_decimals()
}

/// Interpolate a timestamp (ms) into fractional candle-index space.
pub fn ts_to_index(candles: &[Candle], ts: f64, tf: Timeframe) -> f64 {
    let n = candles.len();
    if n == 0 {
        return 0.0;
    }
    let step = tf.as_secs() as f64 * 1000.0;
    let pos = candles.partition_point(|c| (c.ts as f64) <= ts);
    if pos == 0 {
        return (ts - candles[0].ts as f64) / step;
    }
    if pos >= n {
        let last_step = if n >= 2 {
            let s = (candles[n - 1].ts - candles[n - 2].ts) as f64;
            if s > 0.0 {
                s
            } else {
                step
            }
        } else {
            step
        };
        return (n - 1) as f64 + (ts - candles[n - 1].ts as f64) / last_step;
    }
    let t0 = candles[pos - 1].ts as f64;
    let t1 = candles[pos].ts as f64;
    let frac = if t1 > t0 { (ts - t0) / (t1 - t0) } else { 0.0 };
    (pos - 1) as f64 + frac
}

/// Convert fractional candle index to a timestamp in ms.
pub fn index_to_ts(candles: &[Candle], idx: f64, tf: Timeframe) -> f64 {
    let n = candles.len();
    if n == 0 {
        return 0.0;
    }
    if n == 1 || idx <= 0.0 {
        return candles[0].ts as f64 + idx * tf.as_secs() as f64 * 1000.0;
    }
    let last_step = {
        let s = (candles[n - 1].ts - candles[n - 2].ts) as f64;
        if s > 0.0 {
            s
        } else {
            tf.as_secs() as f64 * 1000.0
        }
    };
    if idx >= (n - 1) as f64 {
        return candles[n - 1].ts as f64 + (idx - (n - 1) as f64) * last_step;
    }
    let i = idx.floor() as usize;
    let frac = idx - i as f64;
    let t0 = candles[i].ts as f64;
    let t1 = candles[i + 1].ts as f64;
    t0 + frac * (t1 - t0)
}

/// Convert a screen position on the main plot to a chart anchor (snapping to OHLC when magnet is on).
pub fn anchor_from_screen(
    geom: &Geom,
    data: &[Candle],
    tf: Timeframe,
    magnet: bool,
    p: Pos2,
) -> ChartPoint {
    if data.is_empty() {
        return ChartPoint {
            ts: 0.0,
            price: 0.0,
        };
    }
    let px = p.x.clamp(geom.plot.left(), geom.plot.right());
    let py = p.y.clamp(geom.plot.top(), geom.plot.bottom());
    let idx = geom.idx_at(px);
    if magnet {
        let ci = (idx.round() as isize).clamp(0, data.len() as isize - 1) as usize;
        let c = &data[ci];
        let candidates = [c.open, c.high, c.low, c.close];
        let candle_x = geom.x(ci as f64);
        let dx = candle_x - px;
        let mut best = c.close;
        let mut best_d2 = f32::INFINITY;
        for v in candidates {
            // Magnet snapping is a screen-space proximity test. Vertical-only
            // distance can snap to a candle far away horizontally when bars
            // are wide or the pointer is between candles.
            let dy = geom.y(v) - py;
            let d2 = dx * dx + dy * dy;
            if d2 < best_d2 {
                best_d2 = d2;
                best = v;
            }
        }
        if best_d2 <= 16.0 * 16.0 {
            return ChartPoint {
                ts: c.ts as f64,
                price: best,
            };
        }
    }
    ChartPoint {
        ts: index_to_ts(data, idx, tf),
        price: geom.price_at(py),
    }
}

pub fn dashed_line(painter: &Painter, a: Pos2, b: Pos2, stroke: Stroke, dash: f32, gap: f32) {
    let d = b - a;
    let len = d.length();
    if len < 0.5 {
        return;
    }
    let dir = d / len;
    let mut t = 0.0_f32;
    while t < len {
        let t2 = (t + dash).min(len);
        painter.line_segment([a + dir * t, a + dir * t2], stroke);
        t += dash + gap;
    }
}

/// Distance from point p to segment a-b.
pub fn point_seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_sq();
    if l2 < 1e-6 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Extend the line through a,b to the plot bounds. `both` = false extends only forward from a through b.
pub fn extend_line(plot: Rect, a: Pos2, b: Pos2, both: bool) -> (Pos2, Pos2) {
    let d = b - a;
    if d.length_sq() < 1e-6 {
        return (a, b);
    }
    let mut ts: Vec<f32> = Vec::new();
    if d.x.abs() > 1e-6 {
        for x in [plot.left(), plot.right()] {
            let t = (x - a.x) / d.x;
            let y = a.y + d.y * t;
            if y >= plot.top() - 1.0 && y <= plot.bottom() + 1.0 {
                ts.push(t);
            }
        }
    }
    if d.y.abs() > 1e-6 {
        for y in [plot.top(), plot.bottom()] {
            let t = (y - a.y) / d.y;
            let x = a.x + d.x * t;
            if x >= plot.left() - 1.0 && x <= plot.right() + 1.0 {
                ts.push(t);
            }
        }
    }
    if ts.is_empty() {
        return (a, b);
    }
    let t_min = ts.iter().cloned().fold(f32::INFINITY, f32::min);
    let t_max = ts.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let t0 = if both { t_min.min(0.0) } else { 0.0 };
    let t1 = if both { t_max.max(1.0) } else { t_max.max(1.0) };
    (a + d * t0, a + d * t1)
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn add_months(y: i32, m: u32, k: u32) -> (i32, u32) {
    let total = (y as i64) * 12 + (m as i64 - 1) + k as i64;
    let ny = total.div_euclid(12) as i32;
    let nm = (total.rem_euclid(12) + 1) as u32;
    (ny, nm)
}

/// Compute aligned time-axis ticks for the visible range: (timestamp ms, label, is_major).
pub fn time_ticks(geom: &Geom, data: &[Candle], tf: Timeframe) -> Vec<(Ts, String)> {
    let n = data.len();
    if n == 0 {
        return Vec::new();
    }
    let (i0, i1) = geom.visible_indices();
    let avg_bar_ms = if i1 > i0 {
        ((data[i1].ts - data[i0].ts) as f64 / (i1 - i0) as f64).max(1.0)
    } else {
        tf.as_secs() as f64 * 1000.0
    };
    let px_per_ms = geom.bar_width as f64 / avg_bar_ms;
    let min_px = 98.0_f64;
    let time_at_x = |x: f32| -> f64 {
        let idx = geom.idx_at(x);
        let i = (idx.floor().max(0.0) as usize).min(n.saturating_sub(2).max(0));
        if n >= 2 {
            data[i].ts as f64 + (idx - i as f64) * (data[i + 1].ts - data[i].ts) as f64
        } else {
            data[0].ts as f64
        }
    };
    let t_left = time_at_x(geom.plot.left());
    let t_right = time_at_x(geom.plot.right());
    let day = 86_400_000_i64;
    let steps: [i64; 15] = [
        60_000,
        300_000,
        900_000,
        1_800_000,
        3_600_000,
        7_200_000,
        14_400_000,
        21_600_000,
        43_200_000,
        day,
        2 * day,
        3 * day,
        7 * day,
        14 * day,
        28 * day,
    ];
    let mut out: Vec<(Ts, String)> = Vec::new();
    let mut chosen: Option<i64> = None;
    for s in steps {
        if s as f64 * px_per_ms >= min_px {
            chosen = Some(s);
            break;
        }
    }
    match chosen {
        Some(step) if step < 31 * day => {
            let sf = step as f64;
            let first = ((t_left / sf).floor() as i64 + 1) * step;
            let mut t = first;
            let mut guard = 0;
            while (t as f64) <= t_right && guard < 200 {
                guard += 1;
                let x = geom.x(ts_to_index(data, t as f64, tf));
                if x >= geom.plot.left() - 1.0 && x <= geom.plot.right() + 1.0 {
                    let label = if step < day {
                        if step < 60_000 {
                            fmt_utc_time(t)
                        } else if step < 3_600_000 {
                            fmt_utc_time(t)
                        } else {
                            fmt_utc_time(t)
                        }
                    } else {
                        let (_, m, d) = ts_to_ymd(t);
                        format!("{:02} {}", d, MONTHS[(m.saturating_sub(1) as usize) % 12])
                    };
                    out.push((t, label));
                }
                t += step;
            }
        }
        _ => {
            // calendar month ticks
            let month_ms = 30.44 * day as f64;
            let mut k: u32 = 1;
            for cand in [1u32, 2, 3, 6, 12, 24, 60, 120] {
                k = cand;
                if cand as f64 * month_ms * px_per_ms >= min_px {
                    break;
                }
            }
            let (y0, m0, _) = ts_to_ymd(t_left.max(0.0) as Ts);
            let (mut y, mut m) = add_months(y0, m0, 0);
            // align to a multiple of k months from January of the aligned year
            if k > 1 {
                let total = y as i64 * 12 + (m as i64 - 1);
                let aligned = (total / k as i64) * k as i64;
                y = aligned.div_euclid(12) as i32;
                m = (aligned.rem_euclid(12) + 1) as u32;
            }
            let mut guard = 0;
            while guard < 400 {
                guard += 1;
                let t = ymd_to_ts(y, m, 1);
                if (t as f64) > t_right + month_ms {
                    break;
                }
                if (t as f64) >= t_left - month_ms {
                    let x = geom.x(ts_to_index(data, t as f64, tf));
                    if x >= geom.plot.left() - 1.0 && x <= geom.plot.right() + 1.0 {
                        let label = if k >= 12 {
                            format!("{}", y)
                        } else {
                            MONTHS[((m - 1) as usize) % 12].to_string()
                        };
                        out.push((t, label));
                    }
                }
                let (ny, nm) = add_months(y, m, k);
                y = ny;
                m = nm;
            }
        }
    }
    let _ = days_in_month;
    out
}

/// Value range for an indicator pane over the visible range, padded for readability.
pub fn pane_range(inst: &IndicatorInstance, i0: usize, i1: usize) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for p in &inst.plots {
        if p.data.is_empty() {
            continue;
        }
        let end = i1.min(p.data.len() - 1);
        if i0 > end {
            continue;
        }
        for i in i0..=end {
            if let Some(v) = p.data[i] {
                if v.is_finite() {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
        }
    }
    for h in &inst.def.hlines {
        if h.is_finite() {
            lo = lo.min(*h);
            hi = hi.max(*h);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return (-1.0, 1.0);
    }
    if (hi - lo).abs() < 1e-12 {
        let d = if hi.abs() > 1e-9 {
            hi.abs() * 0.05
        } else {
            1.0
        };
        return (lo - d, hi + d);
    }
    let pad = (hi - lo) * 0.08;
    (lo - pad, hi + pad)
}

pub fn fmt_axis_num(v: f64) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    let a = v.abs();
    if a == 0.0 {
        "0".into()
    } else if a >= 1000.0 {
        fmt_price(v, 2)
    } else if a >= 10.0 {
        fmt_price(v, 2)
    } else if a >= 1.0 {
        fmt_price(v, 3)
    } else if a >= 0.001 {
        fmt_price(v, 5)
    } else {
        fmt_price_auto(v)
    }
}

/// Small helper to paint text with a rounded background pill; returns the occupied rect.
#[allow(clippy::too_many_arguments)]
pub fn tag(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    bold: bool,
    fg: Color32,
    bg: Color32,
    pad: egui::Vec2,
) -> Rect {
    let g = painter.layout_no_wrap(text.to_owned(), font(size, bold), fg);
    let rect = align
        .align_size_within_rect(g.size(), Rect::from_center_size(pos, g.size()))
        .expand2(pad);
    painter.rect_filled(rect, egui::CornerRadius::same(3), bg);
    painter.galley(rect.min + pad, g, fg);
    rect
}

pub fn pct_change_str(delta: f64, pct: f64) -> String {
    format!("{} ({})", fmt_signed(delta, 2), fmt_pct(pct))
}

pub fn fmt_signed_pct(v: f64) -> String {
    if v > 0.0 {
        format!("+{}", fmt_pct(v))
    } else {
        fmt_pct(v)
    }
}
