//! Binance Spot public market data (no API key, no account).
//! REST: /api/v3/klines, /api/v3/ticker/24hr. Stream: combined WebSocket
//! (`<symbol>@kline_<interval>` + `<symbol>@miniTicker`).

use crate::{symbol_info, Ticker};
use rchart_core::{Candle, Timeframe};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

const REST_HOSTS: [&str; 4] = [
    "https://data-api.binance.vision",
    "https://api1.binance.com",
    "https://api.binance.com",
    "https://api4.binance.com",
];

const WS_HOSTS: [&str; 2] = [
    "wss://data-stream.binance.vision",
    "wss://stream.binance.com:9443",
];

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(30))
        .build()
}

// A 429/418 response applies to the API client, not just one endpoint.
 // Share the cooldown across every worker so concurrent requests do not keep
 // hammering alternate Binance hosts after the account has been rate limited.
static RATE_LIMIT_UNTIL_MS: AtomicI64 = AtomicI64::new(0);

fn unix_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn get_json(path_and_query: &str) -> Result<Value, String> {
    let now = unix_now_ms();
    let blocked_until = RATE_LIMIT_UNTIL_MS.load(Ordering::SeqCst);
    if blocked_until > now {
        let wait_secs = blocked_until.saturating_sub(now).saturating_add(999) / 1000;
        return Err(format!("Binance REST is cooling down after rate limiting; retry in about {wait_secs}s"));
    }
    let a = agent();
    let mut last_err = String::from("no host tried");
    for host in REST_HOSTS {
        let url = format!("{host}{path_and_query}");
        match a.get(&url).call() {
            Ok(resp) => match resp.into_json::<Value>() {
                Ok(v) => return Ok(v),
                Err(e) => last_err = format!("{host}: invalid response: {e}"),
            },
            Err(ureq::Error::Status(code, response)) => {
                last_err = format!("{host}: HTTP {code}");
                if code == 429 || code == 418 {
                    // Binance supplies Retry-After in seconds on rate-limit responses.
                    // Use conservative defaults if the header is absent or malformed.
                    let default_wait_ms = if code == 418 { 10 * 60 * 1000 } else { 60 * 1000 };
                    let wait_ms = response
                        .header("Retry-After")
                        .and_then(|value| value.trim().parse::<i64>().ok())
                        .filter(|seconds| *seconds > 0)
                        .map(|seconds| seconds.saturating_mul(1000))
                        .unwrap_or(default_wait_ms);
                    RATE_LIMIT_UNTIL_MS.fetch_max(
                        unix_now_ms().saturating_add(wait_ms),
                        Ordering::SeqCst,
                    );
                    return Err(format!("Binance HTTP {code}: REST requests paused for about {}s", wait_ms.saturating_add(999) / 1000));
                }
            },
            Err(e) => last_err = format!("{host}: {e}"),
        }
    }
    Err(last_err)
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|x| x.is_finite())
}

fn parse_kline(v: &Value) -> Option<Candle> {
    let a = v.as_array()?;
    if a.len() < 6 {
        return None;
    }
    let ts = a[0]
        .as_i64()
        .or_else(|| a[0].as_str().and_then(|s| s.parse().ok()))?;
    Some(Candle {
        ts,
        open: num(&a[1])?,
        high: num(&a[2])?,
        low: num(&a[3])?,
        close: num(&a[4])?,
        volume: num(&a[5])?,
    })
}

/// Fetch up to `limit` most recent candles for `symbol` / `tf` (max 5000, newest last).
/// Paginates backwards with `endTime`; older history is silently dropped if unavailable.
pub fn fetch_klines(symbol: &str, tf: Timeframe, limit: usize) -> Result<Vec<Candle>, String> {
    let limit = limit.clamp(1, 5000);
    let sym = symbol.to_ascii_uppercase();
    let mut out: Vec<Candle> = Vec::new();
    let mut end_time: Option<i64> = None;

    while out.len() < limit {
        let want = (limit - out.len()).min(1000);
        let mut q = format!(
            "/api/v3/klines?symbol={}&interval={}&limit={}",
            encode(&sym),
            tf.binance(),
            want
        );
        if let Some(e) = end_time {
            q.push_str(&format!("&endTime={e}"));
        }
        let v = get_json(&q)?;
        let arr = v
            .as_array()
            .ok_or_else(|| "unexpected klines response".to_string())?;
        if arr.is_empty() {
            break;
        }
        let got = arr.len();
        let mut batch: Vec<Candle> = arr.iter().filter_map(parse_kline).collect();
        batch.sort_by_key(|c| c.ts);
        batch.dedup_by_key(|c| c.ts);
        let first_ts = match batch.first() {
            Some(c) => c.ts,
            None => break,
        };
        batch.extend(out);
        out = batch;
        if got < want || end_time.is_some_and(|prev| first_ts - 1 >= prev) {
            break;
        }
        end_time = Some(first_ts - 1);
    }
    out.sort_by_key(|c| c.ts);
    out.dedup_by_key(|c| c.ts);
    if out.len() > limit {
        let skip = out.len() - limit;
        out.drain(0..skip);
    }
    Ok(out)
}

