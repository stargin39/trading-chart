//! Market data layer for RustChart.
//! Free public providers only:
//!   * Binance Spot REST + WebSocket for crypto (no API key required)
//!   * Biquote REST + polling for forex, indices, commodities and stocks (no API key)
//! Clean-room implementation; no code or assets from any commercial terminal.

use rchart_core::{Candle, Timeframe};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

pub mod binance;
pub mod biquote;
pub use binance::StreamEvent;

/// Raw catalog embedded at compile time (symbol, ticker, names, tick size, provider…).
const CATALOG_JSON: &str = include_str!("catalog.json");

fn default_provider() -> String {
    "binance".to_string()
}
fn default_class() -> String {
    "crypto".to_string()
}

/// Basic instrument metadata used by search, the legend and the watchlist.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SymbolInfo {
    /// Canonical provider symbol (e.g. "BTCUSDT", "EURUSD", "AAPL").
    pub symbol: String,
    /// Short ticker shown in the UI (e.g. "BTCUSDT", "EURUSD", "AAPL").
    #[serde(default)]
    pub ticker: String,
    pub base: String,
    pub quote: String,
    /// Human readable asset name, e.g. "Bitcoin".
    pub display: String,
    /// "Bitcoin / TetherUS"-style description.
    pub description: String,
    /// Minimum price increment quoted by the venue (used for decimals).
    #[serde(alias = "tick")]
    pub tick_size: f64,
    /// Minimum quantity increment quoted by the venue.
    #[serde(alias = "step")]
    pub step_size: f64,
    /// Market-data provider: "binance" or "biquote".
    #[serde(default = "default_provider")]
    pub provider: String,
    /// Asset class: "crypto", "forex", "indices", "stocks", "commodities".
    #[serde(default = "default_class")]
    pub class: String,
    /// Venue / exchange label ("Binance", "FX", "NASDAQ", "NYSE", "INDEX", "COMEX"…).
    #[serde(default)]
    pub exchange: String,
}

impl SymbolInfo {
    /// "BTC / USDT"
    pub fn pair_label(&self) -> String {
        format!("{} / {}", self.base, self.quote)
    }
    /// Number of decimals implied by the tick size (e.g. 0.01 -> 2, 0.00000001 -> 8).
    pub fn price_decimals(&self) -> usize {
        decimals_from_tick(self.tick_size)
    }
    /// Ticker shown in tabs, watchlist and search (falls back to the canonical symbol).
    pub fn ticker(&self) -> &str {
        if self.ticker.is_empty() { &self.symbol } else { &self.ticker }
    }
    pub fn is_crypto(&self) -> bool {
        self.provider == "binance"
    }
    /// Display label for the venue (e.g. "Binance Spot", "Biquote · FX").
    pub fn venue_label(&self) -> String {
        if self.is_crypto() {
            "Binance Spot".to_string()
        } else {
            let ex = match self.class.as_str() {
                "forex" => "FX".to_string(),
                "indices" => "Indices".to_string(),
                "stocks" => {
                    if self.exchange.is_empty() { "Stocks".to_string() } else { self.exchange.clone() }
                }
                "commodities" => "Commodities".to_string(),
                _ => self.exchange.clone(),
            };
            format!("Biquote · {ex}")
        }
    }
    /// Short exchange tag for the chart legend ("Binance", "FX", "NASDAQ"…).
    pub fn exchange_tag(&self) -> String {
        if self.is_crypto() {
            "Binance".to_string()
        } else if self.exchange.is_empty() {
            match self.class.as_str() {
                "forex" => "FX".to_string(),
                "indices" => "INDEX".to_string(),
                "commodities" => "FUTURES".to_string(),
                _ => "STOCKS".to_string(),
            }
        } else {
            self.exchange.clone()
        }
    }
    /// Uppercase section title used by the watchlist and search dialog.
    pub fn class_heading(&self) -> &'static str {
        match self.class.as_str() {
            "stocks" => "STOCKS",
            "indices" => "INDICES",
            "commodities" => "FUTURES",
            "forex" => "FOREX",
            "crypto" => "CRYPTO",
            _ => "OTHER",
        }
    }
    /// Human readable class name for filter chips.
    pub fn class_name(&self) -> &'static str {
        match self.class.as_str() {
            "stocks" => "Stocks",
            "indices" => "Indices",
            "commodities" => "Futures",
            "forex" => "Forex",
            "crypto" => "Crypto",
            _ => "Other",
        }
    }
}

