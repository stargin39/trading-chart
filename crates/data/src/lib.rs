//! Market data layer for RustChart.
//! Public market-data providers:
//!   * Binance Spot REST + WebSocket for crypto (no API key required)
//!   * EV Trading Labs yearly UTC OHLC archives for closed-year FX/metals/index data
//!   * ForexSB's public Dukascopy-backed gzip archives for M1 and recent history
//!   * Biquote REST + polling as a recent rolling-feed fallback
//! All historical sources used here are public and independent of broker credentials.

use rchart_core::{Candle, Timeframe};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

pub mod binance;
pub mod biquote;
pub mod bybit;
pub mod evtradelabs;
pub mod forexsb;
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
    /// Contract/lot specification when the venue publishes one. `None` means
    /// the market data source does not provide it; callers must not invent one.
    #[serde(default)]
    pub contract: Option<ContractSpec>,
}

/// Per-instrument contract details. Quantities are expressed in base units
/// (the asset being priced), while `contract_size` is the number of base units
/// represented by one contract/lot.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ContractSpec {
    pub contract_size: f64,
    pub tick_value: f64,
    pub min_qty: f64,
    pub source: String,
}

impl SymbolInfo {
    /// "BTC / USDT"
    pub fn pair_label(&self) -> String {
        format!("{} / {}", self.base, self.quote)
    }
    /// Contract specification for this symbol, or `None` when unavailable.
    ///
    /// Spot crypto uses a 1:1 contract with the venue's tick/step values.
    /// Forex, indices, commodities and stocks are left unspecified because
    /// their contract sizes depend on the broker/venue and are not published
    /// by the free data feed.
    pub fn contract_spec(&self) -> Option<ContractSpec> {
        if let Some(spec) = &self.contract {
            return Some(spec.clone());
        }
        if self.class == "crypto" {
            return Some(ContractSpec {
                contract_size: 1.0,
                tick_value: self.tick_size,
                min_qty: self.step_size,
                source: "spot".to_string(),
            });
        }
        None
    }
    /// Number of decimals implied by the tick size (e.g. 0.01 -> 2, 0.00000001 -> 8).
    pub fn price_decimals(&self) -> usize {
        decimals_from_tick(self.tick_size)
    }
    /// Ticker shown in tabs, watchlist and search (falls back to the canonical symbol).
    pub fn ticker(&self) -> &str {
        if self.ticker.is_empty() {
            &self.symbol
        } else {
            &self.ticker
        }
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
                    if self.exchange.is_empty() {
                        "Stocks".to_string()
                    } else {
                        self.exchange.clone()
                    }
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

/// Convert a contract/lot quantity to base units.
pub fn contracts_to_base(contracts: f64, contract_size: f64) -> f64 {
    if contracts.is_finite() && contract_size.is_finite() && contract_size > 0.0 {
        contracts * contract_size
    } else {
        f64::NAN
    }
}

/// Convert a base-unit quantity to contracts/lots.
pub fn base_to_contracts(qty: f64, contract_size: f64) -> f64 {
    if qty.is_finite() && contract_size.is_finite() && contract_size > 0.0 {
        qty / contract_size
    } else {
        f64::NAN
    }
}

/// Plan a position from a cash risk amount and a stop distance in quote price
/// units. Returns `(base_qty, contracts)` using `contract_size`.
pub fn plan_position_size(
    risk_cash: f64,
    stop_distance: f64,
    contract_size: f64,
) -> Option<(f64, f64)> {
    if !risk_cash.is_finite()
        || risk_cash <= 0.0
        || !stop_distance.is_finite()
        || stop_distance <= 0.0
    {
        return None;
    }
    let base_qty = risk_cash / stop_distance;
    let contracts = base_to_contracts(base_qty, contract_size);
    Some((base_qty, contracts))
}

/// Enforce the symbol's minimum order size in base units. A missing spec cannot
/// be enforced and is not a reason to invent a minimum.
pub fn validate_contract_qty(spec: Option<&ContractSpec>, qty_base: f64) -> Result<(), String> {
    let Some(spec) = spec else {
        return Ok(());
    };
    if !qty_base.is_finite() || qty_base <= 0.0 {
        return Err("Quantity must be a positive number".to_string());
    }
    if qty_base + 1e-12 < spec.min_qty {
        return Err(format!(
            "Quantity {} is below the minimum order size {}",
            rchart_core::fmt_qty(qty_base),
            rchart_core::fmt_qty(spec.min_qty)
        ));
    }
    Ok(())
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
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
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
    if candles.is_empty() {
        None
    } else {
        Some(candles)
    }
}

/// Refresh a candle cache without downloading the full history on every launch.
///
/// First launch downloads the requested history. Later launches only refresh the
/// cached tail: Binance backfills from the last cached candle, while Biquote's
/// latest-bars endpoint refreshes a small tail and merges it with local history.
pub fn fetch_klines_cached(
    symbol: &str,
    tf: Timeframe,
    limit: usize,
) -> Result<Vec<Candle>, String> {
    let Some(mut cached) = load_cached_klines(symbol, tf) else {
        return fetch_klines(symbol, tf, limit);
    };
    cached.sort_by_key(|c| c.ts);
    cached.dedup_by_key(|c| c.ts);
    let Some(last_ts) = cached.last().map(|c| c.ts) else {
        return fetch_klines(symbol, tf, limit);
    };

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(last_ts);
    let bar_ms = tf.as_secs().saturating_mul(1000).max(1);
    let is_crypto = symbol_info(symbol).is_crypto();
    // Binance kline streams keep crypto candles current between REST refreshes.
    // Biquote only streams tickers, not candles, so its cached OHLC bars must
    // still be refreshed even when the latest candle belongs to the current TF.
    if cached_crypto_tail_is_fresh(is_crypto, now, last_ts, bar_ms) {
        return Ok(merge_candle_cache(Vec::new(), cached, limit));
    }

    let fresh = if is_crypto {
        let start = refresh_start_ms(last_ts, now, bar_ms, 100_000);
        match binance::fetch_klines_range(symbol, tf, start, now, 100_000) {
            Ok(candles) => candles,
            Err(error) => {
                eprintln!("Using cached {symbol} candles after Binance refresh failed: {error}");
                Vec::new()
            }
        }
    } else {
        // Biquote currently exposes only a latest-bars endpoint, not start/end
        // pagination. Refresh the tail and preserve the older cached candles.
        match fetch_klines(symbol, tf, limit) {
            Ok(candles) => candles,
            Err(error) => {
                eprintln!(
                    "Using cached {symbol} candles after market-data refresh failed: {error}"
                );
                Vec::new()
            }
        }
    };

    Ok(merge_candle_cache(fresh, cached, limit))
}

/// Whether a recent cached candle tail can be reused without a REST refresh.
/// Only crypto has a live kline stream; other providers stream ticks only.
fn cached_crypto_tail_is_fresh(is_crypto: bool, now: i64, last_ts: i64, bar_ms: i64) -> bool {
    is_crypto && now.saturating_sub(last_ts) <= bar_ms.saturating_add(30_000)
}

/// Start timestamp for a cache-refresh backfill.
///
/// Normally the backfill starts at the last cached candle. After a very long
/// absence the gap can exceed the fetch cap, so the start is clamped forward
/// to the newest `max_candles - 1` bars: a capped response keeps its oldest
/// candles, so without this clamp the most recent data would be truncated
/// away and the chart would end in the middle of the gap.
fn refresh_start_ms(last_ts: i64, now: i64, bar_ms: i64, max_candles: usize) -> i64 {
    let span = (max_candles.max(2) as i64 - 1).saturating_mul(bar_ms);
    last_ts.max(now.saturating_sub(span))
}

/// Merge freshly downloaded candles into the local cache.
///
/// On a duplicate timestamp the freshly downloaded candle wins: the cached
/// copy is often a partial snapshot of a candle that was still forming when
/// the app last saved. Deduplication keeps the first of equal timestamps, so
/// `fresh` must come first after the stable sort. The result is trimmed to
/// `limit` candles, always keeping the newest.
fn merge_candle_cache(fresh: Vec<Candle>, cached: Vec<Candle>, limit: usize) -> Vec<Candle> {
    let mut merged = fresh;
    merged.extend(cached);
    merged.sort_by_key(|c| c.ts);
    merged.dedup_by_key(|c| c.ts);
    let keep = limit.max(1);
    if merged.len() > keep {
        let keep_from = merged.len() - keep;
        merged.drain(0..keep_from);
    }
    merged
}

static CATALOG: OnceLock<Vec<SymbolInfo>> = OnceLock::new();

fn inner_catalog() -> &'static Vec<SymbolInfo> {
    CATALOG
        .get_or_init(|| serde_json::from_str::<Vec<SymbolInfo>>(CATALOG_JSON).unwrap_or_default())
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
            (
                up.strip_suffix("USDC").unwrap_or(&up).to_string(),
                "USDC",
                "USDC",
            )
        };
        return SymbolInfo {
            symbol: up.clone(),
            ticker: up,
            base: base.clone(),
            quote: quote.to_string(),
            display: base.clone(),
            description: format!("{base} / {quote_name}"),
            tick_size: 0.01,
            step_size: 0.00001,
            provider: "binance".into(),
            class: "crypto".into(),
            exchange: "Binance".into(),
            contract: None,
        };
    }
    // Infer Forex only when the suffix is a recognized ISO currency code.
    // Unknown tickers remain OTHER rather than being mislabeled as FX pairs.
    const FX_QUOTES: &[&str] = &[
        "AED", "ARS", "AUD", "BDT", "BGN", "BHD", "BND", "BOB", "BRL", "BSD", "BZD", "CAD", "CHF",
        "CLP", "CNY", "COP", "CRC", "CZK", "DKK", "DOP", "DZD", "EGP", "EUR", "FJD", "GBP", "GHS",
        "GIP", "HKD", "HNL", "HTG", "HUF", "IDR", "ILS", "INR", "IQD", "IRR", "ISK", "JMD", "JOD",
        "JPY", "KES", "KGS", "KHR", "KWD", "KYD", "KZT", "LAK", "LBP", "LKR", "LRD", "LSL", "LYD",
        "MAD", "MDL", "MKD", "MMK", "MNT", "MOP", "MRU", "MUR", "MVR", "MWK", "MXN", "MYR", "MZN",
        "NAD", "NGN", "NIO", "NOK", "NPR", "NZD", "OMR", "PAB", "PEN", "PGK", "PHP", "PKR", "PLN",
        "PYG", "QAR", "RON", "RSD", "RUB", "SAR", "SBD", "SCR", "SDG", "SEK", "SGD", "SHP", "SLE",
        "SOS", "SRD", "SSP", "STN", "SVC", "SYP", "SZL", "THB", "TJS", "TMT", "TND", "TOP", "TRY",
        "TTD", "TWD", "TZS", "UAH", "UGX", "USD", "UYU", "UZS", "VES", "VND", "VUV", "WST", "XAF",
        "XCD", "XOF", "XPF", "YER", "ZAR", "ZMW", "ZWG",
    ];
    let quote = FX_QUOTES
        .iter()
        .copied()
        .find(|q| up.is_ascii() && up.len() == 6 && up.ends_with(q));
    let is_forex = quote.is_some();
    let base = if let Some(q) = quote {
        up[..up.len() - q.len()].to_string()
    } else {
        up.clone()
    };
    let quote = quote.unwrap_or("USD");
    SymbolInfo {
        symbol: up.clone(),
        ticker: up,
        base: base.clone(),
        quote: quote.to_string(),
        display: base.clone(),
        description: format!("{base} / {quote}"),
        tick_size: 0.01,
        step_size: 0.01,
        provider: "biquote".into(),
        class: if is_forex { "forex" } else { "other" }.into(),
        exchange: if is_forex { "FX" } else { "Biquote" }.into(),
        contract: None,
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

/// Fetch candles for an explicit UTC-millisecond range.
/// Crypto uses Binance date pagination. FX/metals/indices prefer the public
/// closed-year archive, then public Dukascopy-backed recent history, then Biquote.
/// Every source is independent of broker execution credentials.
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
    let info = symbol_info(symbol);
    if info.is_crypto() {
        match binance::fetch_klines_range(symbol, tf, start_ms, end_ms, max_candles) {
            Ok(candles) if crypto_range_covers(&candles, tf, start_ms, end_ms) => Ok(candles),
            binance_result => {
                let binance_error = match binance_result {
                    Ok(candles) => format!(
                        "Binance returned incomplete history ({} candles)",
                        candles.len()
                    ),
                    Err(error) => error,
                };
                bybit::fetch_klines_range(symbol, tf, start_ms, end_ms, max_candles)
                    .and_then(|candles| {
                        if crypto_range_covers(&candles, tf, start_ms, end_ms) {
                            eprintln!("Using Bybit Spot history for {symbol}; Binance range was unavailable or incomplete.");
                            Ok(candles)
                        } else {
                            Err(format!(
                                "Bybit returned incomplete history ({} candles)",
                                candles.len()
                            ))
                        }
                    })
                    .map_err(|bybit_error| {
                        format!("Binance: {binance_error}. Bybit Spot fallback: {bybit_error}")
                    })
            }
        }
    } else {
        fetch_public_market_range(symbol, tf, start_ms, end_ms, max_candles)
    }
}

