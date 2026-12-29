//! Bybit public Spot historical klines (no API key).
//! Used as a fallback when Binance range history is unavailable.
use rchart_core::{Candle, Timeframe};
use serde_json::Value;
use std::time::Duration;

const HOSTS: [&str; 2] = ["https://api.bybit.com", "https://api.bytick.com"];

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
}

fn interval(tf: Timeframe) -> &'static str {
    match tf {
        Timeframe::M1 => "1",
        Timeframe::M5 => "5",
        Timeframe::M15 => "15",
        Timeframe::M30 => "30",
        Timeframe::H1 => "60",
        Timeframe::H4 => "240",
        Timeframe::D1 => "D",
        Timeframe::W1 => "W",
        Timeframe::MN1 => "M",
    }
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|s| s.parse::<f64>().ok()))
        .filter(|n| n.is_finite())
}

fn parse_kline(value: &Value) -> Option<Candle> {
    let row = value.as_array()?;
    if row.len() < 6 {
        return None;
    }
    let ts = row[0]
        .as_i64()
        .or_else(|| row[0].as_str().and_then(|s| s.parse::<i64>().ok()))?;
    Some(Candle {
        ts,
        open: number(&row[1])?,
        high: number(&row[2])?,
        low: number(&row[3])?,
        close: number(&row[4])?,
        volume: number(&row[5])?,
    })
}

fn request_page(
    symbol: &str,
    tf: Timeframe,
    start_ms: i64,
    end_ms: i64,
    limit: usize,
) -> Result<Vec<Candle>, String> {
    let query = format!(
        "/v5/market/kline?category=spot&symbol={}&interval={}&start={}&end={}&limit={}",
        symbol.to_ascii_uppercase(),
        interval(tf),
        start_ms,
        end_ms,
        limit.clamp(1, 1000)
    );
    let client = agent();
    let mut last_error = "no Bybit host responded".to_string();
    for host in HOSTS {
        match client.get(&format!("{host}{query}")).call() {
            Ok(response) => {
                let value: Value = response
                    .into_json()
                    .map_err(|e| format!("Bybit returned invalid JSON: {e}"))?;
                let code = value.get("retCode").and_then(Value::as_i64).unwrap_or(-1);
                if code != 0 {
                    last_error = format!(
                        "Bybit API error {code}: {}",
                        value.get("retMsg").and_then(Value::as_str).unwrap_or("unknown error")
                    );
                    continue;
                }
                let rows = value
                    .get("result")
                    .and_then(|v| v.get("list"))
                    .and_then(Value::as_array)
                    .ok_or_else(|| "Bybit response has no kline list".to_string())?;
                let mut candles: Vec<Candle> = rows.iter().filter_map(parse_kline).collect();
                candles.retain(|c| c.ts >= start_ms && c.ts <= end_ms);
                candles.sort_by_key(|c| c.ts);
                candles.dedup_by_key(|c| c.ts);
                return Ok(candles);
            }
            Err(ureq::Error::Status(code, _)) => {
                last_error = format!("{host}: HTTP {code}");
            }
            Err(error) => last_error = format!("{host}: {error}"),
        }
    }
    Err(last_error)
}

/// Fetch an explicit UTC-millisecond range. Bybit returns newest-first pages;
/// walking the end timestamp backwards avoids skipping older candles.
pub fn fetch_klines_range(
    symbol: &str,
    tf: Timeframe,
    start_ms: i64,
    end_ms: i64,
    max_candles: usize,
) -> Result<Vec<Candle>, String> {
    if start_ms < 0 || end_ms <= start_ms || max_candles == 0 {
        return Err("Invalid Bybit historical range".into());
    }
    let limit = max_candles.min(100_000);
    let mut out = Vec::new();
    let mut page_end = end_ms;
    while page_end >= start_ms && out.len() < limit {
        let want = (limit - out.len()).min(1000);
        let batch = request_page(symbol, tf, start_ms, page_end, want)?;
        let Some(first_ts) = batch.first().map(|c| c.ts) else {
            break;
        };
        let before = out.len();
        out.extend(batch);
        if out.len() == before || first_ts <= start_ms {
            break;
        }
        page_end = first_ts.saturating_sub(1);
    }
    out.sort_by_key(|c| c.ts);
    out.dedup_by_key(|c| c.ts);
    if out.len() > limit {
        out.truncate(limit);
    }
    if out.is_empty() {
        Err(format!("Bybit returned no Spot candles for {symbol}"))
    } else {
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bybit_intervals_match_all_supported_timeframes() {
        assert_eq!(
            Timeframe::ALL.map(interval),
            ["1", "5", "15", "30", "60", "240", "D", "W", "M"]
        );
    }

    #[test]
    fn parses_bybit_spot_kline_rows() {
        let row = serde_json::json!([
            "1670608800000", "17071", "17073", "17027", "17055.5", "268611", "15.744"
        ]);
        let candle = parse_kline(&row).unwrap();
        assert_eq!(candle.ts, 1_670_608_800_000);
        assert_eq!(candle.open, 17_071.0);
        assert_eq!(candle.high, 17_073.0);
        assert_eq!(candle.low, 17_027.0);
        assert_eq!(candle.close, 17_055.5);
        assert_eq!(candle.volume, 268_611.0);
    }
}
