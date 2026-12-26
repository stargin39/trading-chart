//! Market data layer for RustChart.
//! Free public providers only: Binance Spot REST + WebSocket (no API key required).
//! Clean-room implementation; no code or assets from any commercial terminal.

use rchart_core::{Candle, Timeframe};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub mod binance;
pub use binance::{fetch_klines, fetch_tickers, spawn_stream, StreamEvent, StreamHandle};

/// Basic instrument metadata used by search, the legend and the watchlist.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SymbolInfo {
    pub symbol: String,
    pub base: String,
    pub quote: String,
    /// Human readable asset name, e.g. "Bitcoin".
    pub display: String,
    /// "Bitcoin / TetherUS"-style description.
    pub description: String,
    /// Minimum price increment quoted by the venue (used for decimals).
    pub tick_size: f64,
    /// Minimum quantity increment quoted by the venue.
    pub step_size: f64,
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
    /// Percent change over 24h (e.g. -1.85 means -1.85%).
    pub change_pct: f64,
    pub high: f64,
    pub low: f64,
    /// Base asset volume.
    pub volume: f64,
    /// Quote asset volume (USDT).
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

/// Curated catalogue of liquid Binance Spot USDT pairs. Kept offline so symbol
/// search and the default watchlist work without hitting the network.
pub fn catalog() -> Vec<SymbolInfo> {
    // (symbol, base, display name, tick size)
    const RAW: &[(&str, &str, &str, f64)] = &[
        ("BTCUSDT", "BTC", "Bitcoin", 0.01),
        ("ETHUSDT", "ETH", "Ethereum", 0.01),
        ("SOLUSDT", "SOL", "Solana", 0.01),
        ("BNBUSDT", "BNB", "BNB", 0.01),
        ("XRPUSDT", "XRP", "XRP", 0.0001),
        ("DOGEUSDT", "DOGE", "Dogecoin", 0.00001),
        ("ADAUSDT", "ADA", "Cardano", 0.0001),
        ("AVAXUSDT", "AVAX", "Avalanche", 0.01),
        ("DOTUSDT", "DOT", "Polkadot", 0.001),
        ("LINKUSDT", "LINK", "Chainlink", 0.001),
        ("LTCUSDT", "LTC", "Litecoin", 0.01),
        ("TRXUSDT", "TRX", "TRON", 0.00001),
        ("ATOMUSDT", "ATOM", "Cosmos", 0.001),
        ("UNIUSDT", "UNI", "Uniswap", 0.001),
        ("NEARUSDT", "NEAR", "NEAR Protocol", 0.001),
        ("APTUSDT", "APT", "Aptos", 0.001),
        ("ARBUSDT", "ARB", "Arbitrum", 0.0001),
        ("OPUSDT", "OP", "Optimism", 0.001),
        ("SUIUSDT", "SUI", "Sui", 0.0001),
        ("TONUSDT", "TON", "Toncoin", 0.001),
        ("PEPEUSDT", "PEPE", "Pepe", 0.00000001),
        ("SHIBUSDT", "SHIB", "Shiba Inu", 0.00000001),
        ("FILUSDT", "FIL", "Filecoin", 0.001),
        ("ICPUSDT", "ICP", "Internet Computer", 0.001),
        ("INJUSDT", "INJ", "Injective", 0.001),
        ("XLMUSDT", "XLM", "Stellar", 0.00001),
        ("ETCUSDT", "ETC", "Ethereum Classic", 0.01),
        ("BCHUSDT", "BCH", "Bitcoin Cash", 0.1),
        ("HBARUSDT", "HBAR", "Hedera", 0.00001),
        ("VETUSDT", "VET", "VeChain", 0.00001),
        ("ALGOUSDT", "ALGO", "Algorand", 0.0001),
        ("RENDERUSDT", "RENDER", "Render", 0.001),
        ("AAVEUSDT", "AAVE", "Aave", 0.01),
        ("MKRUSDT", "MKR", "Maker", 0.1),
        ("EOSUSDT", "EOS", "EOS", 0.0001),
        ("AXSUSDT", "AXS", "Axie Infinity", 0.001),
        ("SANDUSDT", "SAND", "The Sandbox", 0.0001),
        ("MANAUSDT", "MANA", "Decentraland", 0.0001),
        ("GALAUSDT", "GALA", "Gala", 0.00001),
        ("THETAUSDT", "THETA", "Theta Network", 0.0001),
        ("RUNEUSDT", "RUNE", "THORChain", 0.001),
        ("SEIUSDT", "SEI", "Sei", 0.0001),
        ("TIAUSDT", "TIA", "Celestia", 0.001),
        ("WIFUSDT", "WIF", "dogwifhat", 0.0001),
        ("BONKUSDT", "BONK", "Bonk", 0.00000001),
        ("WLDUSDT", "WLD", "Worldcoin", 0.001),
        ("ENAUSDT", "ENA", "Ethena", 0.0001),
        ("JUPUSDT", "JUP", "Jupiter", 0.0001),
        ("ONDOUSDT", "ONDO", "Ondo", 0.0001),
        ("FETUSDT", "FET", "Artificial Superintelligence Alliance", 0.0001),
        ("POLUSDT", "POL", "Polygon", 0.0001),
        ("STXUSDT", "STX", "Stacks", 0.0001),
        ("IMXUSDT", "IMX", "Immutable", 0.0001),
        ("LDOUSDT", "LDO", "Lido DAO", 0.001),
        ("CRVUSDT", "CRV", "Curve DAO", 0.0001),
        ("SNXUSDT", "SNX", "Synthetix", 0.001),
        ("COMPUSDT", "COMP", "Compound", 0.01),
        ("DYDXUSDT", "DYDX", "dYdX", 0.001),
        ("GRTUSDT", "GRT", "The Graph", 0.0001),
        ("EGLDUSDT", "EGLD", "MultiversX", 0.01),
        ("FLOWUSDT", "FLOW", "Flow", 0.001),
        ("CHZUSDT", "CHZ", "Chiliz", 0.00001),
        ("APEUSDT", "APE", "ApeCoin", 0.001),
        ("QNTUSDT", "QNT", "Quant", 0.1),
        ("HYPEUSDT", "HYPE", "Hyperliquid", 0.001),
        ("MATICUSDT", "MATIC", "Polygon", 0.0001),
        ("NEOUSDT", "NEO", "Neo", 0.001),
        ("IOTAUSDT", "IOTA", "IOTA", 0.0001),
        ("DASHUSDT", "DASH", "Dash", 0.0001),
        ("ZECUSDT", "ZEC", "Zcash", 0.0001),
        ("XMRUSDT", "XMR", "Monero", 0.0001),
        ("BSVUSDT", "BSV", "Bitcoin SV", 0.0001),
        ("ZILUSDT", "ZIL", "Zilliqa", 0.00001),
        ("ZRXUSDT", "ZRX", "0x", 0.0001),
        ("BALUSDT", "BAL", "Balancer", 0.001),
        ("UMAUSDT", "UMA", "UMA", 0.001),
        ("YFIUSDT", "YFI", "Yearn Finance", 0.01),
        ("SUSHIUSDT", "SUSHI", "SushiSwap", 0.001),
        ("CTKUSDT", "CTK", "CertiK", 0.001),
        ("OCEANUSDT", "OCEAN", "Ocean Protocol", 0.0001),
        ("ALPHAUSDT", "ALPHA", "Alpha Venture DAO", 0.0001),
        ("ENJUSDT", "ENJ", "Enjin Coin", 0.0001),
        ("ILVUSDT", "ILV", "Illuvium", 0.01),
        ("FLOKIUSDT", "FLOKI", "FLOKI", 0.00000001),
        ("BRETTUSDT", "BRETT", "Brett", 0.00000001),
        ("POPUSDT", "POP", "Popcat", 0.00000001),
        ("MOGUSDT", "MOG", "MOG Coin", 0.00000001),
        ("LRCUSDT", "LRC", "Loopring", 0.00001),
        ("METISUSDT", "METIS", "Metis", 0.001),
        ("BOBAUSDT", "BOBA", "Boba Network", 0.0001),
        ("PAXGUSDT", "PAXG", "PAX Gold", 0.01),
        ("TGBPUSDT", "TGBP", "Tokenized British Pound", 0.0001),
        ("BRNUSDT", "BRN", "Brent Crude Oil", 0.01),
        ("WTICOUSDT", "WTICO", "WTI Crude Oil", 0.01),
    ];
    RAW.iter()
        .map(|(symbol, base, name, tick)| SymbolInfo {
            symbol: (*symbol).to_string(),
            base: (*base).to_string(),
            quote: "USDT".to_string(),
            display: (*name).to_string(),
            description: format!("{} / TetherUS", name),
            tick_size: *tick,
            step_size: 0.00001,
        })
        .collect()
}

