//! Public Dukascopy-backed historical bars exposed by ForexSB.
//!
//! The metadata and LightBar gzip files are public and require no account or API
//! key. Native files provide M1/M5/M15/M30; higher periods are aggregated from
//! M30. Timestamps are minutes since 2000-01-01 UTC. OHLC is shifted by half the
//! recorded spread to approximate midpoint prices for this app's single-price
//! Candle model.

use flate2::read::GzDecoder;
use rchart_core::{Candle, Timeframe};
use serde_json::Value;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::time::Duration;

const DATA_URL: &str = "https://data.forexsb.com/datafeed/data/dukascopy";
const META_URL: &str = "https://data.forexsb.com/datafeed/info/premium.json.gz";
const EPOCH_2000_MS: i64 = 946_684_800_000;
const MINUTE_MS: i64 = 60_000;

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .user_agent("Mozilla/5.0 RustChart/1.0 (public historical data)")
        .build()
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let client = agent();
    let mut last_error = String::new();
    for attempt in 0..3 {
        match client.get(url).call() {
            Ok(response) => {
                let mut bytes = Vec::new();
                response
                    .into_reader()
                    .read_to_end(&mut bytes)
                    .map_err(|e| format!("ForexSB download read failed: {e}"))?;
                if bytes.is_empty() {
                    return Err(format!("ForexSB returned an empty file: {url}"));
                }
                return Ok(bytes);
            }
            Err(ureq::Error::Status(404, _)) => {
                return Err(format!("ForexSB has no archive at {url}"));
            }
            Err(error) => {
                last_error = error.to_string();
                if attempt < 2 {
                    std::thread::sleep(Duration::from_secs(1 << attempt));
                }
            }
        }
    }
    Err(format!("ForexSB request failed for {url}: {last_error}"))
}

fn is_fresh(path: &PathBuf, ttl: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|modified| modified.elapsed().unwrap_or(Duration::MAX) < ttl)
        .unwrap_or(false)
}

fn decode_payload(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.is_empty() {
        return Err("ForexSB returned an empty payload".into());
    }
    // Depending on how the HTTP layer handles `Content-Encoding: gzip`, the
    // response body may arrive still gzip-framed or already decompressed.
    // Accept both so a valid .lb.gz / JSON payload is never decoded twice.
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return Ok(bytes.to_vec());
    }
    let mut decoder = GzDecoder::new(Cursor::new(bytes));
    let mut decoded = Vec::new();
    decoder
        .read_to_end(&mut decoded)
        .map_err(|e| format!("ForexSB gzip decode failed: {e}"))?;
    Ok(decoded)
}

fn write_cache(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("ForexSB cache directory failed: {e}"))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("ForexSB cache write failed: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("ForexSB cache commit failed: {e}"))?;
    Ok(())
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|n| n.is_finite())
}

#[derive(Clone, Copy, Debug)]
struct SymbolMeta {
    price_scale: f64,
    volume_scale: f64,
}

fn parse_symbol_meta(bytes: &[u8], symbol: &str) -> Result<SymbolMeta, String> {
    let json = decode_payload(bytes)?;
    let value: Value = serde_json::from_slice(&json)
        .map_err(|e| format!("ForexSB metadata JSON decode failed: {e}"))?;
    let item = value
        .get(symbol)
        .ok_or_else(|| format!("ForexSB metadata does not list {symbol}"))?;
    let price_scale = number(item.get("priceScale"))
        .filter(|v| *v > 0.0)
        .ok_or_else(|| format!("ForexSB has invalid priceScale for {symbol}"))?;
    let volume_scale = number(item.get("volumeScale"))
        .filter(|v| *v > 0.0)
        .unwrap_or(1.0);
    Ok(SymbolMeta {
        price_scale,
        volume_scale,
    })
}

fn load_symbol_meta(symbol: &str) -> Result<SymbolMeta, String> {
    let path = crate::cache_dir().join("forexsb").join("premium.json.gz");
    let ttl = Duration::from_secs(7 * 24 * 60 * 60);
    if is_fresh(&path, ttl) {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(meta) = parse_symbol_meta(&bytes, symbol) {
                return Ok(meta);
            }
        }
        let _ = std::fs::remove_file(&path);
    }
    let bytes = download(META_URL)?;
    let meta = parse_symbol_meta(&bytes, symbol)?;
    write_cache(&path, &bytes)?;
    Ok(meta)
}

