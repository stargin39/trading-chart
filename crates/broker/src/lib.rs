//! Broker integration contracts.
//!
//! BrokerAdapter exposes market data, account information and history.
//! BrokerExecution is a separate capability contract for normalized order
//! routing. Providers must enforce their own account/environment restrictions;
//! the current OANDA execution implementation is Practice-only.

use rchart_core::PaperAccount;
use rchart_data::SymbolInfo;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Error,
}

#[derive(Debug, thiserror::Error)]
pub enum BrokerError {
    #[error("not connected")]
    NotConnected,
    #[error("authentication failed")]
    AuthFailed,
    #[error("network error: {0}")]
    Network(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
}

/// Read-only view of a broker account.
#[derive(Debug, Clone)]
pub struct AccountSnapshot {
    pub balance: f64,
    pub equity: f64,
    pub margin_used: f64,
    pub free_margin: f64,
    pub currency: String,
}

/// A live broker trade with the provider's stable position/trade identifier.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokerPosition {
    pub id: String,
    pub instrument: String,
    /// Signed units: positive is long, negative is short.
    pub units: f64,
    pub entry_price: f64,
    pub unrealized_pl: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
}

impl BrokerPosition {
    pub fn is_long(&self) -> bool { self.units >= 0.0 }
    pub fn quantity(&self) -> f64 { self.units.abs() }
}

/// A normalized working order returned by a broker.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokerPendingOrder {
    pub id: String,
    pub instrument: String,
    pub order_type: String,
    pub side: String,
    pub quantity: f64,
    pub price: Option<f64>,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
}

/// Normalized transaction record shared by broker providers and the History UI.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokerTransaction {
    pub id: String,
    pub kind: String,
    pub instrument: String,
    pub units: Option<f64>,
    pub price: Option<f64>,
    pub realized_pl: Option<f64>,
    /// Provider timestamp in RFC3339 form when available.
    pub time: String,
}

impl BrokerTransaction {
    pub fn matches_filter(&self, needle: &str) -> bool {
        if needle.trim().is_empty() { return true; }
        let query = needle.trim().to_ascii_lowercase();
        self.id.to_ascii_lowercase().contains(&query)
            || self.kind.to_ascii_lowercase().contains(&query)
            || self.instrument.to_ascii_lowercase().contains(&query)
            || self.time.to_ascii_lowercase().contains(&query)
            || self.units.map(|v| v.to_string().contains(&query)).unwrap_or(false)
            || self.price.map(|v| v.to_string().contains(&query)).unwrap_or(false)
            || self.realized_pl.map(|v| v.to_string().contains(&query)).unwrap_or(false)
    }

    pub fn summary(&self) -> String {
        let mut parts = vec![format!("{} · #{}", self.kind, self.id)];
        if !self.instrument.is_empty() { parts.push(self.instrument.clone()); }
        if let Some(units) = self.units { parts.push(format!("units {}", units)); }
        if let Some(price) = self.price { parts.push(format!("price {}", price)); }
        if let Some(pl) = self.realized_pl { parts.push(format!("P&L {}", pl)); }
        if !self.time.is_empty() { parts.push(self.time.clone()); }
        parts.join(" · ")
    }
}

/// A broker data adapter. This interface is intentionally read-only; order
/// routing is exposed separately through BrokerExecution.
pub trait BrokerAdapter: Send + Sync {
    fn name(&self) -> &str;
    fn connect(&mut self) -> Result<(), BrokerError>;
    fn disconnect(&mut self);
    fn connection_state(&self) -> ConnectionState;
    fn account(&self) -> Result<AccountSnapshot, BrokerError>;
    fn positions(&self) -> Result<Vec<String>, BrokerError>;
    /// Structured open trades. Older/data-only adapters may leave this empty.
    fn open_trades(&self) -> Result<Vec<BrokerPosition>, BrokerError> { Ok(Vec::new()) }
    /// Working orders; older adapters may leave this empty.
    fn pending_orders(&self) -> Result<Vec<BrokerPendingOrder>, BrokerError> { Ok(Vec::new()) }
    fn history(&self) -> Result<Vec<BrokerTransaction>, BrokerError>;
    fn contract_spec(&self, symbol: &str) -> Option<SymbolInfo>;
    fn last_price(&self, symbol: &str) -> Option<f64>;
    fn paper_account(&self) -> Option<PaperAccount> {
        None
    }
}

