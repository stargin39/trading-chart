//! Biquote public market data (no API key): forex, indices, commodities and stocks.
//! REST: `/api/latest?symbols=…` (batch quotes) and `/api/{SYMBOL}/ohlc?interval=…&limit=…`.
//! The free API has no WebSocket, so a lightweight polling stream keeps the active
//! candle and watchlist quotes fresh while markets are open.

use crate::Ticker;
use rchart_core::{Candle, Timeframe};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

const HOST: &str = "https://biquote.io";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(25))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) RustChart/1.0")
        .build()
}

fn get_json(path: &str) -> Result<Value, String> {
    let url = format!("{HOST}{path}");
    let resp = agent().get(&url).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("biquote HTTP {code} for {path}"),
        other => format!("biquote: {other}"),
    })?;
    resp.into_json::<Value>()
        .map_err(|e| format!("biquote: invalid JSON: {e}"))
}

fn num(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|x| x.is_finite())
}

/// Convert a calendar date to days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

/// Parse an ISO-8601 timestamp like `2026-12-24T21:00:00Z` (fractional seconds and
/// numeric offsets accepted) into milliseconds since the Unix epoch.
pub fn parse_iso_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 20
        || b.get(4) != Some(&b'-')
        || b.get(7) != Some(&b'-')
        || b.get(10) != Some(&b'T')
        || b.get(13) != Some(&b':')
        || b.get(16) != Some(&b':')
    {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<i64> {
        let part = b.get(r)?;
        if part.is_empty() || !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(part).ok()?.parse().ok()
    };
    let y = digits(0..4)?;
    let mo = digits(5..7)?;
    let d = digits(8..10)?;
    let h = digits(11..13)?;
    let mi = digits(14..16)?;
    let sec = digits(17..19)?;
    if !(1..=12).contains(&mo) || h > 23 || mi > 59 || sec > 59 {
        return None;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d < 1 || d > month_days[(mo - 1) as usize] {
        return None;
    }
    let mut i = 19;
    let mut ms = 0i64;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let begin = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        let count = i - begin;
        if count == 0 || count > 9 {
            return None;
        }
        let fraction = std::str::from_utf8(&b[begin..i]).ok()?;
        let first = &fraction[..fraction.len().min(3)];
        ms = first.parse::<i64>().ok()?;
        for _ in first.len()..3 {
            ms *= 10;
        }
    }
    let mut offset_secs = 0i64;
    match b.get(i).copied()? {
        b'Z' if i + 1 == b.len() => {}
        sign @ (b'+' | b'-') => {
            if i + 6 != b.len() || b.get(i + 3) != Some(&b':') {
                return None;
            }
            let oh = digits(i + 1..i + 3)?;
            let om = digits(i + 4..i + 6)?;
            if oh > 14 || om > 59 || (oh == 14 && om != 0) {
                return None;
            }
            let magnitude = oh * 3600 + om * 60;
            offset_secs = if sign == b'-' { -magnitude } else { magnitude };
        }
        _ => return None,
    }
    let days = days_from_civil(y, mo, d);
    Some((days * 86_400 + h * 3600 + mi * 60 + sec - offset_secs) * 1000 + ms)
}

fn parse_bar(v: &Value) -> Option<Candle> {
    let ts = parse_iso_ms(v.get("openTime")?.as_str()?)?;
    let open = num(v.get("open"))?;
    let high = num(v.get("high"))?;
    let low = num(v.get("low"))?;
    let close = num(v.get("close"))?;
    if [open, high, low, close].iter().any(|p| *p <= 0.0)
        || high < open.max(close)
        || low > open.min(close)
        || high < low
    {
        return None;
    }
    // FX / CFD feeds report 0 traded volume; tick volume is the useful proxy.
    let vol = num(v.get("volume")).unwrap_or(0.0);
    let tick_vol = num(v.get("tickVolume")).unwrap_or(0.0);
    if vol < 0.0 || tick_vol < 0.0 {
        return None;
    }
    let volume = if vol > 0.0 { vol } else { tick_vol };
    Some(Candle {
        ts,
        open,
        high,
        low,
        close,
        volume,
    })
}