/// Fetch candles inside an explicit UTC-millisecond range (inclusive bounds).
/// Binance is paginated forward in batches of 1000; results are oldest-first.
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
    let sym = symbol.to_ascii_uppercase();
    let mut out = Vec::new();
    let mut cursor = start_ms;
    let limit = max_candles.min(100_000);
    while cursor <= end_ms && out.len() < limit {
        let want = (limit - out.len()).min(1000);
        let q = format!(
            "/api/v3/klines?symbol={}&interval={}&startTime={}&endTime={}&limit={}",
            encode(&sym),
            tf.binance(),
            cursor,
            end_ms,
            want
        );
        let value = get_json(&q)?;
        let rows = value
            .as_array()
            .ok_or_else(|| "unexpected klines response".to_string())?;
        if rows.is_empty() {
            break;
        }
        let mut batch: Vec<Candle> = rows.iter().filter_map(parse_kline).collect();
        batch.sort_by_key(|c| c.ts);
        batch.dedup_by_key(|c| c.ts);
        let Some(last_ts) = batch.last().map(|c| c.ts) else {
            break;
        };
        let before = out.len();
        out.extend(
            batch
                .into_iter()
                .filter(|c| c.ts >= start_ms && c.ts <= end_ms),
        );
        if out.len() == before || last_ts < cursor {
            break;
        }
        cursor = last_ts.saturating_add(1);
        if rows.len() < want {
            break;
        }
    }
    out.sort_by_key(|c| c.ts);
    out.dedup_by_key(|c| c.ts);
    if out.len() > limit {
        out.truncate(limit);
    }
    Ok(out)
}

fn parse_ticker(v: &Value, percent_field: &str) -> Option<Ticker> {
    let symbol = v.get("symbol")?.as_str()?.to_string();
    let last = num(v.get("lastPrice")?)?;
    let change_pct = v.get(percent_field).and_then(num).unwrap_or_else(|| {
        let open = v.get("openPrice").and_then(num).unwrap_or(0.0);
        if open > 0.0 {
            (last - open) / open * 100.0
        } else {
            0.0
        }
    });
    Some(Ticker {
        symbol,
        last,
        change_pct,
        high: v.get("highPrice").and_then(num).unwrap_or(0.0),
        low: v.get("lowPrice").and_then(num).unwrap_or(0.0),
        volume: v.get("volume").and_then(num).unwrap_or(0.0),
        quote_volume: v.get("quoteVolume").and_then(num).unwrap_or(0.0),
    })
}

/// Fetch 24h rolling tickers for a list of symbols (single request).
pub fn fetch_tickers(symbols: &[String]) -> Result<Vec<Ticker>, String> {
    if symbols.is_empty() {
        return Ok(Vec::new());
    }
    let list = symbols
        .iter()
        .map(|s| format!("\"{}\"", s.to_ascii_uppercase()))
        .collect::<Vec<_>>()
        .join(",");
    let q = format!(
        "/api/v3/ticker/24hr?symbols={}",
        encode(&format!("[{list}]"))
    );
    let v = get_json(&q)?;
    let arr = v
        .as_array()
        .ok_or_else(|| "unexpected ticker response".to_string())?;
    Ok(arr
        .iter()
        .filter_map(|x| parse_ticker(x, "priceChangePercent"))
        .collect())
}

/// Minimal percent-encoding for query values (keeps unreserved characters).
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// WebSocket stream
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum StreamEvent {
    /// WebSocket connection established (or re-established).
    Connected,
    /// Stream lost; a reconnect will be attempted automatically.
    Disconnected(String),
    /// Update for the active symbol's current candle (`closed=false`) or a finalized candle.
    Kline {
        symbol: String,
        candle: Candle,
        closed: bool,
    },
    /// 24h mini-ticker update for a symbol (watchlist rows, last price).
    Ticker(Ticker),
}

