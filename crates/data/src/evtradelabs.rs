//! Public, no-login historical OHLC archives from EV Trading Labs.
//!
//! Closed-year archives contain UTC Unix-second timestamps and both BID and ASK
//! OHLC. The app uses midpoint candles for charting/replay. The current calendar
//! year is intentionally not requested: the provider marks it as account-only.

use flate2::read::GzDecoder;
use rchart_core::{Candle, Timeframe};
use serde_json::Value;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const BASE_URL: &str = "https://evtradelabs.com/api/simulator/data";
const MIN_YEAR: i32 = 2003;

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .user_agent("Mozilla/5.0 RustChart/1.0 (public historical data)")
        .build()
}

fn current_utc_year() -> i32 {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0);
    rchart_core::ts_to_ymd(now_ms).0
}

/// Latest full calendar year the public archive can serve without an account.
pub fn latest_closed_year() -> i32 {
    current_utc_year() - 1
}

/// UTC timestamp at which the current (account-only) year begins.
pub fn archive_end_exclusive_ms() -> i64 {
    rchart_core::ymd_to_ts(current_utc_year(), 1, 1)
}

/// Whether the public closed-year archive lists this chart symbol or alias.
pub fn supports_symbol(symbol: &str) -> bool {
    archive_symbol(symbol).is_some()
}

fn archive_symbol(symbol: &str) -> Option<&'static str> {
    match symbol.to_ascii_uppercase().as_str() {
        "XAUUSD" | "XAGUSD" | "EURUSD" | "GBPUSD" | "USDJPY" | "EURGBP" | "GBPJPY" | "AUDUSD"
        | "USDCHF" | "DJ" | "NQ" | "SP500" | "BRENT" | "WTI" | "DAX" | "FTSE" | "NIKKEI"
        | "BTCUSD" | "ETHUSD" => Some(match symbol.to_ascii_uppercase().as_str() {
            "XAUUSD" => "XAUUSD",
            "XAGUSD" => "XAGUSD",
            "EURUSD" => "EURUSD",
            "GBPUSD" => "GBPUSD",
            "USDJPY" => "USDJPY",
            "EURGBP" => "EURGBP",
            "GBPJPY" => "GBPJPY",
            "AUDUSD" => "AUDUSD",
            "USDCHF" => "USDCHF",
            "DJ" => "DJ",
            "NQ" => "NQ",
            "SP500" => "SP500",
            "BRENT" => "BRENT",
            "WTI" => "WTI",
            "DAX" => "DAX",
            "FTSE" => "FTSE",
            "NIKKEI" => "NIKKEI",
            "BTCUSD" => "BTCUSD",
            "ETHUSD" => "ETHUSD",
            _ => unreachable!(),
        }),
        // Common chart aliases used by this app.
        "US30" => Some("DJ"),
        "USTEC" => Some("NQ"),
        "US500" => Some("SP500"),
        "DE30" => Some("DAX"),
        "UK100" => Some("FTSE"),
        _ => None,
    }
}

/// Return the archive timeframe and whether the downloaded bars need aggregation.
fn source_timeframe(tf: Timeframe) -> (&'static str, bool) {
    match tf {
        Timeframe::M1 => ("M1", false),
        Timeframe::M5 => ("M5", false),
        Timeframe::M15 => ("M15", false),
        Timeframe::M30 => ("M15", true),
        Timeframe::H1 => ("H1", false),
        Timeframe::H4 => ("H4", false),
        Timeframe::D1 => ("D1", false),
        Timeframe::W1 | Timeframe::MN1 => ("D1", true),
    }
}

fn cache_path(symbol: &str, timeframe: &str, year: i32) -> PathBuf {
    crate::cache_dir()
        .join("evtradelabs")
        .join(symbol)
        .join(timeframe)
        .join(format!("{year}.json.gz"))
}

fn download_year(symbol: &str, timeframe: &str, year: i32) -> Result<Vec<u8>, String> {
    let url = format!("{BASE_URL}/{symbol}/{timeframe}/{year}.json.gz");
    let client = agent();
    let mut last_error = String::new();

    for attempt in 0..3 {
        match client.get(&url).call() {
            Ok(response) => {
                let mut bytes = Vec::new();
                response
                    .into_reader()
                    .read_to_end(&mut bytes)
                    .map_err(|e| {
                        format!("EV archive read failed for {symbol} {timeframe} {year}: {e}")
                    })?;
                if bytes.is_empty() {
                    return Err(format!(
                        "EV archive returned an empty file for {symbol} {timeframe} {year}"
                    ));
                }
                return Ok(bytes);
            }
            Err(ureq::Error::Status(404, _)) => {
                return Err(format!(
                    "EV archive has no {symbol} {timeframe} data for {year}"
                ));
            }
            Err(error) => {
                last_error = format!("{error}");
                if attempt < 2 {
                    std::thread::sleep(Duration::from_secs(1 << attempt));
                }
            }
        }
    }

    Err(format!(
        "EV archive request failed for {symbol} {timeframe} {year}: {last_error}"
    ))
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|n| n.is_finite())
}