fn period_for(tf: Timeframe) -> (u8, bool) {
    match tf {
        Timeframe::M1 => (1, false),
        Timeframe::M5 => (5, false),
        Timeframe::M15 => (15, false),
        Timeframe::M30 => (30, false),
        Timeframe::H1 | Timeframe::H4 | Timeframe::D1 | Timeframe::W1 | Timeframe::MN1 => {
            (30, true)
        }
    }
}

fn data_path(symbol: &str, period: u8) -> PathBuf {
    crate::cache_dir()
        .join("forexsb")
        .join(format!("{symbol}{period}.lb.gz"))
}

/// Decode and validate a cached or freshly downloaded bar payload.
fn decode_bars(bytes: &[u8], meta: SymbolMeta) -> Result<Vec<Candle>, String> {
    let raw = decode_payload(bytes)?;
    parse_records(&raw, meta)
}

fn load_bars(symbol: &str, period: u8, meta: SymbolMeta) -> Result<Vec<Candle>, String> {
    let url = format!("{DATA_URL}/{symbol}{period}.lb.gz");
    let path = data_path(symbol, period);
    let ttl = Duration::from_secs(12 * 60 * 60);
    if is_fresh(&path, ttl) {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(candles) = decode_bars(&bytes, meta) {
                return Ok(candles);
            }
        }
        let _ = std::fs::remove_file(&path);
    }
    let bytes = download(&url)?;
    let candles = decode_bars(&bytes, meta)?;
    write_cache(&path, &bytes)?;
    Ok(candles)
}

fn read_i32(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("four-byte field"),
    )
}

fn valid_ohlc(open: f64, high: f64, low: f64, close: f64) -> bool {
    [open, high, low, close]
        .iter()
        .all(|p| p.is_finite() && *p > 0.0)
        && high >= open.max(close)
        && low <= open.min(close)
        && high >= low
}

fn parse_with_record_size(
    bytes: &[u8],
    record_size: usize,
    meta: SymbolMeta,
) -> Option<Vec<Candle>> {
    if bytes.is_empty() || bytes.len() % record_size != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / record_size);
    let mut previous_ts = None;
    for record in bytes.chunks_exact(record_size) {
        let minute = read_i32(record, 0);
        if minute < 0 {
            return None;
        }
        let ts = EPOCH_2000_MS.checked_add(i64::from(minute).checked_mul(MINUTE_MS)?)?;
        if previous_ts.is_some_and(|prev| ts <= prev) {
            return None;
        }
        let open_raw = read_i32(record, 4);
        let high_raw = read_i32(record, 8);
        let low_raw = read_i32(record, 12);
        let close_raw = read_i32(record, 16);
        let volume_raw = read_i32(record, 20);
        let spread_raw = if record_size == 28 {
            read_i32(record, 24)
        } else {
            0
        };
        if volume_raw < 0 || spread_raw < 0 {
            return None;
        }

        let half_spread = spread_raw as f64 / meta.price_scale * 0.5;
        let open = open_raw as f64 / meta.price_scale + half_spread;
        let high = high_raw as f64 / meta.price_scale + half_spread;
        let low = low_raw as f64 / meta.price_scale + half_spread;
        let close = close_raw as f64 / meta.price_scale + half_spread;
        if !valid_ohlc(open, high, low, close) {
            return None;
        }
        let volume = volume_raw as f64 / meta.volume_scale;
        out.push(Candle {
            ts,
            open,
            high,
            low,
            close,
            volume,
        });
        previous_ts = Some(ts);
    }
    Some(out)
}

fn parse_records(bytes: &[u8], meta: SymbolMeta) -> Result<Vec<Candle>, String> {
    let parsed = parse_with_record_size(bytes, 28, meta)
        .or_else(|| parse_with_record_size(bytes, 24, meta))
        .ok_or_else(|| {
            format!(
                "ForexSB binary data is invalid ({} bytes; expected 28-byte or legacy 24-byte records)",
                bytes.len()
            )
        })?;
    if parsed.is_empty() {
        return Err("ForexSB archive contains no candles".into());
    }
    Ok(parsed)
}

