//! Technical indicators: definitions, defaults and pure computation.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::candles::Candle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IndicatorCategory {
    Trend,
    Momentum,
    Volatility,
    Volume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlotKind {
    Line,
    Histogram,
    Dots,
    Area,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParamSpec {
    pub key: String,
    pub label: String,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub integer: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutputSpec {
    pub label: String,
    pub kind: PlotKind,
    pub color_slot: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndicatorDef {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub category: IndicatorCategory,
    pub overlay: bool,
    pub params: Vec<ParamSpec>,
    pub outputs: Vec<OutputSpec>,
    pub hlines: Vec<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plot {
    pub label: String,
    pub kind: PlotKind,
    pub color_slot: usize,
    pub data: Vec<Option<f64>>,
    pub hline: Option<f64>,
}

use IndicatorCategory::*;
use PlotKind::*;

fn pi(key: &str, label: &str, default: f64, min: f64, max: f64) -> ParamSpec {
    ParamSpec {
        key: key.into(),
        label: label.into(),
        default,
        min,
        max,
        step: 1.0,
        integer: true,
    }
}

fn pf(key: &str, label: &str, default: f64, min: f64, max: f64, step: f64) -> ParamSpec {
    ParamSpec {
        key: key.into(),
        label: label.into(),
        default,
        min,
        max,
        step,
        integer: false,
    }
}

fn os(label: &str, kind: PlotKind, color_slot: usize) -> OutputSpec {
    OutputSpec {
        label: label.into(),
        kind,
        color_slot,
    }
}

fn def(
    id: &str,
    name: &str,
    short_name: &str,
    category: IndicatorCategory,
    overlay: bool,
    params: Vec<ParamSpec>,
    outputs: Vec<OutputSpec>,
    hlines: Vec<f64>,
) -> IndicatorDef {
    IndicatorDef {
        id: id.into(),
        name: name.into(),
        short_name: short_name.into(),
        category,
        overlay,
        params,
        outputs,
        hlines,
    }
}

/// All indicator definitions supported by the terminal.
pub fn indicator_defs() -> Vec<IndicatorDef> {
    vec![
        def(
            "sma",
            "Simple Moving Average",
            "SMA",
            Trend,
            true,
            vec![pi("length", "Length", 9.0, 1.0, 500.0)],
            vec![os("SMA", Line, 0)],
            vec![],
        ),
        def(
            "ema",
            "Exponential Moving Average",
            "EMA",
            Trend,
            true,
            vec![pi("length", "Length", 9.0, 1.0, 500.0)],
            vec![os("EMA", Line, 0)],
            vec![],
        ),
        def(
            "wma",
            "Weighted Moving Average",
            "WMA",
            Trend,
            true,
            vec![pi("length", "Length", 9.0, 1.0, 500.0)],
            vec![os("WMA", Line, 0)],
            vec![],
        ),
        def(
            "vwma",
            "Volume Weighted Moving Average",
            "VWMA",
            Trend,
            true,
            vec![pi("length", "Length", 14.0, 1.0, 500.0)],
            vec![os("VWMA", Line, 0)],
            vec![],
        ),
        def(
            "bb",
            "Bollinger Bands",
            "BB",
            Volatility,
            true,
            vec![
                pi("length", "Length", 20.0, 1.0, 500.0),
                pf("mult", "Multiplier", 2.0, 0.1, 10.0, 0.1),
            ],
            vec![
                os("Basis", Line, 0),
                os("Upper", Line, 1),
                os("Lower", Line, 2),
            ],
            vec![],
        ),
        def(
            "vwap",
            "VWAP",
            "VWAP",
            Trend,
            true,
            vec![],
            vec![os("VWAP", Line, 0)],
            vec![],
        ),
        def(
            "supertrend",
            "SuperTrend",
            "SuperTrend",
            Trend,
            true,
            vec![
                pi("atr_length", "ATR Length", 10.0, 1.0, 500.0),
                pf("factor", "Factor", 3.0, 0.1, 20.0, 0.1),
            ],
            vec![os("SuperTrend", Line, 0)],
            vec![],
        ),
        def(
            "psar",
            "Parabolic SAR",
            "PSAR",
            Trend,
            true,
            vec![
                pf("step", "Step", 0.02, 0.001, 1.0, 0.001),
                pf("max", "Max", 0.2, 0.01, 1.0, 0.01),
            ],
            vec![os("SAR", Dots, 0)],
            vec![],
        ),
        def(
            "ichimoku",
            "Ichimoku Cloud",
            "Ichimoku",
            Trend,
            true,
            vec![
                pi("tenkan", "Tenkan", 9.0, 1.0, 500.0),
                pi("kijun", "Kijun", 26.0, 1.0, 500.0),
                pi("senkou", "Senkou", 52.0, 1.0, 500.0),
            ],
            vec![
                os("Conversion Line", Line, 0),
                os("Base Line", Line, 1),
                os("Lagging Span", Line, 2),
                os("Lead 1", Line, 3),
                os("Lead 2", Line, 4),
            ],
            vec![],
        ),
        def(
            "keltner",
            "Keltner Channels",
            "KC",
            Volatility,
            true,
            vec![
                pi("length", "Length", 20.0, 1.0, 500.0),
                pf("mult", "Multiplier", 2.0, 0.1, 10.0, 0.1),
            ],
            vec![
                os("Basis", Line, 0),
                os("Upper", Line, 1),
                os("Lower", Line, 2),
            ],
            vec![],
        ),
        def(
            "donchian",
            "Donchian Channels",
            "DC",
            Volatility,
            true,
            vec![pi("length", "Length", 20.0, 1.0, 500.0)],
            vec![
                os("Basis", Line, 0),
                os("Upper", Line, 1),
                os("Lower", Line, 2),
            ],
            vec![],
        ),
        def(
            "volume",
            "Volume",
            "Vol",
            Volume,
            false,
            vec![pi("ma_length", "MA Length", 20.0, 1.0, 500.0)],
            vec![os("Volume", Histogram, 0), os("MA", Line, 1)],
            vec![],
        ),
        def(
            "rsi",
            "Relative Strength Index",
            "RSI",
            Momentum,
            false,
            vec![pi("length", "Length", 14.0, 1.0, 500.0)],
            vec![os("RSI", Line, 0)],
            vec![70.0, 30.0],
        ),
        def(
            "macd",
            "MACD",
            "MACD",
            Momentum,
            false,
            vec![
                pi("fast", "Fast", 12.0, 1.0, 500.0),
                pi("slow", "Slow", 26.0, 1.0, 500.0),
                pi("signal", "Signal", 9.0, 1.0, 500.0),
            ],
            vec![
                os("MACD", Line, 0),
                os("Signal", Line, 1),
                os("Histogram", Histogram, 2),
            ],
            vec![],
        ),
        def(
            "stoch",
            "Stochastic",
            "Stoch",
            Momentum,
            false,
            vec![
                pi("k", "K", 14.0, 1.0, 500.0),
                pi("d", "D", 3.0, 1.0, 500.0),
                pi("smooth", "Smooth", 3.0, 1.0, 500.0),
            ],
            vec![os("%K", Line, 0), os("%D", Line, 1)],
            vec![80.0, 20.0],
        ),
        def(
            "stochrsi",
            "Stochastic RSI",
            "Stoch RSI",
            Momentum,
            false,
            vec![
                pi("rsi_length", "RSI Length", 14.0, 1.0, 500.0),
                pi("stoch_length", "Stoch Length", 14.0, 1.0, 500.0),
                pi("k", "K", 3.0, 1.0, 500.0),
                pi("d", "D", 3.0, 1.0, 500.0),
            ],
            vec![os("%K", Line, 0), os("%D", Line, 1)],
            vec![80.0, 20.0],
        ),
        def(
            "cci",
            "Commodity Channel Index",
            "CCI",
            Momentum,
            false,
            vec![pi("length", "Length", 20.0, 1.0, 500.0)],
            vec![os("CCI", Line, 0)],
            vec![100.0, -100.0],
        ),
        def(
            "adx",
            "Average Directional Index",
            "ADX",
            Momentum,
            false,
            vec![
                pi("di_length", "DI Length", 14.0, 1.0, 500.0),
                pi("adx_smoothing", "ADX Smoothing", 14.0, 1.0, 500.0),
            ],
            vec![os("ADX", Line, 0), os("+DI", Line, 1), os("-DI", Line, 2)],
            vec![25.0],
        ),
        def(
            "atr",
            "Average True Range",
            "ATR",
            Volatility,
            false,
            vec![pi("length", "Length", 14.0, 1.0, 500.0)],
            vec![os("ATR", Line, 0)],
            vec![],
        ),
        def(
            "obv",
            "On Balance Volume",
            "OBV",
            Volume,
            false,
            vec![],
            vec![os("OBV", Line, 0)],
            vec![],
        ),
        def(
            "mfi",
            "Money Flow Index",
            "MFI",
            Volume,
            false,
            vec![pi("length", "Length", 14.0, 1.0, 500.0)],
            vec![os("MFI", Line, 0)],
            vec![80.0, 20.0],
        ),
        def(
            "momentum",
            "Momentum",
            "Mom",
            Momentum,
            false,
            vec![pi("length", "Length", 10.0, 1.0, 500.0)],
            vec![os("Mom", Line, 0)],
            vec![0.0],
        ),
        def(
            "roc",
            "Rate of Change",
            "ROC",
            Momentum,
            false,
            vec![pi("length", "Length", 9.0, 1.0, 500.0)],
            vec![os("ROC", Line, 0)],
            vec![0.0],
        ),
        def(
            "williams_r",
            "Williams %R",
            "%R",
            Momentum,
            false,
            vec![pi("length", "Length", 14.0, 1.0, 500.0)],
            vec![os("%R", Line, 0)],
            vec![-20.0, -80.0],
        ),
    ]
}

pub fn indicator_def(id: &str) -> Option<IndicatorDef> {
    indicator_defs().into_iter().find(|d| d.id == id)
}

/// Parameter defaults for `def_id` (empty map for unknown ids).
pub fn default_params(def_id: &str) -> BTreeMap<String, f64> {
    match indicator_def(def_id) {
        Some(d) => d
            .params
            .iter()
            .map(|p| (p.key.clone(), p.default))
            .collect(),
        None => BTreeMap::new(),
    }
}

// ---------------------------------------------------------------------------
// Pure math helpers (all return Vec<Option<f64>> aligned with the input).
// ---------------------------------------------------------------------------

fn get_param(params: &BTreeMap<String, f64>, key: &str, default: f64) -> f64 {
    match params.get(key) {
        Some(v) if v.is_finite() => *v,
        _ => default,
    }
}

fn pu(params: &BTreeMap<String, f64>, key: &str, default: f64, min: f64, max: f64) -> usize {
    let v = get_param(params, key, default).round().clamp(min, max);
    v as usize
}

fn pfv(params: &BTreeMap<String, f64>, key: &str, default: f64, min: f64, max: f64) -> f64 {
    get_param(params, key, default).clamp(min, max)
}

fn window_mean(values: &[f64], n: usize) -> Vec<Option<f64>> {
    let len = values.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    for i in (n - 1)..len {
        let mut sum = 0.0;
        let mut ok = true;
        for &v in &values[i + 1 - n..=i] {
            if !v.is_finite() {
                ok = false;
                break;
            }
            sum += v;
        }
        if ok {
            out[i] = Some(sum / n as f64);
        }
    }
    out
}

fn ema(values: &[f64], n: usize) -> Vec<Option<f64>> {
    let len = values.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    let mut sum = 0.0;
    for &v in &values[..n] {
        if !v.is_finite() {
            return out;
        }
        sum += v;
    }
    let alpha = 2.0 / (n as f64 + 1.0);
    let mut prev = sum / n as f64;
    out[n - 1] = Some(prev);
    for i in n..len {
        let v = values[i];
        if !v.is_finite() {
            break;
        }
        prev = alpha * v + (1.0 - alpha) * prev;
        out[i] = Some(prev);
    }
    out
}

fn wilder_smooth(values: &[f64], n: usize) -> Vec<Option<f64>> {
    let len = values.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    let mut sum = 0.0;
    for &v in &values[..n] {
        if !v.is_finite() {
            return out;
        }
        sum += v;
    }
    let nf = n as f64;
    let mut prev = sum / nf;
    out[n - 1] = Some(prev);
    for i in n..len {
        let v = values[i];
        if !v.is_finite() {
            break;
        }
        prev = (prev * (nf - 1.0) + v) / nf;
        out[i] = Some(prev);
    }
    out
}

fn ema_options(values: &[Option<f64>], n: usize) -> Vec<Option<f64>> {
    let len = values.len();
    let mut out = vec![None; len];
    if n == 0 {
        return out;
    }
    let Some(start) = values.iter().position(|v| v.is_some()) else {
        return out;
    };
    let mut count = 0usize;
    let mut sum = 0.0;
    let mut i = start;
    while i < len && count < n {
        match values[i] {
            Some(v) if v.is_finite() => {
                sum += v;
                count += 1;
                i += 1;
            }
            _ => return out,
        }
    }
    if count < n {
        return out;
    }
    let alpha = 2.0 / (n as f64 + 1.0);
    let mut prev = sum / n as f64;
    out[start + n - 1] = Some(prev);
    while i < len {
        match values[i] {
            Some(v) if v.is_finite() => {
                prev = alpha * v + (1.0 - alpha) * prev;
                out[i] = Some(prev);
            }
            _ => break,
        }
        i += 1;
    }
    out
}

fn sma_options(values: &[Option<f64>], n: usize) -> Vec<Option<f64>> {
    let len = values.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    for i in (n - 1)..len {
        let mut sum = 0.0;
        let mut ok = true;
        for j in (i + 1 - n)..=i {
            match values[j] {
                Some(v) if v.is_finite() => sum += v,
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            out[i] = Some(sum / n as f64);
        }
    }
    out
}

fn sub_options(a: &[Option<f64>], b: &[Option<f64>]) -> Vec<Option<f64>> {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| match (x, y) {
            (Some(u), Some(v)) if u.is_finite() && v.is_finite() => Some(u - v),
            _ => None,
        })
        .collect()
}

fn highest_high(candles: &[Candle], n: usize) -> Vec<Option<f64>> {
    let len = candles.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    for i in (n - 1)..len {
        let mut mx = f64::NEG_INFINITY;
        let mut ok = true;
        for c in &candles[i + 1 - n..=i] {
            if !c.high.is_finite() {
                ok = false;
                break;
            }
            if c.high > mx {
                mx = c.high;
            }
        }
        if ok {
            out[i] = Some(mx);
        }
    }
    out
}

fn lowest_low(candles: &[Candle], n: usize) -> Vec<Option<f64>> {
    let len = candles.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    for i in (n - 1)..len {
        let mut mn = f64::INFINITY;
        let mut ok = true;
        for c in &candles[i + 1 - n..=i] {
            if !c.low.is_finite() {
                ok = false;
                break;
            }
            if c.low < mn {
                mn = c.low;
            }
        }
        if ok {
            out[i] = Some(mn);
        }
    }
    out
}

fn true_range(candles: &[Candle]) -> Vec<f64> {
    let mut out = Vec::with_capacity(candles.len());
    for (i, c) in candles.iter().enumerate() {
        let prev_ok = i == 0 || candles[i - 1].close.is_finite();
        if !(c.high.is_finite() && c.low.is_finite() && prev_ok) {
            out.push(f64::NAN);
            continue;
        }
        let hl = (c.high - c.low).abs();
        if i == 0 {
            out.push(hl);
        } else {
            let pc = candles[i - 1].close;
            out.push(hl.max((c.high - pc).abs()).max((c.low - pc).abs()));
        }
    }
    out
}

fn mid_options(high: &[Option<f64>], low: &[Option<f64>]) -> Vec<Option<f64>> {
    high.iter()
        .zip(low.iter())
        .map(|(h, l)| match (h, l) {
            (Some(a), Some(b)) if a.is_finite() && b.is_finite() => Some((a + b) / 2.0),
            _ => None,
        })
        .collect()
}

fn mk(
    label: &str,
    kind: PlotKind,
    color_slot: usize,
    data: Vec<Option<f64>>,
    hline: Option<f64>,
) -> Plot {
    Plot {
        label: label.to_string(),
        kind,
        color_slot,
        data,
        hline,
    }
}

/// Compute an indicator. Returns `None` for an unknown id. Missing or
/// non-finite params fall back to defaults. Output plots match the definition
/// (same order, labels, kinds and slots) and every `data` vector has
/// `candles.len()` entries. Values before enough data are `None`.
pub fn compute_indicator(
    def_id: &str,
    candles: &[Candle],
    params: &BTreeMap<String, f64>,
) -> Option<Vec<Plot>> {
    let len = candles.len();
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    match def_id {
        "sma" => {
            let n = pu(params, "length", 9.0, 1.0, 500.0);
            Some(vec![mk("SMA", Line, 0, window_mean(&closes, n), None)])
        }
        "ema" => {
            let n = pu(params, "length", 9.0, 1.0, 500.0);
            Some(vec![mk("EMA", Line, 0, ema(&closes, n), None)])
        }
        "wma" => {
            let n = pu(params, "length", 9.0, 1.0, 500.0);
            Some(vec![mk("WMA", Line, 0, wma(&closes, n), None)])
        }
        "vwma" => {
            let n = pu(params, "length", 14.0, 1.0, 500.0);
            Some(vec![mk("VWMA", Line, 0, vwma(candles, n), None)])
        }
        "bb" => {
            let n = pu(params, "length", 20.0, 1.0, 500.0);
            let mult = pfv(params, "mult", 2.0, 0.0, 1000.0);
            let (basis, upper, lower) = bollinger(&closes, n, mult);
            Some(vec![
                mk("Basis", Line, 0, basis, None),
                mk("Upper", Line, 1, upper, None),
                mk("Lower", Line, 2, lower, None),
            ])
        }
        "vwap" => Some(vec![mk("VWAP", Line, 0, vwap(candles), None)]),
        "supertrend" => {
            let n = pu(params, "atr_length", 10.0, 1.0, 500.0);
            let factor = pfv(params, "factor", 3.0, 0.0, 1000.0);
            Some(vec![mk(
                "SuperTrend",
                Line,
                0,
                supertrend(candles, n, factor),
                None,
            )])
        }
        "psar" => {
            let step = pfv(params, "step", 0.02, 1e-6, 10.0);
            let max = pfv(params, "max", 0.2, 1e-6, 10.0);
            Some(vec![mk("SAR", Dots, 0, psar(candles, step, max), None)])
        }
        "ichimoku" => {
            let tenkan = pu(params, "tenkan", 9.0, 1.0, 500.0);
            let kijun = pu(params, "kijun", 26.0, 1.0, 500.0);
            let senkou = pu(params, "senkou", 52.0, 1.0, 500.0);
            let (conv, base, lag, lead1, lead2) = ichimoku(candles, tenkan, kijun, senkou);
            Some(vec![
                mk("Conversion Line", Line, 0, conv, None),
                mk("Base Line", Line, 1, base, None),
                mk("Lagging Span", Line, 2, lag, None),
                mk("Lead 1", Line, 3, lead1, None),
                mk("Lead 2", Line, 4, lead2, None),
            ])
        }
        "keltner" => {
            let n = pu(params, "length", 20.0, 1.0, 500.0);
            let mult = pfv(params, "mult", 2.0, 0.0, 1000.0);
            let (basis, upper, lower) = keltner(candles, n, mult);
            Some(vec![
                mk("Basis", Line, 0, basis, None),
                mk("Upper", Line, 1, upper, None),
                mk("Lower", Line, 2, lower, None),
            ])
        }
        "donchian" => {
            let n = pu(params, "length", 20.0, 1.0, 500.0);
            let (basis, upper, lower) = donchian(candles, n);
            Some(vec![
                mk("Basis", Line, 0, basis, None),
                mk("Upper", Line, 1, upper, None),
                mk("Lower", Line, 2, lower, None),
            ])
        }
        "volume" => {
            let n = pu(params, "ma_length", 20.0, 1.0, 500.0);
            let vols: Vec<f64> = candles.iter().map(|c| c.volume).collect();
            let vol_plot: Vec<Option<f64>> = vols
                .iter()
                .map(|v| if v.is_finite() { Some(*v) } else { None })
                .collect();
            let ma = window_mean(&vols, n);
            Some(vec![
                mk("Volume", Histogram, 0, vol_plot, None),
                mk("MA", Line, 1, ma, None),
            ])
        }
        "rsi" => {
            let n = pu(params, "length", 14.0, 1.0, 500.0);
            Some(vec![mk("RSI", Line, 0, rsi(&closes, n), None)])
        }
        "macd" => {
            let fast = pu(params, "fast", 12.0, 1.0, 500.0);
            let slow = pu(params, "slow", 26.0, 1.0, 500.0);
            let sig = pu(params, "signal", 9.0, 1.0, 250.0);
            let ef = ema(&closes, fast);
            let es = ema(&closes, slow);
            let macd_line = sub_options(&ef, &es);
            let signal = ema_options(&macd_line, sig);
            let hist = sub_options(&macd_line, &signal);
            Some(vec![
                mk("MACD", Line, 0, macd_line, None),
                mk("Signal", Line, 1, signal, None),
                mk("Histogram", Histogram, 2, hist, None),
            ])
        }
        "stoch" => {
            let k = pu(params, "k", 14.0, 1.0, 500.0);
            let d = pu(params, "d", 3.0, 1.0, 500.0);
            let smooth = pu(params, "smooth", 3.0, 1.0, 500.0);
            let (kp, dp) = stochastic(candles, k, d, smooth);
            Some(vec![
                mk("%K", Line, 0, kp, None),
                mk("%D", Line, 1, dp, None),
            ])
        }
        "stochrsi" => {
            let rlen = pu(params, "rsi_length", 14.0, 1.0, 500.0);
            let slen = pu(params, "stoch_length", 14.0, 1.0, 500.0);
            let k = pu(params, "k", 3.0, 1.0, 500.0);
            let d = pu(params, "d", 3.0, 1.0, 500.0);
            let (kp, dp) = stoch_rsi(&closes, rlen, slen, k, d);
            Some(vec![
                mk("%K", Line, 0, kp, None),
                mk("%D", Line, 1, dp, None),
            ])
        }
        "cci" => {
            let n = pu(params, "length", 20.0, 1.0, 500.0);
            Some(vec![mk("CCI", Line, 0, cci(candles, n), None)])
        }
        "adx" => {
            let n = pu(params, "di_length", 14.0, 1.0, 500.0);
            let sm = pu(params, "adx_smoothing", 14.0, 1.0, 500.0);
            let (adx_v, pdi, mdi) = adx_calc(candles, n, sm);
            Some(vec![
                mk("ADX", Line, 0, adx_v, Some(25.0)),
                mk("+DI", Line, 1, pdi, None),
                mk("-DI", Line, 2, mdi, None),
            ])
        }
        "atr" => {
            let n = pu(params, "length", 14.0, 1.0, 500.0);
            let tr = true_range(candles);
            Some(vec![mk("ATR", Line, 0, wilder_smooth(&tr, n), None)])
        }
        "obv" => Some(vec![mk("OBV", Line, 0, obv(candles), None)]),
        "mfi" => {
            let n = pu(params, "length", 14.0, 1.0, 500.0);
            Some(vec![mk("MFI", Line, 0, mfi(candles, n), None)])
        }
        "momentum" => {
            let n = pu(params, "length", 10.0, 1.0, 500.0);
            let mut out = vec![None; len];
            for i in n..len {
                if closes[i].is_finite() && closes[i - n].is_finite() {
                    out[i] = Some(closes[i] - closes[i - n]);
                }
            }
            Some(vec![mk("Mom", Line, 0, out, Some(0.0))])
        }
        "roc" => {
            let n = pu(params, "length", 9.0, 1.0, 500.0);
            let mut out = vec![None; len];
            for i in n..len {
                let prev = closes[i - n];
                if prev.is_finite() && closes[i].is_finite() && prev != 0.0 {
                    out[i] = Some((closes[i] - prev) / prev * 100.0);
                }
            }
            Some(vec![mk("ROC", Line, 0, out, Some(0.0))])
        }
        "williams_r" => {
            let n = pu(params, "length", 14.0, 1.0, 500.0);
            Some(vec![mk("%R", Line, 0, williams_r(candles, n), None)])
        }
        _ => None,
    }
}

fn wma(values: &[f64], n: usize) -> Vec<Option<f64>> {
    let len = values.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    let denom = n as f64 * (n as f64 + 1.0) / 2.0;
    for i in (n - 1)..len {
        let mut sum = 0.0;
        let mut ok = true;
        for (k, &v) in values[i + 1 - n..=i].iter().enumerate() {
            if !v.is_finite() {
                ok = false;
                break;
            }
            sum += v * (k + 1) as f64;
        }
        if ok {
            out[i] = Some(sum / denom);
        }
    }
    out
}

fn vwma(candles: &[Candle], n: usize) -> Vec<Option<f64>> {
    let len = candles.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    for i in (n - 1)..len {
        let mut pv = 0.0;
        let mut vv = 0.0;
        let mut ok = true;
        for c in &candles[i + 1 - n..=i] {
            if !c.close.is_finite() || !c.volume.is_finite() {
                ok = false;
                break;
            }
            pv += c.close * c.volume;
            vv += c.volume;
        }
        if ok && vv > 0.0 {
            out[i] = Some(pv / vv);
        }
    }
    out
}

fn bollinger(
    closes: &[f64],
    n: usize,
    mult: f64,
) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let len = closes.len();
    let basis = window_mean(closes, n);
    let mut upper = vec![None; len];
    let mut lower = vec![None; len];
    if n == 0 {
        return (basis, upper, lower);
    }
    for i in 0..len {
        let Some(mean) = basis[i] else { continue };
        let mut sq = 0.0;
        let mut ok = true;
        for &x in &closes[i + 1 - n..=i] {
            if !x.is_finite() {
                ok = false;
                break;
            }
            let d = x - mean;
            sq += d * d;
        }
        if ok {
            let sd = (sq / n as f64).max(0.0).sqrt();
            upper[i] = Some(mean + mult * sd);
            lower[i] = Some(mean - mult * sd);
        }
    }
    (basis, upper, lower)
}

fn vwap(candles: &[Candle]) -> Vec<Option<f64>> {
    let mut out = Vec::with_capacity(candles.len());
    let mut cur_day: Option<i64> = None;
    let mut cum_pv = 0.0;
    let mut cum_v = 0.0;
    for c in candles {
        let day = c.ts.div_euclid(86_400_000);
        if cur_day != Some(day) {
            cur_day = Some(day);
            cum_pv = 0.0;
            cum_v = 0.0;
        }
        if !c.high.is_finite()
            || !c.low.is_finite()
            || !c.close.is_finite()
            || !c.volume.is_finite()
        {
            out.push(None);
            continue;
        }
        if c.volume > 0.0 {
            let tp = (c.high + c.low + c.close) / 3.0;
            cum_pv += tp * c.volume;
            cum_v += c.volume;
        }
        if cum_v > 0.0 {
            out.push(Some(cum_pv / cum_v));
        } else {
            out.push(None);
        }
    }
    out
}

fn supertrend(candles: &[Candle], n: usize, factor: f64) -> Vec<Option<f64>> {
    let len = candles.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    let tr = true_range(candles);
    let atr = wilder_smooth(&tr, n);
    let mut started = false;
    let mut fu = 0.0;
    let mut fl = 0.0;
    let mut up = true;
    for i in 0..len {
        let Some(a) = atr[i].filter(|a| a.is_finite()) else {
            continue;
        };
        let c = candles[i];
        if !c.high.is_finite() || !c.low.is_finite() || !c.close.is_finite() {
            continue;
        }
        let hl2 = (c.high + c.low) / 2.0;
        let bu = hl2 + factor * a;
        let bl = hl2 - factor * a;
        if !started {
            fu = bu;
            fl = bl;
            started = true;
            up = c.close >= hl2;
            out[i] = Some(if up { fl } else { fu });
            continue;
        }
        let prev_close = candles[i - 1].close;
        if !prev_close.is_finite() {
            continue;
        }
        fu = if bu < fu || prev_close > fu { bu } else { fu };
        fl = if bl > fl || prev_close < fl { bl } else { fl };
        if up {
            if c.close < fl {
                up = false;
                out[i] = Some(fu);
            } else {
                out[i] = Some(fl);
            }
        } else if c.close > fu {
            up = true;
            out[i] = Some(fl);
        } else {
            out[i] = Some(fu);
        }
    }
    out
}

fn psar(candles: &[Candle], step0: f64, max0: f64) -> Vec<Option<f64>> {
    let len = candles.len();
    let mut out = vec![None; len];
    if len == 0 {
        return out;
    }
    let step = if step0.is_finite() && step0 > 0.0 {
        step0
    } else {
        0.02
    };
    let max = if max0.is_finite() && max0 >= step {
        max0
    } else {
        0.2f64.max(step)
    };
    if len == 1 {
        if candles[0].low.is_finite() {
            out[0] = Some(candles[0].low);
        }
        return out;
    }
    let c0 = candles[0];
    let mut up = candles[1].close >= c0.close;
    let mut sar = if up { c0.low } else { c0.high };
    let mut ep = if up { c0.high } else { c0.low };
    let mut af = step;
    out[0] = Some(sar);
    for i in 1..len {
        let c = candles[i];
        if !c.high.is_finite() || !c.low.is_finite() || !c.close.is_finite() {
            out[i] = None;
            continue;
        }
        let p1 = candles[i - 1];
        sar += af * (ep - sar);
        if up {
            sar = sar.min(p1.low);
            if i >= 2 {
                sar = sar.min(candles[i - 2].low);
            }
            if c.low < sar {
                up = false;
                sar = ep;
                ep = c.low;
                af = step;
            } else if c.high > ep {
                ep = c.high;
                af = (af + step).min(max);
            }
        } else {
            sar = sar.max(p1.high);
            if i >= 2 {
                sar = sar.max(candles[i - 2].high);
            }
            if c.high > sar {
                up = true;
                sar = ep;
                ep = c.high;
                af = step;
            } else if c.low < ep {
                ep = c.low;
                af = (af + step).min(max);
            }
        }
        out[i] = Some(sar);
    }
    out
}

fn ichimoku(
    candles: &[Candle],
    tenkan: usize,
    kijun: usize,
    senkou: usize,
) -> (
    Vec<Option<f64>>,
    Vec<Option<f64>>,
    Vec<Option<f64>>,
    Vec<Option<f64>>,
    Vec<Option<f64>>,
) {
    let len = candles.len();
    let conv = mid_options(&highest_high(candles, tenkan), &lowest_low(candles, tenkan));
    let base = mid_options(&highest_high(candles, kijun), &lowest_low(candles, kijun));
    let span_b = mid_options(&highest_high(candles, senkou), &lowest_low(candles, senkou));
    let mut lag = vec![None; len];
    for i in 0..len {
        if i + kijun < len && candles[i + kijun].close.is_finite() {
            lag[i] = Some(candles[i + kijun].close);
        }
    }
    let mut lead1 = vec![None; len];
    let mut lead2 = vec![None; len];
    for i in kijun..len {
        let j = i - kijun;
        if let (Some(a), Some(b)) = (conv[j], base[j]) {
            lead1[i] = Some((a + b) / 2.0);
        }
        lead2[i] = span_b[j];
    }
    (conv, base, lag, lead1, lead2)
}

fn keltner(
    candles: &[Candle],
    n: usize,
    mult: f64,
) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let len = candles.len();
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let basis = ema(&closes, n);
    let tr = true_range(candles);
    let atr = wilder_smooth(&tr, n);
    let mut upper = vec![None; len];
    let mut lower = vec![None; len];
    for i in 0..len {
        if let (Some(b), Some(a)) = (basis[i], atr[i]) {
            upper[i] = Some(b + mult * a);
            lower[i] = Some(b - mult * a);
        }
    }
    (basis, upper, lower)
}

fn donchian(
    candles: &[Candle],
    n: usize,
) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let len = candles.len();
    let upper = highest_high(candles, n);
    let lower = lowest_low(candles, n);
    let mut basis = vec![None; len];
    for i in 0..len {
        if let (Some(u), Some(l)) = (upper[i], lower[i]) {
            basis[i] = Some((u + l) / 2.0);
        }
    }
    (basis, upper, lower)
}

fn rsi_value(avg_gain: f64, avg_loss: f64) -> f64 {
    if avg_loss <= 0.0 {
        if avg_gain > 0.0 {
            100.0
        } else {
            50.0
        }
    } else {
        let rs = avg_gain / avg_loss;
        100.0 - 100.0 / (1.0 + rs)
    }
}

/// Wilder RSI. First value at index `n` (needs `n + 1` closes); a flat series
/// yields 50, a strictly rising series 100.
fn rsi(closes: &[f64], n: usize) -> Vec<Option<f64>> {
    let len = closes.len();
    let mut out = vec![None; len];
    if n == 0 || len <= n {
        return out;
    }
    let nf = n as f64;
    let mut avg_gain = 0.0;
    let mut avg_loss = 0.0;
    for i in 1..=n {
        let diff = closes[i] - closes[i - 1];
        if !diff.is_finite() {
            return out;
        }
        if diff >= 0.0 {
            avg_gain += diff / nf;
        } else {
            avg_loss += -diff / nf;
        }
    }
    out[n] = Some(rsi_value(avg_gain, avg_loss));
    for i in (n + 1)..len {
        let diff = closes[i] - closes[i - 1];
        if !diff.is_finite() {
            break;
        }
        let (g, l) = if diff >= 0.0 {
            (diff, 0.0)
        } else {
            (0.0, -diff)
        };
        avg_gain = (avg_gain * (nf - 1.0) + g) / nf;
        avg_loss = (avg_loss * (nf - 1.0) + l) / nf;
        out[i] = Some(rsi_value(avg_gain, avg_loss));
    }
    out
}

fn stochastic(
    candles: &[Candle],
    k: usize,
    d: usize,
    smooth: usize,
) -> (Vec<Option<f64>>, Vec<Option<f64>>) {
    let len = candles.len();
    let hh = highest_high(candles, k);
    let ll = lowest_low(candles, k);
    let mut raw = vec![None; len];
    for i in 0..len {
        if let (Some(h), Some(l)) = (hh[i], ll[i]) {
            let close = candles[i].close;
            if close.is_finite() {
                let range = h - l;
                raw[i] = Some(if range > 0.0 {
                    100.0 * (close - l) / range
                } else {
                    50.0
                });
            }
        }
    }
    let kline = sma_options(&raw, smooth.max(1));
    let dline = sma_options(&kline, d.max(1));
    (kline, dline)
}

fn stoch_rsi(
    closes: &[f64],
    rsi_len: usize,
    stoch_len: usize,
    k: usize,
    d: usize,
) -> (Vec<Option<f64>>, Vec<Option<f64>>) {
    let len = closes.len();
    let rsi_v = rsi(closes, rsi_len);
    let mut raw = vec![None; len];
    if stoch_len == 0 || len < stoch_len {
        return (vec![None; len], vec![None; len]);
    }
    for i in (stoch_len - 1)..len {
        let Some(cur) = rsi_v[i] else { continue };
        let mut mn = f64::INFINITY;
        let mut mx = f64::NEG_INFINITY;
        let mut ok = true;
        for v in &rsi_v[i + 1 - stoch_len..=i] {
            match v {
                Some(x) if x.is_finite() => {
                    if *x < mn {
                        mn = *x;
                    }
                    if *x > mx {
                        mx = *x;
                    }
                }
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok && cur.is_finite() {
            let range = mx - mn;
            raw[i] = Some(if range > 0.0 {
                100.0 * (cur - mn) / range
            } else {
                50.0
            });
        }
    }
    let kline = sma_options(&raw, k.max(1));
    let dline = sma_options(&kline, d.max(1));
    (kline, dline)
}

fn cci(candles: &[Candle], n: usize) -> Vec<Option<f64>> {
    let len = candles.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    let tp: Vec<f64> = candles
        .iter()
        .map(|c| (c.high + c.low + c.close) / 3.0)
        .collect();
    let sma = window_mean(&tp, n);
    for i in (n - 1)..len {
        let Some(mean) = sma[i] else { continue };
        let mut dev = 0.0;
        let mut ok = true;
        for &x in &tp[i + 1 - n..=i] {
            if !x.is_finite() {
                ok = false;
                break;
            }
            dev += (x - mean).abs();
        }
        if !ok {
            continue;
        }
        let md = dev / n as f64;
        out[i] = Some(if md > 0.0 {
            (tp[i] - mean) / (0.015 * md)
        } else {
            0.0
        });
    }
    out
}

fn adx_calc(
    candles: &[Candle],
    n: usize,
    smoothing: usize,
) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let len = candles.len();
    let mut adx_out = vec![None; len];
    let mut pdi_out = vec![None; len];
    let mut mdi_out = vec![None; len];
    if n == 0 || smoothing == 0 || len <= n {
        return (adx_out, pdi_out, mdi_out);
    }
    let mut tr = vec![0.0; len];
    let mut pdm = vec![0.0; len];
    let mut mdm = vec![0.0; len];
    for i in 1..len {
        let (h, l) = (candles[i].high, candles[i].low);
        let (ph, pl, pc) = (
            candles[i - 1].high,
            candles[i - 1].low,
            candles[i - 1].close,
        );
        if !(h.is_finite() && l.is_finite() && ph.is_finite() && pl.is_finite() && pc.is_finite()) {
            tr[i] = f64::NAN;
            continue;
        }
        let up = h - ph;
        let down = pl - l;
        if up > down && up > 0.0 {
            pdm[i] = up;
        }
        if down > up && down > 0.0 {
            mdm[i] = down;
        }
        tr[i] = (h - l).abs().max((h - pc).abs()).max((l - pc).abs());
    }
    let nf = n as f64;
    let mut s_tr = 0.0;
    let mut s_p = 0.0;
    let mut s_m = 0.0;
    for i in 1..=n {
        s_tr += tr[i];
        s_p += pdm[i];
        s_m += mdm[i];
    }
    if !(s_tr.is_finite() && s_p.is_finite() && s_m.is_finite()) {
        return (adx_out, pdi_out, mdi_out);
    }
    s_tr /= nf;
    s_p /= nf;
    s_m /= nf;
    let mut dx = vec![None; len];
    let di = |sp: f64, sm: f64, st: f64| -> (f64, f64) {
        if st > 0.0 {
            (100.0 * sp / st, 100.0 * sm / st)
        } else {
            (0.0, 0.0)
        }
    };
    let (mut p, mut m) = di(s_p, s_m, s_tr);
    pdi_out[n] = Some(p);
    mdi_out[n] = Some(m);
    dx[n] = Some(if p + m > 0.0 {
        100.0 * (p - m).abs() / (p + m)
    } else {
        0.0
    });
    for i in (n + 1)..len {
        if !tr[i].is_finite() {
            break;
        }
        s_tr = (s_tr * (nf - 1.0) + tr[i]) / nf;
        s_p = (s_p * (nf - 1.0) + pdm[i]) / nf;
        s_m = (s_m * (nf - 1.0) + mdm[i]) / nf;
        let (np, nm) = di(s_p, s_m, s_tr);
        p = np;
        m = nm;
        pdi_out[i] = Some(p);
        mdi_out[i] = Some(m);
        dx[i] = Some(if p + m > 0.0 {
            100.0 * (p - m).abs() / (p + m)
        } else {
            0.0
        });
    }
    let first_adx = n + smoothing - 1;
    if first_adx < len {
        let sf = smoothing as f64;
        let mut sum = 0.0;
        let mut ok = true;
        for j in n..=first_adx {
            match dx[j] {
                Some(v) => sum += v,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            let mut prev = sum / sf;
            adx_out[first_adx] = Some(prev);
            for i in (first_adx + 1)..len {
                match dx[i] {
                    Some(v) => {
                        prev = (prev * (sf - 1.0) + v) / sf;
                        adx_out[i] = Some(prev);
                    }
                    None => break,
                }
            }
        }
    }
    (adx_out, pdi_out, mdi_out)
}

fn obv(candles: &[Candle]) -> Vec<Option<f64>> {
    let mut out = Vec::with_capacity(candles.len());
    let mut acc = 0.0;
    for i in 0..candles.len() {
        if i > 0 {
            let c = candles[i].close;
            let p = candles[i - 1].close;
            let v = candles[i].volume;
            if c.is_finite() && p.is_finite() && v.is_finite() {
                if c > p {
                    acc += v;
                } else if c < p {
                    acc -= v;
                }
            }
        }
        out.push(Some(acc));
    }
    out
}

fn mfi(candles: &[Candle], n: usize) -> Vec<Option<f64>> {
    let len = candles.len();
    let mut out = vec![None; len];
    if n == 0 || len <= n {
        return out;
    }
    let tp: Vec<f64> = candles
        .iter()
        .map(|c| (c.high + c.low + c.close) / 3.0)
        .collect();
    let mut pos = vec![0.0; len];
    let mut neg = vec![0.0; len];
    for i in 1..len {
        let flow_ok = tp[i].is_finite() && tp[i - 1].is_finite() && candles[i].volume.is_finite();
        if !flow_ok {
            continue;
        }
        let flow = tp[i] * candles[i].volume;
        if tp[i] > tp[i - 1] {
            pos[i] = flow;
        } else if tp[i] < tp[i - 1] {
            neg[i] = flow;
        }
    }
    for i in n..len {
        let mut psum = 0.0;
        let mut nsum = 0.0;
        let mut ok = true;
        for j in (i + 1 - n)..=i {
            if !tp[j].is_finite() || !tp[j - 1].is_finite() {
                ok = false;
                break;
            }
            psum += pos[j];
            nsum += neg[j];
        }
        if !ok {
            continue;
        }
        out[i] = Some(if nsum > 0.0 {
            let rs = psum / nsum;
            100.0 - 100.0 / (1.0 + rs)
        } else if psum > 0.0 {
            100.0
        } else {
            50.0
        });
    }
    out
}

fn williams_r(candles: &[Candle], n: usize) -> Vec<Option<f64>> {
    let len = candles.len();
    let mut out = vec![None; len];
    if n == 0 || len < n {
        return out;
    }
    let hh = highest_high(candles, n);
    let ll = lowest_low(candles, n);
    for i in (n - 1)..len {
        if let (Some(h), Some(l)) = (hh[i], ll[i]) {
            let c = candles[i].close;
            if !c.is_finite() {
                continue;
            }
            let range = h - l;
            out[i] = Some(if range > 0.0 {
                -100.0 * (h - c) / range
            } else {
                -50.0
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closes(vals: &[f64]) -> Vec<Candle> {
        vals.iter()
            .enumerate()
            .map(|(i, &c)| Candle {
                ts: i as i64 * 60_000,
                open: c,
                high: c + 1.0,
                low: c - 1.0,
                close: c,
                volume: 10.0,
            })
            .collect()
    }

    fn hlc(rows: &[(f64, f64, f64)]) -> Vec<Candle> {
        rows.iter()
            .enumerate()
            .map(|(i, &(h, l, c))| Candle {
                ts: i as i64 * 60_000,
                open: c,
                high: h,
                low: l,
                close: c,
                volume: 1.0,
            })
            .collect()
    }

    fn run(id: &str, candles: &[Candle], kv: &[(&str, f64)]) -> Vec<Plot> {
        let mut p = BTreeMap::new();
        for (k, v) in kv {
            p.insert(k.to_string(), *v);
        }
        compute_indicator(id, candles, &p).expect("known indicator id")
    }

    fn approx(a: Option<f64>, b: f64) {
        let v = a.expect("expected Some value");
        assert!((v - b).abs() < 1e-6, "{} != {}", v, b);
    }

    fn test_candles(n: usize) -> Vec<Candle> {
        (0..n)
            .map(|i| {
                let c = 100.0 + i as f64 * 0.15 + (i as f64 * 0.35).sin() * 4.0;
                Candle {
                    ts: i as i64 * 60_000,
                    open: c - 0.2,
                    high: c + 1.3,
                    low: c - 1.1,
                    close: c,
                    volume: 50.0 + (i % 7) as f64 * 10.0,
                }
            })
            .collect()
    }

    #[test]
    fn defs_complete_unique_and_defaults() {
        let defs = indicator_defs();
        assert_eq!(defs.len(), 24);
        let mut ids: Vec<&str> = defs.iter().map(|d| d.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 24);
        let expected = [
            "sma",
            "ema",
            "wma",
            "vwma",
            "bb",
            "vwap",
            "supertrend",
            "psar",
            "ichimoku",
            "keltner",
            "donchian",
            "volume",
            "rsi",
            "macd",
            "stoch",
            "stochrsi",
            "cci",
            "adx",
            "atr",
            "obv",
            "mfi",
            "momentum",
            "roc",
            "williams_r",
        ];
        for id in expected {
            assert!(indicator_def(id).is_some(), "missing def {}", id);
        }
        assert!(indicator_def("nope").is_none());
        let sma = default_params("sma");
        assert_eq!(sma.get("length"), Some(&9.0));
        assert!(default_params("vwap").is_empty());
        assert!(default_params("obv").is_empty());
        assert!(default_params("unknown").is_empty());
        let macd = default_params("macd");
        assert_eq!(macd.get("fast"), Some(&12.0));
        assert_eq!(macd.get("slow"), Some(&26.0));
        assert_eq!(macd.get("signal"), Some(&9.0));
        let stoch = default_params("stoch");
        assert_eq!(stoch.get("k"), Some(&14.0));
        assert_eq!(stoch.get("d"), Some(&3.0));
        assert_eq!(stoch.get("smooth"), Some(&3.0));
        let sr = default_params("stochrsi");
        assert_eq!(sr.get("rsi_length"), Some(&14.0));
        assert_eq!(sr.get("stoch_length"), Some(&14.0));
    }

    #[test]
    fn defs_metadata_matches_contract() {
        let bb = indicator_def("bb").expect("bb");
        assert!(bb.overlay);
        assert_eq!(bb.outputs.len(), 3);
        assert_eq!(bb.outputs[0].label, "Basis");
        assert_eq!(bb.outputs[1].label, "Upper");
        assert_eq!(bb.outputs[2].label, "Lower");
        for (i, o) in bb.outputs.iter().enumerate() {
            assert_eq!(o.kind, PlotKind::Line);
            assert_eq!(o.color_slot, i);
        }
        let len = bb
            .params
            .iter()
            .find(|p| p.key == "length")
            .expect("length");
        assert_eq!(len.default, 20.0);
        assert!(len.integer);
        let mult = bb.params.iter().find(|p| p.key == "mult").expect("mult");
        assert_eq!(mult.default, 2.0);
        assert!((mult.step - 0.1).abs() < 1e-12);
        assert!(!mult.integer);

        let vol = indicator_def("volume").expect("volume");
        assert!(!vol.overlay);
        assert_eq!(vol.outputs[0].kind, PlotKind::Histogram);
        assert_eq!(vol.outputs[1].kind, PlotKind::Line);
        assert_eq!(vol.params[0].key, "ma_length");
        assert_eq!(vol.params[0].default, 20.0);

        let psar = indicator_def("psar").expect("psar");
        assert_eq!(psar.outputs[0].kind, PlotKind::Dots);

        let adx = indicator_def("adx").expect("adx");
        assert_eq!(adx.outputs.len(), 3);
        assert_eq!(
            adx.outputs
                .iter()
                .map(|o| o.label.as_str())
                .collect::<Vec<_>>(),
            vec!["ADX", "+DI", "-DI"]
        );
        assert_eq!(
            adx.params
                .iter()
                .map(|p| p.key.as_str())
                .collect::<Vec<_>>(),
            vec!["di_length", "adx_smoothing"]
        );
        assert_eq!(adx.hlines, vec![25.0]);

        let ichi = indicator_def("ichimoku").expect("ichimoku");
        assert_eq!(
            ichi.params
                .iter()
                .map(|p| p.key.as_str())
                .collect::<Vec<_>>(),
            vec!["tenkan", "kijun", "senkou"]
        );
        assert_eq!(
            ichi.params.iter().map(|p| p.default).collect::<Vec<_>>(),
            vec![9.0, 26.0, 52.0]
        );
        assert_eq!(ichi.outputs.len(), 5);
        assert_eq!(ichi.outputs[4].color_slot, 4);

        let rsi = indicator_def("rsi").expect("rsi");
        assert_eq!(rsi.hlines, vec![70.0, 30.0]);
        assert!(!rsi.overlay);
        let stoch = indicator_def("stoch").expect("stoch");
        assert_eq!(stoch.hlines, vec![80.0, 20.0]);
        let cci = indicator_def("cci").expect("cci");
        assert_eq!(cci.hlines, vec![100.0, -100.0]);
        let will = indicator_def("williams_r").expect("williams_r");
        assert_eq!(will.hlines, vec![-20.0, -80.0]);
        assert_eq!(will.outputs[0].label, "%R");
    }

    #[test]
    fn every_definition_computes_matching_plots() {
        let candles = test_candles(120);
        for d in indicator_defs() {
            let with_defaults =
                compute_indicator(&d.id, &candles, &default_params(&d.id)).expect("computed");
            let with_empty =
                compute_indicator(&d.id, &candles, &BTreeMap::new()).expect("computed");
            assert_eq!(
                with_defaults.len(),
                d.outputs.len(),
                "plot count for {}",
                d.id
            );
            assert_eq!(
                serde_json::to_string(&with_defaults).expect("json"),
                serde_json::to_string(&with_empty).expect("json"),
                "empty params should match defaults for {}",
                d.id
            );
            for (plot, spec) in with_defaults.iter().zip(d.outputs.iter()) {
                assert_eq!(plot.label, spec.label, "label for {}", d.id);
                assert_eq!(plot.kind, spec.kind, "kind for {} {}", d.id, spec.label);
                assert_eq!(
                    plot.color_slot, spec.color_slot,
                    "slot for {} {}",
                    d.id, spec.label
                );
                assert_eq!(plot.data.len(), candles.len(), "data len for {}", d.id);
                assert!(
                    plot.data.iter().any(|v| v.is_some()),
                    "no values for {} {}",
                    d.id,
                    spec.label
                );
                for v in plot.data.iter().flatten() {
                    assert!(v.is_finite(), "non-finite value in {} {}", d.id, spec.label);
                }
            }
            for p in &d.params {
                assert!(
                    p.default >= p.min && p.default <= p.max,
                    "default out of range for {} {}",
                    d.id,
                    p.key
                );
                assert!(p.step > 0.0, "step for {} {}", d.id, p.key);
                assert!(p.min < p.max, "range for {} {}", d.id, p.key);
                assert!(!p.key.is_empty() && !p.label.is_empty());
            }
        }
    }

    #[test]
    fn unknown_indicator_is_none() {
        let candles = closes(&[1.0, 2.0, 3.0]);
        assert!(compute_indicator("no_such_indicator", &candles, &BTreeMap::new()).is_none());
        assert!(compute_indicator("", &[], &BTreeMap::new()).is_none());
    }

    #[test]
    fn missing_and_invalid_params_fall_back_to_defaults() {
        let candles = closes(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]);
        let def = run("sma", &candles, &[]);
        let explicit = run("sma", &candles, &[("length", 9.0)]);
        assert_eq!(
            serde_json::to_string(&def).expect("j"),
            serde_json::to_string(&explicit).expect("j")
        );
        // Non-finite or missing params use the default, not NaN results.
        let nan_param = run("sma", &candles, &[("length", f64::NAN)]);
        assert_eq!(
            serde_json::to_string(&nan_param).expect("j"),
            serde_json::to_string(&def).expect("j")
        );
        // A different valid length changes the output.
        let short = run("sma", &candles, &[("length", 3.0)]);
        approx(short[0].data[2], 2.0);
        // Zero/negative lengths are clamped instead of panicking.
        let zero_len = run("sma", &candles, &[("length", 0.0)]);
        approx(zero_len[0].data[0], 1.0);
        let neg_len = run("ema", &candles, &[("length", -4.0)]);
        approx(neg_len[0].data[0], 1.0);
        // Out-of-range multipliers are clamped rather than producing garbage.
        let bb = run("bb", &candles, &[("length", 3.0), ("mult", -5.0)]);
        approx(bb[1].data[2], bb[0].data[2].expect("basis"));
        approx(bb[2].data[2], bb[0].data[2].expect("basis"));
    }

    #[test]
    fn sma_known_values_and_warmup() {
        let c = closes(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]);
        let p = run("sma", &c, &[("length", 3.0)]);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].label, "SMA");
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        for i in 2..10 {
            approx(p[0].data[i], (i + 1) as f64 - 1.0);
        }
        // SMA(3) at i=2 is mean(1,2,3)=2; at i=9 mean(8,9,10)=9.
        approx(p[0].data[2], 2.0);
        approx(p[0].data[9], 9.0);
    }

    #[test]
    fn sma_short_and_empty_inputs() {
        let five = closes(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        let p = run("sma", &five, &[("length", 9.0)]);
        assert_eq!(p[0].data.len(), 5);
        assert!(p[0].data.iter().all(|v| v.is_none()));
        let empty = run("sma", &[], &[]);
        assert!(empty[0].data.is_empty());
        // A window containing NaN yields None for that bar only.
        let nan = closes(&[1.0, 2.0, f64::NAN, 4.0, 5.0]);
        let pn = run("sma", &nan, &[("length", 2.0)]);
        approx(pn[0].data[1], 1.5);
        assert!(pn[0].data[2].is_none());
        approx(pn[0].data[4], 4.5);
    }

    #[test]
    fn ema_known_values_and_warmup() {
        let c = closes(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        let p = run("ema", &c, &[("length", 3.0)]);
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        approx(p[0].data[2], 2.0); // SMA seed
        approx(p[0].data[3], 3.0); // 0.5*4 + 0.5*2
        approx(p[0].data[4], 4.0); // 0.5*5 + 0.5*3
    }

    #[test]
    fn ema_seed_is_sma_then_recursive() {
        let c = closes(&[10.0, 20.0, 30.0, 40.0, 50.0, 60.0]);
        let p = run("ema", &c, &[("length", 5.0)]);
        assert!(p[0].data[3].is_none());
        approx(p[0].data[4], 30.0);
        // alpha = 2/6 = 1/3; 1/3*60 + 2/3*30 = 40.
        approx(p[0].data[5], 40.0);
        assert!(run("ema", &c, &[("length", 7.0)])[0]
            .data
            .iter()
            .all(|v| v.is_none()));
    }

    #[test]
    fn wma_known_values() {
        let c = closes(&[1.0, 2.0, 3.0, 4.0]);
        let p = run("wma", &c, &[("length", 3.0)]);
        assert!(p[0].data[1].is_none());
        approx(p[0].data[2], 14.0 / 6.0);
        approx(p[0].data[3], 20.0 / 6.0);
    }

    #[test]
    fn vwma_known_values() {
        let mut c = closes(&[10.0, 20.0, 30.0]);
        c[0].volume = 1.0;
        c[1].volume = 1.0;
        c[2].volume = 2.0;
        let p = run("vwma", &c, &[("length", 3.0)]);
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        approx(p[0].data[2], 22.5);
        let p2 = run("vwma", &c, &[("length", 2.0)]);
        approx(p2[0].data[2], (20.0 + 60.0) / 3.0);
        // Zero total volume cannot be divided: None.
        let mut z = c.clone();
        for k in z.iter_mut() {
            k.volume = 0.0;
        }
        let pz = run("vwma", &z, &[("length", 2.0)]);
        assert!(pz[0].data.iter().all(|v| v.is_none()));
    }

    #[test]
    fn bollinger_known_values() {
        let c = closes(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        let p = run("bb", &c, &[("length", 3.0), ("mult", 2.0)]);
        assert_eq!(p.len(), 3);
        for plot in &p {
            assert!(plot.data[1].is_none());
        }
        let sd = (2.0f64 / 3.0).sqrt();
        approx(p[0].data[2], 2.0);
        approx(p[1].data[2], 2.0 + 2.0 * sd);
        approx(p[2].data[2], 2.0 - 2.0 * sd);
        approx(p[0].data[4], 4.0);
        approx(p[1].data[4], 4.0 + 2.0 * sd);
        approx(p[2].data[4], 4.0 - 2.0 * sd);
    }

    #[test]
    fn bollinger_constant_has_zero_width() {
        let c = closes(&[7.0; 25]);
        let p = run("bb", &c, &[]);
        approx(p[0].data[24], 7.0);
        approx(p[1].data[24], 7.0);
        approx(p[2].data[24], 7.0);
        assert!(p[0].data[18].is_none());
        approx(p[0].data[19], 7.0);
    }

    #[test]
    fn vwap_resets_each_utc_day() {
        let day = 86_400_000i64;
        let mk = |ts: i64, c: f64, v: f64| Candle {
            ts,
            open: c,
            high: c + 1.0,
            low: c - 1.0,
            close: c,
            volume: v,
        };
        let candles = vec![
            mk(0, 10.0, 2.0),
            mk(60_000, 20.0, 2.0),
            mk(day, 30.0, 1.0),
            mk(day + 60_000, 40.0, 3.0),
            mk(2 * day, 50.0, 0.0),
            mk(2 * day + 60_000, 60.0, 2.0),
        ];
        let p = run("vwap", &candles, &[]);
        approx(p[0].data[0], 10.0);
        approx(p[0].data[1], 15.0);
        approx(p[0].data[2], 30.0);
        approx(p[0].data[3], 37.5);
        assert!(p[0].data[4].is_none());
        approx(p[0].data[5], 60.0);
    }

    #[test]
    fn supertrend_uptrend_then_flip() {
        let mut c: Vec<Candle> = (0..30)
            .map(|i| {
                let base = 10.0 + i as f64;
                Candle {
                    ts: i as i64 * 60_000,
                    open: base - 0.2,
                    high: base + 0.5,
                    low: base - 0.5,
                    close: base,
                    volume: 1.0,
                }
            })
            .collect();
        let p = run("supertrend", &c, &[("atr_length", 3.0), ("factor", 3.0)]);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, PlotKind::Line);
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        for i in 2..30 {
            let st = p[0].data[i].expect("supertrend value");
            assert!(
                st <= c[i].close,
                "uptrend line {} above close {} at {}",
                st,
                c[i].close,
                i
            );
        }
        let early = p[0].data[2].expect("early");
        let late = p[0].data[29].expect("late");
        assert!(
            late > early,
            "uptrend line should rise: {} vs {}",
            late,
            early
        );

        // Sharp drop flips the trend: line moves above price.
        for k in 0..8 {
            let ts = ((30 + k) as i64) * 60_000;
            let base = 39.0 - 3.0 * (k as f64 + 1.0);
            c.push(Candle {
                ts,
                open: base + 0.2,
                high: base + 0.5,
                low: base - 0.5,
                close: base,
                volume: 1.0,
            });
        }
        let p = run("supertrend", &c, &[("atr_length", 3.0), ("factor", 3.0)]);
        let last_close = c.last().expect("last").close;
        let last_st = p[0].data.last().copied().flatten().expect("last value");
        assert!(
            last_st > last_close,
            "downtrend line {} should sit above close {}",
            last_st,
            last_close
        );
    }

    #[test]
    fn supertrend_short_inputs_are_none() {
        let p = run("supertrend", &[], &[]);
        assert!(p[0].data.is_empty());
        let one = run("supertrend", &closes(&[10.0]), &[]);
        assert_eq!(one[0].data, vec![None]);
        let three = run(
            "supertrend",
            &closes(&[10.0, 11.0, 12.0]),
            &[("atr_length", 5.0)],
        );
        assert!(three[0].data.iter().all(|v| v.is_none()));
        // Zero ATR window/factor clamps safely without panicking or NaN.
        let four = run(
            "supertrend",
            &closes(&[10.0, 11.0, 12.0, 13.0]),
            &[("atr_length", 0.0), ("factor", 0.0)],
        );
        assert!(four[0].data[0].is_some());
    }

    #[test]
    fn psar_uptrend_and_reversal() {
        let mut c: Vec<Candle> = (0..20)
            .map(|i| {
                let base = 10.0 + i as f64;
                Candle {
                    ts: i as i64 * 60_000,
                    open: base,
                    high: base + 0.5,
                    low: base - 0.5,
                    close: base,
                    volume: 1.0,
                }
            })
            .collect();
        let p = run("psar", &c, &[]);
        assert_eq!(p[0].kind, PlotKind::Dots);
        assert_eq!(p[0].data.len(), 20);
        for i in 1..20 {
            let sar = p[0].data[i].expect("sar");
            assert!(
                sar <= c[i].low,
                "SAR {} should be at/below low {} at {}",
                sar,
                c[i].low,
                i
            );
            assert!(sar < c[i].close);
        }
        assert!(p[0].data[19].expect("last") > p[0].data[1].expect("first"));

        for k in 0..6 {
            let ts = ((20 + k) as i64) * 60_000;
            let base = 29.0 - 4.0 * (k as f64 + 1.0);
            c.push(Candle {
                ts,
                open: base,
                high: base + 0.5,
                low: base - 0.5,
                close: base,
                volume: 1.0,
            });
        }
        let p2 = run("psar", &c, &[]);
        let last_sar = p2[0].data.last().copied().flatten().expect("sar");
        let last_close = c.last().expect("c").close;
        assert!(
            last_sar > last_close,
            "after reversal SAR {} should be above close {}",
            last_sar,
            last_close
        );
    }

    #[test]
    fn psar_single_and_degenerate_params() {
        let one = vec![Candle {
            ts: 0,
            open: 10.0,
            high: 11.0,
            low: 9.0,
            close: 10.5,
            volume: 1.0,
        }];
        let p = run("psar", &one, &[]);
        assert_eq!(p[0].data, vec![Some(9.0)]);
        let empty = run("psar", &[], &[]);
        assert!(empty[0].data.is_empty());
        let c = closes(&[10.0, 11.0, 10.5, 12.0, 11.5, 13.0]);
        let bad = run("psar", &c, &[("step", 0.0), ("max", 0.0)]);
        assert_eq!(bad[0].data.len(), 6);
        assert!(bad[0].data.iter().all(|v| v.is_some()));
    }

    #[test]
    fn ichimoku_known_lines_and_displacement() {
        let c: Vec<Candle> = (0..60)
            .map(|i| {
                let cl = 10.0 + i as f64;
                Candle {
                    ts: i as i64 * 60_000,
                    open: cl,
                    high: cl + 1.0,
                    low: cl - 1.0,
                    close: cl,
                    volume: 1.0,
                }
            })
            .collect();
        let p = run(
            "ichimoku",
            &c,
            &[("tenkan", 3.0), ("kijun", 5.0), ("senkou", 8.0)],
        );
        assert_eq!(p.len(), 5);
        let conv = &p[0].data;
        let base = &p[1].data;
        let lag = &p[2].data;
        let lead1 = &p[3].data;
        let lead2 = &p[4].data;
        assert!(conv[1].is_none());
        approx(conv[2], 11.0);
        assert!(base[3].is_none());
        approx(base[4], 12.0);
        assert!(lead1[8].is_none());
        approx(lead1[9], 12.5);
        assert!(lead2[11].is_none());
        approx(lead2[12], 13.5);
        // Lagging span is close shifted back by kijun: index i holds close[i + kijun].
        approx(lag[0], 15.0);
        approx(lag[54], 69.0);
        assert!(lag[55].is_none());
        assert!(lead1[0].is_none());
        assert!(lead2[0].is_none());
    }

    #[test]
    fn keltner_known_values() {
        let c: Vec<Candle> = (0..25)
            .map(|i| Candle {
                ts: i as i64 * 60_000,
                open: 100.0,
                high: 101.0,
                low: 99.0,
                close: 100.0,
                volume: 5.0,
            })
            .collect();
        let p = run("keltner", &c, &[("length", 5.0), ("mult", 2.0)]);
        assert_eq!(p.len(), 3);
        for plot in &p {
            assert!(plot.data[3].is_none());
            approx(
                plot.data[4],
                if std::ptr::eq(plot, &p[1]) {
                    104.0
                } else if std::ptr::eq(plot, &p[2]) {
                    96.0
                } else {
                    100.0
                },
            );
            approx(
                plot.data[24],
                if std::ptr::eq(plot, &p[1]) {
                    104.0
                } else if std::ptr::eq(plot, &p[2]) {
                    96.0
                } else {
                    100.0
                },
            );
        }
        let p2 = run("keltner", &c, &[("length", 5.0), ("mult", 1.5)]);
        approx(p2[1].data[24], 103.0);
        approx(p2[2].data[24], 97.0);
    }

    #[test]
    fn donchian_known_values() {
        let c = closes(&(1..=20).map(|i| i as f64).collect::<Vec<f64>>());
        let p = run("donchian", &c, &[("length", 5.0)]);
        assert_eq!(p.len(), 3);
        assert!(p[0].data[3].is_none());
        assert!(p[1].data[3].is_none());
        assert!(p[2].data[3].is_none());
        approx(p[1].data[4], 6.0);
        approx(p[2].data[4], 0.0);
        approx(p[0].data[4], 3.0);
        approx(p[1].data[19], 21.0);
        approx(p[2].data[19], 15.0);
        approx(p[0].data[19], 18.0);
    }

    #[test]
    fn volume_plots_and_ma() {
        let mut c = closes(&[10.0, 11.0, 12.0, 13.0, 14.0]);
        for (i, k) in c.iter_mut().enumerate() {
            k.volume = (i + 1) as f64;
        }
        let p = run("volume", &c, &[("ma_length", 3.0)]);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].kind, PlotKind::Histogram);
        assert_eq!(p[0].label, "Volume");
        for i in 0..5 {
            approx(p[0].data[i], (i + 1) as f64);
        }
        assert!(p[1].data[1].is_none());
        approx(p[1].data[2], 2.0);
        approx(p[1].data[4], 4.0);
        // Default ma_length is 20.
        let flat = closes(&[10.0; 25]);
        let pd = run("volume", &flat, &[]);
        assert!(pd[1].data[18].is_none());
        approx(pd[1].data[19], 10.0);
    }

    #[test]
    fn rsi_extremes_and_flat() {
        let up = closes(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let p = run("rsi", &up, &[("length", 3.0)]);
        assert!(p[0].data[2].is_none());
        approx(p[0].data[3], 100.0);
        approx(p[0].data[5], 100.0);
        let down = closes(&[6.0, 5.0, 4.0, 3.0, 2.0, 1.0]);
        let p = run("rsi", &down, &[("length", 3.0)]);
        approx(p[0].data[3], 0.0);
        approx(p[0].data[5], 0.0);
        let flat = closes(&[5.0; 6]);
        let p = run("rsi", &flat, &[("length", 3.0)]);
        approx(p[0].data[3], 50.0);
        approx(p[0].data[5], 50.0);
        let short = run("rsi", &closes(&[1.0, 2.0, 3.0]), &[]);
        assert!(short[0].data.iter().all(|v| v.is_none()));
        let empty = run("rsi", &[], &[]);
        assert!(empty[0].data.is_empty());
    }

    #[test]
    fn rsi_wilder_known_sequence() {
        let c = closes(&[10.0, 11.0, 10.5, 11.5, 11.0]);
        let p = run("rsi", &c, &[("length", 2.0)]);
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        approx(p[0].data[2], 100.0 - 100.0 / 3.0);
        approx(p[0].data[3], 100.0 - 100.0 / 7.0);
        approx(p[0].data[4], 100.0 - 100.0 / 2.2);
    }

    #[test]
    fn macd_default_warmup_and_flat_zero() {
        let c = closes(&[100.0; 45]);
        let p = run("macd", &c, &[]);
        assert_eq!(p.len(), 3);
        assert_eq!(p[2].kind, PlotKind::Histogram);
        assert!(p[0].data[24].is_none());
        approx(p[0].data[25], 0.0);
        assert!(p[1].data[31].is_none());
        assert!(p[2].data[32].is_none());
        approx(p[1].data[33], 0.0);
        approx(p[2].data[33], 0.0);
        approx(p[0].data[44], 0.0);
        // 30 candles: MACD exists but signal/histogram need more data.
        let p30 = run("macd", &closes(&[100.0; 30]), &[]);
        approx(p30[0].data[25], 0.0);
        assert!(p30[1].data.iter().all(|v| v.is_none()));
        assert!(p30[2].data.iter().all(|v| v.is_none()));
    }

    #[test]
    fn macd_custom_params_known_values() {
        let c = closes(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let p = run("macd", &c, &[("fast", 2.0), ("slow", 4.0), ("signal", 2.0)]);
        assert!(p[0].data[2].is_none());
        approx(p[0].data[3], 1.0);
        approx(p[0].data[4], 1.0);
        approx(p[0].data[5], 1.0);
        assert!(p[1].data[3].is_none());
        approx(p[1].data[4], 1.0);
        approx(p[1].data[5], 1.0);
        assert!(p[2].data[3].is_none());
        approx(p[2].data[4], 0.0);
        approx(p[2].data[5], 0.0);
    }

    #[test]
    fn stoch_known_values() {
        let c = hlc(&[
            (11.0, 9.0, 10.0),
            (13.0, 11.0, 12.0),
            (12.0, 10.0, 11.0),
            (14.0, 12.0, 13.0),
        ]);
        let p = run("stoch", &c, &[("k", 3.0), ("d", 1.0), ("smooth", 1.0)]);
        assert_eq!(p.len(), 2);
        for plot in &p {
            assert!(plot.data[0].is_none());
            assert!(plot.data[1].is_none());
            approx(plot.data[2], 50.0);
            approx(plot.data[3], 75.0);
        }
    }

    #[test]
    fn stoch_flat_range_and_smoothing_warmup() {
        let flat = hlc(&[(10.0, 10.0, 10.0); 8]);
        let p = run("stoch", &flat, &[("k", 2.0), ("d", 2.0), ("smooth", 2.0)]);
        assert!(p[0].data[1].is_none());
        assert!(p[1].data[2].is_none());
        approx(p[0].data[2], 50.0);
        approx(p[1].data[3], 50.0);
        approx(p[0].data[7], 50.0);
        approx(p[1].data[7], 50.0);
        // Default parameters: raw from 13, %K from 15, %D from 17.
        let c = test_candles(40);
        let pd = run("stoch", &c, &[]);
        assert!(pd[0].data[14].is_none());
        assert!(pd[0].data[15].is_some());
        assert!(pd[1].data[16].is_none());
        assert!(pd[1].data[17].is_some());
    }

    #[test]
    fn stochrsi_flat_rsi_gives_50() {
        let c = closes(&(1..=40).map(|i| i as f64).collect::<Vec<f64>>());
        let p = run(
            "stochrsi",
            &c,
            &[
                ("rsi_length", 5.0),
                ("stoch_length", 5.0),
                ("k", 2.0),
                ("d", 2.0),
            ],
        );
        assert!(p[0].data[9].is_none());
        approx(p[0].data[10], 50.0);
        assert!(p[1].data[10].is_none());
        approx(p[1].data[11], 50.0);
        approx(p[0].data[39], 50.0);
    }

    #[test]
    fn stochrsi_default_warmup_and_bounds() {
        let c = test_candles(90);
        let p = run("stochrsi", &c, &[]);
        assert!(p[0].data[28].is_none());
        assert!(p[0].data[29].is_some());
        assert!(p[1].data[30].is_none());
        assert!(p[1].data[31].is_some());
        for v in p[0].data.iter().chain(p[1].data.iter()).flatten() {
            assert!(*v >= -1e-9 && *v <= 100.0 + 1e-9, "out of range: {}", v);
        }
        let short = run("stochrsi", &closes(&[1.0; 10]), &[]);
        assert!(short[0].data.iter().all(|v| v.is_none()));
    }

    #[test]
    fn cci_known_values_and_flat() {
        let c = hlc(&[
            (1.0, 1.0, 1.0),
            (2.0, 2.0, 2.0),
            (3.0, 3.0, 3.0),
            (4.0, 4.0, 4.0),
        ]);
        let p = run("cci", &c, &[("length", 3.0)]);
        assert!(p[0].data[1].is_none());
        approx(p[0].data[2], 100.0);
        approx(p[0].data[3], 100.0);
        let flat = hlc(&[(5.0, 5.0, 5.0); 5]);
        let pf = run("cci", &flat, &[("length", 3.0)]);
        assert!(pf[0].data[1].is_none());
        approx(pf[0].data[2], 0.0);
    }

    #[test]
    fn adx_uptrend_known_values() {
        let c: Vec<Candle> = (0..60)
            .map(|i| {
                let cl = 10.0 + i as f64;
                Candle {
                    ts: i as i64 * 60_000,
                    open: cl,
                    high: cl + 0.5,
                    low: cl - 0.5,
                    close: cl,
                    volume: 1.0,
                }
            })
            .collect();
        let p = run("adx", &c, &[("di_length", 3.0), ("adx_smoothing", 3.0)]);
        assert_eq!(p.len(), 3);
        assert!(p[1].data[2].is_none());
        assert!(p[1].data[3].is_some());
        assert!(p[0].data[4].is_none());
        assert!(p[0].data[5].is_some());
        approx(p[1].data[3], 200.0 / 3.0);
        approx(p[2].data[3], 0.0);
        approx(p[0].data[5], 100.0);
        approx(p[0].data[59], 100.0);
        approx(p[1].data[59], 200.0 / 3.0);
        approx(p[2].data[59], 0.0);
    }

    #[test]
    fn adx_downtrend_and_short_input() {
        let c: Vec<Candle> = (0..60)
            .map(|i| {
                let cl = 100.0 - i as f64;
                Candle {
                    ts: i as i64 * 60_000,
                    open: cl,
                    high: cl + 0.5,
                    low: cl - 0.5,
                    close: cl,
                    volume: 1.0,
                }
            })
            .collect();
        let p = run("adx", &c, &[("di_length", 3.0), ("adx_smoothing", 3.0)]);
        approx(p[1].data[10], 0.0);
        approx(p[2].data[10], 200.0 / 3.0);
        approx(p[0].data[10], 100.0);
        // Too short for DI: everything None, no panic.
        let short = run("adx", &closes(&[1.0; 14]), &[]);
        for plot in &short {
            assert!(plot.data.iter().all(|v| v.is_none()));
        }
        let empty = run("adx", &[], &[]);
        assert!(empty.iter().all(|p| p.data.is_empty()));
    }

    #[test]
    fn atr_known_values() {
        let c = hlc(&[
            (10.0, 8.0, 9.0),
            (12.0, 10.0, 11.0),
            (13.0, 11.0, 12.0),
            (13.0, 11.0, 12.0),
        ]);
        let p = run("atr", &c, &[("length", 2.0)]);
        assert!(p[0].data[0].is_none());
        approx(p[0].data[1], 2.5);
        approx(p[0].data[2], 2.25);
        approx(p[0].data[3], 2.125);
        let flat = hlc(&[(101.0, 99.0, 100.0); 10]);
        let pf = run("atr", &flat, &[("length", 3.0)]);
        assert!(pf[0].data[1].is_none());
        approx(pf[0].data[2], 2.0);
        approx(pf[0].data[9], 2.0);
        let short = run("atr", &closes(&[1.0, 2.0]), &[]);
        assert!(short[0].data.iter().all(|v| v.is_none()));
    }

    #[test]
    fn obv_known_values() {
        let mut c = closes(&[100.0, 101.0, 101.0, 99.0]);
        for (i, k) in c.iter_mut().enumerate() {
            k.volume = [10.0, 20.0, 30.0, 40.0][i];
        }
        let p = run("obv", &c, &[]);
        assert_eq!(
            p[0].data,
            vec![Some(0.0), Some(20.0), Some(20.0), Some(-20.0)]
        );
        let empty = run("obv", &[], &[]);
        assert!(empty[0].data.is_empty());
    }

    #[test]
    fn mfi_known_values_and_extremes() {
        let c = hlc(&[
            (10.0, 10.0, 10.0),
            (11.0, 11.0, 11.0),
            (10.0, 10.0, 10.0),
            (11.0, 11.0, 11.0),
        ]);
        let p = run("mfi", &c, &[("length", 2.0)]);
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        let expected = 100.0 - 100.0 / 2.1;
        approx(p[0].data[2], expected);
        approx(p[0].data[3], expected);
        let up = hlc(&[
            (10.0, 10.0, 10.0),
            (11.0, 11.0, 11.0),
            (12.0, 12.0, 12.0),
            (13.0, 13.0, 13.0),
        ]);
        let pu = run("mfi", &up, &[("length", 2.0)]);
        approx(pu[0].data[2], 100.0);
        approx(pu[0].data[3], 100.0);
        let down = hlc(&[
            (13.0, 13.0, 13.0),
            (12.0, 12.0, 12.0),
            (11.0, 11.0, 11.0),
            (10.0, 10.0, 10.0),
        ]);
        let pd = run("mfi", &down, &[("length", 2.0)]);
        approx(pd[0].data[2], 0.0);
        let flat = hlc(&[(5.0, 5.0, 5.0); 5]);
        let pflat = run("mfi", &flat, &[("length", 2.0)]);
        approx(pflat[0].data[2], 50.0);
        let short = run("mfi", &opens_short(), &[]);
        assert!(short[0].data.iter().all(|v| v.is_none()));
    }

    fn opens_short() -> Vec<Candle> {
        closes(&[1.0; 10])
    }

    #[test]
    fn momentum_known_values_and_hline() {
        let c = closes(&[10.0, 12.0, 15.0, 14.0]);
        let p = run("momentum", &c, &[("length", 2.0)]);
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        approx(p[0].data[2], 5.0);
        approx(p[0].data[3], 2.0);
        assert_eq!(p[0].hline, Some(0.0));
        assert_eq!(indicator_def("momentum").expect("def").hlines, vec![0.0]);
    }

    #[test]
    fn roc_known_values_and_zero_guard() {
        let c = closes(&[10.0, 12.0, 15.0, 12.0]);
        let p = run("roc", &c, &[("length", 2.0)]);
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        approx(p[0].data[2], 50.0);
        approx(p[0].data[3], 0.0);
        assert_eq!(p[0].hline, Some(0.0));
        let z = closes(&[0.0, 1.0, 2.0]);
        let pz = run("roc", &z, &[("length", 1.0)]);
        assert!(pz[0].data[1].is_none());
        approx(pz[0].data[2], 100.0);
    }

    #[test]
    fn williams_r_known_values() {
        let c = hlc(&[
            (11.0, 9.0, 10.0),
            (13.0, 11.0, 12.0),
            (12.0, 10.0, 11.0),
            (14.0, 12.0, 13.0),
        ]);
        let p = run("williams_r", &c, &[("length", 3.0)]);
        assert!(p[0].data[0].is_none());
        assert!(p[0].data[1].is_none());
        approx(p[0].data[2], -50.0);
        approx(p[0].data[3], -25.0);
        assert_eq!(p[0].label, "%R");
        let flat = hlc(&[(10.0, 10.0, 10.0); 4]);
        let pf = run("williams_r", &flat, &[("length", 3.0)]);
        approx(pf[0].data[2], -50.0);
    }

    #[test]
    fn indicator_hline_semantics() {
        let c = test_candles(60);
        let mom = run("momentum", &c, &[]);
        assert_eq!(mom[0].hline, Some(0.0));
        let roc = run("roc", &c, &[]);
        assert_eq!(roc[0].hline, Some(0.0));
        let adx = run("adx", &c, &[]);
        assert_eq!(adx[0].hline, Some(25.0));
        assert!(adx[1].hline.is_none() && adx[2].hline.is_none());
        // Multi-level indicators keep their levels in IndicatorDef.hlines only.
        for (id, expected) in [
            ("rsi", vec![70.0, 30.0]),
            ("stoch", vec![80.0, 20.0]),
            ("stochrsi", vec![80.0, 20.0]),
        ] {
            let p = run(id, &c, &[]);
            assert!(p.iter().all(|pl| pl.hline.is_none()), "{} plot hline", id);
            assert_eq!(indicator_def(id).expect("def").hlines, expected);
        }
        let bb = run("bb", &c, &[]);
        assert!(bb.iter().all(|pl| pl.hline.is_none()));
    }

    #[test]
    fn empty_single_two_and_nan_candles_never_panic() {
        let mut nan5 = test_candles(5);
        nan5[2].close = f64::NAN;
        nan5[2].high = f64::NAN;
        nan5[2].low = f64::NAN;
        nan5[2].open = f64::NAN;
        nan5[2].volume = f64::NAN;
        let inputs: Vec<Vec<Candle>> = vec![
            Vec::new(),
            closes(&[10.0]),
            closes(&[10.0, 11.0]),
            nan5,
            vec![Candle {
                ts: 0,
                open: f64::NAN,
                high: f64::NAN,
                low: f64::NAN,
                close: f64::NAN,
                volume: f64::NAN,
            }],
        ];
        for d in indicator_defs() {
            for input in &inputs {
                let plots = compute_indicator(&d.id, input, &BTreeMap::new()).expect("known id");
                assert_eq!(plots.len(), d.outputs.len(), "{}", d.id);
                for plot in &plots {
                    assert_eq!(
                        plot.data.len(),
                        input.len(),
                        "{} on len {}",
                        d.id,
                        input.len()
                    );
                    for v in plot.data.iter().flatten() {
                        assert!(
                            v.is_finite(),
                            "{} produced non-finite {} for input len {}",
                            d.id,
                            v,
                            input.len()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn short_series_respect_warmups() {
        let c = closes(&[1.0; 10]);
        for (id, expected_len) in [
            ("sma", 1),
            ("ema", 1),
            ("wma", 1),
            ("vwma", 1),
            ("supertrend", 1),
            ("ichimoku", 5),
            ("keltner", 3),
            ("donchian", 3),
            ("volume", 2),
            ("macd", 3),
            ("stoch", 2),
            ("stochrsi", 2),
            ("cci", 1),
            ("adx", 3),
            ("atr", 1),
            ("obv", 1),
            ("mfi", 1),
            ("momentum", 1),
            ("roc", 1),
            ("williams_r", 1),
            ("psar", 1),
        ] {
            let plots = compute_indicator(id, &c, &BTreeMap::new()).expect("known id");
            assert_eq!(plots.len(), expected_len, "{}", id);
            assert!(plots.iter().all(|p| p.data.len() == c.len()), "{}", id);
        }
    }
}
