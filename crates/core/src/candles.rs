//! Candles, timeframe aggregation and Heikin Ashi.

use serde::{Deserialize, Serialize};

use crate::time::{align_ts, Timeframe};

/// Unix epoch milliseconds, UTC.
pub type Ts = i64;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Candle {
    pub ts: Ts,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

/// Group candles by their timestamp aligned to `tf`, sorted ascending by time.
/// Open comes from the earliest candle in each bucket, close from the latest,
/// high/low are the extremes and volume is summed. NaNs are ignored by the
/// high/low comparisons.
pub fn aggregate(candles: &[Candle], tf: Timeframe) -> Vec<Candle> {
    if candles.is_empty() {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..candles.len()).collect();
    order.sort_by(|&a, &b| candles[a].ts.cmp(&candles[b].ts));
    let mut out: Vec<Candle> = Vec::new();
    for &i in &order {
        let c = candles[i];
        let bucket = align_ts(c.ts, tf);
        match out.last_mut() {
            Some(last) if last.ts == bucket => {
                last.high = last.high.max(c.high);
                last.low = last.low.min(c.low);
                last.close = c.close;
                last.volume += c.volume;
            }
            _ => out.push(Candle {
                ts: bucket,
                open: c.open,
                high: c.high,
                low: c.low,
                close: c.close,
                volume: c.volume,
            }),
        }
    }
    out
}

/// Heikin Ashi candles. First HA open = (open + close) / 2; later HA open =
/// (previous HA open + previous HA close) / 2. HA close = (o + h + l + c) / 4.
/// High/low include the HA open and HA close. Timestamp and volume are kept.
pub fn heikin_ashi(candles: &[Candle]) -> Vec<Candle> {
    let mut out = Vec::with_capacity(candles.len());
    let mut prev_open = 0.0;
    let mut prev_close = 0.0;
    for (i, c) in candles.iter().enumerate() {
        let ha_close = (c.open + c.high + c.low + c.close) / 4.0;
        let ha_open = if i == 0 {
            (c.open + c.close) / 2.0
        } else {
            (prev_open + prev_close) / 2.0
        };
        let ha_high = c.high.max(ha_open).max(ha_close);
        let ha_low = c.low.min(ha_open).min(ha_close);
        out.push(Candle {
            ts: c.ts,
            open: ha_open,
            high: ha_high,
            low: ha_low,
            close: ha_close,
            volume: c.volume,
        });
        prev_open = ha_open;
        prev_close = ha_close;
    }
    out
}

/// Merge a live candle into a series: replace the last candle when the
/// timestamp matches, append when newer, ignore when older than the last.
pub fn merge_live_candle(candles: &mut Vec<Candle>, c: Candle) {
    match candles.last_mut() {
        Some(last) if last.ts == c.ts => *last = c,
        Some(last) if c.ts > last.ts => candles.push(c),
        Some(_) => {}
        None => candles.push(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fmt::{ts_to_ymd, ymd_to_ts};

    fn c(ts: Ts, o: f64, h: f64, l: f64, cl: f64, v: f64) -> Candle {
        Candle {
            ts,
            open: o,
            high: h,
            low: l,
            close: cl,
            volume: v,
        }
    }

    #[test]
    fn aggregate_empty() {
        assert!(aggregate(&[], Timeframe::H1).is_empty());
        assert!(heikin_ashi(&[]).is_empty());
    }

    #[test]
    fn aggregate_intraday_merges_ohlcv() {
        let m = 60_000;
        let candles = vec![
            c(0, 10.0, 12.0, 9.0, 11.0, 5.0),
            c(m, 11.0, 15.0, 8.0, 14.0, 7.0),
            c(4 * m, 14.0, 16.0, 13.0, 13.5, 3.0),
            c(5 * m, 13.5, 14.0, 12.0, 12.5, 2.0),
        ];
        let out = aggregate(&candles, Timeframe::M5);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], c(0, 10.0, 16.0, 8.0, 13.5, 15.0));
        assert_eq!(out[1], c(5 * m, 13.5, 14.0, 12.0, 12.5, 2.0));
    }

    #[test]
    fn aggregate_sorts_unsorted_input() {
        let m = 60_000;
        let candles = vec![
            c(5 * m, 20.0, 21.0, 19.0, 20.5, 1.0),
            c(0, 10.0, 12.0, 9.0, 11.0, 2.0),
            c(2 * m, 11.0, 13.0, 10.0, 12.0, 3.0),
        ];
        let out = aggregate(&candles, Timeframe::M5);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].ts, 0);
        assert_eq!(out[0].open, 10.0);
        assert_eq!(out[0].close, 12.0);
        assert_eq!(out[0].high, 13.0);
        assert_eq!(out[0].low, 9.0);
        assert_eq!(out[0].volume, 5.0);
        assert_eq!(out[1].ts, 5 * m);
    }

    #[test]
    fn aggregate_daily_and_weekly() {
        let d = 86_400_000i64;
        // Monday 2024-01-01, two days in same week and one day next week.
        let mon = ymd_to_ts(2024, 1, 1);
        let candles = vec![
            c(mon + 3_600_000, 1.0, 2.0, 0.5, 1.5, 10.0),
            c(mon + 7_200_000, 1.5, 3.0, 1.0, 2.5, 20.0),
            c(mon + d + 1000, 2.5, 4.0, 2.0, 3.0, 30.0),
            c(mon + 7 * d, 3.0, 5.0, 2.5, 4.5, 40.0),
        ];
        let daily = aggregate(&candles, Timeframe::D1);
        assert_eq!(daily.len(), 3);
        assert_eq!(daily[0], c(mon, 1.0, 3.0, 0.5, 2.5, 30.0));
        assert_eq!(daily[1], c(mon + d, 2.5, 4.0, 2.0, 3.0, 30.0));
        let weekly = aggregate(&candles, Timeframe::W1);
        assert_eq!(weekly.len(), 2);
        assert_eq!(weekly[0].ts, mon);
        assert_eq!(weekly[0], c(mon, 1.0, 4.0, 0.5, 3.0, 60.0));
        assert_eq!(weekly[1].ts, mon + 7 * d);
        assert_eq!(weekly[1].volume, 40.0);
    }

    #[test]
    fn aggregate_monthly_uses_calendar_months() {
        let candles = vec![
            c(ymd_to_ts(2024, 1, 5), 1.0, 2.0, 0.5, 1.5, 1.0),
            c(ymd_to_ts(2024, 1, 31) + 3_600_000, 1.5, 3.0, 1.0, 2.0, 2.0),
            c(ymd_to_ts(2024, 2, 1), 2.0, 4.0, 1.5, 3.0, 3.0),
        ];
        let out = aggregate(&candles, Timeframe::MN1);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].ts, ymd_to_ts(2024, 1, 1));
        assert!((out[0].volume - 3.0).abs() < 1e-12);
        assert_eq!(out[1].ts, ymd_to_ts(2024, 2, 1));
    }

    #[test]
    fn heikin_ashi_known_values() {
        let candles = vec![
            c(0, 10.0, 12.0, 9.0, 11.0, 1.0),
            c(1, 11.0, 13.0, 10.0, 12.0, 2.0),
            c(2, 12.0, 14.0, 11.0, 13.0, 3.0),
        ];
        let ha = heikin_ashi(&candles);
        assert_eq!(ha.len(), 3);
        assert!((ha[0].close - 10.5).abs() < 1e-12);
        assert!((ha[0].open - 10.5).abs() < 1e-12);
        assert_eq!(ha[0].high, 12.0);
        assert_eq!(ha[0].low, 9.0);
        assert!((ha[1].close - 11.5).abs() < 1e-12);
        assert!((ha[1].open - 10.5).abs() < 1e-12);
        assert_eq!(ha[1].high, 13.0);
        assert_eq!(ha[1].low, 10.0);
        assert!((ha[2].close - 12.5).abs() < 1e-12);
        assert!((ha[2].open - 11.0).abs() < 1e-12);
        assert_eq!(ha[2].high, 14.0);
        assert_eq!(ha[2].low, 11.0);
        assert_eq!(ha[2].volume, 3.0);
        assert_eq!(ha[2].ts, 2);
    }

    #[test]
    fn heikin_ashi_extends_high_low_with_ha_body() {
        let candles = vec![
            c(0, 100.0, 101.0, 99.0, 100.0, 1.0),
            c(1, 110.0, 110.0, 110.0, 110.0, 1.0),
        ];
        let ha = heikin_ashi(&candles);
        assert!((ha[1].open - 100.0).abs() < 1e-12);
        assert!((ha[1].close - 110.0).abs() < 1e-12);
        assert_eq!(ha[1].high, 110.0);
        assert_eq!(ha[1].low, 100.0);
    }

    #[test]
    fn merge_live_candle_rules() {
        let mut v: Vec<Candle> = Vec::new();
        let a = c(1000, 1.0, 2.0, 0.5, 1.5, 5.0);
        merge_live_candle(&mut v, a);
        assert_eq!(v.len(), 1);
        // Same ts replaces.
        let a2 = c(1000, 1.0, 3.0, 0.5, 2.5, 9.0);
        merge_live_candle(&mut v, a2);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0], a2);
        // Newer appends.
        let b = c(2000, 2.5, 3.5, 2.0, 3.0, 4.0);
        merge_live_candle(&mut v, b);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1], b);
        // Older ignored.
        let old = c(500, 0.1, 0.2, 0.1, 0.2, 1.0);
        merge_live_candle(&mut v, old);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1], b);
    }

    #[test]
    fn aggregate_roundtrip_ts_in_bucket() {
        let m = 60_000;
        let candles = vec![
            c(10 * m, 1.0, 2.0, 0.5, 1.5, 1.0),
            c(14 * m + 59_999, 1.5, 2.5, 1.0, 2.0, 3.0),
        ];
        let out = aggregate(&candles, Timeframe::M15);
        assert_eq!(out.len(), 1);
        let (_, _, day) = ts_to_ymd(out[0].ts);
        assert_eq!(day, 1);
        assert_eq!(out[0].ts, 0);
        assert_eq!(out[0].close, 2.0);
        assert_eq!(out[0].volume, 4.0);
    }
}
