//! Opt-in live checks against the public, credential-free historical providers.
//! Run with: `cargo test -p rchart-data --test live_public_history -- --ignored --nocapture`
use rchart_core::{align_ts, Candle, Timeframe};
use rchart_data::fetch_klines_range;

fn ymd_ms(y: i32, m: u32, d: u32) -> i64 {
    rchart_core::ymd_to_ts(y, m, d)
}

fn assert_valid_series(
    symbol: &str,
    tf: Timeframe,
    start_ms: i64,
    end_ms: i64,
    candles: &[Candle],
) {
    assert!(!candles.is_empty(), "{symbol} {tf:?} returned no candles");
    let bucket_floor = align_ts(start_ms, tf);
    let mut prev = i64::MIN;
    for (i, c) in candles.iter().enumerate() {
        assert!(
            c.ts >= bucket_floor,
            "{symbol} {tf:?} candle {i} before containing bucket start: {} < {bucket_floor}",
            c.ts
        );
        assert!(
            c.ts < end_ms,
            "{symbol} {tf:?} candle {i} at/after end: {} >= {end_ms}",
            c.ts
        );
        assert!(
            c.ts > prev,
            "{symbol} {tf:?} not strictly increasing at {i}: {prev} then {}",
            c.ts
        );
        prev = c.ts;
        assert_eq!(
            c.ts,
            align_ts(c.ts, tf),
            "{symbol} {tf:?} candle {i} not aligned to timeframe: {}",
            c.ts
        );
        for (name, value) in [
            ("open", c.open),
            ("high", c.high),
            ("low", c.low),
            ("close", c.close),
        ] {
            assert!(
                value.is_finite() && value > 0.0,
                "{symbol} {tf:?} bad {name} at {}: {value}",
                c.ts
            );
        }
        assert!(
            c.high >= c.open.max(c.close),
            "{symbol} {tf:?} high < max(open,close) at {}",
            c.ts
        );
        assert!(
            c.low <= c.open.min(c.close),
            "{symbol} {tf:?} low > min(open,close) at {}",
            c.ts
        );
        assert!(
            c.volume.is_finite() && c.volume >= 0.0,
            "{symbol} {tf:?} bad volume at {}: {}",
            c.ts,
            c.volume
        );
    }
    // No provider may return a candle that is still forming at the requested
    // exclusive right edge (allowing the 1 ms inclusive-end tolerance).
    let last = candles.last().unwrap();
    let last_end = match tf {
        Timeframe::W1 => last.ts + 7 * 86_400_000,
        Timeframe::MN1 => {
            let (y, m, _) = rchart_core::ts_to_ymd(last.ts);
            let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            ymd_ms(ny, nm, 1)
        }
        other => last.ts + other.as_secs() * 1000,
    };
    assert!(
        last_end <= end_ms + 1,
        "{symbol} {tf:?} trailing partial candle at {}",
        last.ts
    );
    println!(
        "{symbol} {tf:?}: {} candles {}..{}",
        candles.len(),
        rchart_core::fmt_utc_date(candles[0].ts),
        rchart_core::fmt_utc_date(last.ts)
    );
}

#[test]
#[ignore]
fn live_xauusd_and_eurusd_closed_year_archive() {
    let start = ymd_ms(2024, 1, 1);
    let end = ymd_ms(2025, 1, 1);
    for symbol in ["XAUUSD", "EURUSD"] {
        for tf in [
            Timeframe::M5,
            Timeframe::M15,
            Timeframe::M30,
            Timeframe::H1,
            Timeframe::H4,
            Timeframe::D1,
            Timeframe::W1,
            Timeframe::MN1,
        ] {
            let candles = fetch_klines_range(symbol, tf, start, end, 100_000)
                .unwrap_or_else(|e| panic!("{symbol} {tf:?}: {e}"));
            assert_valid_series(symbol, tf, start, end, &candles);
        }
    }
}

