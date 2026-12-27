//! Formatting and calendar helpers (UTC only, no external date crates).

use crate::time::Ts;

const DAY_MS: i64 = 86_400_000;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Suggested number of decimal places for a price.
pub fn decimals_for(price: f64) -> usize {
    let a = price.abs();
    if a >= 100.0 {
        2
    } else if a >= 1.0 {
        4
    } else if a >= 0.01 {
        5
    } else {
        6
    }
}

fn group_thousands(int_part: &str) -> String {
    let bytes = int_part.as_bytes();
    let mut out = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*b as char);
    }
    out
}

/// Fixed decimals with `,` thousands separators, e.g. `97,432.15`.
pub fn fmt_price(v: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return format!("{}", v);
    }
    let neg = v < 0.0;
    let s = format!("{:.*}", decimals, v.abs());
    let (int_part, frac_part) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s.as_str(), None),
    };
    let mut out = group_thousands(int_part);
    if let Some(f) = frac_part {
        out.push('.');
        out.push_str(f);
    }
    let all_zero = int_part.bytes().all(|b| b == b'0')
        && frac_part
            .map(|f| f.bytes().all(|b| b == b'0'))
            .unwrap_or(true);
    if neg && !all_zero {
        format!("-{}", out)
    } else {
        out
    }
}

pub fn fmt_price_auto(v: f64) -> String {
    fmt_price(v, decimals_for(v))
}