fn interval_for(tf: Timeframe) -> &'static str {
    match tf {
        Timeframe::M1 => "1m",
        Timeframe::M5 => "5m",
        Timeframe::M15 => "15m",
        Timeframe::M30 => "30m",
        Timeframe::H1 => "1h",
        Timeframe::H4 => "4h",
        Timeframe::D1 | Timeframe::W1 | Timeframe::MN1 => "1d",
    }
}

/// Group daily candles into calendar weeks (Monday open) or months using the
/// same UTC bucket alignment as the rest of the application.
fn aggregate_calendar(daily: &[Candle], tf: Timeframe) -> Vec<Candle> {
    if matches!(tf, Timeframe::W1 | Timeframe::MN1) {
        rchart_core::candles::aggregate(daily, tf)
    } else {
        let mut out = daily.to_vec();
        out.sort_by_key(|c| c.ts);
        out.dedup_by_key(|c| c.ts);
        out
    }
}

/// Select bars in `[start_ms, end_ms)`, expanding the query start to the
/// containing bucket for weekly/monthly aggregation and dropping any trailing
/// bucket cut by the exclusive right edge.
fn select_range_bars(bars: &[Candle], tf: Timeframe, start_ms: i64, end_ms: i64) -> Vec<Candle> {
    let query_start_ms = if matches!(tf, Timeframe::W1 | Timeframe::MN1) {
        rchart_core::align_ts(start_ms, tf)
    } else {
        start_ms
    };
    let mut candles: Vec<Candle> = bars
        .iter()
        .copied()
        .filter(|c| c.ts >= query_start_ms && c.ts < end_ms)
        .collect();
    candles.sort_by_key(|c| c.ts);
    candles.dedup_by_key(|c| c.ts);
    if matches!(tf, Timeframe::W1 | Timeframe::MN1) {
        candles = aggregate_calendar(&candles, tf);
    }
    candles.retain(|c| crate::evtradelabs::aggregated_bucket_is_complete(c, tf, end_ms));
    candles
}

fn trim_tail(mut v: Vec<Candle>, limit: usize) -> Vec<Candle> {
    if v.len() > limit {
        let skip = v.len() - limit;
        v.drain(0..skip);
    }
    v
}

/// Klines for a biquote symbol, oldest-first, at most `limit` candles.
pub fn fetch_klines(symbol: &str, tf: Timeframe, limit: usize) -> Result<Vec<Candle>, String> {
    let limit = limit.clamp(1, 5000);
    let sym = symbol.to_ascii_uppercase();
    let interval = interval_for(tf);
    // Daily history is capped at 500 bars by the provider.
    let want = match tf {
        Timeframe::W1 | Timeframe::MN1 => 500,
        _ => limit.min(1000),
    };
    let v = get_json(&format!("/api/{sym}/ohlc?interval={interval}&limit={want}"))?;
    let arr = v.get("bars").and_then(|b| b.as_array()).ok_or_else(|| {
        v.get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("unexpected OHLC response")
            .to_string()
    })?;
    let mut bars: Vec<Candle> = arr.iter().filter_map(parse_bar).collect();
    bars.sort_by_key(|c| c.ts);
    bars.dedup_by_key(|c| c.ts);
    let out = match tf {
        Timeframe::W1 | Timeframe::MN1 => aggregate_calendar(&bars, tf),
        _ => bars,
    };
    Ok(trim_tail(out, limit))
}