/// Check that a crypto provider returned both ends of a requested range.
/// Weekly/monthly bars may begin after the exact start timestamp because the
/// request can fall inside a calendar bucket; the tail may be a forming bar.
fn crypto_range_covers(candles: &[Candle], tf: Timeframe, start_ms: i64, end_ms: i64) -> bool {
    let Some(first) = candles.first().map(|c| c.ts) else {
        return false;
    };
    let Some(last) = candles.last().map(|c| c.ts) else {
        return false;
    };
    let bar_ms = tf.as_secs().saturating_mul(1000);
    let start_tolerance = if matches!(tf, Timeframe::W1 | Timeframe::MN1) {
        bar_ms
    } else {
        0
    };
    first <= start_ms.saturating_add(start_tolerance)
        && last.saturating_add(bar_ms.saturating_mul(2)) >= end_ms
}

const ARCHIVE_GAP_TOLERANCE_MS: i64 = 8 * 86_400_000;

/// Recent feeds return only complete buckets, so the newest weekly/monthly
/// candle is the start of the last closed bucket. That start can be up to one
/// bucket width plus the forming bucket's age before the requested end.
fn recent_tail_tolerance(tf: Timeframe) -> i64 {
    match tf {
        Timeframe::MN1 => 62 * 86_400_000,
        Timeframe::W1 => 14 * 86_400_000,
        _ => 3 * 86_400_000,
    }
}