fn timestamp_seconds(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    value
        .as_i64()
        .or_else(|| value.as_u64().and_then(|n| i64::try_from(n).ok()))
        .or_else(|| value.as_str().and_then(|s| s.parse::<i64>().ok()))
}

fn valid_ohlc(open: f64, high: f64, low: f64, close: f64) -> bool {
    [open, high, low, close]
        .iter()
        .all(|p| p.is_finite() && *p > 0.0)
        && high >= open.max(close)
        && low <= open.min(close)
        && high >= low
}

/// Parse the documented archive JSON array. Prices are midpoint averages of the
/// supplied BID and ASK OHLC; volume remains the source tick-volume value.
fn parse_archive_value(value: &Value) -> Result<Vec<Candle>, String> {
    let rows = value
        .as_array()
        .or_else(|| value.get("data").and_then(Value::as_array))
        .ok_or_else(|| "EV archive JSON does not contain a candle array".to_string())?;

    let mut candles = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(seconds) = timestamp_seconds(row.get("ts")) else {
            continue;
        };
        let Some(ts) = seconds.checked_mul(1000) else {
            continue;
        };
        let (Some(bid_o), Some(bid_h), Some(bid_l), Some(bid_c)) = (
            number(row.get("o")),
            number(row.get("h")),
            number(row.get("l")),
            number(row.get("c")),
        ) else {
            continue;
        };
        let (Some(ask_o), Some(ask_h), Some(ask_l), Some(ask_c)) = (
            number(row.get("ao")),
            number(row.get("ah")),
            number(row.get("al")),
            number(row.get("ac")),
        ) else {
            continue;
        };

        let open = (bid_o + ask_o) * 0.5;
        let high = (bid_h + ask_h) * 0.5;
        let low = (bid_l + ask_l) * 0.5;
        let close = (bid_c + ask_c) * 0.5;
        if !valid_ohlc(open, high, low, close) {
            continue;
        }
        let Some(volume) = number(row.get("v")) else {
            continue;
        };
        if volume < 0.0 {
            continue;
        }
        candles.push(Candle {
            ts,
            open,
            high,
            low,
            close,
            volume,
        });
    }

    if rows.is_empty() || candles.len() * 10 < rows.len() * 9 {
        return Err(format!(
            "EV archive candle validation failed: decoded {} of {} rows",
            candles.len(),
            rows.len()
        ));
    }
    candles.sort_by_key(|c| c.ts);
    candles.dedup_by_key(|c| c.ts);
    if candles.is_empty() {
        return Err("EV archive contains no valid candles".into());
    }
    Ok(candles)
}

fn decode_gzip(bytes: &[u8]) -> Result<Vec<Candle>, String> {
    let mut decoder = GzDecoder::new(Cursor::new(bytes));
    let mut decoded = Vec::new();
    decoder
        .read_to_end(&mut decoded)
        .map_err(|e| format!("EV archive gzip decode failed: {e}"))?;
    let value: Value = serde_json::from_slice(&decoded)
        .map_err(|e| format!("EV archive JSON decode failed: {e}"))?;
    parse_archive_value(&value)
}

fn validate_year(candles: &[Candle], year: i32) -> Result<(), String> {
    let start = rchart_core::ymd_to_ts(year, 1, 1);
    let end = rchart_core::ymd_to_ts(year + 1, 1, 1);
    if candles.is_empty() || candles.iter().any(|c| c.ts < start || c.ts >= end) {
        return Err(format!(
            "EV archive returned candles outside calendar year {year}"
        ));
    }
    Ok(())
}

fn load_year(symbol: &str, timeframe: &str, year: i32) -> Result<Vec<Candle>, String> {
    let path = cache_path(symbol, timeframe, year);
    if let Ok(bytes) = std::fs::read(&path) {
        if let Ok(candles) = decode_gzip(&bytes) {
            if validate_year(&candles, year).is_ok() {
                return Ok(candles);
            }
        }
        let _ = std::fs::remove_file(&path);
    }

    let bytes = download_year(symbol, timeframe, year)?;
    let candles = decode_gzip(&bytes)?;
    validate_year(&candles, year)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("EV archive cache directory failed: {e}"))?;
    }
    let tmp = path.with_extension("json.gz.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| format!("EV archive cache write failed: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("EV archive cache commit failed: {e}"))?;
    Ok(candles)
}