/// Handle to a background market-data stream. Dropping it signals the thread to stop;
/// call [`StreamHandle::stop`] to also join it.
pub struct StreamHandle {
    stop: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl StreamHandle {
    /// Build a handle from a stop flag and worker thread (used by other polling providers).
    pub fn from_parts(stop: Arc<AtomicBool>, join: Option<std::thread::JoinHandle<()>>) -> Self {
        Self { stop, join }
    }

    /// Ask the worker to finish without joining (safe to call from the UI thread).
    pub fn signal_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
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

/// Spawn a background WebSocket task: kline updates for `symbol` at `tf` plus mini-ticker
/// updates for every symbol in `watch` (deduplicated, active symbol included).
pub fn spawn_stream(
    symbol: String,
    tf: Timeframe,
    watch: Vec<String>,
    tx: Sender<StreamEvent>,
) -> StreamHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let join = std::thread::Builder::new()
        .name("rchart-binance-ws".to_string())
        .spawn(move || {
            let sym = symbol.to_ascii_uppercase();
            let mut streams: Vec<String> = vec![format!(
                "{}@kline_{}",
                sym.to_ascii_lowercase(),
                tf.binance()
            )];
            let mut seen: Vec<String> = vec![sym.clone()];
            for w in watch {
                let w = w.to_ascii_uppercase();
                if !seen.contains(&w) {
                    seen.push(w.clone());
                    streams.push(format!("{}@miniTicker", w.to_ascii_lowercase()));
                }
            }
            let path = format!("/stream?streams={}", streams.join("/"));
            let mut host_idx = 0usize;
            while !stop_thread.load(Ordering::SeqCst) {
                let url = format!("{}{}", WS_HOSTS[host_idx % WS_HOSTS.len()], path);
                host_idx += 1;
                match tungstenite::connect(url.as_str()) {
                    Ok((mut ws, _resp)) => {
                        if tx.send(StreamEvent::Connected).is_err() {
                            break;
                        }
                        loop {
                            if stop_thread.load(Ordering::SeqCst) {
                                break;
                            }
                            match ws.read() {
                                Ok(tungstenite::Message::Text(txt)) => {
                                    handle_text(txt.as_str(), &tx);
                                }
                                Ok(tungstenite::Message::Binary(bin)) => {
                                    if let Ok(s) = std::str::from_utf8(&bin) {
                                        handle_text(s, &tx);
                                    }
                                }
                                Ok(tungstenite::Message::Ping(p)) => {
                                    let _ = ws.send(tungstenite::Message::Pong(p));
                                }
                                Ok(tungstenite::Message::Close(_)) => {
                                    let _ = tx.send(StreamEvent::Disconnected(
                                        "stream closed".to_string(),
                                    ));
                                    break;
                                }
                                Ok(_) => {}
                                Err(e) => {
                                    let _ = tx.send(StreamEvent::Disconnected(e.to_string()));
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(StreamEvent::Disconnected(e.to_string()));
                    }
                }
                sleep_interruptible(&stop_thread, Duration::from_secs(2));
            }
        })
        .ok();
    StreamHandle { stop, join }
}

fn handle_text(text: &str, tx: &Sender<StreamEvent>) {
    let v: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return,
    };
    let data = v.get("data").unwrap_or(&v);
    let event = data.get("e").and_then(|x| x.as_str()).unwrap_or("");
    match event {
        "kline" => {
            let k = match data.get("k") {
                Some(k) => k,
                None => return,
            };
            let symbol = data
                .get("s")
                .and_then(|x| x.as_str())
                .or_else(|| k.get("s").and_then(|x| x.as_str()))
                .unwrap_or("")
                .to_string();
            let Some(ts) = k.get("t").and_then(|x| x.as_i64()) else {
                return;
            };
            let (Some(open), Some(high), Some(low), Some(close)) = (
                k.get("o").and_then(num),
                k.get("h").and_then(num),
                k.get("l").and_then(num),
                k.get("c").and_then(num),
            ) else {
                return;
            };
            let volume = k.get("v").and_then(num).unwrap_or(0.0);
            let closed = k.get("x").and_then(|x| x.as_bool()).unwrap_or(false);
            let _ = tx.send(StreamEvent::Kline {
                symbol: symbol.clone(),
                candle: Candle {
                    ts,
                    open,
                    high,
                    low,
                    close,
                    volume,
                },
                closed,
            });
            // The candle close is also the latest price for the watchlist row.
            if closed {
                let _ = tx.send(StreamEvent::Ticker(Ticker {
                    symbol,
                    last: close,
                    ..Ticker::default()
                }));
            }
        }
        "24hrMiniTicker" => {
            let Some(symbol) = data.get("s").and_then(|x| x.as_str()) else {
                return;
            };
            let (Some(close), Some(open)) =
                (data.get("c").and_then(num), data.get("o").and_then(num))
            else {
                return;
            };
            let change_pct = if open > 0.0 {
                (close - open) / open * 100.0
            } else {
                0.0
            };
            let _ = tx.send(StreamEvent::Ticker(Ticker {
                symbol: symbol.to_string(),
                last: close,
                change_pct,
                high: data.get("h").and_then(num).unwrap_or(0.0),
                low: data.get("l").and_then(num).unwrap_or(0.0),
                volume: data.get("v").and_then(num).unwrap_or(0.0),
                quote_volume: data.get("q").and_then(num).unwrap_or(0.0),
            }));
        }
        _ => {}
    }
}

/// Formats a symbol's display name for the chart legend, e.g. "Bitcoin / TetherUS".
pub fn legend_subtitle(symbol: &str) -> String {
    symbol_info(symbol).description
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_handles_brackets_and_quotes() {
        assert_eq!(encode("[\"BTCUSDT\"]"), "%5B%22BTCUSDT%22%5D");
    }

    #[test]
    fn parse_kline_row() {
        let v: Value = serde_json::from_str(
            r#"[1700000000000,"100.5","101.0","99.5","100.8","123.4","1700003599999","12400.0",10,"50","5000","0"]"#,
        )
        .unwrap();
        let c = parse_kline(&v).unwrap();
        assert_eq!(c.ts, 1700000000000);
        assert_eq!(c.open, 100.5);
        assert_eq!(c.close, 100.8);
        assert_eq!(c.volume, 123.4);
        assert!(parse_kline(&Value::Null).is_none());
    }

    #[test]
    fn parse_rest_ticker() {
        let v: Value = serde_json::from_str(
            r#"{"symbol":"BTCUSDT","lastPrice":"64515.67","priceChangePercent":"-1.25","highPrice":"66000","lowPrice":"64000","volume":"1000","quoteVolume":"65000000"}"#,
        )
        .unwrap();
        let t = parse_ticker(&v, "priceChangePercent").unwrap();
        assert_eq!(t.symbol, "BTCUSDT");
        assert!((t.last - 64515.67).abs() < 1e-6);
        assert!((t.change_pct + 1.25).abs() < 1e-6);
    }

    #[test]
    fn mini_ticker_ws_event_is_parsed() {
        let (tx, rx) = std::sync::mpsc::channel();
        let msg = r#"{"stream":"btcusdt@miniTicker","data":{"e":"24hrMiniTicker","E":1700000000000,"s":"BTCUSDT","c":"100.0","o":"90.0","h":"105.0","l":"88.0","v":"10.5","q":"1000.0"}}"#;
        handle_text(msg, &tx);
        match rx.recv().unwrap() {
            StreamEvent::Ticker(t) => {
                assert_eq!(t.symbol, "BTCUSDT");
                assert!((t.last - 100.0).abs() < 1e-9);
                assert!((t.change_pct - 11.111111).abs() < 1e-4);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn kline_ws_event_is_parsed() {
        let (tx, rx) = std::sync::mpsc::channel();
        let msg = r#"{"stream":"btcusdt@kline_1m","data":{"e":"kline","E":1700000000000,"s":"BTCUSDT","k":{"t":1700000000000,"o":"100","h":"101","l":"99","c":"100.5","v":"12.5","x":false}}}"#;
        handle_text(msg, &tx);
        match rx.recv().unwrap() {
            StreamEvent::Kline {
                symbol,
                candle,
                closed,
            } => {
                assert_eq!(symbol, "BTCUSDT");
                assert_eq!(candle.ts, 1700000000000);
                assert!((candle.close - 100.5).abs() < 1e-9);
                assert!(!closed);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
