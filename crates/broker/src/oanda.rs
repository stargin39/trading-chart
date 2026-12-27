use crate::{AccountSnapshot, BrokerAdapter, BrokerError, ConnectionState};
use rchart_data::SymbolInfo;
use serde_json::Value;
use std::sync::Mutex;

pub struct OandaBroker {
    token: String,
    account_id: String,
    practice: bool,
    state: Mutex<ConnectionState>,
}

impl OandaBroker {
    pub fn new(token: String, account_id: String, practice: bool) -> Self {
        Self {
            token,
            account_id,
            practice,
            state: Mutex::new(ConnectionState::Disconnected),
        }
    }

    fn base_url(&self) -> &'static str {
        if self.practice {
            "https://api-fxpractice.oanda.com"
        } else {
            "https://api-fxtrade.oanda.com"
        }
    }

    fn get(&self, path: &str) -> Result<Value, BrokerError> {
        let url = format!("{}{}", self.base_url(), path);
        let resp = ureq::get(&url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|e| BrokerError::Network(e.to_string()))?;
        let v: Value = resp
            .into_json()
            .map_err(|e| BrokerError::Network(e.to_string()))?;
        Ok(v)
    }
}

impl BrokerAdapter for OandaBroker {
    fn name(&self) -> &str {
        "oanda"
    }
    fn connect(&mut self) -> Result<(), BrokerError> {
        // Verify credentials by fetching the account.
        let path = format!("/v3/accounts/{}", self.account_id);
        let v = self.get(&path)?;
        if v.get("account").is_none() {
            *self.state.lock().unwrap() = ConnectionState::Error;
            return Err(BrokerError::AuthFailed);
        }
        *self.state.lock().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    fn disconnect(&mut self) {
        *self.state.lock().unwrap() = ConnectionState::Disconnected;
    }
    fn connection_state(&self) -> ConnectionState {
        *self.state.lock().unwrap()
    }
    fn account(&self) -> Result<AccountSnapshot, BrokerError> {
        let path = format!("/v3/accounts/{}", self.account_id);
        let v = self.get(&path)?;
        let acc = v
            .get("account")
            .ok_or(BrokerError::Network("missing account".into()))?;
        let balance = acc
            .get("balance")
            .and_then(|x| x.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let equity = acc
            .get("NAV")
            .and_then(|x| x.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(balance);
        let margin_used = acc
            .get("marginUsed")
            .and_then(|x| x.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let free_margin = acc
            .get("marginAvailable")
            .and_then(|x| x.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let currency = acc
            .get("currency")
            .and_then(|x| x.as_str())
            .unwrap_or("USD")
            .to_string();
        Ok(AccountSnapshot {
            balance,
            equity,
            margin_used,
            free_margin,
            currency,
        })
    }
    fn positions(&self) -> Result<Vec<String>, BrokerError> {
        let path = format!("/v3/accounts/{}/positions", self.account_id);
        let v = self.get(&path)?;
        let mut out = Vec::new();
        if let Some(arr) = v.get("positions").and_then(|x| x.as_array()) {
            for p in arr {
                if let Some(inst) = p.get("instrument").and_then(|x| x.as_str()) {
                    out.push(inst.to_string());
                }
            }
        }
        Ok(out)
    }
    fn history(&self) -> Result<Vec<String>, BrokerError> {
        let path = format!("/v3/accounts/{}/transactions", self.account_id);
        let v = self.get(&path)?;
        let mut out = Vec::new();
        if let Some(arr) = v.get("transactions").and_then(|x| x.as_array()) {
            for t in arr {
                if let Some(id) = t.get("id").and_then(|x| x.as_str()) {
                    out.push(id.to_string());
                }
            }
        }
        Ok(out)
    }
    fn contract_spec(&self, symbol: &str) -> Option<SymbolInfo> {
        // OANDA instrument names use underscore (EUR_USD); map from our symbol.
        let inst = if symbol.len() == 6 {
            format!("{}_{}", &symbol[..3], &symbol[3..])
        } else {
            symbol.to_string()
        };
        let path = format!("/v3/instruments/{}", inst);
        let v = self.get(&path).ok()?;
        let inst_obj = v.get("instrument")?;
        let pip = inst_obj
            .get("pipLocation")
            .and_then(|x| x.as_i64())
            .unwrap_or(-4);
        let tick_size = 10f64.powi(pip as i32);
        Some(SymbolInfo {
            symbol: symbol.to_string(),
            ticker: symbol.to_string(),
            base: symbol[..3].to_string(),
            quote: symbol[3..].to_string(),
            display: symbol.to_string(),
            description: symbol.to_string(),
            tick_size,
            step_size: tick_size,
            provider: "oanda".into(),
            class: "forex".into(),
            exchange: "OANDA".into(),
            contract: None,
        })
    }
    fn last_price(&self, symbol: &str) -> Option<f64> {
        let inst = if symbol.len() == 6 {
            format!("{}_{}", &symbol[..3], &symbol[3..])
        } else {
            symbol.to_string()
        };
        let path = format!(
            "/v3/accounts/{}/pricing?instruments={}",
            self.account_id, inst
        );
        let v = self.get(&path).ok()?;
        let prices = v.get("prices")?.as_array()?;
        let p = prices.first()?;
        p.get("closeoutBid")
            .or_else(|| {
                p.get("bids")
                    .and_then(|b| b.get(0))
                    .and_then(|x| x.get("price"))
            })
            .and_then(|x| x.as_str())
            .and_then(|s| s.parse::<f64>().ok())
    }
}