#[test]
#[ignore]
fn live_xauusd_and_eurusd_mid_bucket_closed_year_ranges() {
    for symbol in ["XAUUSD", "EURUSD"] {
        // Starts mid-week/mid-month and ends mid-week/mid-month in 2024.
        let start = ymd_ms(2024, 2, 14);
        let end = ymd_ms(2024, 11, 20);
        for tf in [Timeframe::W1, Timeframe::MN1] {
            let candles = fetch_klines_range(symbol, tf, start, end, 100_000)
                .unwrap_or_else(|e| panic!("{symbol} {tf:?}: {e}"));
            assert_valid_series(symbol, tf, start, end, &candles);
            assert_eq!(
                candles[0].ts,
                align_ts(start, tf),
                "{symbol} {tf:?} must return the complete bucket containing the start"
            );
        }
    }
}

#[test]
#[ignore]
fn live_xauusd_and_eurusd_cross_year_and_current_year() {
    // Fifteen months keeps M5 within the app's 100k candle cap while still
    // crossing the closed-year/current-year provider boundary.
    let start = ymd_ms(2025, 10, 1);
    let end = ymd_ms(2026, 12, 29) + 86_400_000;
    for symbol in ["XAUUSD", "EURUSD"] {
        for tf in [
            Timeframe::M5,
            Timeframe::M15,
            Timeframe::H1,
            Timeframe::H4,
            Timeframe::D1,
            Timeframe::W1,
            Timeframe::MN1,
        ] {
            let candles = fetch_klines_range(symbol, tf, start, end, 100_000)
                .unwrap_or_else(|e| panic!("{symbol} cross-year {tf:?}: {e}"));
            assert_valid_series(symbol, tf, start, end, &candles);
        }
    }
}

#[test]
#[ignore]
fn live_xauusd_and_eurusd_current_year_full_range() {
    let start = ymd_ms(2026, 1, 1);
    let end = ymd_ms(2026, 12, 29) + 86_400_000;
    for symbol in ["XAUUSD", "EURUSD"] {
        for tf in [
            Timeframe::M5,
            Timeframe::M15,
            Timeframe::M30,
            Timeframe::H1,
            Timeframe::H4,
            Timeframe::D1,
            Timeframe::W1,
            Timeframe::MN1,
        ] {
            let candles = fetch_klines_range(symbol, tf, start, end, 100_000)
                .unwrap_or_else(|e| panic!("{symbol} current-year {tf:?}: {e}"));
            assert_valid_series(symbol, tf, start, end, &candles);
            let start_tolerance = match tf {
                Timeframe::W1 | Timeframe::MN1 => 0,
                Timeframe::D1 => 5 * 86_400_000,
                _ => 3 * 86_400_000,
            };
            assert!(
                candles[0].ts <= start + start_tolerance,
                "{symbol} {tf:?} current-year feed starts too late: {}",
                candles[0].ts
            );
        }
    }
}

#[test]
#[ignore]
fn live_xauusd_current_year_m1() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let start = now - 2 * 86_400_000;
    let candles = fetch_klines_range("XAUUSD", Timeframe::M1, start, now, 100_000)
        .unwrap_or_else(|e| panic!("XAUUSD M1: {e}"));
    assert_valid_series("XAUUSD", Timeframe::M1, start, now, &candles);
}

#[test]
#[ignore]
fn live_xauusd_m1_rejects_uncovered_old_range() {
    let start = ymd_ms(2026, 1, 1);
    let end = ymd_ms(2026, 2, 1);
    let error = fetch_klines_range("XAUUSD", Timeframe::M1, start, end, 100_000)
        .expect_err("M1 rolling retention cannot cover January 2026");
    assert!(
        error.contains("history starts")
            || error.contains("starts at")
            || error.contains("no 1m")
            || error.contains("no M1"),
        "unexpected coverage error: {error}"
    );
    println!("XAUUSD M1 old range rejected: {error}");
}