fn validate_recent_tail(candles: &[Candle], end_ms: i64, tf: Timeframe) -> Result<(), String> {
    let last = candles
        .last()
        .map(|c| c.ts)
        .ok_or("Recent provider returned no candles")?;
    if end_ms.saturating_sub(last) > recent_tail_tolerance(tf) {
        return Err(format!(
            "Recent feed ends at {}, too far before the requested end",
            rchart_core::fmt_utc_date(last)
        ));
    }
    Ok(())
}

fn validate_recent_start(candles: &[Candle], start_ms: i64, tf: Timeframe) -> Result<(), String> {
    let first = candles
        .first()
        .map(|c| c.ts)
        .ok_or("Recent provider returned no candles")?;
    let limit = match tf {
        Timeframe::W1 | Timeframe::MN1 => start_ms,
        Timeframe::D1 => start_ms + 5 * 86_400_000,
        _ => start_ms + 3 * 86_400_000,
    };
    if first > limit {
        return Err(format!(
            "Recent feed starts at {}, leaving a gap after the requested start",
            rchart_core::fmt_utc_date(first)
        ));
    }
    Ok(())
}

/// Combine historical and recent segments in timestamp order. A bucket present
/// in both segments is taken from the recent feed, which is built from the
/// currently complete source data rather than an archive snapshot.
fn merge_history_with_recent(historical: Vec<Candle>, recent: Vec<Candle>) -> Vec<Candle> {
    let mut by_ts: BTreeMap<i64, Candle> = BTreeMap::new();
    for candle in historical {
        by_ts.insert(candle.ts, candle);
    }
    for candle in recent {
        by_ts.insert(candle.ts, candle);
    }
    by_ts.into_values().collect()
}