fn parse_latest_ticker(symbol: &str, v: &Value) -> Option<Ticker> {
    let last = num(v.get("mid"))
        .filter(|x| *x > 0.0)
        .or_else(|| {
            let bid = num(v.get("bid")).unwrap_or(0.0);
            let ask = num(v.get("ask")).unwrap_or(0.0);
            if bid > 0.0 && ask > 0.0 {
                Some((bid + ask) * 0.5)
            } else if bid > 0.0 {
                Some(bid)
            } else if ask > 0.0 {
                Some(ask)
            } else {
                None
            }
        })
        .or_else(|| num(v.get("last")).filter(|x| *x > 0.0))?;
    Some(Ticker {
        symbol: symbol.to_string(),
        last,
        change_pct: f64::NAN, // filled in from daily bars when available
        high: num(v.get("high")).unwrap_or(0.0),
        low: num(v.get("low")).unwrap_or(0.0),
        volume: num(v.get("volume")).unwrap_or(0.0),
        quote_volume: num(v.get("tickVolume")).unwrap_or(0.0),
    })
}

/// Convert a Unix-millisecond timestamp to an ISO-8601 UTC timestamp accepted by Biquote.
fn format_iso_ms(ts: i64) -> String {
    let days = ts.div_euclid(86_400_000);
    let day_ms = ts.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    let hour = day_ms / 3_600_000;
    let minute = (day_ms % 3_600_000) / 60_000;
    let second = (day_ms % 60_000) / 1_000;
    let millis = day_ms % 1_000;
    if millis == 0 {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
    } else {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
    }
}

/// Fetch a bounded UTC date range from Biquote's public OHLC endpoint.
///
/// Biquote documents `from` and `to`, but retains only a rolling window per
/// timeframe. This function therefore returns only candles the provider actually
/// supplies and reports an explicit error when the requested range has no data.
pub fn fetch_klines_range(
    symbol: &str,
    tf: Timeframe,
    start_ms: i64,
    end_ms: i64,
    max_candles: usize,
) -> Result<Vec<Candle>, String> {
    if start_ms < 0 || end_ms <= start_ms || max_candles == 0 {
        return Err(
            "Invalid historical range: end must be after start and limit must be positive".into(),
        );
    }

    // Weekly and monthly candles are aggregated from daily bars, as in fetch_klines.
    let interval = match tf {
        Timeframe::W1 | Timeframe::MN1 => "1d",
        _ => interval_for(tf),
    };
    let multiplier = match tf {
        Timeframe::W1 => 7,
        Timeframe::MN1 => 31,
        _ => 1,
    };
    let limit = max_candles.saturating_mul(multiplier).clamp(1, 1000);
    let sym = symbol.to_ascii_uppercase();
    // Start fetching daily bars from the beginning of the containing bucket for
    // aggregated timeframes so the first weekly/monthly candle is complete.
    // The right edge is exclusive, matching the other range providers.
    let query_start_ms = if matches!(tf, Timeframe::W1 | Timeframe::MN1) {
        rchart_core::align_ts(start_ms, tf)
    } else {
        start_ms
    };
    let from = format_iso_ms(query_start_ms);
    let to = format_iso_ms(end_ms);
    let path = format!("/api/{sym}/ohlc?interval={interval}&limit={limit}&from={from}&to={to}");
    let value = get_json(&path)?;
    let bars = value.get("bars").and_then(Value::as_array).ok_or_else(|| {
        value
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unexpected historical OHLC response")
            .to_string()
    })?;

    let parsed: Vec<Candle> = bars.iter().filter_map(parse_bar).collect();
    let candles = select_range_bars(&parsed, tf, start_ms, end_ms);
    if candles.is_empty() {
        return Err(format!(
            "Biquote returned no {interval} candles for {sym} between {from} and {to}. Its public OHLC history is a limited rolling window; older dates require another historical-data provider."
        ));
    }
    Ok(trim_tail(candles, max_candles))
}