/// Stable identity for a broker account. The provider and account ID together
/// identify the execution destination; display names are never used for routing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BrokerAccountId {
    pub provider: String,
    pub account_id: String,
}

/// Environment is explicit so a caller cannot silently route a demo order to live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionEnvironment {
    Demo,
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokerOrderType {
    Market,
    Limit,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeInForce {
    Day,
    GoodTillCancelled,
    ImmediateOrCancel,
    FillOrKill,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BrokerCapabilities {
    pub market_orders: bool,
    pub limit_orders: bool,
    pub stop_orders: bool,
    pub modify_stop_loss: bool,
    pub modify_take_profit: bool,
    pub partial_close: bool,
    pub cancel_orders: bool,
    pub modify_pending_orders: bool,
    pub streaming_prices: bool,
    pub historical_data: bool,
}

/// A normalized order request. Prices are expressed in the broker's native
/// quote convention; adapters are responsible for symbol/contract conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderRequest {
    pub account: BrokerAccountId,
    pub environment: ExecutionEnvironment,
    pub symbol: String,
    pub side: BrokerSide,
    pub order_type: BrokerOrderType,
    pub quantity: f64,
    pub limit_price: Option<f64>,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub time_in_force: TimeInForce,
    pub client_order_id: Option<String>,
}

impl OrderRequest {
    pub fn validate(&self) -> Result<(), BrokerError> {
        if self.account.provider.trim().is_empty() || self.account.account_id.trim().is_empty() {
            return Err(BrokerError::Unsupported("a broker account must be selected".into()));
        }
        if self.symbol.trim().is_empty() {
            return Err(BrokerError::Unsupported("symbol is required".into()));
        }
        if !self.quantity.is_finite() || self.quantity <= 0.0 {
            return Err(BrokerError::Unsupported("quantity must be finite and positive".into()));
        }
        if self.order_type == BrokerOrderType::Market && self.limit_price.is_some() {
            return Err(BrokerError::Unsupported(
                "market orders must not include a limit or trigger price".into(),
            ));
        }
        if self.order_type == BrokerOrderType::Limit
            && !self.limit_price.is_some_and(|p| p.is_finite() && p > 0.0)
        {
            return Err(BrokerError::Unsupported("limit orders require a positive limit price".into()));
        }
        if self.order_type == BrokerOrderType::Stop
            && !self.limit_price.is_some_and(|p| p.is_finite() && p > 0.0)
        {
            return Err(BrokerError::Unsupported("stop orders require a positive trigger price".into()));
        }
        for (name, price) in [("stop loss", self.stop_loss), ("take profit", self.take_profit)] {
            if price.is_some_and(|p| !p.is_finite() || p <= 0.0) {
                return Err(BrokerError::Unsupported(format!("{name} must be positive and finite")));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrderReceipt {
    pub broker_order_id: String,
    pub status: String,
    pub filled_quantity: f64,
    pub average_fill_price: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PositionProtection {
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
}

/// Execution is deliberately separate from BrokerAdapter. A provider can
/// expose quotes/account data without being granted order-routing capability.
pub trait BrokerExecution: Send + Sync {
    fn capabilities(&self) -> BrokerCapabilities;
    fn submit_order(&mut self, request: OrderRequest) -> Result<OrderReceipt, BrokerError>;
    fn modify_position_protection(
        &mut self,
        account: &BrokerAccountId,
        position_id: &str,
        protection: PositionProtection,
    ) -> Result<(), BrokerError>;
    fn reduce_position(
        &mut self,
        account: &BrokerAccountId,
        position_id: &str,
        quantity: f64,
    ) -> Result<OrderReceipt, BrokerError>;
    fn close_position(
        &mut self,
        account: &BrokerAccountId,
        position_id: &str,
    ) -> Result<OrderReceipt, BrokerError>;
    fn cancel_order(
        &mut self,
        account: &BrokerAccountId,
        order_id: &str,
    ) -> Result<(), BrokerError>;
    /// Replace a working order. Providers may implement this as an atomic
    /// cancel-and-recreate operation; the returned receipt identifies the new order.
    fn replace_pending_order(
        &mut self,
        account: &BrokerAccountId,
        order_id: &str,
        request: OrderRequest,
    ) -> Result<OrderReceipt, BrokerError>;
}

/// A no-op adapter used for tests and offline mode.
pub struct NullBroker;

impl BrokerAdapter for NullBroker {
    fn name(&self) -> &str {
        "null"
    }
    fn connect(&mut self) -> Result<(), BrokerError> {
        Ok(())
    }
    fn disconnect(&mut self) {}
    fn connection_state(&self) -> ConnectionState {
        ConnectionState::Disconnected
    }
    fn account(&self) -> Result<AccountSnapshot, BrokerError> {
        Err(BrokerError::NotConnected)
    }
    fn positions(&self) -> Result<Vec<String>, BrokerError> {
        Ok(vec![])
    }
    fn history(&self) -> Result<Vec<BrokerTransaction>, BrokerError> {
        Ok(vec![])
    }
    fn contract_spec(&self, _symbol: &str) -> Option<SymbolInfo> {
        None
    }
    fn last_price(&self, _symbol: &str) -> Option<f64> {
        None
    }
}

#[allow(dead_code)]
pub fn _ensure_hashmap() -> HashMap<String, f64> {
    HashMap::new()
}
pub mod credentials;
pub mod oanda;
pub use oanda::OandaBroker;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn null_broker_connects() {
        let mut b = NullBroker;
        assert!(b.connect().is_ok());
        assert_eq!(b.name(), "null");
    }
    #[test]
    fn oanda_broker_constructs() {
        let b = OandaBroker::new("tok".into(), "acc".into(), true);
        assert_eq!(b.name(), "oanda");
    }
    #[test]
    fn order_request_rejects_missing_account_and_invalid_size() {
        let mut request = OrderRequest {
            account: BrokerAccountId {
                provider: "oanda".into(),
                account_id: "practice-123".into(),
            },
            environment: ExecutionEnvironment::Demo,
            symbol: "XAU_USD".into(),
            side: BrokerSide::Buy,
            order_type: BrokerOrderType::Market,
            quantity: 0.1,
            limit_price: None,
            stop_loss: None,
            take_profit: None,
            time_in_force: TimeInForce::GoodTillCancelled,
            client_order_id: None,
        };
        assert!(request.validate().is_ok());
        request.quantity = f64::NAN;
        assert!(request.validate().is_err());
        request.quantity = 0.1;
        request.account.account_id.clear();
        assert!(request.validate().is_err());
    }

    #[test]
    fn pending_order_requires_a_positive_trigger_price() {
        let request = OrderRequest {
            account: BrokerAccountId {
                provider: "oanda".into(),
                account_id: "practice-123".into(),
            },
            environment: ExecutionEnvironment::Demo,
            symbol: "XAU_USD".into(),
            side: BrokerSide::Sell,
            order_type: BrokerOrderType::Stop,
            quantity: 1.0,
            limit_price: None,
            stop_loss: None,
            take_profit: None,
            time_in_force: TimeInForce::GoodTillCancelled,
            client_order_id: None,
        };
        assert!(request.validate().is_err());
    }
}
pub use credentials::CredentialStore;