fn validate_recent_segment(
    candles: &[Candle],
    cutoff_ms: i64,
    end_ms: i64,
    tf: Timeframe,
) -> Result<(), String> {
    let first = candles
        .first()
        .map(|c| c.ts)
        .ok_or("Recent provider returned no candles")?;
    if first > cutoff_ms + ARCHIVE_GAP_TOLERANCE_MS {
        return Err(format!(
            "Recent feed starts at {}, leaving a gap after the closed-year archive",
            rchart_core::fmt_utc_date(first)
        ));
    }
    validate_recent_tail(candles, end_ms, tf)
}

fn fetch_public_market_range(
    symbol: &str,
    tf: Timeframe,
    start_ms: i64,
    end_ms: i64,
    max_candles: usize,
) -> Result<Vec<Candle>, String> {
    let cutoff_ms = evtradelabs::archive_end_exclusive_ms();

    // A range wholly inside a closed year prefers the deep UTC archive. M1 is
    // account-only at that provider, so ForexSB is tried next for recent M1.
    if end_ms <= cutoff_ms {
        return evtradelabs::fetch_klines_range(symbol, tf, start_ms, end_ms, max_candles)
            .or_else(|archive_error| {
                forexsb::fetch_klines_range(symbol, tf, start_ms, end_ms, max_candles)
                    .map_err(|recent_error| format!(
                        "Historical archive: {archive_error}. Dukascopy recent archive: {recent_error}"
                    ))
            });
    }

    // Current-year-only ranges use the public Dukascopy file, then Biquote's
    // rolling feed if the requested dates are outside that file's retention.
    if start_ms >= cutoff_ms {
        let candles = forexsb::fetch_klines_range(symbol, tf, start_ms, end_ms, max_candles)
            .or_else(|archive_error| {
                biquote::fetch_klines_range(symbol, tf, start_ms, end_ms, max_candles).map_err(
                    |rolling_error| {
                        format!(
                        "Dukascopy archive: {archive_error}. Biquote rolling feed: {rolling_error}"
                    )
                    },
                )
            })?;
        validate_recent_start(&candles, start_ms, tf)?;
        validate_recent_tail(&candles, end_ms, tf)?;
        return Ok(candles);
    }

    // Cross-year ranges combine the public closed-year archive with the current
    // no-login Dukascopy feed. This avoids silently omitting the current year.
    match evtradelabs::fetch_klines_range(symbol, tf, start_ms, cutoff_ms, max_candles) {
        Ok(historical) => {
            if historical.len() >= max_candles {
                return Err(format!(
                    "Closed-year archive already exceeds the backtest candle limit ({max_candles}); shorten the range or use a higher timeframe."
                ));
            }
            let remaining = max_candles - historical.len();
            let recent = forexsb::fetch_klines_range(
                symbol, tf, cutoff_ms, end_ms, remaining
            )
            .or_else(|archive_error| {
                biquote::fetch_klines_range(symbol, tf, cutoff_ms, end_ms, remaining)
                    .map_err(|rolling_error| format!(
                        "Dukascopy current-year archive: {archive_error}. Biquote rolling feed: {rolling_error}"
                    ))
            })?;
            validate_recent_segment(&recent, cutoff_ms, end_ms, tf)?;
            let historical = merge_history_with_recent(historical, recent);
            if historical.len() > max_candles {
                return Err(format!(
                    "Combined historical range exceeds the backtest candle limit of {max_candles}"
                ));
            }
            Ok(historical)
        }
        Err(archive_error) => {
            // The archive may not carry this symbol/timeframe as far back as
            // requested. A single Dukascopy file can still cover the whole range.
            let candles = forexsb::fetch_klines_range(symbol, tf, start_ms, end_ms, max_candles)
                .or_else(|recent_error| {
                    biquote::fetch_klines_range(symbol, tf, start_ms, end_ms, max_candles)
                        .map_err(|rolling_error| format!(
                            "Public historical archive: {archive_error}. Dukascopy archive: {recent_error}. Biquote: {rolling_error}"
                        ))
                })?;
            validate_recent_start(&candles, start_ms, tf)?;
            validate_recent_tail(&candles, end_ms, tf)?;
            Ok(candles)
        }
    }
}