/// Fetch the previous completed daily close. It remains stable between sessions.
fn previous_daily_close(symbol: &str) -> Option<f64> {
    let v = get_json(&format!("/api/{symbol}/ohlc?interval=1d&limit=3")).ok()?;
    let arr = v.get("bars")?.as_array()?;
    let mut bars: Vec<Candle> = arr.iter().filter_map(parse_bar).collect();
    bars.sort_by_key(|c| c.ts);
    bars.dedup_by_key(|c| c.ts);
    (bars.len() >= 2)
        .then(|| bars[bars.len() - 2].close)
        .filter(|p| *p > 0.0)
}

fn change_from_previous_close(last: f64, previous: f64, fallback: f64) -> f64 {
    if previous.is_finite() && previous > 0.0 && last.is_finite() && last > 0.0 {
        ((last - previous) / previous * 100.0).clamp(-99.0, 500.0)
    } else {
        fallback
    }
}

fn daily_change_pct(symbol: &str, last: f64, fallback: f64) -> f64 {
    previous_daily_close(symbol)
        .map(|p| change_from_previous_close(last, p, fallback))
        .unwrap_or(fallback)
}

fn latest_map(symbols: &[String]) -> Result<HashMap<String, Value>, String> {
    let mut out = HashMap::new();
    for chunk in symbols.chunks(40) {
        let q = chunk
            .iter()
            .map(|s| format!("symbols={}", s.to_ascii_uppercase()))
            .collect::<Vec<_>>()
            .join("&");
        let v = get_json(&format!("/api/latest?{q}"))?;
        let obj = v
            .as_object()
            .ok_or_else(|| "unexpected latest response".to_string())?;
        for (k, val) in obj {
            out.insert(k.to_ascii_uppercase(), val.clone());
        }
    }
    Ok(out)
}

/// Fetch quotes and daily-change statistics for a batch of biquote symbols.
pub fn fetch_tickers(symbols: &[String]) -> Result<Vec<Ticker>, String> {
    if symbols.is_empty() {
        return Ok(Vec::new());
    }
    let syms: Vec<String> = symbols.iter().map(|s| s.to_ascii_uppercase()).collect();
    let map = latest_map(&syms)?;
    let n = syms.len();
    let threads = n.clamp(1, 8);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (tick_tx, tick_rx) = std::sync::mpsc::channel::<(usize, Ticker)>();
    let next_ref = &next;
    let syms_ref = &syms;
    let map_ref = &map;
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let tick_tx = tick_tx.clone();
            scope.spawn(move || loop {
                let i = next_ref.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let sym = &syms_ref[i];
                let Some(val) = map_ref.get(sym) else {
                    continue;
                };
                let Some(mut t) = parse_latest_ticker(sym, val) else {
                    continue;
                };
                let pct = daily_change_pct(sym, t.last, 0.0);
                t.change_pct = if pct.is_finite() { pct } else { 0.0 };
                let _ = tick_tx.send((i, t));
            });
        }
        drop(tick_tx);
    });
    let mut tickers: Vec<Option<Ticker>> = vec![None; n];
    for (i, t) in tick_rx {
        tickers[i] = Some(t);
    }
    Ok(tickers.into_iter().flatten().collect())
}

fn sleep_interruptible(stop: &AtomicBool, total: Duration) {
    let step = Duration::from_millis(100);
    let mut left = total;
    while !stop.load(Ordering::SeqCst) && !left.is_zero() {
        let s = left.min(step);
        std::thread::sleep(s);
        left = left.saturating_sub(s);
    }
}