/// Fetch a UTC range from the public Dukascopy-backed feed.
///
/// M1/M5/M15/M30 are downloaded directly. H1/H4/D1/W1/MN1 are aggregated from
/// the public M30 archive. M1 is a rolling 200k-bar file, so older requested
/// dates may be outside its retained window.
pub fn fetch_klines_range(
    symbol: &str,
    tf: Timeframe,
    start_ms: i64,
    end_ms: i64,
    max_candles: usize,
) -> Result<Vec<Candle>, String> {
    if start_ms < 0 || end_ms <= start_ms || max_candles == 0 {
        return Err("Invalid ForexSB historical range".into());
    }
    let symbol = symbol.to_ascii_uppercase();
    let meta = load_symbol_meta(&symbol)?;
    let (period, needs_aggregation) = period_for(tf);
    let source = load_bars(&symbol, period, meta)?;
    let earliest = source.first().map(|c| c.ts).unwrap_or(0);
    let latest = source.last().map(|c| c.ts).unwrap_or(0);
    // For aggregated candles, start from the beginning of the target bucket so
    // the first weekly/monthly/hourly candle is built from the whole bucket
    // instead of only the tail after `start_ms`.
    let range_start = if needs_aggregation {
        rchart_core::align_ts(start_ms, tf)
    } else {
        start_ms
    };
    if range_start < earliest {
        return Err(format!(
            "ForexSB {symbol} {tf:?} history starts at UTC {}; requested start is earlier",
            rchart_core::fmt::fmt_utc_date(earliest)
        ));
    }
    let bars: Vec<Candle> = source
        .into_iter()
        .filter(|c| c.ts >= range_start && c.ts < end_ms)
        .collect();
    if bars.is_empty() {
        return Err(format!(
            "ForexSB returned no {tf:?} candles for {symbol} in the requested UTC range; available history is {} to {}",
            rchart_core::fmt::fmt_utc_date(earliest),
            rchart_core::fmt::fmt_utc_date(latest)
        ));
    }
    let mut selected = if needs_aggregation {
        rchart_core::candles::aggregate(&bars, tf)
    } else {
        bars
    };
    // Never hand back a candle that is still forming at the requested right
    // edge (including the current bucket of a rolling feed).
    selected.retain(|c| crate::evtradelabs::aggregated_bucket_is_complete(c, tf, end_ms));
    if selected.is_empty() {
        return Err(format!(
            "ForexSB returned no {tf:?} candles for {symbol} in the requested UTC range"
        ));
    }
    selected.sort_by_key(|c| c.ts);
    if selected.len() > max_candles {
        return Err(format!(
            "ForexSB range contains {} candles, above the backtest limit of {max_candles}",
            selected.len()
        ));
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_i32(bytes: &mut Vec<u8>, value: i32) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn parses_28_byte_records_as_utc_midpoint_prices() {
        let mut bytes = Vec::new();
        // 2000-01-01 00:00 UTC, EURUSD at 5 digits, 8 points spread.
        for value in [0, 110_000, 110_100, 109_900, 110_050, 1234, 8] {
            push_i32(&mut bytes, value);
        }
        let bars = parse_records(
            &bytes,
            SymbolMeta {
                price_scale: 100_000.0,
                volume_scale: 1.0,
            },
        )
        .unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].ts, EPOCH_2000_MS);
        assert!((bars[0].open - 1.10004).abs() < 1e-10);
        assert!((bars[0].high - 1.10104).abs() < 1e-10);
        assert!((bars[0].low - 1.09904).abs() < 1e-10);
        assert!((bars[0].close - 1.10054).abs() < 1e-10);
        assert_eq!(bars[0].volume, 1234.0);
    }

    #[test]
    fn parses_xauusd_using_metadata_price_scale() {
        let mut bytes = Vec::new();
        // XAUUSD is published with priceScale=1000 and volumeScale=1.
        for value in [10_000, 4_321_000, 4_322_000, 4_320_000, 4_321_500, 250, 20] {
            push_i32(&mut bytes, value);
        }
        let bars = parse_records(
            &bytes,
            SymbolMeta {
                price_scale: 1_000.0,
                volume_scale: 1.0,
            },
        )
        .unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].ts, EPOCH_2000_MS + 10_000 * MINUTE_MS);
        assert!((bars[0].open - 4_321.01).abs() < 1e-10);
        assert!((bars[0].high - 4_322.01).abs() < 1e-10);
        assert!((bars[0].low - 4_320.01).abs() < 1e-10);
        assert!((bars[0].close - 4_321.51).abs() < 1e-10);
        assert_eq!(bars[0].volume, 250.0);
    }

    #[test]
    fn parses_legacy_24_byte_records_without_spread() {
        let mut bytes = Vec::new();
        for value in [1, 2000, 2100, 1900, 2050, 50] {
            push_i32(&mut bytes, value);
        }
        let bars = parse_records(
            &bytes,
            SymbolMeta {
                price_scale: 1000.0,
                volume_scale: 1.0,
            },
        )
        .unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].ts, EPOCH_2000_MS + MINUTE_MS);
        assert_eq!(bars[0].open, 2.0);
        assert_eq!(bars[0].volume, 50.0);
    }

    #[test]
    fn corrupt_cached_metadata_and_bar_payloads_are_rejected() {
        assert!(parse_symbol_meta(b"not json", "XAUUSD").is_err());
        assert!(parse_symbol_meta(br#"{"XAUUSD":{"priceScale":0}}"#, "XAUUSD").is_err());
        assert!(parse_symbol_meta(br#"{"EURUSD":{"priceScale":100000}}"#, "XAUUSD").is_err());
        let meta = SymbolMeta {
            price_scale: 1000.0,
            volume_scale: 1.0,
        };
        // Truncated / garbage cache files fail instead of yielding bars.
        assert!(decode_bars(b"garbage", meta).is_err());
        assert!(decode_bars(&[0x1f, 0x8b, 0x00], meta).is_err());
        // Valid record with broken OHLC ordering is rejected.
        let mut bad = Vec::new();
        for value in [1i32, 1000, 900, 1100, 1000, 10, 0] {
            bad.extend_from_slice(&value.to_le_bytes());
        }
        assert!(decode_bars(&bad, meta).is_err());
        // Timestamp regression/duplicate within a cached payload is rejected.
        let mut duplicate = Vec::new();
        for _ in 0..2 {
            for value in [1i32, 1000, 1100, 900, 1050, 10, 0] {
                duplicate.extend_from_slice(&value.to_le_bytes());
            }
        }
        assert!(decode_bars(&duplicate, meta).is_err());
        // A raw gzip payload with valid records is accepted.
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;
        let mut raw = Vec::new();
        for value in [1i32, 1000, 1100, 900, 1050, 10, 0] {
            raw.extend_from_slice(&value.to_le_bytes());
        }
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&raw).unwrap();
        let gz = encoder.finish().unwrap();
        assert_eq!(decode_bars(&gz, meta).unwrap().len(), 1);
        assert_eq!(decode_bars(&raw, meta).unwrap().len(), 1);
    }

    #[test]
    fn decodes_plain_and_gzip_payloads_without_double_decoding() {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write;

        let plain = b"{\"XAUUSD\":{\"priceScale\":1000}}";
        assert_eq!(decode_payload(plain).unwrap(), plain);

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(plain).unwrap();
        let gz = encoder.finish().unwrap();
        assert!(gz.starts_with(&[0x1f, 0x8b]));
        assert_eq!(decode_payload(&gz).unwrap(), plain);

        assert!(decode_payload(&[]).is_err());
        assert!(decode_payload(&[0x1f, 0x8b, 0x00]).is_err());
    }

    #[test]
    fn derives_higher_periods_from_m30() {
        assert_eq!(period_for(Timeframe::M1), (1, false));
        assert_eq!(period_for(Timeframe::M5), (5, false));
        assert_eq!(period_for(Timeframe::M15), (15, false));
        assert_eq!(period_for(Timeframe::M30), (30, false));
        assert_eq!(period_for(Timeframe::H1), (30, true));
        assert_eq!(period_for(Timeframe::MN1), (30, true));
    }
}