/// Start of the target candle containing the requested range start.
fn aggregation_start_ms(tf: Timeframe, start_ms: i64, needs_aggregation: bool) -> i64 {
    if needs_aggregation {
        rchart_core::align_ts(start_ms, tf)
    } else {
        start_ms
    }
}

/// Whether an aggregated target candle is complete at the requested right edge.
///
/// Range endpoints from the UI are inclusive milliseconds (`23:59:59.999`), so
/// a bucket ending at the next UTC midnight counts as complete with a 1 ms
/// tolerance. ForexSB/Biquote aggregate intraday and daily candles too, so this
/// applies to every timeframe they build from a lower source timeframe.
pub(crate) fn aggregated_bucket_is_complete(candle: &Candle, tf: Timeframe, end_ms: i64) -> bool {
    let inclusive_end = end_ms.saturating_add(1);
    match tf {
        Timeframe::W1 => candle.ts.saturating_add(7 * 86_400_000) <= inclusive_end,
        Timeframe::MN1 => {
            let (year, month, _) = rchart_core::ts_to_ymd(candle.ts);
            let (next_year, next_month) = if month == 12 {
                (year + 1, 1)
            } else {
                (year, month + 1)
            };
            rchart_core::ymd_to_ts(next_year, next_month, 1) <= inclusive_end
        }
        _ => candle.ts.saturating_add(tf.as_secs().saturating_mul(1000)) <= inclusive_end,
    }
}