pub fn decimals_from_tick(tick: f64) -> usize {
    if !tick.is_finite() || tick <= 0.0 {
        return 2;
    }
    let d = -tick.log10();
    let r = d.round();
    if (d - r).abs() < 1e-6 {
        r.clamp(0.0, 10.0) as usize
    } else {
        (d.ceil()).clamp(0.0, 10.0) as usize
    }
}

/// Rolling 24h statistics for one symbol.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Ticker {
    pub symbol: String,
    pub last: f64,
    /// Percent change over the session/day (e.g. -1.85 means -1.85%).
    pub change_pct: f64,
    pub high: f64,
    pub low: f64,
    /// Base asset volume.
    pub volume: f64,
    /// Quote asset volume.
    pub quote_volume: f64,
}

/// Base directory for user data. `$XDG_DATA_HOME/rustchart` or `~/.local/share/rustchart`.
pub fn data_dir() -> PathBuf {
    if let Ok(x) = std::env::var("XDG_DATA_HOME") {
        if !x.is_empty() {
            return PathBuf::from(x).join("rustchart");
        }
    }
    home_dir().join(".local/share/rustchart")
}

/// Base directory for configuration. `$XDG_CONFIG_HOME/rustchart` or `~/.config/rustchart`.
pub fn config_dir() -> PathBuf {
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
        if !x.is_empty() {
            return PathBuf::from(x).join("rustchart");
        }
    }
    home_dir().join(".config/rustchart")
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

/// Directory used for cached candles.
pub fn cache_dir() -> PathBuf {
    data_dir().join("cache")
}

fn cache_file(symbol: &str, tf: Timeframe) -> PathBuf {
    let safe: String = symbol
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' })
        .collect();
    cache_dir().join(format!("klines_{}_{}.json", safe, tf.label()))
}

/// Persist candles to the local disk cache. Best effort.
pub fn save_cached_klines(symbol: &str, tf: Timeframe, candles: &[Candle]) -> Result<(), String> {
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cache dir: {e}"))?;
    let path = cache_file(symbol, tf);
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec(candles).map_err(|e| format!("encode cache: {e}"))?;
    std::fs::write(&tmp, data).map_err(|e| format!("write cache: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("rename cache: {e}"))?;
    Ok(())
}

/// Load candles from the local disk cache if present.
pub fn load_cached_klines(symbol: &str, tf: Timeframe) -> Option<Vec<Candle>> {
    let path = cache_file(symbol, tf);
    let data = std::fs::read(path).ok()?;
    let candles: Vec<Candle> = serde_json::from_slice(&data).ok()?;
    if candles.is_empty() { None } else { Some(candles) }
}

static CATALOG: OnceLock<Vec<SymbolInfo>> = OnceLock::new();

fn inner_catalog() -> &'static Vec<SymbolInfo> {
    CATALOG.get_or_init(|| serde_json::from_str::<Vec<SymbolInfo>>(CATALOG_JSON).unwrap_or_default())
}

/// Offline instrument catalogue: crypto (Binance Spot) + forex, indices,
/// commodities and stocks (Biquote). Order: curated popular first per class.
pub fn catalog() -> &'static [SymbolInfo] {
    inner_catalog().as_slice()
}