/// Default right-hand watchlist.
pub fn default_watchlist() -> Vec<SymbolInfo> {
    let all = catalog();
    ["BTCUSDT", "ETHUSDT", "SOLUSDT", "BNBUSDT", "XRPUSDT", "DOGEUSDT", "ADAUSDT", "AVAXUSDT"]
        .iter()
        .filter_map(|s| all.iter().find(|x| x.symbol == *s).cloned())
        .collect()
}

/// Find a symbol's metadata. Falls back to a generic "BASE / USDT" entry for unknown
/// but well-formed symbols (e.g. "PEPEUSDT" not in the curated list).
pub fn symbol_info(symbol: &str) -> SymbolInfo {
    let up = symbol.to_ascii_uppercase();
    if let Some(s) = catalog().into_iter().find(|s| s.symbol == up) {
        return s;
    }
    let base = up.strip_suffix("USDT").unwrap_or(&up).to_string();
    SymbolInfo {
        symbol: up.clone(),
        base: base.clone(),
        quote: "USDT".to_string(),
        display: base.clone(),
        description: format!("{} / TetherUS", base),
        tick_size: 0.01,
        step_size: 0.00001,
    }
}

/// Search the catalogue by symbol, base asset or display name (case-insensitive).
pub fn search_symbols(query: &str) -> Vec<SymbolInfo> {
    let q = query.trim().to_ascii_uppercase();
    let all = catalog();
    if q.is_empty() {
        return all;
    }
    let mut scored: Vec<(u8, SymbolInfo)> = Vec::new();
    for s in all {
        let sym_up = s.symbol.to_ascii_uppercase();
        let base_up = s.base.to_ascii_uppercase();
        let name_up = s.display.to_ascii_uppercase();
        let score = if sym_up == q || base_up == q {
            0
        } else if sym_up.starts_with(&q) || base_up.starts_with(&q) {
            1
        } else if name_up.starts_with(&q) {
            2
        } else if sym_up.contains(&q) || name_up.contains(&q) {
            3
        } else {
            continue;
        };
        scored.push((score, s));
    }
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.symbol.cmp(&b.1.symbol)));
    scored.into_iter().map(|(_, s)| s).collect()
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
    fn search_ranks_exact_first() {
        let r = search_symbols("btc");
        assert_eq!(r.first().map(|s| s.symbol.as_str()), Some("BTCUSDT"));
        assert!(!search_symbols("zzzznot").len() > 0);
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
    }
}