/// Fetch rolling tickers, routing each symbol to the right provider.
pub fn fetch_tickers(symbols: &[String]) -> Result<Vec<Ticker>, String> {
    if symbols.is_empty() {
        return Ok(Vec::new());
    }
    let (crypto, other): (Vec<String>, Vec<String>) = symbols
        .iter()
        .cloned()
        .partition(|s| symbol_info(s).is_crypto());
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
    let crypto_watch: Vec<String> = watch
        .iter()
        .filter(|s| symbol_info(s).is_crypto())
        .cloned()
        .collect();
    let bq_watch: Vec<String> = watch
        .iter()
        .filter(|s| !symbol_info(s).is_crypto())
        .cloned()
        .collect();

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
        handles.push(biquote::spawn_stream(
            Some((symbol.clone(), tf)),
            all_bq,
            tx.clone(),
        ));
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
    fn crypto_range_coverage_accounts_for_calendar_bucket_alignment() {
        let start = 1_000_000_000_000i64;
        let end = start + 300 * Timeframe::W1.as_secs() * 1000;
        assert!(crypto_range_covers(
            &[candle(start + 6 * 86_400_000, 1.0), candle(end, 2.0)],
            Timeframe::W1,
            start,
            end
        ));
        assert!(!crypto_range_covers(
            &[candle(start + 8 * 86_400_000, 1.0), candle(end, 2.0)],
            Timeframe::W1,
            start,
            end
        ));
        assert!(!crypto_range_covers(
            &[candle(start + 1, 1.0), candle(end, 2.0)],
            Timeframe::H1,
            start,
            end
        ));
        assert!(!crypto_range_covers(
            &[candle(start, 1.0), candle(end - 3 * 3_600_000, 2.0)],
            Timeframe::H1,
            start,
            end
        ));
    }

    #[test]
    fn only_crypto_with_live_klines_skips_a_recent_rest_refresh() {
        assert!(cached_crypto_tail_is_fresh(
            true, 1_000_000, 970_000, 60_000
        ));
        assert!(!cached_crypto_tail_is_fresh(
            false, 1_000_000, 970_000, 60_000
        ));
        assert!(!cached_crypto_tail_is_fresh(
            true, 1_000_000, 900_000, 60_000
        ));
    }

    fn candle(ts: i64, close: f64) -> Candle {
        Candle {
            ts,
            open: close,
            high: close,
            low: close,
            close,
            volume: 1.0,
        }
    }

    #[test]
    fn cache_merge_prefers_fresh_candles_on_duplicate_timestamps() {
        // The cached candle is a partial snapshot saved while the candle was
        // still forming; the fresh download holds the completed candle.
        let cached = vec![candle(100, 1.0), candle(101, 1.1)];
        let fresh = vec![candle(100, 1.2), candle(102, 1.3)];
        let merged = merge_candle_cache(fresh, cached, 100);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].ts, 100);
        assert_eq!(
            merged[0].close, 1.2,
            "fresh candle must win on duplicate ts"
        );
    }

    #[test]
    fn recent_tail_validation_accepts_last_closed_bucket_and_rejects_stale_feed() {
        let candle_at = |y, m, d| Candle {
            ts: rchart_core::ymd_to_ts(y, m, d),
            ..candle(0, 1.0)
        };
        // Weekly: end Tuesday 29 Dec 2026. The week of 28 Dec is still
        // forming, so 21 Dec is the newest complete weekly candle.
        let end = rchart_core::ymd_to_ts(2026, 12, 30);
        assert!(validate_recent_tail(&[candle_at(2026, 12, 21)], end, Timeframe::W1).is_ok());
        assert!(validate_recent_tail(&[candle_at(2026, 12, 14)], end, Timeframe::W1).is_err());
        // Monthly: November 2026 is the newest complete month on 29 Dec.
        assert!(validate_recent_tail(&[candle_at(2026, 11, 1)], end, Timeframe::MN1).is_ok());
        assert!(validate_recent_tail(&[candle_at(2026, 10, 1)], end, Timeframe::MN1).is_err());
        // Worst case for a complete-only monthly feed: just before the next
        // month boundary, the newest closed bucket is two calendar starts back.
        let almost_sep = rchart_core::ymd_to_ts(2026, 9, 1) - 2;
        assert!(validate_recent_tail(&[candle_at(2026, 7, 1)], almost_sep, Timeframe::MN1).is_ok());
        assert!(
            validate_recent_tail(&[candle_at(2026, 6, 1)], almost_sep, Timeframe::MN1).is_err()
        );
        // Snapshot staleness for intraday feeds is still rejected quickly.
        let now = rchart_core::ymd_to_ts(2026, 12, 29) + 12 * 3_600_000;
        assert!(validate_recent_tail(
            &[Candle {
                ts: now - 4 * 86_400_000,
                ..candle(0, 1.0)
            }],
            now,
            Timeframe::H1
        )
        .is_err());
    }

    #[test]
    fn recent_segment_wins_on_duplicate_boundary_buckets() {
        let historical = vec![candle(100, 1.0), candle(200, 2.0)];
        let recent = vec![candle(200, 9.0), candle(300, 3.0)];
        let merged = merge_history_with_recent(historical, recent);
        assert_eq!(
            merged.iter().map(|c| c.ts).collect::<Vec<_>>(),
            vec![100, 200, 300]
        );
        assert_eq!(merged[1].close, 9.0);
    }

    #[test]
    fn cache_merge_trims_to_limit_keeping_newest() {
        let cached = vec![candle(1, 1.0), candle(2, 2.0)];
        let fresh = vec![candle(3, 3.0), candle(4, 4.0)];
        let merged = merge_candle_cache(fresh, cached, 2);
        assert_eq!(merged.iter().map(|c| c.ts).collect::<Vec<_>>(), vec![3, 4]);
    }

    #[test]
    fn refresh_start_bounds_backfill_window_so_newest_survive_truncation() {
        let bar_ms = 60_000i64;
        let now = 1_000_000_000_000i64;
        // Short absence: backfill from the last cached candle, unchanged.
        let last_ts = now - 500 * bar_ms;
        assert_eq!(refresh_start_ms(last_ts, now, bar_ms, 100_000), last_ts);
        // Very long absence (500k bars back): clamp forward so the capped
        // fetch keeps the newest candles instead of truncating them away.
        let ancient = now - 500_000 * bar_ms;
        let start = refresh_start_ms(ancient, now, bar_ms, 100_000);
        assert_eq!(start, now - 99_999 * bar_ms);
        assert!(start > ancient);
    }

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
        for s in [
            "EURUSD", "GBPUSD", "USDJPY", "AAPL", "NVDA", "MSFT", "TSLA", "USTEC", "US500",
            "XAUUSD", "USOIL", "BTCUSDT",
        ] {
            let info = all
                .iter()
                .find(|x| x.symbol == s)
                .unwrap_or_else(|| panic!("missing {s}"));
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
    fn crypto_contract_spec_is_one_to_one() {
        let s = symbol_info("BTCUSDT");
        let spec = s.contract_spec().expect("crypto spot spec");
        assert_eq!(spec.contract_size, 1.0);
        assert_eq!(spec.tick_value, s.tick_size);
        assert_eq!(spec.min_qty, s.step_size);
        assert_eq!(spec.source, "spot");
    }

    #[test]
    fn non_crypto_contract_specs_are_missing_not_fabricated() {
        for sym in ["EURUSD", "XAUUSD", "AAPL", "US500"] {
            assert!(
                symbol_info(sym).contract_spec().is_none(),
                "{sym} should not invent a contract specification"
            );
        }
    }

    #[test]
    fn forex_quote_currencies_include_cny_krw() {
        let cny = symbol_info("usdcny");
        assert_eq!(cny.base, "USD");
        assert_eq!(cny.quote, "CNY");
        assert_eq!(cny.class, "forex");
        let krw = symbol_info("usdkrw");
        assert_eq!(krw.base, "USD");
        assert_eq!(krw.quote, "KRW");
        assert_eq!(krw.class, "forex");
    }

    #[test]
    fn contract_quantity_helpers_and_validation() {
        let spec = ContractSpec {
            contract_size: 100.0,
            tick_value: 1.0,
            min_qty: 100.0,
            source: "test".into(),
        };
        assert_eq!(contracts_to_base(1.5, 100.0), 150.0);
        assert_eq!(base_to_contracts(150.0, 100.0), 1.5);
        let (base, contracts) = plan_position_size(100.0, 5.0, 100.0).unwrap();
        assert_eq!(base, 20.0);
        assert_eq!(contracts, 0.2);
        assert!(validate_contract_qty(Some(&spec), 100.0).is_ok());
        assert!(validate_contract_qty(Some(&spec), 99.9).is_err());
        assert!(validate_contract_qty(None, 1.0).is_ok());
        assert!(plan_position_size(100.0, 0.0, 1.0).is_none());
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