/// Default watchlist, TradingView-style: a spread across stocks, indices,
/// futures, forex and crypto.
pub fn default_watchlist() -> Vec<SymbolInfo> {
    [
        "AAPL", "NVDA", "TSLA", "USTEC", "US500", "XAUUSD", "USOIL", "EURUSD", "GBPUSD", "USDJPY",
        "BTCUSDT", "ETHUSDT",
    ]
    .iter()
    .filter_map(|s| catalog().iter().find(|x| x.symbol == *s).cloned())
    .collect()
}

/// Find a symbol's metadata. Falls back to a generic entry for unknown but
/// well-formed symbols (e.g. a new Binance listing not yet in the catalogue).
pub fn symbol_info(symbol: &str) -> SymbolInfo {
    let up = symbol.to_ascii_uppercase();
    if let Some(s) = catalog().iter().find(|s| s.symbol == up) {
        return s.clone();
    }
    if up.ends_with("USDT") || up.ends_with("USDC") {
        let (base, quote, quote_name) = if let Some(base) = up.strip_suffix("USDT") {
            (base.to_string(), "USDT", "TetherUS")
        } else {
            (up.strip_suffix("USDC").unwrap_or(&up).to_string(), "USDC", "USDC")
        };
        return SymbolInfo {
            symbol: up.clone(), ticker: up, base: base.clone(), quote: quote.to_string(),
            display: base.clone(), description: format!("{base} / {quote_name}"),
            tick_size: 0.01, step_size: 0.00001, provider: "binance".into(),
            class: "crypto".into(), exchange: "Binance".into(),
        };
    }
    // Infer Forex only when the suffix is a recognized ISO currency code.
    // Unknown tickers remain OTHER rather than being mislabeled as FX pairs.
    let quote = ["USD", "EUR", "GBP", "JPY", "CHF", "CAD", "AUD", "NZD", "SGD", "HKD", "NOK", "SEK", "MXN", "ZAR", "TRY", "PLN", "HUF", "CZK", "CNH"].iter()
        .find(|q| up.is_ascii() && up.len() == 6 && up.ends_with(*q)).copied();
    let is_forex = quote.is_some();
    let base = if let Some(q) = quote { up[..up.len() - q.len()].to_string() } else { up.clone() };
    let quote = quote.unwrap_or("USD");
    SymbolInfo {
        symbol: up.clone(), ticker: up, base: base.clone(), quote: quote.to_string(),
        display: base.clone(), description: format!("{base} / {quote}"),
        tick_size: 0.01, step_size: 0.01, provider: "biquote".into(),
        class: if is_forex { "forex" } else { "other" }.into(),
        exchange: if is_forex { "FX" } else { "Biquote" }.into(),
    }
}

/// Search the catalogue by ticker, symbol, display name or description (case-insensitive).
pub fn search_symbols(query: &str) -> Vec<SymbolInfo> {
    let q = query.trim().to_ascii_uppercase();
    let all = catalog();
    if q.is_empty() {
        return all.to_vec();
    }
    let mut scored: Vec<(u8, SymbolInfo)> = Vec::new();
    for s in all {
        let sym_up = s.symbol.to_ascii_uppercase();
        let tick_up = s.ticker().to_ascii_uppercase();
        let base_up = s.base.to_ascii_uppercase();
        let name_up = s.display.to_ascii_uppercase();
        let desc_up = s.description.to_ascii_uppercase();
        let score = if sym_up == q || tick_up == q || base_up == q {
            0
        } else if sym_up.starts_with(&q) || tick_up.starts_with(&q) || base_up.starts_with(&q) {
            1
        } else if name_up.starts_with(&q) || desc_up.starts_with(&q) {
            2
        } else if sym_up.contains(&q) || name_up.contains(&q) || desc_up.contains(&q) {
            3
        } else {
            continue;
        };
        scored.push((score, s.clone()));
    }
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| class_rank(&a.1.class).cmp(&class_rank(&b.1.class)))
            .then_with(|| a.1.symbol.cmp(&b.1.symbol))
    });
    scored.into_iter().map(|(_, s)| s).collect()
}

