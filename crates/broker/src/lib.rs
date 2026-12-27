//! Read-only broker integration traits.
//!
//! This crate defines the adapter surface used to connect to a broker for
//! market data, account information and history. It intentionally contains
//! NO order execution, modification or cancellation APIs. Real trading must
//! be implemented in a separate, security-reviewed crate.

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

/// A broker adapter. Implementations provide market data and account
/// information only. Order execution is deliberately out of scope.
pub trait BrokerAdapter: Send + Sync {
    fn name(&self) -> &str;
    fn connect(&mut self) -> Result<(), BrokerError>;
    fn disconnect(&mut self);
    fn connection_state(&self) -> ConnectionState;
    fn account(&self) -> Result<AccountSnapshot, BrokerError>;
    fn positions(&self) -> Result<Vec<String>, BrokerError>;
    fn history(&self) -> Result<Vec<String>, BrokerError>;
    fn contract_spec(&self, symbol: &str) -> Option<SymbolInfo>;
    fn last_price(&self, symbol: &str) -> Option<f64>;
    fn paper_account(&self) -> Option<PaperAccount> {
        None
    }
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
    fn history(&self) -> Result<Vec<String>, BrokerError> {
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
}
pub use credentials::CredentialStore;
