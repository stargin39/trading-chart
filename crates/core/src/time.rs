//! Timeframes and UTC timestamp alignment.

use serde::{Deserialize, Serialize};

use crate::fmt::{ts_to_ymd, ymd_to_ts};

/// Unix epoch milliseconds, UTC.
pub type Ts = i64;

/// Milliseconds in one UTC day.
pub(crate) const DAY_MS: i64 = 86_400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Timeframe {
    M1,
    M5,
    M15,
    M30,
    H1,
    H4,
    D1,
    W1,
    MN1,
}

impl Timeframe {
    pub const ALL: [Timeframe; 9] = [
        Timeframe::M1,
        Timeframe::M5,
        Timeframe::M15,
        Timeframe::M30,
        Timeframe::H1,
        Timeframe::H4,
        Timeframe::D1,
        Timeframe::W1,
        Timeframe::MN1,
    ];

    /// Duration of one bar in seconds (`MN1` is a nominal 30 days).
    pub fn as_secs(self) -> i64 {
        match self {
            Timeframe::M1 => 60,
            Timeframe::M5 => 300,
            Timeframe::M15 => 900,
            Timeframe::M30 => 1800,
            Timeframe::H1 => 3600,
            Timeframe::H4 => 14400,
            Timeframe::D1 => 86400,
            Timeframe::W1 => 604800,
            Timeframe::MN1 => 2_592_000,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Timeframe::M1 => "1m",
            Timeframe::M5 => "5m",
            Timeframe::M15 => "15m",
            Timeframe::M30 => "30m",
            Timeframe::H1 => "1h",
            Timeframe::H4 => "4h",
            Timeframe::D1 => "D",
            Timeframe::W1 => "W",
            Timeframe::MN1 => "M",
        }
    }

    /// Parse a timeframe label. Accepts the canonical labels plus `"1D"`,
    /// `"1W"`, `"1M"`, `"1H"` and other case variants. The exact label `"1m"`
    /// is one minute; `"1M"`/`"M"`/`"m"` are one month.
    pub fn from_label(s: &str) -> Option<Timeframe> {
        let t = s.trim();
        match t {
            "1m" => return Some(Timeframe::M1),
            "1M" | "M" | "m" | "1mo" | "1MO" | "1Mo" => return Some(Timeframe::MN1),
            _ => {}
        }
        match t.to_ascii_lowercase().as_str() {
            "1m" => Some(Timeframe::M1),
            "5m" => Some(Timeframe::M5),
            "15m" => Some(Timeframe::M15),
            "30m" => Some(Timeframe::M30),
            "1h" | "h" => Some(Timeframe::H1),
            "4h" => Some(Timeframe::H4),
            "d" | "1d" => Some(Timeframe::D1),
            "w" | "1w" => Some(Timeframe::W1),
            "mo" | "1mo" | "mn" | "1mn" => Some(Timeframe::MN1),
            _ => None,
        }
    }

    /// Timeframe string used by the Binance kline API.
    pub fn binance(self) -> &'static str {
        match self {
            Timeframe::M1 => "1m",
            Timeframe::M5 => "5m",
            Timeframe::M15 => "15m",
            Timeframe::M30 => "30m",
            Timeframe::H1 => "1h",
            Timeframe::H4 => "4h",
            Timeframe::D1 => "1d",
            Timeframe::W1 => "1w",
            Timeframe::MN1 => "1M",
        }
    }
}