/// Spawn a background polling task for biquote symbols.
/// `active`: optional `(symbol, timeframe)` whose current candle is refreshed by `Kline` events.
/// `watch`: symbols whose quotes are pushed as `Ticker` events.
/// Market state is read from the quote payload: closed markets are polled lazily, open
/// markets every few seconds.
pub fn spawn_stream(
    active: Option<(String, Timeframe)>,
    watch: Vec<String>,
    tx: Sender<crate::StreamEvent>,
) -> crate::binance::StreamHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let join = std::thread::Builder::new()
        .name("rchart-biquote-poll".to_string())
        .spawn(move || {
            let mut syms: Vec<String> = Vec::new();
            if let Some((s, _)) = &active {
                syms.push(s.to_ascii_uppercase());
            }
            for w in &watch {
                let w = w.to_ascii_uppercase();
                if !syms.contains(&w) {
                    syms.push(w);
                }
            }
            if syms.is_empty() {
                return;
            }
            let mut connected = false;
            // Reuse completed daily closes for 15 minutes instead of requesting OHLC on every quote poll.
            let mut daily_close_cache: HashMap<String, (f64, Instant)> = HashMap::new();
            while !stop_thread.load(Ordering::SeqCst) {
                let mut open_market = false;
                match latest_map(&syms) {
                    Ok(map) => {
                        if !connected {
                            connected = true;
                            let _ = tx.send(crate::StreamEvent::Connected);
                        }
                        let mut tickers: Vec<Ticker> = Vec::new();
                        for sym in &syms {
                            let Some(val) = map.get(sym) else { continue };
                            let state = val
                                .get("marketState")
                                .and_then(|x| x.as_str())
                                .unwrap_or("");
                            if state == "open" {
                                open_market = true;
                            }
                            if let Some(mut t) = parse_latest_ticker(sym, val) {
                                // Keep the last known change (from the REST fetch) when the
                                // market is closed; recompute cheaply while it is open.
                                t.change_pct = f64::NAN;
                                tickers.push(t);
                            }
                        }
                        // Refresh missing/expired previous closes in parallel; normal 5-second
                        // quote polls calculate percentage change locally with no OHLC requests.
                        let refresh: Vec<String> = tickers
                            .iter()
                            .map(|t| t.symbol.clone())
                            .filter(|sym| {
                                daily_close_cache
                                    .get(sym)
                                    .map(|(_, at)| at.elapsed() >= Duration::from_secs(15 * 60))
                                    .unwrap_or(true)
                            })
                            .collect();
                        if !refresh.is_empty() {
                            let next = std::sync::atomic::AtomicUsize::new(0);
                            let slots: Vec<std::sync::Mutex<Option<(String, f64)>>> = (0..refresh
                                .len())
                                .map(|_| std::sync::Mutex::new(None))
                                .collect();
                            std::thread::scope(|scope| {
                                for _ in 0..refresh.len().clamp(1, 6) {
                                    scope.spawn(|| loop {
                                        let i = next.fetch_add(1, Ordering::Relaxed);
                                        if i >= refresh.len() {
                                            break;
                                        }
                                        if let Some(close) = previous_daily_close(&refresh[i]) {
                                            *slots[i].lock().unwrap() =
                                                Some((refresh[i].clone(), close));
                                        }
                                    });
                                }
                            });
                            for slot in slots {
                                if let Some((symbol, close)) = slot.into_inner().unwrap() {
                                    daily_close_cache.insert(symbol, (close, Instant::now()));
                                }
                            }
                        }
                        for mut t in tickers {
                            t.change_pct = daily_close_cache
                                .get(&t.symbol)
                                .map(|(close, _)| change_from_previous_close(t.last, *close, 0.0))
                                .unwrap_or(0.0);
                            let _ = tx.send(crate::StreamEvent::Ticker(t));
                        }
                        if let Some((sym, tf)) = &active {
                            if open_market {
                                // refresh current candle (limit 2 returns the forming bar last)
                                if let Ok(bars) = fetch_klines(sym, *tf, 2) {
                                    if let Some(c) = bars.last().copied() {
                                        let _ = tx.send(crate::StreamEvent::Kline {
                                            symbol: sym.clone(),
                                            candle: c,
                                            closed: false,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        if connected {
                            connected = false;
                            let _ = tx.send(crate::StreamEvent::Disconnected(e));
                        }
                    }
                }
                let wait = if open_market { 5 } else { 20 };
                sleep_interruptible(&stop_thread, Duration::from_secs(wait));
            }
        })
        .ok();
    crate::binance::StreamHandle::from_parts(stop, join)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iso_timestamps() {
        assert_eq!(parse_iso_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso_ms("2026-12-24T21:00:00Z"),
            Some(1_798_146_000_000)
        );
        assert_eq!(
            parse_iso_ms("2026-12-24T21:00:00.250Z"),
            Some(1_798_146_000_250)
        );
        assert_eq!(
            parse_iso_ms("2026-12-24T23:00:00+02:00"),
            Some(1_798_146_000_000)
        );
        assert_eq!(parse_iso_ms("garbage"), None);
        assert_eq!(parse_iso_ms("2026-02-30T12:00:00Z"), None);
        assert_eq!(parse_iso_ms("2026-13-01T12:00:00Z"), None);
        assert_eq!(parse_iso_ms("2026-12-24T24:00:00Z"), None);
        assert_eq!(parse_iso_ms("2026-12-24T21:00:00"), None);
        assert_eq!(parse_iso_ms("2026-12-24T21:00:00+15:00"), None);
        assert_eq!(
            parse_iso_ms("2026-12-24T21:00:00.1Z"),
            Some(1_798_146_000_100)
        );
    }

    #[test]
    fn parses_bar_payload_and_falls_back_to_tick_volume() {
        let v: Value = serde_json::from_str(
            r#"{"openTime":"2026-12-24T21:00:00Z","open":1.07,"high":1.08,"low":1.06,"close":1.075,"volume":0,"tickVolume":1066,"isOpen":true}"#,
        )
        .unwrap();
        let c = parse_bar(&v).unwrap();
        assert_eq!(c.ts, 1_798_146_000_000);
        assert_eq!(c.volume, 1066.0);
        assert!((c.close - 1.075).abs() < 1e-12);
        let invalid: Value = serde_json::from_str(r#"{"openTime":"2026-12-24T21:00:00Z","open":1.07,"high":1.05,"low":1.06,"close":1.075,"volume":0}"#).unwrap();
        assert!(parse_bar(&invalid).is_none());
        let negative_volume: Value = serde_json::from_str(r#"{"openTime":"2026-12-24T21:00:00Z","open":1.07,"high":1.08,"low":1.06,"close":1.075,"volume":-1}"#).unwrap();
        assert!(parse_bar(&negative_volume).is_none());
    }

    #[test]
    fn aggregates_weeks_and_months() {
        let day = 86_400_000;
        // Mon 2026-12-21 .. Fri 2026-12-25, then Mon 2026-12-28
        let base = parse_iso_ms("2026-12-21T00:00:00Z").unwrap();
        let mk = |d: i64, o: f64, h: f64, l: f64, c: f64| Candle {
            ts: base + d * day,
            open: o,
            high: h,
            low: l,
            close: c,
            volume: 1.0,
        };
        let daily = vec![
            mk(0, 10.0, 11.0, 9.0, 10.5),
            mk(1, 10.5, 12.0, 10.0, 11.5),
            mk(4, 11.5, 13.0, 11.0, 12.0),
            mk(7, 12.0, 12.5, 11.5, 12.2),
        ];
        let w = aggregate_calendar(&daily, Timeframe::W1);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].ts, base);
        assert_eq!(w[0].open, 10.0);
        assert_eq!(w[0].high, 13.0);
        assert_eq!(w[0].low, 9.0);
        assert_eq!(w[0].close, 12.0);
        let m = aggregate_calendar(&daily, Timeframe::MN1);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].close, 12.2);
    }

    #[test]
    fn range_selection_uses_exclusive_end_and_aligned_calendar_buckets() {
        let day = 86_400_000i64;
        let monday = parse_iso_ms("2026-12-21T00:00:00Z").unwrap();
        let mk = |d: i64, close: f64| Candle {
            ts: monday + d * day,
            open: close,
            high: close,
            low: close,
            close,
            volume: 1.0,
        };
        // Mon 21 .. Fri 25, Mon 28, Tue 29, Wed 30 (at the exclusive end).
        let daily = vec![
            mk(0, 10.0),
            mk(1, 11.0),
            mk(4, 12.0),
            mk(7, 13.0),
            mk(8, 14.0),
            mk(9, 15.0),
        ];
        // Starting mid-week still builds the complete containing week.
        let weekly = select_range_bars(&daily, Timeframe::W1, monday + 2 * day, monday + 14 * day);
        assert_eq!(weekly.len(), 2);
        assert_eq!(weekly[0].ts, monday);
        assert_eq!(weekly[0].open, 10.0);
        assert_eq!(weekly[0].close, 12.0);
        assert_eq!(weekly[1].ts, monday + 7 * day);
        assert_eq!(weekly[1].close, 15.0);
        // A right edge in the middle of a week drops that partial bucket.
        let partial_week =
            select_range_bars(&daily, Timeframe::W1, monday + 2 * day, monday + 9 * day);
        assert_eq!(partial_week.len(), 1);
        assert_eq!(partial_week[0].ts, monday);
        // Mid-month start aligns to the first of the month for MN1.
        let jan1 = parse_iso_ms("2026-01-01T00:00:00Z").unwrap();
        let feb1 = parse_iso_ms("2026-02-01T00:00:00Z").unwrap();
        let mar1 = parse_iso_ms("2026-03-01T00:00:00Z").unwrap();
        let apr1 = parse_iso_ms("2026-04-01T00:00:00Z").unwrap();
        let monthly_bars = vec![
            Candle {
                ts: jan1,
                ..mk(0, 1.0)
            },
            Candle {
                ts: feb1,
                ..mk(0, 2.0)
            },
            Candle {
                ts: mar1,
                ..mk(0, 3.0)
            },
            Candle {
                ts: apr1,
                ..mk(0, 4.0)
            },
        ];
        let monthly = select_range_bars(&monthly_bars, Timeframe::MN1, feb1 + 10 * day, apr1);
        assert_eq!(
            monthly.iter().map(|c| c.ts).collect::<Vec<_>>(),
            vec![feb1, mar1]
        );
        // Intraday end is exclusive.
        let intraday = vec![mk(0, 1.0), mk(1, 2.0), mk(2, 3.0)];
        let h4 = select_range_bars(&intraday, Timeframe::H4, monday, monday + day);
        assert_eq!(h4.len(), 1);
        assert_eq!(h4[0].ts, monday);
    }

    #[test]
    #[ignore]
    fn live_fetch_smoke() {
        let c = fetch_klines("EURUSD", Timeframe::D1, 5).unwrap();
        assert!(!c.is_empty());
        let w = fetch_klines("EURUSD", Timeframe::W1, 5).unwrap();
        assert!(!w.is_empty());
        let t = fetch_tickers(&["EURUSD".to_string(), "AAPL".to_string()]).unwrap();
        assert_eq!(t.len(), 2, "{t:?}");
        for x in &t {
            assert!(x.last > 0.0 && x.change_pct.is_finite(), "{x:?}");
        }
    }

    #[test]
    fn formats_unix_milliseconds_as_utc_iso() {
        assert_eq!(format_iso_ms(0), "1970-01-01T00:00:00Z");
        assert_eq!(
            format_iso_ms(parse_iso_ms("2026-12-24T21:00:00.250Z").unwrap()),
            "2026-12-24T21:00:00.250Z"
        );
        assert_eq!(
            format_iso_ms(parse_iso_ms("2024-02-29T23:59:59Z").unwrap()),
            "2024-02-29T23:59:59Z"
        );
    }

    #[test]
    fn interval_mapping_is_stable() {
        assert_eq!(interval_for(Timeframe::M15), "15m");
        assert_eq!(interval_for(Timeframe::H4), "4h");
        assert_eq!(interval_for(Timeframe::D1), "1d");
        assert_eq!(interval_for(Timeframe::W1), "1d");
    }
}