/// Fetch public historical candles for a UTC range.
///
/// Only complete calendar years are requested: the provider requires an account
/// for the current year. When the requested range crosses into the current year,
/// this returns the available closed-year portion and never fabricates the gap.
pub fn fetch_klines_range(
    symbol: &str,
    tf: Timeframe,
    start_ms: i64,
    end_ms: i64,
    max_candles: usize,
) -> Result<Vec<Candle>, String> {
    if start_ms < 0 || end_ms <= start_ms || max_candles == 0 {
        return Err("Invalid EV archive range".into());
    }
    let symbol =
        archive_symbol(symbol).ok_or_else(|| format!("EV archive does not list {symbol}"))?;
    if tf == Timeframe::M1 {
        return Err(
            "EV Trading Labs marks M1 archives as account-only; using the public ForexSB M1 feed instead".into()
        );
    }
    let current_year = current_utc_year();
    let cutoff_ms = rchart_core::ymd_to_ts(current_year, 1, 1);
    if start_ms >= cutoff_ms {
        return Err(format!(
            "EV archive requires account access for the current year {current_year}; trying the public rolling feed instead"
        ));
    }
    if rchart_core::ts_to_ymd(start_ms).0 < MIN_YEAR {
        return Err(format!(
            "EV archive coverage starts no earlier than {MIN_YEAR}"
        ));
    }

    let effective_end = end_ms.min(cutoff_ms);
    if effective_end <= start_ms {
        return Err("The requested range is outside the public closed-year archive".into());
    }
    let (source_tf, needs_aggregation) = source_timeframe(tf);

    // Fetch from the beginning of the first target bucket, not the user's
    // exact timestamp. Otherwise a range beginning mid-week/month would build
    // a misleading partial W1/MN1 candle from only the days after start_ms.
    let aggregation_start = aggregation_start_ms(tf, start_ms, needs_aggregation);
    let first_year = rchart_core::ts_to_ymd(aggregation_start).0;
    let last_year = rchart_core::ts_to_ymd(effective_end - 1).0;
    let mut candles = Vec::new();

    for year in first_year..=last_year {
        let year_bars = load_year(symbol, source_tf, year)?;
        candles.extend(
            year_bars
                .into_iter()
                .filter(|c| c.ts >= aggregation_start && c.ts < effective_end),
        );
    }

    candles.sort_by_key(|c| c.ts);
    candles.dedup_by_key(|c| c.ts);
    if needs_aggregation {
        candles = rchart_core::candles::aggregate(&candles, tf);
        // Keep only complete target buckets at the right edge. A selected
        // range may begin mid-week/month, but its first candle is still built
        // from the complete source bucket above.
        candles.retain(|c| aggregated_bucket_is_complete(c, tf, effective_end));
    }
    if candles.is_empty() {
        return Err(format!(
            "EV archive returned no {tf:?} candles for {symbol} in the selected UTC range"
        ));
    }
    if candles.len() > max_candles {
        return Err(format!(
            "The selected range contains {} candles, above the backtest limit of {max_candles}. Choose a shorter date range or a higher timeframe.",
            candles.len()
        ));
    }
    Ok(candles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_start_expands_to_full_week_and_month_buckets() {
        let wednesday = rchart_core::ymd_to_ts(2024, 1, 3) + 12 * 3_600_000;
        assert_eq!(
            aggregation_start_ms(Timeframe::W1, wednesday, true),
            rchart_core::ymd_to_ts(2024, 1, 1)
        );

        let mid_month = rchart_core::ymd_to_ts(2024, 2, 15);
        assert_eq!(
            aggregation_start_ms(Timeframe::MN1, mid_month, true),
            rchart_core::ymd_to_ts(2024, 2, 1)
        );
        assert_eq!(
            aggregation_start_ms(Timeframe::H1, mid_month, false),
            mid_month
        );
    }

    #[test]
    fn excludes_incomplete_week_and_month_at_range_end() {
        let week = Candle {
            ts: rchart_core::ymd_to_ts(2024, 1, 1),
            open: 1.0,
            high: 1.0,
            low: 1.0,
            close: 1.0,
            volume: 1.0,
        };
        let month = Candle {
            ts: rchart_core::ymd_to_ts(2024, 2, 1),
            ..week
        };
        assert!(!aggregated_bucket_is_complete(
            &week,
            Timeframe::W1,
            rchart_core::ymd_to_ts(2024, 1, 5)
        ));
        assert!(aggregated_bucket_is_complete(
            &week,
            Timeframe::W1,
            rchart_core::ymd_to_ts(2024, 1, 8)
        ));
        // Inclusive UI range end one millisecond before the next midnight.
        assert!(aggregated_bucket_is_complete(
            &week,
            Timeframe::W1,
            rchart_core::ymd_to_ts(2024, 1, 8) - 1
        ));
        let h1 = Candle {
            ts: rchart_core::ymd_to_ts(2024, 1, 1) + 3_600_000,
            ..week
        };
        assert!(!aggregated_bucket_is_complete(
            &h1,
            Timeframe::H1,
            rchart_core::ymd_to_ts(2024, 1, 1) + 5_400_000
        ));
        assert!(aggregated_bucket_is_complete(
            &h1,
            Timeframe::H1,
            rchart_core::ymd_to_ts(2024, 1, 1) + 7_200_000
        ));
        assert!(!aggregated_bucket_is_complete(
            &month,
            Timeframe::MN1,
            rchart_core::ymd_to_ts(2024, 2, 29)
        ));
        assert!(aggregated_bucket_is_complete(
            &month,
            Timeframe::MN1,
            rchart_core::ymd_to_ts(2024, 3, 1)
        ));
    }

    #[test]
    fn parses_bid_ask_archive_as_midpoint_utc_candles() {
        let value = serde_json::json!([{
            "ts": 1_704_067_200_i64,
            "o": 1.1000, "h": 1.1010, "l": 1.0990, "c": 1.1005,
            "ao": 1.1002, "ah": 1.1012, "al": 1.0992, "ac": 1.1007,
            "v": 123.0
        }]);
        let bars = parse_archive_value(&value).unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].ts, 1_704_067_200_000);
        assert!((bars[0].open - 1.1001).abs() < 1e-10);
        assert!((bars[0].high - 1.1011).abs() < 1e-10);
        assert!((bars[0].low - 1.0991).abs() < 1e-10);
        assert!((bars[0].close - 1.1006).abs() < 1e-10);
        assert_eq!(bars[0].volume, 123.0);
    }

    #[test]
    fn rejects_archive_rows_outside_the_requested_calendar_year() {
        let bars = vec![Candle {
            ts: rchart_core::ymd_to_ts(2024, 12, 31),
            open: 1.0,
            high: 1.0,
            low: 1.0,
            close: 1.0,
            volume: 1.0,
        }];
        assert!(validate_year(&bars, 2024).is_ok());
        assert!(validate_year(&bars, 2025).is_err());
    }

    #[test]
    fn supports_only_known_archive_symbols_and_aliases() {
        assert_eq!(archive_symbol("XAUUSD"), Some("XAUUSD"));
        assert_eq!(archive_symbol("US500"), Some("SP500"));
        assert_eq!(archive_symbol("USTEC"), Some("NQ"));
        assert_eq!(archive_symbol("UNKNOWN"), None);
        assert!(supports_symbol("XAUUSD"));
        assert!(supports_symbol("US500"));
        assert!(!supports_symbol("AAPL"));
    }

    #[test]
    fn maps_unsupported_chart_periods_to_base_archive_periods() {
        assert_eq!(source_timeframe(Timeframe::M30), ("M15", true));
        assert_eq!(source_timeframe(Timeframe::W1), ("D1", true));
        assert_eq!(source_timeframe(Timeframe::MN1), ("D1", true));
        assert_eq!(source_timeframe(Timeframe::H1), ("H1", false));
    }
}