fn class_rank(c: &str) -> u8 {
    match c {
        "stocks" => 0,
        "indices" => 1,
        "commodities" => 2,
        "forex" => 3,
        "crypto" => 4,
        _ => 5,
    }
}

/// Rank used for section ordering in the watchlist and quick search.
pub fn class_order(c: &str) -> u8 {
    class_rank(c)
}

// ---------------------------------------------------------------------------
// Provider routing
// ---------------------------------------------------------------------------

/// Fetch candles from the provider that serves `symbol`.
pub fn fetch_klines(symbol: &str, tf: Timeframe, limit: usize) -> Result<Vec<Candle>, String> {
    if symbol_info(symbol).is_crypto() {
        binance::fetch_klines(symbol, tf, limit)
    } else {
        biquote::fetch_klines(symbol, tf, limit)
    }
}

/// Fetch rolling tickers, routing each symbol to the right provider.
pub fn fetch_tickers(symbols: &[String]) -> Result<Vec<Ticker>, String> {
    if symbols.is_empty() {
        return Ok(Vec::new());
    }
    let (crypto, other): (Vec<String>, Vec<String>) =
        symbols.iter().cloned().partition(|s| symbol_info(s).is_crypto());
    let mut out: Vec<Ticker> = Vec::new();
    let mut first_err: Option<String> = None;
    if !crypto.is_empty() {
        match binance::fetch_tickers(&crypto) {
            Ok(v) => out.extend(v),
            Err(e) => first_err = Some(e),
        }
    }
    if !other.is_empty() {
        match biquote::fetch_tickers(&other) {
            Ok(v) => out.extend(v),
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(e) = first_err {
            return Err(e);
        }
    }
    Ok(out)
}

/// Handle to one or more background market-data streams. Dropping it signals all
/// workers to stop without blocking the UI thread.
pub struct StreamHandle {
    inner: Vec<binance::StreamHandle>,
}

impl StreamHandle {
    pub fn stop(&mut self) {
        for h in &mut self.inner {
            h.stop();
        }
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        for h in &mut self.inner {
            h.signal_stop();
        }
    }
}

/// Spawn streaming for the active symbol plus watchlist quotes. Crypto symbols go
/// through Binance's WebSocket; everything else uses the Biquote polling stream.
pub fn spawn_stream(
    symbol: String,
    tf: Timeframe,
    watch: Vec<String>,
    tx: Sender<StreamEvent>,
) -> StreamHandle {
    let active_info = symbol_info(&symbol);
    let mut handles: Vec<binance::StreamHandle> = Vec::new();
    let crypto_watch: Vec<String> = watch.iter().filter(|s| symbol_info(s).is_crypto()).cloned().collect();
    let bq_watch: Vec<String> = watch.iter().filter(|s| !symbol_info(s).is_crypto()).cloned().collect();

    if active_info.is_crypto() {
        let mut w = crypto_watch.clone();
        w.retain(|s| !s.eq_ignore_ascii_case(&symbol));
        handles.push(binance::spawn_stream(symbol.clone(), tf, w, tx.clone()));
        if !bq_watch.is_empty() {
            handles.push(biquote::spawn_stream(None, bq_watch, tx.clone()));
        }
    } else {
        let mut all_bq = bq_watch.clone();
        if !all_bq.iter().any(|s| s.eq_ignore_ascii_case(&symbol)) {
            all_bq.insert(0, symbol.clone());
        }
        handles.push(biquote::spawn_stream(Some((symbol.clone(), tf)), all_bq, tx.clone()));
        // Still stream crypto watchlist quotes over the Binance WebSocket.
        if let Some(first) = crypto_watch.first() {
            let mut w = crypto_watch.clone();
            w.retain(|s| s != first);
            handles.push(binance::spawn_stream(first.clone(), tf, w, tx.clone()));
        }
    }
    StreamHandle { inner: handles }
}

/// Formats a symbol's display name for the chart legend, e.g. "Bitcoin / TetherUS".
pub fn legend_subtitle(symbol: &str) -> String {
    symbol_info(symbol).description
}

/// All distinct asset classes present in the catalogue, in display order.
pub fn asset_classes() -> Vec<(&'static str, &'static str)> {
    vec![
        ("stocks", "Stocks"),
        ("indices", "Indices"),
        ("commodities", "Futures"),
        ("forex", "Forex"),
        ("crypto", "Crypto"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_unique_symbols() {
        let all = catalog();
        assert!(all.len() >= 40);
        let mut syms: Vec<&str> = all.iter().map(|s| s.symbol.as_str()).collect();
        syms.sort();
        syms.dedup();
        assert_eq!(syms.len(), all.len());
    }

    #[test]
    fn catalog_covers_forex_nasdaq_and_indices() {
        let all = catalog();
        for s in ["EURUSD", "GBPUSD", "USDJPY", "AAPL", "NVDA", "MSFT", "TSLA", "USTEC", "US500", "XAUUSD", "USOIL", "BTCUSDT"] {
            let info = all.iter().find(|x| x.symbol == s).unwrap_or_else(|| panic!("missing {s}"));
            assert!(!info.ticker().is_empty());
        }
        let n_forex = all.iter().filter(|s| s.class == "forex").count();
        assert!(n_forex > 100, "forex count {n_forex}");
        let n_stocks = all.iter().filter(|s| s.class == "stocks").count();
        assert!(n_stocks > 200, "stock count {n_stocks}");
    }

    #[test]
    fn routing_picks_provider_by_class() {
        assert!(symbol_info("BTCUSDT").is_crypto());
        assert!(symbol_info("ETHUSDT").is_crypto());
        assert!(!symbol_info("EURUSD").is_crypto());
        assert!(!symbol_info("AAPL").is_crypto());
        assert_eq!(symbol_info("EURUSD").provider, "biquote");
        assert_eq!(symbol_info("USTEC").class, "indices");
        assert_eq!(symbol_info("nvda").symbol, "NVDA");
        assert_eq!(symbol_info("NVDA").ticker(), "NVDA");
    }

    #[test]
    fn search_ranks_exact_first() {
        let r = search_symbols("btc");
        assert_eq!(r.first().map(|s| s.symbol.as_str()), Some("BTCUSDT"));
        let r = search_symbols("eurusd");
        assert_eq!(r.first().map(|s| s.symbol.as_str()), Some("EURUSD"));
        let r = search_symbols("apple");
        assert_eq!(r.first().map(|s| s.symbol.as_str()), Some("AAPL"));
        assert!(search_symbols("zzzznot").is_empty());
    }

    #[test]
    fn decimals_from_tick_works() {
        assert_eq!(decimals_from_tick(0.01), 2);
        assert_eq!(decimals_from_tick(0.00000001), 8);
        assert_eq!(decimals_from_tick(0.0), 2);
    }

    #[test]
    fn unknown_symbol_falls_back() {
        let s = symbol_info("foousdt");
        assert_eq!(s.symbol, "FOOUSDT");
        assert_eq!(s.base, "FOO");
        let fx = symbol_info("zzzeur");
        assert_eq!(fx.provider, "biquote");
        assert_eq!(fx.base, "ZZZ");
        assert_eq!(fx.quote, "EUR");
        let usdc = symbol_info("btcusdc");
        assert_eq!(usdc.base, "BTC");
        assert_eq!(usdc.quote, "USDC");
        assert!(usdc.is_crypto());
        let unknown = symbol_info("abcdef");
        assert_eq!(unknown.class, "other");
        assert_eq!(unknown.base, "ABCDEF");
    }

    #[test]
    fn default_watchlist_spans_asset_classes() {
        let wl = default_watchlist();
        assert!(wl.iter().any(|s| s.class == "forex"));
        assert!(wl.iter().any(|s| s.class == "stocks"));
        assert!(wl.iter().any(|s| s.class == "indices"));
        assert!(wl.iter().any(|s| s.class == "crypto"));
    }
}