/// Trim trailing zeros, at most 6 decimals.
pub fn fmt_qty(v: f64) -> String {
    if !v.is_finite() {
        return format!("{}", v);
    }
    let mut s = format!("{:.6}", v);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

/// Compact volume: `1.23K`, `4.56M`, `7.89B`, `1.20T`.
pub fn fmt_volume(v: f64) -> String {
    if !v.is_finite() {
        return format!("{}", v);
    }
    let a = v.abs();
    let (scaled, suffix) = if a >= 1e12 {
        (v / 1e12, "T")
    } else if a >= 1e9 {
        (v / 1e9, "B")
    } else if a >= 1e6 {
        (v / 1e6, "M")
    } else if a >= 1e3 {
        (v / 1e3, "K")
    } else {
        (v, "")
    };
    format!("{:.2}{}", scaled, suffix)
}

/// Signed percentage with 2 decimals, e.g. `+1.23%`.
pub fn fmt_pct(v: f64) -> String {
    if !v.is_finite() {
        return format!("{}%", v);
    }
    format!("{:+.2}%", v)
}

/// Signed fixed-decimal number, e.g. `+12.30` / `-4.00`.
pub fn fmt_signed(v: f64, decimals: usize) -> String {
    if !v.is_finite() {
        return format!("{}", v);
    }
    let s = format!("{:.*}", decimals, v);
    if s.starts_with('-') {
        s
    } else {
        format!("+{}", s)
    }
}

/// `"14:30"` (UTC).
pub fn fmt_utc_time(ts: Ts) -> String {
    let secs = ts.div_euclid(1000).rem_euclid(86_400);
    format!("{:02}:{:02}", secs / 3600, (secs % 3600) / 60)
}

/// `"12 Dec '26"` (UTC).
pub fn fmt_utc_date(ts: Ts) -> String {
    let (y, m, d) = ts_to_ymd(ts);
    let mon = MONTHS
        .get(m.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("?");
    format!("{:02} {} '{:02}", d, mon, y.rem_euclid(100))
}

/// `"12 Dec '26 14:30"` (UTC).
pub fn fmt_utc_datetime(ts: Ts) -> String {
    format!("{} {}", fmt_utc_date(ts), fmt_utc_time(ts))
}

/// Convert epoch milliseconds to a UTC `(year, month, day)` using Howard
/// Hinnant's civil-from-days algorithm.
pub fn ts_to_ymd(ts: Ts) -> (i32, u32, u32) {
    let days = ts.div_euclid(DAY_MS);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    (y as i32, m as u32, d as u32)
}

/// Convert a UTC calendar date to midnight epoch milliseconds.
pub fn ymd_to_ts(y: i32, m: u32, d: u32) -> Ts {
    let m = m.clamp(1, 12) as i64;
    let d = d.clamp(1, 31) as i64;
    let mut y = y as i64;
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    days * DAY_MS
}

/// Ascending "nice" tick values (steps of 1/2/2.5/5 * 10^n) covering
/// `[min, max]`, with at least two ticks. Returns empty for non-finite inputs
/// or when `min == max`.
pub fn nice_ticks(min: f64, max: f64, target: usize) -> Vec<f64> {
    if !min.is_finite() || !max.is_finite() || min == max {
        return Vec::new();
    }
    let (lo, hi) = if min < max { (min, max) } else { (max, min) };
    let target = (target.max(2)) as f64;
    let raw = (hi - lo) / target;
    if !(raw > 0.0) || !raw.is_finite() {
        return Vec::new();
    }
    let exp = raw.log10().floor();
    let base = 10f64.powf(exp);
    let frac = raw / base;
    let eps = 1e-9;
    let mult = if frac <= 1.0 + eps {
        1.0
    } else if frac <= 2.0 + eps {
        2.0
    } else if frac <= 2.5 + eps {
        2.5
    } else if frac <= 5.0 + eps {
        5.0
    } else {
        10.0
    };
    let step = mult * base;
    if !(step > 0.0) || !step.is_finite() {
        return Vec::new();
    }
    let i0 = (lo / step - 1e-9).ceil();
    let i1 = (hi / step + 1e-9).floor();
    if !i0.is_finite() || !i1.is_finite() {
        return Vec::new();
    }
    let clean_decimals = ((-exp).max(0.0) as usize + 2).min(12);
    let scale = 10f64.powi(clean_decimals as i32);
    let clean = |x: f64| -> f64 {
        let r = (x * scale).round() / scale;
        if r == 0.0 {
            0.0
        } else {
            r
        }
    };
    let mut ticks = Vec::new();
    let mut k = i0;
    while k <= i1 && ticks.len() < 10_000 {
        ticks.push(clean(k * step));
        k += 1.0;
    }
    if ticks.len() < 2 {
        ticks.clear();
        ticks.push(clean(i0 * step));
        ticks.push(clean((i0 + 1.0) * step));
    }
    ticks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_vec(a: &[f64], b: &[f64]) {
        assert_eq!(a.len(), b.len(), "length mismatch: {:?} vs {:?}", a, b);
        for (x, y) in a.iter().zip(b.iter()) {
            assert!((x - y).abs() < 1e-9, "{} != {}", x, y);
        }
    }

    #[test]
    fn decimals_thresholds() {
        assert_eq!(decimals_for(97_432.15), 2);
        assert_eq!(decimals_for(100.0), 2);
        assert_eq!(decimals_for(1234.0), 2);
        assert_eq!(decimals_for(99.99), 4);
        assert_eq!(decimals_for(1.0), 4);
        assert_eq!(decimals_for(0.5), 5);
        assert_eq!(decimals_for(0.01), 5);
        assert_eq!(decimals_for(0.009), 6);
        assert_eq!(decimals_for(0.0), 6);
        assert_eq!(decimals_for(-120.0), 2);
    }

    #[test]
    fn fmt_price_groups_thousands() {
        assert_eq!(fmt_price(97_432.15, 2), "97,432.15");
        assert_eq!(fmt_price(1_234_567.891, 2), "1,234,567.89");
        assert_eq!(fmt_price(-1234.5, 2), "-1,234.50");
        assert_eq!(fmt_price(0.5, 3), "0.500");
        assert_eq!(fmt_price(999.0, 0), "999");
        assert_eq!(fmt_price(1000.0, 0), "1,000");
        assert_eq!(fmt_price(123.0, 2), "123.00");
        assert_eq!(fmt_price(-0.001, 2), "0.00");
        assert_eq!(fmt_price(0.0, 2), "0.00");
    }

    #[test]
    fn fmt_price_auto_uses_decimals_for() {
        assert_eq!(fmt_price_auto(97_432.15), "97,432.15");
        assert_eq!(fmt_price_auto(1.23456), "1.2346");
        assert_eq!(fmt_price_auto(0.001234), "0.001234");
        assert_eq!(fmt_price_auto(0.05), "0.05000");
        assert_eq!(fmt_price_auto(123.456), "123.46");
    }

    #[test]
    fn fmt_qty_trims_zeros() {
        assert_eq!(fmt_qty(1.5), "1.5");
        assert_eq!(fmt_qty(1.0), "1");
        assert_eq!(fmt_qty(0.123456789), "0.123457");
        assert_eq!(fmt_qty(100.0), "100");
        assert_eq!(fmt_qty(-0.0), "0");
        assert_eq!(fmt_qty(12.340000), "12.34");
        assert_eq!(fmt_qty(0.0), "0");
    }

    #[test]
    fn fmt_volume_suffixes() {
        assert_eq!(fmt_volume(1234.0), "1.23K");
        assert_eq!(fmt_volume(4_560_000.0), "4.56M");
        assert_eq!(fmt_volume(7_890_000_000.0), "7.89B");
        assert_eq!(fmt_volume(1.2e12), "1.20T");
        assert_eq!(fmt_volume(999.0), "999.00");
        assert_eq!(fmt_volume(-1500.0), "-1.50K");
    }

    #[test]
    fn fmt_pct_and_signed() {
        assert_eq!(fmt_pct(12.3), "+12.30%");
        assert_eq!(fmt_pct(-4.0), "-4.00%");
        assert_eq!(fmt_pct(0.0), "+0.00%");
        assert_eq!(fmt_signed(12.3, 2), "+12.30");
        assert_eq!(fmt_signed(-4.0, 2), "-4.00");
        assert_eq!(fmt_signed(0.0, 2), "+0.00");
        assert_eq!(fmt_signed(5.0, 0), "+5");
    }

    #[test]
    fn fmt_utc_time_basic() {
        assert_eq!(fmt_utc_time(0), "00:00");
        assert_eq!(fmt_utc_time((14 * 3600 + 30 * 60) * 1000), "14:30");
        assert_eq!(
            fmt_utc_time((23 * 3600 + 59 * 60 + 59) * 1000 + 999),
            "23:59"
        );
        assert_eq!(fmt_utc_time(-1000), "23:59");
        assert_eq!(fmt_utc_time(86_400_000 + 60_000), "00:01");
    }

    #[test]
    fn fmt_utc_date_and_datetime() {
        let ts = ymd_to_ts(2026, 12, 12) + (14 * 3600 + 30 * 60) * 1000;
        assert_eq!(fmt_utc_date(ts), "12 Dec '26");
        assert_eq!(fmt_utc_time(ts), "14:30");
        assert_eq!(fmt_utc_datetime(ts), "12 Dec '26 14:30");
        assert_eq!(fmt_utc_date(0), "01 Jan '70");
        assert_eq!(fmt_utc_date(ymd_to_ts(2000, 2, 29)), "29 Feb '00");
        assert_eq!(fmt_utc_date(ymd_to_ts(2024, 7, 4)), "04 Jul '24");
    }

    #[test]
    fn ymd_conversion_known_dates() {
        assert_eq!(ymd_to_ts(1970, 1, 1), 0);
        assert_eq!(ymd_to_ts(1969, 12, 31), -86_400_000);
        assert_eq!(ymd_to_ts(2000, 1, 1), 946_684_800_000);
        assert_eq!(ymd_to_ts(2024, 1, 1), 1_704_067_200_000);
        assert_eq!(ts_to_ymd(0), (1970, 1, 1));
        assert_eq!(ts_to_ymd(-1), (1969, 12, 31));
        assert_eq!(ts_to_ymd(86_400_000), (1970, 1, 2));
        for (y, m, d) in [
            (2024, 2, 29),
            (2023, 12, 31),
            (2000, 3, 1),
            (1999, 12, 31),
            (2026, 12, 26),
        ] {
            let ts = ymd_to_ts(y, m, d);
            assert_eq!(ts_to_ymd(ts), (y, m, d), "roundtrip {}-{}-{}", y, m, d);
        }
    }

    #[test]
    fn nice_ticks_basic_ranges() {
        approx_vec(&nice_ticks(0.0, 1.0, 5), &[0.0, 0.2, 0.4, 0.6, 0.8, 1.0]);
        approx_vec(
            &nice_ticks(97_400.0, 97_500.0, 5),
            &[97_400.0, 97_420.0, 97_440.0, 97_460.0, 97_480.0, 97_500.0],
        );
        approx_vec(&nice_ticks(-1.0, 1.0, 4), &[-1.0, -0.5, 0.0, 0.5, 1.0]);
        approx_vec(
            &nice_ticks(0.12, 0.13, 5),
            &[0.12, 0.122, 0.124, 0.126, 0.128, 0.13],
        );
    }

    #[test]
    fn nice_ticks_edges() {
        assert!(nice_ticks(5.0, 5.0, 5).is_empty());
        assert!(nice_ticks(f64::NAN, 1.0, 5).is_empty());
        assert!(nice_ticks(0.0, f64::INFINITY, 5).is_empty());
        assert!(nice_ticks(f64::NEG_INFINITY, 1.0, 5).is_empty());
        // Reversed bounds are swapped; target 0 is clamped to 2.
        let t = nice_ticks(1.0, 0.0, 0);
        assert!(t.len() >= 2);
        assert!(t[0] <= 0.0 && *t.last().unwrap() >= 1.0);
        for w in t.windows(2) {
            assert!(w[1] > w[0]);
        }
        // Awkward ranges still produce at least two ascending ticks near the range.
        for (lo, hi, target) in [
            (0.0, 0.9, 2),
            (0.0, 1.1, 2),
            (-7.3, -6.9, 3),
            (1e-7, 3e-7, 4),
            (1e9, 1.0001e9, 5),
        ] {
            let ticks = nice_ticks(lo, hi, target);
            assert!(
                ticks.len() >= 2,
                "too few ticks for {}..{}: {:?}",
                lo,
                hi,
                ticks
            );
            for w in ticks.windows(2) {
                assert!(w[1] > w[0], "not ascending: {:?}", ticks);
            }
            let half = (hi - lo) * 0.5;
            assert!(
                ticks[0] >= lo - half && ticks[0] <= lo + half,
                "first tick {:?} for {}..{}",
                ticks,
                lo,
                hi
            );
            let last = *ticks.last().unwrap();
            assert!(
                last >= hi - half && last <= hi + half,
                "last tick {:?} for {}..{}",
                ticks,
                lo,
                hi
            );
        }
        // Zero range spanning negative to positive keeps a clean 0.0 tick.
        let z = nice_ticks(-1.0, 1.0, 4);
        assert!(z.iter().any(|v| v.abs() < 1e-12));
        assert!(!z.iter().any(|v| *v == 0.0 && v.is_sign_negative()));
    }
}