/// Floor a timestamp (ms) to the start of its UTC bucket for `tf`.
/// Intraday buckets and `D1` are fixed-duration; `W1` starts on Monday 00:00
/// UTC; `MN1` starts on the first day of the calendar month.
pub fn align_ts(ts: Ts, tf: Timeframe) -> Ts {
    match tf {
        Timeframe::MN1 => {
            let (y, m, _) = ts_to_ymd(ts);
            ymd_to_ts(y, m, 1)
        }
        Timeframe::W1 => {
            const WEEK_MS: i64 = 604_800_000;
            const SHIFT: i64 = 3 * DAY_MS; // epoch was a Thursday
            (ts + SHIFT).div_euclid(WEEK_MS) * WEEK_MS - SHIFT
        }
        other => {
            let step = other.as_secs() * 1000;
            ts.div_euclid(step) * step
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeframe_metadata() {
        assert_eq!(Timeframe::ALL.len(), 9);
        let secs: Vec<i64> = Timeframe::ALL.iter().map(|t| t.as_secs()).collect();
        assert_eq!(
            secs,
            vec![60, 300, 900, 1800, 3600, 14400, 86400, 604800, 2592000]
        );
        let labels: Vec<&str> = Timeframe::ALL.iter().map(|t| t.label()).collect();
        assert_eq!(
            labels,
            vec!["1m", "5m", "15m", "30m", "1h", "4h", "D", "W", "M"]
        );
        let binance: Vec<&str> = Timeframe::ALL.iter().map(|t| t.binance()).collect();
        assert_eq!(
            binance,
            vec!["1m", "5m", "15m", "30m", "1h", "4h", "1d", "1w", "1M"]
        );
    }

    #[test]
    fn timeframe_from_label_variants() {
        assert_eq!(Timeframe::from_label("1m"), Some(Timeframe::M1));
        assert_eq!(Timeframe::from_label("5m"), Some(Timeframe::M5));
        assert_eq!(Timeframe::from_label("15m"), Some(Timeframe::M15));
        assert_eq!(Timeframe::from_label("30m"), Some(Timeframe::M30));
        assert_eq!(Timeframe::from_label("1h"), Some(Timeframe::H1));
        assert_eq!(Timeframe::from_label("1H"), Some(Timeframe::H1));
        assert_eq!(Timeframe::from_label("4h"), Some(Timeframe::H4));
        assert_eq!(Timeframe::from_label("4H"), Some(Timeframe::H4));
        assert_eq!(Timeframe::from_label("D"), Some(Timeframe::D1));
        assert_eq!(Timeframe::from_label("1D"), Some(Timeframe::D1));
        assert_eq!(Timeframe::from_label("1d"), Some(Timeframe::D1));
        assert_eq!(Timeframe::from_label("W"), Some(Timeframe::W1));
        assert_eq!(Timeframe::from_label("1W"), Some(Timeframe::W1));
        assert_eq!(Timeframe::from_label("M"), Some(Timeframe::MN1));
        assert_eq!(Timeframe::from_label("1M"), Some(Timeframe::MN1));
        assert_eq!(Timeframe::from_label("1mo"), Some(Timeframe::MN1));
        assert_eq!(Timeframe::from_label(" 5m "), Some(Timeframe::M5));
        assert_eq!(Timeframe::from_label("2h"), None);
        assert_eq!(Timeframe::from_label(""), None);
    }

    #[test]
    fn align_intraday() {
        let ts = 1_700_000_123_456i64;
        for tf in [
            Timeframe::M1,
            Timeframe::M5,
            Timeframe::M15,
            Timeframe::M30,
            Timeframe::H1,
            Timeframe::H4,
        ] {
            let step = tf.as_secs() * 1000;
            let a = align_ts(ts, tf);
            assert_eq!(a % step, 0);
            assert!(a <= ts && ts - a < step);
        }
        assert_eq!(align_ts(3_599_999, Timeframe::H1), 0);
        assert_eq!(align_ts(3_600_000, Timeframe::H1), 3_600_000);
        assert_eq!(align_ts(0, Timeframe::M5), 0);
    }

    #[test]
    fn align_daily_and_weekly() {
        assert_eq!(align_ts(86_400_000 + 5, Timeframe::D1), 86_400_000);
        assert_eq!(align_ts(86_400_000 - 1, Timeframe::D1), 0);
        // 2024-01-01 is a Monday.
        let monday = ymd_to_ts(2024, 1, 1);
        assert_eq!(monday, 1_704_067_200_000);
        let wednesday_noon = monday + 2 * 86_400_000 + 12 * 3_600_000;
        let sunday = monday + 6 * 86_400_000 + 23 * 3_600_000;
        assert_eq!(align_ts(monday, Timeframe::W1), monday);
        assert_eq!(align_ts(wednesday_noon, Timeframe::W1), monday);
        assert_eq!(align_ts(sunday, Timeframe::W1), monday);
        assert_eq!(
            align_ts(monday + 7 * 86_400_000, Timeframe::W1),
            monday + 7 * 86_400_000
        );
        // Epoch (Thursday) falls in the week starting Monday 1969-12-29.
        assert_eq!(align_ts(0, Timeframe::W1), -3 * 86_400_000);
    }

    #[test]
    fn align_monthly() {
        let jan31 = ymd_to_ts(2024, 1, 31) + 15 * 3_600_000;
        assert_eq!(align_ts(jan31, Timeframe::MN1), ymd_to_ts(2024, 1, 1));
        let feb29 = ymd_to_ts(2024, 2, 29) + 3_600_000;
        assert_eq!(align_ts(feb29, Timeframe::MN1), ymd_to_ts(2024, 2, 1));
        let dec31 = ymd_to_ts(2023, 12, 31) + 600_000;
        assert_eq!(align_ts(dec31, Timeframe::MN1), ymd_to_ts(2023, 12, 1));
    }

    #[test]
    fn align_pre_epoch() {
        assert_eq!(align_ts(-1, Timeframe::M1), -60_000);
        assert_eq!(align_ts(-1, Timeframe::D1), -86_400_000);
        assert_eq!(align_ts(-1, Timeframe::MN1), ymd_to_ts(1969, 12, 1));
        assert_eq!(align_ts(-86_400_000, Timeframe::D1), -86_400_000);
    }
}
