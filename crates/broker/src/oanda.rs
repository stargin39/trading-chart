use crate::{
    AccountSnapshot, BrokerAdapter, BrokerCapabilities, BrokerError, BrokerExecution, BrokerPendingOrder,
    BrokerAccountId, BrokerOrderType, BrokerSide, ConnectionState, ExecutionEnvironment,
    OrderReceipt, OrderRequest, PositionProtection, TimeInForce,
};
use rchart_data::SymbolInfo;
use serde_json::{json, Value};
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
    fn open_trades(&self) -> Result<Vec<crate::BrokerPosition>, BrokerError> {
        let path = format!("/v3/accounts/{}/openTrades", self.account_id);
        let value = self.get(&path)?;
        let number = |object: &Value, key: &str| object.get(key)
            .and_then(|v| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64()));
        let mut trades = Vec::new();
        if let Some(items) = value.get("trades").and_then(Value::as_array) {
            for trade in items {
                let id = trade.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let instrument = trade.get("instrument").and_then(Value::as_str).unwrap_or("").to_string();
                let units = number(trade, "currentUnits").unwrap_or(0.0);
                if id.is_empty() || instrument.is_empty() || units == 0.0 { continue; }
                let stop_loss = trade.get("stopLossOrder").and_then(|v| number(v, "price"));
                let take_profit = trade.get("takeProfitOrder").and_then(|v| number(v, "price"));
                trades.push(crate::BrokerPosition {
                    id,
                    instrument,
                    units,
                    entry_price: number(trade, "price").unwrap_or(0.0),
                    unrealized_pl: number(trade, "unrealizedPL").unwrap_or(0.0),
                    stop_loss,
                    take_profit,
                });
            }
        }
        Ok(trades)
    }
    fn pending_orders(&self) -> Result<Vec<BrokerPendingOrder>, BrokerError> {
        let path = format!("/v3/accounts/{}/pendingOrders", self.account_id);
        let value = self.get(&path)?;
        let number = |object: &Value, key: &str| object.get(key)
            .and_then(|v| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64()));
        let mut orders = Vec::new();
        if let Some(items) = value.get("orders").and_then(Value::as_array) {
            for order in items {
                let id = order.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let instrument = order.get("instrument").and_then(Value::as_str).unwrap_or("").to_string();
                let units = number(order, "units").unwrap_or(0.0);
                if id.is_empty() || instrument.is_empty() || units == 0.0 { continue; }
                orders.push(BrokerPendingOrder {
                    id,
                    instrument,
                    order_type: order.get("type").and_then(Value::as_str).unwrap_or("ORDER").to_string(),
                    side: if units > 0.0 { "BUY".into() } else { "SELL".into() },
                    quantity: units.abs(),
                    price: number(order, "price"),
                    stop_loss: order.get("stopLossOnFill").and_then(|v| number(v, "price")),
                    take_profit: order.get("takeProfitOnFill").and_then(|v| number(v, "price")),
                });
            }
        }
        Ok(orders)
    }
    fn history(&self) -> Result<Vec<crate::BrokerTransaction>, BrokerError> {
        let path = format!("/v3/accounts/{}/transactions", self.account_id);
        let value = self.get(&path)?;
        let mut out = Vec::new();
        if let Some(transactions) = value.get("transactions").and_then(Value::as_array) {
            for transaction in transactions.iter().rev().take(100) {
                let number = |key: &str| transaction.get(key)
                    .and_then(|v| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64()));
                out.push(crate::BrokerTransaction {
                    id: transaction.get("id").and_then(Value::as_str).unwrap_or("—").to_string(),
                    kind: transaction.get("type").and_then(Value::as_str).unwrap_or("TRANSACTION").to_string(),
                    instrument: transaction.get("instrument").and_then(Value::as_str).unwrap_or("").to_string(),
                    units: number("units"),
                    price: number("price"),
                    realized_pl: number("pl"),
                    time: transaction.get("time").and_then(Value::as_str).unwrap_or("").to_string(),
                });
            }
        }
        Ok(out)
    }
    fn contract_spec(&self, symbol: &str) -> Option<SymbolInfo> {
        if symbol.len() != 6 || !symbol.is_ascii() {
            return None;
        }
        let instrument = Self::instrument_name(symbol);
        // OANDA v20 exposes instrument metadata through the account-scoped
        // instruments endpoint, not /v3/instruments/{name}.
        let path = format!(
            "/v3/accounts/{}/instruments?instruments={}",
            self.account_id, instrument
        );
        let value = self.get(&path).ok()?;
        let item = value
            .get("instruments")?
            .as_array()?
            .iter()
            .find(|item| item.get("name").and_then(Value::as_str) == Some(instrument.as_str()))?;
        symbol_info_from_oanda_instrument(symbol, item)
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

impl OandaBroker {
    /// List account IDs accessible to the supplied token. The token is never
    /// persisted by this helper; callers store it through CredentialStore.
    pub fn list_accounts(token: &str, practice: bool) -> Result<Vec<String>, BrokerError> {
        let base = if practice {
            "https://api-fxpractice.oanda.com"
        } else {
            "https://api-fxtrade.oanda.com"
        };
        let response = ureq::get(&format!("{base}/v3/accounts"))
            .set("Authorization", &format!("Bearer {token}"))
            .call()
            .map_err(|e| BrokerError::Network(e.to_string()))?;
        let value: Value = response
            .into_json()
            .map_err(|e| BrokerError::Network(e.to_string()))?;
        let accounts = value
            .get("accounts")
            .and_then(Value::as_array)
            .ok_or_else(|| BrokerError::AuthFailed)?;
        let ids = accounts
            .iter()
            .filter_map(|account| account.get("id").and_then(Value::as_str))
            .map(str::to_string)
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Err(BrokerError::Unsupported(
                "the OANDA token has no accessible v20 accounts".into(),
            ));
        }
        Ok(ids)
    }

    fn post_json(&self, path: &str, body: &Value) -> Result<Value, BrokerError> {
        let url = format!("{}{}", self.base_url(), path);
        ureq::post(&url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Content-Type", "application/json")
            .send_json(body)
            .map_err(|e| BrokerError::Network(e.to_string()))?
            .into_json()
            .map_err(|e| BrokerError::Network(e.to_string()))
    }

    fn put_json(&self, path: &str, body: &Value) -> Result<Value, BrokerError> {
        let url = format!("{}{}", self.base_url(), path);
        ureq::put(&url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .set("Content-Type", "application/json")
            .send_json(body)
            .map_err(|e| BrokerError::Network(e.to_string()))?
            .into_json()
            .map_err(|e| BrokerError::Network(e.to_string()))
    }

    fn put_empty(&self, path: &str) -> Result<(), BrokerError> {
        let url = format!("{}{}", self.base_url(), path);
        ureq::put(&url)
            .set("Authorization", &format!("Bearer {}", self.token))
            .call()
            .map_err(|e| BrokerError::Network(e.to_string()))?;
        Ok(())
    }

    fn ensure_demo_execution(
        &self,
        account: &BrokerAccountId,
        environment: ExecutionEnvironment,
    ) -> Result<(), BrokerError> {
        if account.provider != "oanda" || account.account_id != self.account_id {
            return Err(BrokerError::Unsupported(
                "the selected account does not match this OANDA connection".into(),
            ));
        }
        if environment != ExecutionEnvironment::Demo || !self.practice {
            return Err(BrokerError::Unsupported(
                "OANDA order execution is enabled for Practice accounts only; Live execution is disabled".into(),
            ));
        }
        if self.connection_state() != ConnectionState::Connected {
            return Err(BrokerError::NotConnected);
        }
        Ok(())
    }

    fn instrument_name(symbol: &str) -> String {
        if symbol.len() == 6 && symbol.is_ascii() {
            format!("{}_{}", &symbol[..3], &symbol[3..])
        } else {
            symbol.to_string()
        }
    }

    /// Fail closed when OANDA instrument metadata is unavailable or the requested
    /// units do not satisfy the broker's minimum size and precision.
    fn validate_instrument_quantity(&self, symbol: &str, quantity: f64) -> Result<(), BrokerError> {
        let info = <Self as BrokerAdapter>::contract_spec(self, symbol).ok_or_else(|| {
            BrokerError::Unsupported(format!(
                "could not load OANDA trading specifications for {symbol}; order was not sent"
            ))
        })?;
        validate_oanda_quantity(&info, quantity).map_err(|message| {
            BrokerError::Unsupported(format!("{message} for {symbol}; order was not sent"))
        })
    }

    fn decimal(value: f64) -> String {
        let mut s = format!("{value:.8}");
        while s.contains('.') && s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

/// Convert the account-scoped OANDA v20 instrument payload into app metadata.
/// Price precision and unit precision are independent fields at OANDA.
fn symbol_info_from_oanda_instrument(symbol: &str, item: &Value) -> Option<SymbolInfo> {
    if symbol.len() != 6 || !symbol.is_ascii() {
        return None;
    }
    let pip_location = item.get("pipLocation").and_then(Value::as_i64)?;
    let display_precision = item.get("displayPrecision").and_then(Value::as_u64)?;
    let units_precision = item.get("tradeUnitsPrecision").and_then(Value::as_u64)?;
    let min_qty = item
        .get("minimumTradeSize")
        .and_then(|v| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64()))?;
    if display_precision > 10 || units_precision > 10 || !min_qty.is_finite() || min_qty <= 0.0 {
        return None;
    }
    let tick_size = 10_f64.powi(-(display_precision as i32));
    let step_size = 10_f64.powi(-(units_precision as i32));
    let display = item.get("displayName").and_then(Value::as_str).unwrap_or(symbol).to_string();
    Some(SymbolInfo {
        symbol: symbol.to_string(),
        ticker: symbol.to_string(),
        base: symbol[..3].to_string(),
        quote: symbol[3..].to_string(),
        display: display.clone(),
        description: display,
        tick_size,
        step_size,
        provider: "oanda".into(),
        class: "forex".into(),
        exchange: "OANDA".into(),
        contract: Some(rchart_data::ContractSpec {
            contract_size: 1.0,
            // One tradable price tick for one base unit, expressed in quote currency.
            tick_value: tick_size,
            min_qty,
            source: "OANDA v20 instrument metadata".into(),
        }),
    })
}

/// Validate a requested quantity against the minimum and unit precision supplied
/// by OANDA. This is intentionally separate from the network lookup for testing.
fn validate_oanda_quantity(info: &SymbolInfo, quantity: f64) -> Result<(), String> {
    let spec = info.contract.as_ref()
        .ok_or_else(|| "OANDA trading specifications are incomplete".to_string())?;
    if !quantity.is_finite() || quantity <= 0.0 {
        return Err("quantity must be finite and positive".into());
    }
    if quantity + 1e-12 < spec.min_qty {
        return Err(format!("quantity {quantity} is below OANDA minimum {}", spec.min_qty));
    }
    let step = info.step_size;
    if !step.is_finite() || step <= 0.0 {
        return Err("OANDA quantity precision is invalid".into());
    }
    let normalized = (quantity / step).round() * step;
    let tolerance = (step.abs() * 1e-8).max(1e-12);
    if (quantity - normalized).abs() > tolerance {
        return Err(format!("quantity {quantity} does not match OANDA unit step {step}"));
    }
    Ok(())
}

fn oanda_receipt(value: Value) -> Result<OrderReceipt, BrokerError> {
    let fill = value.get("orderFillTransaction");
    let created = value.get("orderCreateTransaction");
    let trade_id = fill
        .and_then(|v| v.get("tradeOpened"))
        .and_then(|v| v.get("tradeID"))
        .and_then(Value::as_str);
    let id = trade_id
        .or_else(|| fill.and_then(|v| v.get("id")).and_then(Value::as_str))
        .or_else(|| created.and_then(|v| v.get("id")).and_then(Value::as_str))
        .ok_or_else(|| {
            let message = value
                .get("errorMessage")
                .and_then(Value::as_str)
                .unwrap_or("OANDA response did not contain an order or trade ID");
            BrokerError::Network(message.to_string())
        })?;
    let filled_quantity = fill
        .and_then(|v| v.get("units"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
        .abs();
    let average_fill_price = fill
        .and_then(|v| v.get("price"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok());
    Ok(OrderReceipt {
        broker_order_id: id.to_string(),
        status: if fill.is_some() { "FILLED" } else { "PENDING" }.into(),
        filled_quantity,
        average_fill_price,
    })
}

impl BrokerExecution for OandaBroker {
    fn capabilities(&self) -> BrokerCapabilities {
        if !self.practice {
            // Live connections remain read-only until a separately reviewed
            // live-execution policy and explicit UI confirmation exist.
            return BrokerCapabilities::default();
        }
        BrokerCapabilities {
            market_orders: true,
            limit_orders: true,
            stop_orders: true,
            modify_stop_loss: true,
            modify_take_profit: true,
            partial_close: true,
            cancel_orders: true,
            modify_pending_orders: true,
            streaming_prices: false,
            historical_data: false,
        }
    }

    fn submit_order(&mut self, request: OrderRequest) -> Result<OrderReceipt, BrokerError> {
        request.validate()?;
        self.ensure_demo_execution(&request.account, request.environment)?;
        self.validate_instrument_quantity(&request.symbol, request.quantity)?;

        let order_type = match request.order_type {
            BrokerOrderType::Market => "MARKET",
            BrokerOrderType::Limit => "LIMIT",
            BrokerOrderType::Stop => "STOP",
        };
        let tif = match (request.order_type, request.time_in_force) {
            (BrokerOrderType::Market, TimeInForce::ImmediateOrCancel) => "IOC",
            (BrokerOrderType::Market, TimeInForce::FillOrKill) => "FOK",
            (BrokerOrderType::Limit | BrokerOrderType::Stop, TimeInForce::Day) => "GFD",
            (BrokerOrderType::Limit | BrokerOrderType::Stop, TimeInForce::GoodTillCancelled) => "GTC",
            _ => {
                return Err(BrokerError::Unsupported(
                    "this order type and time-in-force combination is not supported by OANDA".into(),
                ))
            }
        };
        let signed_units = if request.side == BrokerSide::Buy {
            request.quantity
        } else {
            -request.quantity
        };
        let mut order = json!({
            "type": order_type,
            "instrument": if request.symbol.len() == 6 { format!("{}_{}", &request.symbol[..3], &request.symbol[3..]) } else { request.symbol.clone() },
            "units": Self::decimal(signed_units),
            "timeInForce": tif,
            "positionFill": "DEFAULT"
        });
        if request.order_type != BrokerOrderType::Market {
            if let Some(price) = request.limit_price {
                order["price"] = json!(Self::decimal(price));
            }
        }
        if let Some(price) = request.stop_loss {
            order["stopLossOnFill"] = json!({
                "timeInForce": "GTC",
                "price": Self::decimal(price)
            });
        }
        if let Some(price) = request.take_profit {
            order["takeProfitOnFill"] = json!({
                "timeInForce": "GTC",
                "price": Self::decimal(price)
            });
        }
        let path = format!("/v3/accounts/{}/orders", self.account_id);
        let response = self.post_json(&path, &json!({ "order": order }))?;
        oanda_receipt(response)
    }

    fn modify_position_protection(
        &mut self,
        account: &BrokerAccountId,
        position_id: &str,
        protection: PositionProtection,
    ) -> Result<(), BrokerError> {
        self.ensure_demo_execution(account, ExecutionEnvironment::Demo)?;
        if position_id.trim().is_empty() {
            return Err(BrokerError::Unsupported("position ID is required".into()));
        }
        let stop_loss = protection.stop_loss.map(|price| json!({
            "timeInForce": "GTC",
            "price": Self::decimal(price)
        })).unwrap_or(Value::Null);
        let take_profit = protection.take_profit.map(|price| json!({
            "timeInForce": "GTC",
            "price": Self::decimal(price)
        })).unwrap_or(Value::Null);
        let path = format!(
            "/v3/accounts/{}/trades/{}/orders",
            self.account_id, position_id
        );
        self.put_json(&path, &json!({
            "stopLoss": stop_loss,
            "takeProfit": take_profit
        }))?;
        Ok(())
    }

    fn reduce_position(
        &mut self,
        account: &BrokerAccountId,
        position_id: &str,
        quantity: f64,
    ) -> Result<OrderReceipt, BrokerError> {
        self.ensure_demo_execution(account, ExecutionEnvironment::Demo)?;
        if position_id.trim().is_empty() || !quantity.is_finite() || quantity <= 0.0 {
            return Err(BrokerError::Unsupported(
                "position ID and a positive finite reduce quantity are required".into(),
            ));
        }
        let path = format!(
            "/v3/accounts/{}/trades/{}/close",
            self.account_id, position_id
        );
        let response = self.put_json(&path, &json!({ "units": Self::decimal(quantity) }))?;
        oanda_receipt(response)
    }

    fn close_position(
        &mut self,
        account: &BrokerAccountId,
        position_id: &str,
    ) -> Result<OrderReceipt, BrokerError> {
        self.ensure_demo_execution(account, ExecutionEnvironment::Demo)?;
        if position_id.trim().is_empty() {
            return Err(BrokerError::Unsupported("position ID is required".into()));
        }
        let path = format!(
            "/v3/accounts/{}/trades/{}/close",
            self.account_id, position_id
        );
        let response = self.put_json(&path, &json!({ "units": "ALL" }))?;
        oanda_receipt(response)
    }

    fn replace_pending_order(
        &mut self,
        account: &BrokerAccountId,
        order_id: &str,
        request: OrderRequest,
    ) -> Result<OrderReceipt, BrokerError> {
        self.ensure_demo_execution(account, ExecutionEnvironment::Demo)?;
        request.validate()?;
        if order_id.trim().is_empty() {
            return Err(BrokerError::Unsupported("order ID is required".into()));
        }
        if request.account != *account {
            return Err(BrokerError::Unsupported("replacement order account does not match the selected account".into()));
        }
        if request.order_type == BrokerOrderType::Market {
            return Err(BrokerError::Unsupported("a pending order can only be replaced by a limit or stop order".into()));
        }
        self.validate_instrument_quantity(&request.symbol, request.quantity)?;
        let order_type = match request.order_type {
            BrokerOrderType::Limit => "LIMIT",
            BrokerOrderType::Stop => "STOP",
            BrokerOrderType::Market => unreachable!(),
        };
        let units = if request.side == BrokerSide::Buy { request.quantity } else { -request.quantity };
        let time_in_force = match request.time_in_force {
            TimeInForce::Day => "GFD",
            TimeInForce::GoodTillCancelled => "GTC",
            _ => return Err(BrokerError::Unsupported("OANDA pending orders support Day or Good-Till-Cancelled time in force".into())),
        };
        let mut order = json!({
            "type": order_type,
            "instrument": Self::instrument_name(&request.symbol),
            "units": Self::decimal(units),
            "price": Self::decimal(request.limit_price.expect("validated pending order price")),
            "timeInForce": time_in_force,
            "positionFill": "DEFAULT"
        });
        if let Some(price) = request.stop_loss {
            order["stopLossOnFill"] = json!({"price": Self::decimal(price), "timeInForce": "GTC"});
        }
        if let Some(price) = request.take_profit {
            order["takeProfitOnFill"] = json!({"price": Self::decimal(price), "timeInForce": "GTC"});
        }
        let path = format!("/v3/accounts/{}/orders/{}", self.account_id, order_id);
        let response = self.put_json(&path, &json!({"order": order}))?;
        oanda_receipt(response)
    }

    fn cancel_order(
        &mut self,
        account: &BrokerAccountId,
        order_id: &str,
    ) -> Result<(), BrokerError> {
        self.ensure_demo_execution(account, ExecutionEnvironment::Demo)?;
        if order_id.trim().is_empty() {
            return Err(BrokerError::Unsupported("order ID is required".into()));
        }
        let path = format!(
            "/v3/accounts/{}/orders/{}/cancel",
            self.account_id, order_id
        );
        self.put_empty(&path)
    }
}

#[cfg(test)]
mod execution_tests {
    use super::*;

    #[test]
    fn oanda_instrument_uses_independent_price_and_unit_precision() {
        let item = json!({
            "name": "EUR_USD",
            "displayName": "EUR/USD",
            "pipLocation": -4,
            "displayPrecision": 5,
            "tradeUnitsPrecision": 0,
            "minimumTradeSize": "1"
        });
        let info = symbol_info_from_oanda_instrument("EURUSD", &item).unwrap();
        assert_eq!(info.tick_size, 0.00001);
        assert_eq!(info.step_size, 1.0);
        let spec = info.contract.unwrap();
        assert_eq!(spec.min_qty, 1.0);
        assert_eq!(spec.tick_value, 0.00001);
    }

    #[test]
    fn oanda_instrument_supports_fractional_units_and_rejects_bad_metadata() {
        let item = json!({
            "name": "ABC_DEF",
            "pipLocation": -2,
            "displayPrecision": 3,
            "tradeUnitsPrecision": 2,
            "minimumTradeSize": "0.01"
        });
        let info = symbol_info_from_oanda_instrument("ABCDEF", &item).unwrap();
        assert_eq!(info.tick_size, 0.001);
        assert_eq!(info.step_size, 0.01);
        assert!(symbol_info_from_oanda_instrument("EURUSD", &json!({
            "pipLocation": -4,
            "displayPrecision": 5,
            "tradeUnitsPrecision": 99,
            "minimumTradeSize": "1"
        })).is_none());
    }

    #[test]
    fn oanda_quantity_validation_enforces_minimum_and_unit_step() {
        let item = json!({
            "name": "EUR_USD",
            "pipLocation": -4,
            "displayPrecision": 5,
            "tradeUnitsPrecision": 2,
            "minimumTradeSize": "0.01"
        });
        let info = symbol_info_from_oanda_instrument("EURUSD", &item).unwrap();
        assert!(validate_oanda_quantity(&info, 0.01).is_ok());
        assert!(validate_oanda_quantity(&info, 1.23).is_ok());
        assert!(validate_oanda_quantity(&info, 0.001).is_err());
        assert!(validate_oanda_quantity(&info, 1.234).is_err());
        assert!(validate_oanda_quantity(&info, f64::NAN).is_err());
    }

    #[test]
    fn decimal_format_is_plain_and_trimmed() {
        assert_eq!(OandaBroker::decimal(12.34000000), "12.34");
        assert_eq!(OandaBroker::decimal(-0.125), "-0.125");
    }

    #[test]
    fn live_execution_is_rejected_and_practice_requires_connection() {
        let account = BrokerAccountId {
            provider: "oanda".into(),
            account_id: "practice-account".into(),
        };
        let practice = OandaBroker::new("token".into(), "practice-account".into(), true);
        assert!(matches!(
            practice.ensure_demo_execution(&account, ExecutionEnvironment::Live),
            Err(BrokerError::Unsupported(_))
        ));
        assert!(matches!(
            practice.ensure_demo_execution(&account, ExecutionEnvironment::Demo),
            Err(BrokerError::NotConnected)
        ));

        let live = OandaBroker::new("token".into(), "practice-account".into(), false);
        assert!(matches!(
            live.ensure_demo_execution(&account, ExecutionEnvironment::Demo),
            Err(BrokerError::Unsupported(_))
        ));
        assert_eq!(live.capabilities(), BrokerCapabilities::default());
    }
}
