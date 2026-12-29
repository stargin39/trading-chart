//! Simulated paper-trading account: market/pending orders, SL/TP and P&L.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::time::Ts;

fn valid_sl_tp(side: Side, price: f64, stop_loss: Option<f64>, take_profit: Option<f64>) -> bool {
    if let Some(sl) = stop_loss {
        if !sl.is_finite() || sl <= 0.0 {
            return false;
        }
        match side {
            Side::Buy if sl > price => return false,
            Side::Sell if sl < price => return false,
            _ => {}
        }
    }
    if let Some(tp) = take_profit {
        if !tp.is_finite() || tp <= 0.0 {
            return false;
        }
        match side {
            Side::Buy if tp <= price => return false,
            Side::Sell if tp >= price => return false,
            _ => {}
        }
    }
    true
}

/// Validate and materialize an exit ladder before any account state is mutated.
fn build_take_profit_ladder(
    side: Side,
    entry: f64,
    position_qty: f64,
    targets: Vec<(f64, f64)>,
) -> Option<Vec<TakeProfitTarget>> {
    if targets.len() > 4 {
        return None;
    }
    let mut total_qty = 0.0;
    let mut previous_price: Option<f64> = None;
    let mut ladder = Vec::with_capacity(targets.len());
    for (price, qty) in targets {
        if !price.is_finite() || price <= 0.0 || !qty.is_finite() || qty <= 0.0 {
            return None;
        }
        let ordered = match side {
            Side::Buy => price > entry && previous_price.map(|p| price > p).unwrap_or(true),
            Side::Sell => price < entry && previous_price.map(|p| price < p).unwrap_or(true),
        };
        if !ordered {
            return None;
        }
        total_qty += qty;
        if !total_qty.is_finite() || total_qty > position_qty + 1e-12 {
            return None;
        }
        previous_price = Some(price);
        ladder.push(TakeProfitTarget {
            price,
            qty,
            hit: false,
        });
    }
    Some(ladder)
}

/// Keep unfilled exit allocations within the remaining open quantity after a manual partial close.
fn reconcile_take_profit_allocations(position: &mut Position) {
    let allocated: f64 = position
        .take_profits
        .iter()
        .filter(|target| !target.hit)
        .map(|target| target.qty)
        .sum();
    if allocated > position.qty + 1e-12 && allocated > 0.0 {
        let scale = position.qty / allocated;
        for target in position
            .take_profits
            .iter_mut()
            .filter(|target| !target.hit)
        {
            target.qty *= scale;
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Side {
    Buy,
    Sell,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum OrderType {
    Market,
    Limit,
    Stop,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Position {
    pub id: u64,
    pub symbol: String,
    pub side: Side,
    pub qty: f64,
    pub entry: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    /// Partial take-profit ladder; quantities use position base units.
    #[serde(default)]
    pub take_profits: Vec<TakeProfitTarget>,
    pub opened_at: Ts,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TakeProfitTarget {
    pub price: f64,
    pub qty: f64,
    #[serde(default)]
    pub hit: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PendingOrder {
    pub id: u64,
    pub symbol: String,
    pub side: Side,
    pub order_type: OrderType,
    pub qty: f64,
    pub price: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    /// Exit ladder is carried atomically from a pending order into its position.
    #[serde(default)]
    pub take_profits: Vec<TakeProfitTarget>,
    pub created_at: Ts,
}

/// Execution record. `kind` is one of `"open"`, `"close"`, `"sl"`, `"tp"`,
/// `"order"` (a triggered pending order). `side` is the position's side.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Fill {
    pub id: u64,
    pub symbol: String,
    pub side: Side,
    pub qty: f64,
    pub price: f64,
    pub ts: Ts,
    pub pnl: f64,
    pub kind: String,
    #[serde(default)]
    pub note: Option<String>,
}

fn default_paper_version() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PaperAccount {
    #[serde(default = "default_paper_version")]
    pub version: u32,
    #[serde(default)]
    pub last_quote_ts: HashMap<String, Ts>,
    pub initial_balance: f64,
    pub balance: f64,
    pub positions: Vec<Position>,
    pub orders: Vec<PendingOrder>,
    pub history: Vec<Fill>,
}

impl PaperAccount {
    pub fn new(initial_balance: f64) -> Self {
        PaperAccount {
            version: 1,
            last_quote_ts: HashMap::new(),
            initial_balance,
            balance: initial_balance,
            positions: Vec::new(),
            orders: Vec::new(),
            history: Vec::new(),
        }
    }

    fn next_id(&self) -> u64 {
        let mut max_id = 0u64;
        for p in &self.positions {
            max_id = max_id.max(p.id);
        }
        for o in &self.orders {
            max_id = max_id.max(o.id);
        }
        for f in &self.history {
            max_id = max_id.max(f.id);
        }
        max_id.saturating_add(1)
    }

    /// Open a position at `price`. Returns the position id, or `None` for
    /// non-positive/non-finite qty or price.
    pub fn place_market(
        &mut self,
        symbol: &str,
        side: Side,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    ) -> Option<u64> {
        self.place_market_with_ladder(
            symbol,
            side,
            qty,
            price,
            ts,
            stop_loss,
            take_profit,
            Vec::new(),
        )
    }

    /// Open a market position and attach its complete TP ladder in one mutation.
    /// All order and ladder validation happens before the account is changed.
    pub fn place_market_with_ladder(
        &mut self,
        symbol: &str,
        side: Side,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        targets: Vec<(f64, f64)>,
    ) -> Option<u64> {
        if !qty.is_finite() || qty <= 0.0 || !price.is_finite() || price <= 0.0 {
            return None;
        }
        if !valid_sl_tp(side, price, stop_loss, take_profit) {
            return None;
        }
        let ladder = build_take_profit_ladder(side, price, qty, targets)?;
        let pos_id = self.next_id();
        self.positions.push(Position {
            id: pos_id,
            symbol: symbol.to_string(),
            side,
            qty,
            entry: price,
            stop_loss,
            take_profit,
            take_profits: ladder,
            opened_at: ts,
        });
        let fill_id = self.next_id();
        self.history.push(Fill {
            id: fill_id,
            symbol: symbol.to_string(),
            side,
            qty,
            price,
            ts,
            pnl: 0.0,
            kind: "open".to_string(),
            note: None,
        });
        Some(pos_id)
    }

    /// Submit an order. `Market` fills immediately (same as `place_market`);
    /// `Limit`/`Stop` are stored until touched by `on_price`. Returns the order
    /// id, or the position id for market orders.
    pub fn place_pending(
        &mut self,
        symbol: &str,
        side: Side,
        order_type: OrderType,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    ) -> Option<u64> {
        self.place_pending_with_ladder(
            symbol,
            side,
            order_type,
            qty,
            price,
            ts,
            stop_loss,
            take_profit,
            Vec::new(),
        )
    }

    /// Submit an order with its TP ladder already attached. Pending orders retain
    /// the ladder until activation; market orders create position + ladder atomically.
    pub fn place_pending_with_ladder(
        &mut self,
        symbol: &str,
        side: Side,
        order_type: OrderType,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        targets: Vec<(f64, f64)>,
    ) -> Option<u64> {
        if !qty.is_finite() || qty <= 0.0 || !price.is_finite() || price <= 0.0 {
            return None;
        }
        if !valid_sl_tp(side, price, stop_loss, take_profit) {
            return None;
        }
        let ladder = build_take_profit_ladder(side, price, qty, targets)?;
        if order_type == OrderType::Market {
            return self.place_market_with_ladder(
                symbol,
                side,
                qty,
                price,
                ts,
                stop_loss,
                take_profit,
                ladder.iter().map(|t| (t.price, t.qty)).collect(),
            );
        }
        let id = self.next_id();
        self.orders.push(PendingOrder {
            id,
            symbol: symbol.to_string(),
            side,
            order_type,
            qty,
            price,
            stop_loss,
            take_profit,
            take_profits: ladder,
            created_at: ts,
        });
        Some(id)
    }

    /// Place a market order only if the notional does not exceed `equity` by
    /// more than a factor of `max_leverage` (1.0 means no leverage).
    pub fn place_market_checked(
        &mut self,
        symbol: &str,
        side: Side,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        equity: f64,
        max_leverage: f64,
    ) -> Option<u64> {
        if !equity.is_finite() || equity <= 0.0 {
            return None;
        }
        let notional = (qty * price).abs();
        let limit = equity * max_leverage.max(0.0);
        if notional > limit + 1e-9 {
            return None;
        }
        self.place_market(symbol, side, qty, price, ts, stop_loss, take_profit)
    }

    /// Place a pending order only if the notional does not exceed `equity`.
    pub fn place_pending_checked(
        &mut self,
        symbol: &str,
        side: Side,
        order_type: OrderType,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        equity: f64,
        max_leverage: f64,
    ) -> Option<u64> {
        if !equity.is_finite() || equity <= 0.0 {
            return None;
        }
        let notional = (qty * price).abs();
        let limit = equity * max_leverage.max(0.0);
        if notional > limit + 1e-9 {
            return None;
        }
        self.place_pending(
            symbol,
            side,
            order_type,
            qty,
            price,
            ts,
            stop_loss,
            take_profit,
        )
    }
    /// Checked market order variant that preserves the account exposure limit
    /// while attaching all partial exits before the position becomes visible.
    pub fn place_market_checked_with_ladder(
        &mut self,
        symbol: &str,
        side: Side,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        equity: f64,
        max_leverage: f64,
        targets: Vec<(f64, f64)>,
    ) -> Option<u64> {
        if !equity.is_finite() || equity <= 0.0 || !max_leverage.is_finite() {
            return None;
        }
        let notional = qty * price;
        let limit = equity * max_leverage.max(0.0);
        if !notional.is_finite() || notional < 0.0 || notional > limit + 1e-9 {
            return None;
        }
        self.place_market_with_ladder(
            symbol,
            side,
            qty,
            price,
            ts,
            stop_loss,
            take_profit,
            targets,
        )
    }

    /// Checked pending-order variant; the exposure check and TP validation both
    /// complete before any pending order is inserted.
    pub fn place_pending_checked_with_ladder(
        &mut self,
        symbol: &str,
        side: Side,
        order_type: OrderType,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        equity: f64,
        max_leverage: f64,
        targets: Vec<(f64, f64)>,
    ) -> Option<u64> {
        if !equity.is_finite() || equity <= 0.0 || !max_leverage.is_finite() {
            return None;
        }
        let notional = qty * price;
        let limit = equity * max_leverage.max(0.0);
        if !notional.is_finite() || notional < 0.0 || notional > limit + 1e-9 {
            return None;
        }
        self.place_pending_with_ladder(
            symbol,
            side,
            order_type,
            qty,
            price,
            ts,
            stop_loss,
            take_profit,
            targets,
        )
    }

    /// Age of the last quote for a symbol, in milliseconds. Returns None if no
    /// quote has been received.
    pub fn quote_age_ms(&self, symbol: &str, now_ts: Ts) -> Option<i64> {
        self.last_quote_ts.get(symbol).map(|&qt| {
            if now_ts >= qt {
                now_ts - qt
            } else {
                0 // clock skew: treat as fresh
            }
        })
    }

    /// Whether the last quote for a symbol is older than `max_age_ms`.
    pub fn quote_is_stale(&self, symbol: &str, now_ts: Ts, max_age_ms: i64) -> bool {
        match self.quote_age_ms(symbol, now_ts) {
            Some(age) => age > max_age_ms,
            None => true, // no quote received yet
        }
    }

    /// Place a market order, rejecting it if the quote is stale (unless a
    /// manual price is used, which bypasses the freshness check).
    pub fn place_market_fresh(
        &mut self,
        symbol: &str,
        side: Side,
        qty: f64,
        price: f64,
        ts: Ts,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        manual_price: bool,
        max_age_ms: i64,
    ) -> Option<u64> {
        if !manual_price && self.quote_is_stale(symbol, ts, max_age_ms) {
            return None;
        }
        self.place_market(symbol, side, qty, price, ts, stop_loss, take_profit)
    }
    pub fn cancel_order(&mut self, id: u64) -> bool {
        if let Some(pos) = self.orders.iter().position(|o| o.id == id) {
            self.orders.remove(pos);
            true
        } else {
            false
        }
    }

    /// Amend the stop loss / take profit of an open position. Returns false
    /// if the position does not exist or the new levels are invalid for the
    /// position's side. The previous and new levels are recorded in history.
    pub fn amend_position(
        &mut self,
        id: u64,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        ts: Ts,
    ) -> bool {
        let Some(idx) = self.positions.iter().position(|p| p.id == id) else {
            return false;
        };
        let entry = self.positions[idx].entry;
        let side = self.positions[idx].side;
        let symbol = self.positions[idx].symbol.clone();
        let qty = self.positions[idx].qty;
        let old_sl = self.positions[idx].stop_loss;
        let old_tp = self.positions[idx].take_profit;
        if !valid_sl_tp(side, entry, stop_loss, take_profit) {
            return false;
        }
        self.positions[idx].stop_loss = stop_loss;
        self.positions[idx].take_profit = take_profit;
        let note = format!(
            "SL {} -> {}; TP {} -> {}",
            old_sl
                .map(crate::fmt::fmt_price_auto)
                .unwrap_or_else(|| "—".into()),
            stop_loss
                .map(crate::fmt::fmt_price_auto)
                .unwrap_or_else(|| "—".into()),
            old_tp
                .map(crate::fmt::fmt_price_auto)
                .unwrap_or_else(|| "—".into()),
            take_profit
                .map(crate::fmt::fmt_price_auto)
                .unwrap_or_else(|| "—".into()),
        );
        self.history.push(Fill {
            id: self.next_id(),
            symbol,
            side,
            qty,
            price: entry,
            ts,
            pnl: 0.0,
            kind: "amend".to_string(),
            note: Some(note),
        });
        true
    }

    /// Resize an open paper position at the current market price.
    /// Reductions are realized as partial closes; increases are added at market
    /// and the position entry is recalculated as a quantity-weighted average.
    pub fn resize_position(&mut self, id: u64, new_qty: f64, price: f64, ts: Ts) -> bool {
        if !new_qty.is_finite() || new_qty <= 0.0 || !price.is_finite() || price <= 0.0 {
            return false;
        }
        let Some(pos) = self.positions.iter().find(|p| p.id == id).cloned() else {
            return false;
        };
        if (new_qty - pos.qty).abs() <= 1e-12 {
            return true;
        }
        if new_qty < pos.qty {
            return self.close_position_partial(id, pos.qty - new_qty, price, ts);
        }
        if !pos.qty.is_finite() || pos.qty <= 0.0 || !pos.entry.is_finite() || pos.entry <= 0.0 {
            return false;
        }
        let added = new_qty - pos.qty;
        let average_entry = (pos.entry * pos.qty + price * added) / new_qty;
        if !average_entry.is_finite()
            || average_entry <= 0.0
            || !valid_sl_tp(pos.side, average_entry, pos.stop_loss, pos.take_profit)
        {
            return false;
        }
        // Existing unfilled targets must remain beyond the new weighted entry.
        let ladder_valid = pos.take_profits.iter().filter(|target| !target.hit).all(|target| {
            match pos.side {
                Side::Buy => target.price > average_entry,
                Side::Sell => target.price < average_entry,
            }
        });
        if !ladder_valid {
            return false;
        }
        let Some(idx) = self.positions.iter().position(|p| p.id == id) else {
            return false;
        };
        let allocation_scale = new_qty / pos.qty;
        if !allocation_scale.is_finite()
            || pos.take_profits.iter().any(|target| {
                !target.hit && !(target.qty * allocation_scale).is_finite()
            })
        {
            return false;
        }
        self.positions[idx].qty = new_qty;
        self.positions[idx].entry = average_entry;
        for target in self.positions[idx].take_profits.iter_mut().filter(|target| !target.hit) {
            target.qty *= allocation_scale;
        }
        reconcile_take_profit_allocations(&mut self.positions[idx]);
        let fill_id = self.next_id();
        self.history.push(Fill {
            id: fill_id,
            symbol: pos.symbol,
            side: pos.side,
            qty: added,
            price,
            ts,
            pnl: 0.0,
            kind: "add".to_string(),
            note: Some(format!("Position volume increased to {}", crate::fmt::fmt_qty(new_qty))),
        });
        true
    }

    /// Process a price update / candle range for `symbol`:
    /// 1. Trigger pending orders touched by the range (fill at order price).
    /// 2. Check SL/TP of open positions using high/low; stop loss is checked
    ///    before take profit when both are touched. Realized P&L is added to
    ///    balance and a `"sl"`/`"tp"` fill is appended.
    pub fn on_price(&mut self, symbol: &str, high: f64, low: f64, price: f64, ts: Ts) {
        if !price.is_finite() {
            return;
        }
        if ts > 0 {
            self.last_quote_ts.insert(symbol.to_string(), ts);
        }
        let hi = if high.is_finite() { high } else { price };
        let lo = if low.is_finite() { low } else { price };

        // 1) Trigger pending orders.
        let mut triggered: Vec<PendingOrder> = Vec::new();
        let mut remaining: Vec<PendingOrder> = Vec::with_capacity(self.orders.len());
        for o in self.orders.drain(..) {
            let hit = if o.symbol != symbol {
                false
            } else {
                match (o.order_type, o.side) {
                    (OrderType::Limit, Side::Buy) => lo <= o.price,
                    (OrderType::Limit, Side::Sell) => hi >= o.price,
                    (OrderType::Stop, Side::Buy) => hi >= o.price,
                    (OrderType::Stop, Side::Sell) => lo <= o.price,
                    (OrderType::Market, _) => true,
                }
            };
            if hit {
                triggered.push(o);
            } else {
                remaining.push(o);
            }
        }
        self.orders = remaining;
        for o in triggered {
            let fill_price = if o.price.is_finite() && o.price > 0.0 {
                o.price
            } else {
                price
            };
            self.positions.push(Position {
                id: o.id,
                symbol: o.symbol.clone(),
                side: o.side,
                qty: o.qty,
                entry: fill_price,
                stop_loss: o.stop_loss,
                take_profit: o.take_profit,
                take_profits: o.take_profits,
                opened_at: ts,
            });
            let fill_id = self.next_id();
            self.history.push(Fill {
                id: fill_id,
                symbol: o.symbol,
                side: o.side,
                qty: o.qty,
                price: fill_price,
                ts,
                pnl: 0.0,
                kind: "order".to_string(),
                note: None,
            });
        }

        // 2) Check SL/TP of positions.
        let mut i = 0;
        while i < self.positions.len() {
            let pos = &self.positions[i];
            if pos.symbol != symbol {
                i += 1;
                continue;
            }
            let sl_hit = match (pos.stop_loss, pos.side) {
                (Some(sl), Side::Buy) => lo <= sl,
                (Some(sl), Side::Sell) => hi >= sl,
                (None, _) => false,
            };
            if sl_hit {
                let pos = self.positions.remove(i);
                let exit_price = pos.stop_loss.unwrap_or(price);
                let pnl = Self::calc_pnl(&pos, exit_price);
                self.balance += pnl;
                self.history.push(Fill {
                    id: self.next_id(),
                    symbol: pos.symbol,
                    side: pos.side,
                    qty: pos.qty,
                    price: exit_price,
                    ts,
                    pnl,
                    kind: "sl".to_string(),
                    note: None,
                });
                continue;
            }

            let mut target_idx = 0;
            while target_idx < self.positions[i].take_profits.len() {
                let target = self.positions[i].take_profits[target_idx].clone();
                let hit = match self.positions[i].side {
                    Side::Buy => hi >= target.price,
                    Side::Sell => lo <= target.price,
                };
                if !target.hit && hit {
                    let close_qty = target.qty.min(self.positions[i].qty);
                    if close_qty > 0.0 {
                        let pos = self.positions[i].clone();
                        let pnl = Self::calc_pnl(&pos, target.price) / pos.qty * close_qty;
                        self.balance += pnl;
                        self.positions[i].qty -= close_qty;
                        self.positions[i].take_profits[target_idx].hit = true;
                        self.history.push(Fill {
                            id: self.next_id(),
                            symbol: pos.symbol,
                            side: pos.side,
                            qty: close_qty,
                            price: target.price,
                            ts,
                            pnl,
                            kind: "tp_partial".to_string(),
                            note: Some(format!("Take-profit target {}", target_idx + 1)),
                        });
                    } else {
                        self.positions[i].take_profits[target_idx].hit = true;
                    }
                }
                target_idx += 1;
            }
            if self.positions[i].qty <= 1e-12 {
                self.positions.remove(i);
                continue;
            }
            let final_tp_hit = match (self.positions[i].take_profit, self.positions[i].side) {
                (Some(tp), Side::Buy) => hi >= tp,
                (Some(tp), Side::Sell) => lo <= tp,
                (None, _) => false,
            };
            if final_tp_hit {
                let pos = self.positions.remove(i);
                let exit_price = pos.take_profit.unwrap_or(price);
                let pnl = Self::calc_pnl(&pos, exit_price);
                self.balance += pnl;
                self.history.push(Fill {
                    id: self.next_id(),
                    symbol: pos.symbol,
                    side: pos.side,
                    qty: pos.qty,
                    price: exit_price,
                    ts,
                    pnl,
                    kind: "tp".to_string(),
                    note: None,
                });
            } else {
                i += 1;
            }
        }
    }

    fn calc_pnl(pos: &Position, price: f64) -> f64 {
        match pos.side {
            Side::Buy => (price - pos.entry) * pos.qty,
            Side::Sell => (pos.entry - price) * pos.qty,
        }
    }

    pub fn close_position(&mut self, id: u64, price: f64, ts: Ts) -> bool {
        if !price.is_finite() || price <= 0.0 {
            return false;
        }
        let Some(idx) = self.positions.iter().position(|p| p.id == id) else {
            return false;
        };
        let pos = self.positions.remove(idx);
        let pnl = Self::calc_pnl(&pos, price);
        self.balance += pnl;
        let fill_id = self.next_id();
        self.history.push(Fill {
            id: fill_id,
            symbol: pos.symbol,
            side: pos.side,
            qty: pos.qty,
            price,
            ts,
            pnl,
            kind: "close".to_string(),
            note: None,
        });
        true
    }

    /// Close a portion of an open position. Returns false if the position does
    /// not exist, the quantity is invalid, or it exceeds the open quantity.
    pub fn close_position_partial(&mut self, id: u64, qty: f64, price: f64, ts: Ts) -> bool {
        if !qty.is_finite() || qty <= 0.0 || !price.is_finite() || price <= 0.0 {
            return false;
        }
        let Some(idx) = self.positions.iter().position(|p| p.id == id) else {
            return false;
        };
        if qty > self.positions[idx].qty + 1e-12 {
            return false;
        }
        let pos = self.positions[idx].clone();
        let close_qty = qty.min(pos.qty);
        let pnl = if pos.side == Side::Buy {
            (price - pos.entry) * close_qty
        } else {
            (pos.entry - price) * close_qty
        };
        self.balance += pnl;
        self.history.push(Fill {
            id: self.next_id(),
            symbol: pos.symbol,
            side: pos.side,
            qty: close_qty,
            price,
            ts,
            pnl,
            kind: "partial_close".to_string(),
            note: None,
        });
        if close_qty >= pos.qty - 1e-12 {
            self.positions.remove(idx);
        } else {
            self.positions[idx].qty -= close_qty;
            reconcile_take_profit_allocations(&mut self.positions[idx]);
        }
        true
    }

    /// Configure an ordered partial take-profit ladder for an open position.
    /// The sum of target quantities must not exceed the current position size.
    pub fn set_take_profit_ladder(&mut self, id: u64, targets: Vec<(f64, f64)>) -> bool {
        let Some(idx) = self.positions.iter().position(|p| p.id == id) else {
            return false;
        };
        let pos = &self.positions[idx];
        let Some(ladder) = build_take_profit_ladder(pos.side, pos.entry, pos.qty, targets) else {
            return false;
        };
        self.positions[idx].take_profits = ladder;
        true
    }

    /// Move an open position's stop loss to its entry price once the trade is
    /// in profit. Returns false when the position is missing, not profitable,
    /// or already protected at break-even (or better).
    pub fn move_stop_to_breakeven(&mut self, id: u64, market_price: f64, ts: Ts) -> bool {
        if !market_price.is_finite() || market_price <= 0.0 {
            return false;
        }
        let Some(pos) = self.positions.iter().find(|p| p.id == id) else {
            return false;
        };
        let favorable = match pos.side {
            Side::Buy => market_price > pos.entry,
            Side::Sell => market_price < pos.entry,
        };
        if !favorable {
            return false;
        }
        let already_protected = match (pos.side, pos.stop_loss) {
            (Side::Buy, Some(sl)) => sl >= pos.entry,
            (Side::Sell, Some(sl)) => sl <= pos.entry,
            (_, None) => false,
        };
        if already_protected {
            return false;
        }
        self.amend_position(id, Some(pos.entry), pos.take_profit, ts)
    }

    /// Ratchet a position's stop loss behind the current market price.
    /// The stop only moves in the protective direction and never loosens.
    pub fn update_trailing_stop(
        &mut self,
        id: u64,
        market_price: f64,
        distance: f64,
        ts: Ts,
    ) -> bool {
        if !market_price.is_finite()
            || market_price <= 0.0
            || !distance.is_finite()
            || distance <= 0.0
        {
            return false;
        }
        let Some(idx) = self.positions.iter().position(|p| p.id == id) else {
            return false;
        };
        let pos = self.positions[idx].clone();
        let candidate = match pos.side {
            Side::Buy => {
                if market_price <= pos.entry {
                    return false;
                }
                market_price - distance
            }
            Side::Sell => {
                if market_price >= pos.entry {
                    return false;
                }
                market_price + distance
            }
        };
        if !candidate.is_finite() || candidate <= 0.0 {
            return false;
        }
        let improves = match (pos.side, pos.stop_loss) {
            (Side::Buy, Some(old)) => candidate > old,
            (Side::Sell, Some(old)) => candidate < old,
            (_, None) => true,
        };
        if !improves {
            return false;
        }
        let valid_vs_target = match (pos.side, pos.take_profit) {
            (Side::Buy, Some(tp)) => candidate < tp,
            (Side::Sell, Some(tp)) => candidate > tp,
            (_, None) => true,
        };
        if !valid_vs_target {
            return false;
        }
        self.positions[idx].stop_loss = Some(candidate);
        self.history.push(Fill {
            id: self.next_id(),
            symbol: pos.symbol,
            side: pos.side,
            qty: pos.qty,
            price: candidate,
            ts,
            pnl: 0.0,
            kind: "trailing_stop".to_string(),
            note: Some(format!(
                "Trailing stop updated to {}",
                crate::fmt::fmt_price_auto(candidate)
            )),
        });
        true
    }

    pub fn close_all(&mut self, symbol: &str, price: f64, ts: Ts) {
        let ids: Vec<u64> = self
            .positions
            .iter()
            .filter(|p| p.symbol == symbol)
            .map(|p| p.id)
            .collect();
        for id in ids {
            self.close_position(id, price, ts);
        }
    }

    pub fn position_pnl(&self, pos: &Position, price: f64) -> f64 {
        Self::calc_pnl(pos, price)
    }

    pub fn unrealized_pnl(&self, symbol: &str, price: f64) -> f64 {
        self.positions
            .iter()
            .filter(|p| p.symbol == symbol)
            .map(|p| Self::calc_pnl(p, price))
            .sum()
    }

    pub fn unrealized_all(&self, prices: &HashMap<String, f64>) -> f64 {
        self.positions
            .iter()
            .map(|p| {
                let price = prices.get(&p.symbol).copied().unwrap_or(p.entry);
                Self::calc_pnl(p, price)
            })
            .sum()
    }

    pub fn equity(&self, prices: &HashMap<String, f64>) -> f64 {
        self.balance + self.unrealized_all(prices)
    }

    pub fn realized_pnl(&self) -> f64 {
        self.history
            .iter()
            .rev()
            .take_while(|fill| fill.kind != "reset")
            .filter(|fill| {
                matches!(
                    fill.kind.as_str(),
                    "close" | "sl" | "tp" | "tp_partial" | "partial_close"
                )
            })
            .map(|fill| fill.pnl)
            .sum()
    }

    /// Apply a deposit or withdrawal. Cash-flow events are recorded in history
    /// but excluded from trading P&L by adjusting the performance baseline.
    pub fn adjust_balance(&mut self, new_balance: f64, ts: Ts) -> bool {
        if !new_balance.is_finite() || new_balance <= 0.0 {
            return false;
        }
        let delta = new_balance - self.balance;
        if delta.abs() < f64::EPSILON {
            return false;
        }
        self.balance = new_balance;
        self.initial_balance = (self.initial_balance + delta).max(0.01);
        let id = self.next_id();
        self.history.push(Fill {
            id,
            symbol: "ACCOUNT".to_string(),
            side: Side::Buy,
            qty: 0.0,
            price: new_balance,
            ts,
            pnl: delta,
            kind: "balance".to_string(),
            note: None,
        });
        true
    }

    /// Start a fresh paper-account session while preserving the audit history.
    pub fn reset(&mut self, new_balance: f64, ts: Ts) -> bool {
        if !new_balance.is_finite() || new_balance <= 0.0 {
            return false;
        }
        let delta = new_balance - self.balance;
        self.positions.clear();
        self.orders.clear();
        self.initial_balance = new_balance;
        self.balance = new_balance;
        let id = self.next_id();
        self.history.push(Fill {
            id,
            symbol: "ACCOUNT".to_string(),
            side: Side::Buy,
            qty: 0.0,
            price: new_balance,
            ts,
            pnl: delta,
            kind: "reset".to_string(),
            note: None,
        });
        true
    }

    /// Validate the account state loaded from disk. Returns false for any
    /// non-finite or non-positive balance/qty/price/SL/TP.
    pub fn validate(&self) -> bool {
        if !self.initial_balance.is_finite() || self.initial_balance <= 0.0 {
            return false;
        }
        if !self.balance.is_finite() || self.balance < 0.0 {
            return false;
        }
        for p in &self.positions {
            if !p.qty.is_finite() || p.qty <= 0.0 {
                return false;
            }
            if !p.entry.is_finite() || p.entry <= 0.0 {
                return false;
            }
            if let Some(sl) = p.stop_loss {
                if !sl.is_finite() || sl <= 0.0 {
                    return false;
                }
            }
            if let Some(tp) = p.take_profit {
                if !tp.is_finite() || tp <= 0.0 {
                    return false;
                }
            }
        }
        for o in &self.orders {
            if !o.qty.is_finite() || o.qty <= 0.0 {
                return false;
            }
            if !o.price.is_finite() || o.price <= 0.0 {
                return false;
            }
            if let Some(sl) = o.stop_loss {
                if !sl.is_finite() || sl <= 0.0 {
                    return false;
                }
            }
            if let Some(tp) = o.take_profit {
                if !tp.is_finite() || tp <= 0.0 {
                    return false;
                }
            }
        }
        true
    }

    /// Margin used, valued at the current market price (mark-to-market).
    pub fn margin_used_at(&self, prices: &HashMap<String, f64>) -> f64 {
        self.positions
            .iter()
            .map(|p| {
                let px = prices.get(&p.symbol).copied().unwrap_or(p.entry);
                (p.qty * px).abs()
            })
            .sum()
    }

    /// Free margin: equity minus mark-to-market margin used.
    pub fn free_margin(&self, prices: &HashMap<String, f64>) -> f64 {
        (self.equity(prices) - self.margin_used_at(prices)).max(0.0)
    }

    /// Margin level as a percentage (equity / used margin * 100).
    pub fn margin_level(&self, prices: &HashMap<String, f64>) -> Option<f64> {
        let used = self.margin_used_at(prices);
        if used > 0.0 {
            Some(self.equity(prices) / used * 100.0)
        } else {
            None
        }
    }
    pub fn margin_used(&self) -> f64 {
        self.positions.iter().map(|p| (p.entry * p.qty).abs()).sum()
    }

    /// Buying power still available for new orders (equity minus used margin).
    pub fn available_funds(&self, prices: &HashMap<String, f64>) -> f64 {
        self.equity(prices) - self.margin_used_at(prices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BTC: &str = "BTCUSDT";
    const ETH: &str = "ETHUSDT";

    fn acct() -> PaperAccount {
        PaperAccount::new(10_000.0)
    }

    #[test]
    fn resize_position_adds_at_market_and_reduces_with_realized_pnl() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 2.0, 100.0, 1, Some(90.0), Some(130.0))
            .expect("open position");

        assert!(a.resize_position(id, 3.0, 110.0, 2));
        let p = a.positions.iter().find(|p| p.id == id).unwrap();
        let expected_entry = (2.0 * 100.0 + 1.0 * 110.0) / 3.0;
        assert!((p.qty - 3.0).abs() < 1e-12);
        assert!((p.entry - expected_entry).abs() < 1e-12);
        assert_eq!(p.stop_loss, Some(90.0));
        assert_eq!(p.take_profit, Some(130.0));
        assert_eq!(a.history.last().unwrap().kind, "add");
        assert_eq!(a.history.last().unwrap().qty, 1.0);

        assert!(a.resize_position(id, 1.5, 120.0, 3));
        let p = a.positions.iter().find(|p| p.id == id).unwrap();
        assert!((p.qty - 1.5).abs() < 1e-12);
        assert!((a.balance - (10_000.0 + (120.0 - expected_entry) * 1.5)).abs() < 1e-9);
        assert_eq!(a.history.last().unwrap().kind, "partial_close");
    }

    #[test]
    fn resize_position_scales_remaining_tp_allocations_and_preserves_direction() {
        let mut a = acct();
        let id = a
            .place_market_with_ladder(
                BTC,
                Side::Buy,
                2.0,
                100.0,
                1,
                Some(90.0),
                None,
                vec![(120.0, 0.5), (130.0, 1.5)],
            )
            .expect("open position");

        assert!(a.resize_position(id, 4.0, 110.0, 2));
        let p = a.positions.iter().find(|p| p.id == id).unwrap();
        assert!((p.take_profits[0].qty - 1.0).abs() < 1e-12);
        assert!((p.take_profits[1].qty - 3.0).abs() < 1e-12);

        let before = a.positions.clone();
        let history_before = a.history.clone();
        // A very high add price would move the average entry beyond both targets.
        assert!(!a.resize_position(id, 5.0, 500.0, 3));
        assert_eq!(a.positions, before);
        assert_eq!(a.history, history_before);
    }

    #[test]
    fn resize_position_rejects_invalid_or_sl_tp_conflicting_changes_without_mutation() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(108.0))
            .expect("open position");
        let before_positions = a.positions.clone();
        let before_history = a.history.clone();

        assert!(!a.resize_position(id, 0.0, 110.0, 2));
        assert!(!a.resize_position(id, f64::NAN, 110.0, 2));
        // Adding at 120 would move the weighted average beyond the long TP.
        assert!(!a.resize_position(id, 2.0, 120.0, 2));
        assert_eq!(a.positions, before_positions);
        assert_eq!(a.history, before_history);
    }

    #[test]
    fn market_order_attaches_multi_tp_ladder_atomically() {
        let mut a = acct();
        let id = a
            .place_market_with_ladder(
                BTC,
                Side::Buy,
                1.0,
                100.0,
                1,
                Some(90.0),
                None,
                vec![(110.0, 0.25), (120.0, 0.25), (130.0, 0.30), (140.0, 0.20)],
            )
            .expect("market order with ladder");
        let p = a.positions.iter().find(|p| p.id == id).unwrap();
        assert_eq!(p.take_profits.len(), 4);
        assert_eq!(p.take_profits.iter().map(|t| t.qty).sum::<f64>(), 1.0);

        let positions_before = a.positions.clone();
        let history_before = a.history.clone();
        assert!(a
            .place_market_with_ladder(
                BTC,
                Side::Buy,
                1.0,
                100.0,
                2,
                None,
                None,
                vec![(110.0, 0.8), (109.0, 0.4)],
            )
            .is_none());
        assert_eq!(a.positions, positions_before);
        assert_eq!(a.history, history_before);
    }

    #[test]
    fn checked_ladder_orders_enforce_equity_limit_without_mutation() {
        let mut a = acct();
        assert!(a
            .place_market_checked_with_ladder(
                BTC,
                Side::Buy,
                2.0,
                100.0,
                1,
                None,
                None,
                100.0,
                1.0,
                vec![(110.0, 1.0)],
            )
            .is_none());
        assert!(a
            .place_pending_checked_with_ladder(
                BTC,
                Side::Buy,
                OrderType::Limit,
                2.0,
                100.0,
                1,
                None,
                None,
                100.0,
                1.0,
                vec![(110.0, 1.0)],
            )
            .is_none());
        assert!(a.positions.is_empty());
        assert!(a.orders.is_empty());
        assert!(a.history.is_empty());
        assert!(a
            .place_market_checked_with_ladder(
                BTC,
                Side::Buy,
                1.0,
                100.0,
                1,
                None,
                None,
                100.0,
                1.0,
                vec![(110.0, 1.0)],
            )
            .is_some());
    }

    #[test]
    fn pending_order_preserves_tp_ladder_when_activated() {
        let mut a = acct();
        let order_id = a
            .place_pending_with_ladder(
                BTC,
                Side::Buy,
                OrderType::Limit,
                1.0,
                95.0,
                1,
                Some(90.0),
                None,
                vec![(110.0, 0.4), (120.0, 0.6)],
            )
            .expect("pending order");
        assert_eq!(a.orders[0].take_profits.len(), 2);

        a.on_price(BTC, 100.0, 94.0, 95.0, 2);
        assert!(a.orders.is_empty());
        let position = a.positions.iter().find(|p| p.id == order_id).unwrap();
        assert_eq!(position.take_profits.len(), 2);
        assert_eq!(position.take_profits[0].price, 110.0);
        assert_eq!(position.take_profits[1].qty, 0.6);
    }

    #[test]
    fn manual_partial_close_reconciles_unfilled_tp_allocations() {
        let mut a = acct();
        let id = a
            .place_market_with_ladder(
                BTC,
                Side::Buy,
                1.0,
                100.0,
                1,
                None,
                None,
                vec![(110.0, 0.5), (120.0, 0.5)],
            )
            .unwrap();
        assert!(a.close_position_partial(id, 0.5, 105.0, 2));
        let p = &a.positions[0];
        assert!((p.qty - 0.5).abs() < 1e-12);
        assert!((p.take_profits.iter().map(|t| t.qty).sum::<f64>() - p.qty).abs() < 1e-12);
        assert!(p.take_profits.iter().all(|t| !t.hit));
    }

    #[test]
    fn legacy_pending_order_without_ladder_deserializes() {
        let json = r#"{"id":1,"symbol":"BTCUSDT","side":"Buy","order_type":"Limit","qty":1.0,"price":95.0,"stop_loss":null,"take_profit":null,"created_at":1}"#;
        let order: PendingOrder = serde_json::from_str(json).expect("legacy pending order");
        assert!(order.take_profits.is_empty());
    }

    #[test]
    fn multi_take_profit_closes_configured_quantities_automatically() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(90.0), None)
            .unwrap();
        assert!(a.set_take_profit_ladder(id, vec![(110.0, 0.4), (120.0, 0.6)]));
        a.on_price(BTC, 111.0, 109.0, 110.0, 2);
        assert_eq!(a.positions[0].qty, 0.6);
        assert_eq!(a.history.last().unwrap().kind, "tp_partial");
        assert!((a.balance - 10_004.0).abs() < 1e-9);
        assert!((a.realized_pnl() - 4.0).abs() < 1e-9);
        a.on_price(BTC, 121.0, 119.0, 120.0, 3);
        assert!(a.positions.is_empty());
        assert!((a.balance - 10_016.0).abs() < 1e-9);
    }

    #[test]
    fn take_profit_ladder_rejects_bad_order_and_overallocation() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, None, None)
            .unwrap();
        assert!(!a.set_take_profit_ladder(id, vec![(110.0, 0.7), (109.0, 0.4)]));
        assert!(!a.set_take_profit_ladder(id, vec![(110.0, 1.1)]));
        assert!(a.positions[0].take_profits.is_empty());
    }

    #[test]
    fn break_even_moves_stop_to_entry_only_after_price_is_favorable() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(90.0), None)
            .unwrap();
        assert!(!a.move_stop_to_breakeven(id, 100.0, 2));
        assert!(a.move_stop_to_breakeven(id, 105.0, 3));
        assert_eq!(a.positions[0].stop_loss, Some(100.0));
        assert!(!a.move_stop_to_breakeven(id, 106.0, 4));
    }

    #[test]
    fn trailing_stop_only_ratchets_in_the_protective_direction() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, None, Some(130.0))
            .unwrap();
        assert!(a.update_trailing_stop(id, 110.0, 5.0, 2));
        assert_eq!(a.positions[0].stop_loss, Some(105.0));
        assert!(!a.update_trailing_stop(id, 108.0, 5.0, 3));
        assert_eq!(a.positions[0].stop_loss, Some(105.0));
        assert!(a.update_trailing_stop(id, 120.0, 5.0, 4));
        assert_eq!(a.positions[0].stop_loss, Some(115.0));
    }

    #[test]
    fn balance_adjustment_is_audited_and_not_counted_as_trading_pnl() {
        let mut a = PaperAccount::new(1_000.0);
        a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, None, None)
            .expect("open");
        let id = a.positions[0].id;
        assert!(a.close_position(id, 110.0, 2));
        assert_eq!(a.realized_pnl(), 10.0);

        assert!(a.adjust_balance(1_100.0, 3));
        assert_eq!(a.balance, 1_100.0);
        assert_eq!(a.initial_balance, 1_090.0);
        assert_eq!(a.realized_pnl(), 10.0);
        let event = a.history.last().expect("cash flow event");
        assert_eq!(event.kind, "balance");
        assert_eq!(event.pnl, 90.0);
        assert_eq!(event.price, 1_100.0);
    }

    #[test]
    fn reset_preserves_history_and_starts_a_new_performance_period() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, None, None)
            .expect("open");
        assert!(a.close_position(id, 90.0, 2));
        let old_history_len = a.history.len();

        assert!(a.reset(5_000.0, 3));
        assert_eq!(a.balance, 5_000.0);
        assert_eq!(a.initial_balance, 5_000.0);
        assert!(a.positions.is_empty());
        assert!(a.orders.is_empty());
        assert_eq!(a.history.len(), old_history_len + 1);
        assert_eq!(a.history.last().unwrap().kind, "reset");
        assert_eq!(a.realized_pnl(), 0.0);
    }

    #[test]
    fn invalid_stop_loss_and_take_profit_are_rejected() {
        let mut a = acct();
        assert_eq!(
            a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(105.0), None),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, None, Some(95.0)),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Sell, 1.0, 100.0, 1, Some(95.0), None),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Sell, 1.0, 100.0, 1, None, Some(105.0)),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(f64::NAN), None),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, None, Some(0.0)),
            None
        );
        assert!(a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .is_some());
    }

    #[test]
    fn validate_rejects_corrupted_state() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .unwrap();
        assert!(a.validate());
        // corrupt balance
        a.balance = f64::NAN;
        assert!(!a.validate());
        a.balance = 1000.0;
        // corrupt qty
        a.positions[0].qty = 0.0;
        assert!(!a.validate());
    }

    #[test]
    fn amend_position_updates_sl_tp_and_records_history() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .expect("open");
        assert!(a.amend_position(id, Some(90.0), Some(120.0), 2));
        let p = a.positions.iter().find(|p| p.id == id).unwrap();
        assert_eq!(p.stop_loss, Some(90.0));
        assert_eq!(p.take_profit, Some(120.0));
        assert!(a.history.iter().any(|f| f.kind == "amend"));
        // invalid amend (SL above entry for long) leaves state unchanged
        assert!(!a.amend_position(id, Some(105.0), Some(120.0), 3));
        let p = a.positions.iter().find(|p| p.id == id).unwrap();
        assert_eq!(p.stop_loss, Some(90.0));
    }

    #[test]
    fn mark_to_market_margin_and_free_margin() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 2.0, 100.0, 1, None, None)
            .expect("open");
        let mut prices = HashMap::new();
        prices.insert(BTC.to_string(), 110.0);
        assert_eq!(a.margin_used_at(&prices), 220.0);
        assert_eq!(a.equity(&prices), 10000.0 + 20.0);
        assert_eq!(a.free_margin(&prices), 10020.0 - 220.0);
        let level = a.margin_level(&prices).unwrap();
        assert!((level - (10020.0 / 220.0 * 100.0)).abs() < 1e-9);
    }

    #[test]
    fn checked_placement_enforces_equity_limit() {
        let mut a = acct();
        // equity 1000, notional 2000 -> rejected
        assert_eq!(
            a.place_market_checked(BTC, Side::Buy, 20.0, 100.0, 1, None, None, 1000.0, 1.0),
            None
        );
        // equity 1000, notional 500 -> accepted
        assert!(a
            .place_market_checked(BTC, Side::Buy, 5.0, 100.0, 1, None, None, 1000.0, 1.0)
            .is_some());
    }

    #[test]
    fn negative_balance_policy_blocks_new_trades() {
        let mut a = acct();
        // drive balance negative via a large loss
        a.place_market(BTC, Side::Buy, 200.0, 100.0, 1, None, None)
            .expect("open");
        let id = a.positions[0].id;
        assert!(a.close_position(id, 1.0, 2));
        assert!(a.balance < 0.0);
        // new trade rejected because equity <= 0
        assert_eq!(
            a.place_market_checked(BTC, Side::Buy, 1.0, 100.0, 3, None, None, a.balance, 1.0),
            None
        );
    }

    #[test]
    fn partial_close_reduces_position_and_records_pnl() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 2.0, 100.0, 1, None, None)
            .expect("open");
        assert!(a.close_position_partial(id, 0.5, 110.0, 2));
        let p = a.positions.iter().find(|p| p.id == id).unwrap();
        assert!((p.qty - 1.5).abs() < 1e-9);
        assert!(a.history.iter().any(|f| f.kind == "partial_close"));
        // over-close rejected
        assert!(!a.close_position_partial(id, 5.0, 110.0, 3));
    }

    #[test]
    fn partial_close_full_removes_position() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, None, None)
            .expect("open");
        assert!(a.close_position_partial(id, 1.0, 110.0, 2));
        assert!(a.positions.is_empty());
    }

    #[test]
    fn quote_staleness_and_fresh_market_order() {
        let mut a = acct();
        a.on_price(BTC, 100.0, 100.0, 100.0, 1000);
        // fresh quote (age 0)
        assert!(!a.quote_is_stale(BTC, 1000, 5000));
        // stale quote (age > max)
        assert!(a.quote_is_stale(BTC, 10000, 5000));
        // no quote received -> stale
        assert!(a.quote_is_stale("NOPE", 1000, 5000));
        // fresh market order accepted
        assert!(a
            .place_market_fresh(BTC, Side::Buy, 1.0, 100.0, 1000, None, None, false, 5000)
            .is_some());
        // stale market order rejected
        assert!(a
            .place_market_fresh(BTC, Side::Buy, 1.0, 100.0, 10000, None, None, false, 5000)
            .is_none());
        // manual price bypasses staleness
        assert!(a
            .place_market_fresh(BTC, Side::Buy, 1.0, 100.0, 10000, None, None, true, 5000)
            .is_some());
    }

    #[test]
    fn clock_skew_treated_as_fresh() {
        let mut a = acct();
        a.on_price(BTC, 100.0, 100.0, 100.0, 1000);
        // now < quote ts -> age 0
        assert!(!a.quote_is_stale(BTC, 500, 5000));
    }

    #[test]
    fn integration_multiple_partial_closes_accumulate_pnl() {
        let mut a = acct();
        let id = a
            .place_market(BTC, Side::Buy, 3.0, 100.0, 1, None, None)
            .expect("open");
        assert!(a.close_position_partial(id, 1.0, 110.0, 2));
        assert!(a.close_position_partial(id, 1.0, 120.0, 3));
        assert!(a.close_position_partial(id, 1.0, 130.0, 4));
        assert!(a.positions.is_empty());
        let expected = 10.0 + 20.0 + 30.0;
        assert!((a.realized_pnl() - expected).abs() < 1e-9);
    }

    #[test]
    fn integration_deposit_does_not_affect_realized_pnl() {
        let mut a = PaperAccount::new(1_000.0);
        let id = a
            .place_market(BTC, Side::Buy, 1.0, 100.0, 1, None, None)
            .expect("open");
        assert!(a.close_position(id, 110.0, 2));
        assert_eq!(a.realized_pnl(), 10.0);
        assert!(a.adjust_balance(2_000.0, 3));
        assert_eq!(a.realized_pnl(), 10.0);
        assert_eq!(a.balance, 2_000.0);
    }

    #[test]
    fn integration_reset_clears_open_positions() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .expect("open");
        assert_eq!(a.positions.len(), 1);
        assert!(a.reset(5_000.0, 2));
        assert!(a.positions.is_empty());
        assert!(a.orders.is_empty());
        assert_eq!(a.balance, 5_000.0);
    }

    #[test]
    fn integration_sl_and_tp_same_candle_uses_stop_first() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(105.0))
            .expect("open");
        // candle range covers both SL and TP
        a.on_price(BTC, 105.0, 95.0, 100.0, 2);
        assert!(a.positions.is_empty());
        // realized should reflect stop loss (-5), not take profit (+5)
        assert!((a.realized_pnl() + 5.0).abs() < 1e-9);
    }

    #[test]
    fn new_account_defaults() {
        let a = acct();
        assert_eq!(a.initial_balance, 10_000.0);
        assert_eq!(a.balance, 10_000.0);
        assert!(a.positions.is_empty());
        assert!(a.orders.is_empty());
        assert!(a.history.is_empty());
        assert_eq!(a.realized_pnl(), 0.0);
    }

    #[test]
    fn place_market_validation() {
        let mut a = acct();
        assert_eq!(
            a.place_market(BTC, Side::Buy, 0.0, 100.0, 1, None, None),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Buy, -1.0, 100.0, 1, None, None),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Buy, f64::NAN, 100.0, 1, None, None),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Buy, 1.0, 0.0, 1, None, None),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Buy, 1.0, -5.0, 1, None, None),
            None
        );
        assert_eq!(
            a.place_market(BTC, Side::Buy, 1.0, f64::INFINITY, 1, None, None),
            None
        );
        assert!(a.positions.is_empty());
        assert!(a.history.is_empty());
    }

    #[test]
    fn place_market_opens_position_and_open_fill() {
        let mut a = acct();
        let id = a.place_market(BTC, Side::Buy, 0.5, 100.0, 1000, Some(95.0), Some(110.0));
        assert_eq!(id, Some(1));
        assert_eq!(a.positions.len(), 1);
        let p = &a.positions[0];
        assert_eq!(p.id, 1);
        assert_eq!(p.symbol, BTC);
        assert_eq!(p.side, Side::Buy);
        assert_eq!(p.qty, 0.5);
        assert_eq!(p.entry, 100.0);
        assert_eq!(p.stop_loss, Some(95.0));
        assert_eq!(p.take_profit, Some(110.0));
        assert_eq!(p.opened_at, 1000);
        assert_eq!(a.balance, 10_000.0);
        assert_eq!(a.history.len(), 1);
        let f = &a.history[0];
        assert_eq!(f.kind, "open");
        assert_eq!(f.side, Side::Buy);
        assert_eq!(f.qty, 0.5);
        assert_eq!(f.price, 100.0);
        assert_eq!(f.ts, 1000);
        assert_eq!(f.pnl, 0.0);
        // Second trade gets distinct ids for positions and fills.
        let id2 = a
            .place_market(ETH, Side::Sell, 1.0, 200.0, 2000, None, None)
            .expect("id");
        assert!(id2 > 1);
        let ids: std::collections::HashSet<u64> = a.history.iter().map(|f| f.id).collect();
        assert_eq!(ids.len(), 2);
        let pos_ids: std::collections::HashSet<u64> = a.positions.iter().map(|p| p.id).collect();
        assert_eq!(pos_ids.len(), 2);
        assert!(!ids.contains(&id2));
        assert_eq!(a.orders.len(), 0);
    }

    #[test]
    fn long_and_short_unrealized_pnl() {
        let mut a = acct();
        let long_id = a
            .place_market(BTC, Side::Buy, 2.0, 100.0, 1, None, None)
            .expect("id");
        let short_id = a
            .place_market(ETH, Side::Sell, 3.0, 100.0, 1, None, None)
            .expect("id");
        let long = a
            .positions
            .iter()
            .find(|p| p.id == long_id)
            .cloned()
            .expect("long");
        let short = a
            .positions
            .iter()
            .find(|p| p.id == short_id)
            .cloned()
            .expect("short");
        assert_eq!(a.position_pnl(&long, 110.0), 20.0);
        assert_eq!(a.position_pnl(&long, 90.0), -20.0);
        assert_eq!(a.position_pnl(&short, 90.0), 30.0);
        assert_eq!(a.position_pnl(&short, 110.0), -30.0);
        assert_eq!(a.unrealized_pnl(BTC, 110.0), 20.0);
        assert_eq!(a.unrealized_pnl(ETH, 110.0), -30.0);
        assert_eq!(a.unrealized_pnl("NOPE", 110.0), 0.0);
        assert_eq!(a.equity(&HashMap::new()), 10_000.0);
    }

    #[test]
    fn unrealized_all_and_equity_with_prices() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 2.0, 100.0, 1, None, None)
            .expect("long");
        a.place_market(ETH, Side::Sell, 1.0, 200.0, 1, None, None)
            .expect("short");
        let mut prices = HashMap::new();
        prices.insert(BTC.to_string(), 110.0);
        prices.insert(ETH.to_string(), 190.0);
        assert_eq!(a.unrealized_all(&prices), 30.0);
        assert_eq!(a.equity(&prices), 10_030.0);
        // Missing symbols contribute zero (valued at entry).
        let mut only_btc = HashMap::new();
        only_btc.insert(BTC.to_string(), 110.0);
        assert_eq!(a.unrealized_all(&only_btc), 20.0);
        assert_eq!(a.equity(&only_btc), 10_020.0);
        assert_eq!(a.balance, 10_000.0);
        assert_eq!(a.realized_pnl(), 0.0);
    }

    #[test]
    fn pending_limit_buy_triggers_on_low() {
        let mut a = acct();
        let oid = a
            .place_pending(
                BTC,
                Side::Buy,
                OrderType::Limit,
                1.0,
                95.0,
                10,
                Some(90.0),
                Some(120.0),
            )
            .expect("order");
        assert_eq!(oid, 1);
        assert_eq!(a.orders.len(), 1);
        assert!(a.positions.is_empty());
        assert!(a.history.is_empty());

        // Low above limit: no fill.
        a.on_price(BTC, 98.0, 96.0, 97.0, 20);
        assert_eq!(a.orders.len(), 1);
        assert!(a.positions.is_empty());

        // Low touches the limit: fill at order price.
        a.on_price(BTC, 97.0, 95.0, 95.5, 30);
        assert!(a.orders.is_empty(), "order should be consumed");
        assert_eq!(a.positions.len(), 1);
        let p = &a.positions[0];
        assert_eq!(p.id, oid);
        assert_eq!(p.entry, 95.0);
        assert_eq!(p.stop_loss, Some(90.0));
        assert_eq!(p.take_profit, Some(120.0));
        assert_eq!(p.opened_at, 30);
        assert_eq!(a.history.len(), 1);
        assert_eq!(a.history[0].kind, "order");
        assert_eq!(a.history[0].price, 95.0);
        assert_eq!(a.history[0].qty, 1.0);
        assert_eq!(a.history[0].pnl, 0.0);
        assert_eq!(a.balance, 10_000.0);
    }

    #[test]
    fn pending_limit_sell_triggers_on_high() {
        let mut a = acct();
        a.place_pending(
            BTC,
            Side::Sell,
            OrderType::Limit,
            2.0,
            105.0,
            10,
            None,
            None,
        )
        .expect("order");
        a.on_price(BTC, 104.0, 99.0, 103.0, 20);
        assert_eq!(a.orders.len(), 1);
        assert!(a.positions.is_empty());
        a.on_price(BTC, 106.0, 100.0, 105.5, 30);
        assert!(a.orders.is_empty());
        assert_eq!(a.positions.len(), 1);
        assert_eq!(a.positions[0].side, Side::Sell);
        assert_eq!(a.positions[0].entry, 105.0);
        assert_eq!(a.history[0].kind, "order");
    }

    #[test]
    fn pending_stop_buy_and_sell() {
        let mut a = acct();
        a.place_pending(BTC, Side::Buy, OrderType::Stop, 1.0, 101.0, 10, None, None)
            .expect("buy stop");
        a.on_price(BTC, 100.5, 99.0, 100.0, 20);
        assert!(a.positions.is_empty());
        a.on_price(BTC, 101.0, 99.5, 101.0, 30);
        assert_eq!(a.positions.len(), 1);
        assert_eq!(a.positions[0].side, Side::Buy);
        assert_eq!(a.positions[0].entry, 101.0);

        let mut b = acct();
        b.place_pending(ETH, Side::Sell, OrderType::Stop, 1.0, 99.0, 10, None, None)
            .expect("sell stop");
        b.on_price(ETH, 101.0, 99.5, 100.0, 20);
        assert!(b.positions.is_empty());
        b.on_price(ETH, 100.0, 99.0, 99.2, 30);
        assert_eq!(b.positions.len(), 1);
        assert_eq!(b.positions[0].side, Side::Sell);
        assert_eq!(b.positions[0].entry, 99.0);
    }

    #[test]
    fn pending_market_fills_immediately() {
        let mut a = acct();
        let id = a
            .place_pending(
                BTC,
                Side::Buy,
                OrderType::Market,
                1.5,
                100.0,
                55,
                Some(95.0),
                None,
            )
            .expect("market");
        assert_eq!(id, 1);
        assert!(a.orders.is_empty());
        assert_eq!(a.positions.len(), 1);
        assert_eq!(a.positions[0].entry, 100.0);
        assert_eq!(a.history.len(), 1);
        assert_eq!(a.history[0].kind, "open");
        // Invalid quantities/prices reject market and pending orders alike.
        assert_eq!(
            a.place_pending(BTC, Side::Buy, OrderType::Market, 0.0, 100.0, 1, None, None),
            None
        );
        assert_eq!(
            a.place_pending(BTC, Side::Buy, OrderType::Limit, -1.0, 100.0, 1, None, None),
            None
        );
        assert_eq!(
            a.place_pending(BTC, Side::Buy, OrderType::Stop, 1.0, 0.0, 1, None, None),
            None
        );
        assert_eq!(
            a.place_pending(
                BTC,
                Side::Buy,
                OrderType::Limit,
                1.0,
                f64::NAN,
                1,
                None,
                None
            ),
            None
        );
        assert_eq!(a.orders.len(), 0);
    }

    #[test]
    fn cancel_order_works_and_prevents_fill() {
        let mut a = acct();
        let id = a
            .place_pending(BTC, Side::Buy, OrderType::Limit, 1.0, 95.0, 1, None, None)
            .expect("order");
        assert!(a.cancel_order(id));
        assert!(!a.cancel_order(id));
        assert!(a.orders.is_empty());
        a.on_price(BTC, 100.0, 90.0, 95.0, 2);
        assert!(a.positions.is_empty());
        assert!(a.history.is_empty());
    }

    #[test]
    fn long_stop_loss_and_take_profit() {
        // Stop loss.
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .expect("open");
        a.on_price(BTC, 105.0, 99.0, 104.0, 2);
        assert_eq!(a.positions.len(), 1);
        assert_eq!(a.balance, 10_000.0);
        a.on_price(BTC, 106.0, 94.0, 94.5, 3);
        assert!(a.positions.is_empty());
        assert_eq!(a.balance, 9_995.0);
        assert_eq!(a.realized_pnl(), -5.0);
        let f = a.history.last().expect("fill");
        assert_eq!(f.kind, "sl");
        assert_eq!(f.price, 95.0);
        assert_eq!(f.pnl, -5.0);
        assert_eq!(f.ts, 3);
        assert_eq!(f.side, Side::Buy);

        // Take profit.
        let mut b = acct();
        b.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .expect("open");
        b.on_price(BTC, 110.0, 99.0, 109.5, 4);
        assert!(b.positions.is_empty());
        assert_eq!(b.balance, 10_010.0);
        assert_eq!(b.history.last().map(|f| f.kind.as_str()), Some("tp"));
        assert_eq!(b.history.last().map(|f| f.pnl), Some(10.0));
        assert_eq!(b.realized_pnl(), 10.0);
    }

    #[test]
    fn both_stop_and_target_hit_uses_stop_first() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 2.0, 100.0, 1, Some(95.0), Some(110.0))
            .expect("open");
        a.on_price(BTC, 120.0, 90.0, 100.0, 2);
        assert!(a.positions.is_empty());
        assert_eq!(a.history.last().map(|f| f.kind.as_str()), Some("sl"));
        assert_eq!(a.history.last().map(|f| f.pnl), Some(-10.0));
        assert_eq!(a.balance, 9_990.0);
    }

    #[test]
    fn short_stop_loss_and_take_profit() {
        let mut a = acct();
        a.place_market(BTC, Side::Sell, 1.0, 100.0, 1, Some(105.0), Some(90.0))
            .expect("open");
        a.on_price(BTC, 104.0, 98.0, 101.0, 2);
        assert_eq!(a.positions.len(), 1);
        a.on_price(BTC, 106.0, 99.0, 105.5, 3);
        assert!(a.positions.is_empty());
        assert_eq!(a.history.last().map(|f| f.kind.as_str()), Some("sl"));
        assert_eq!(a.history.last().map(|f| f.pnl), Some(-5.0));
        assert_eq!(a.balance, 9_995.0);

        let mut b = acct();
        b.place_market(BTC, Side::Sell, 1.0, 100.0, 1, Some(105.0), Some(90.0))
            .expect("open");
        b.on_price(BTC, 101.0, 89.0, 90.5, 4);
        assert!(b.positions.is_empty());
        assert_eq!(b.history.last().map(|f| f.kind.as_str()), Some("tp"));
        assert_eq!(b.history.last().map(|f| f.pnl), Some(10.0));
        assert_eq!(b.balance, 10_010.0);
    }

    #[test]
    fn close_position_and_close_all() {
        let mut a = acct();
        let btc1 = a
            .place_market(BTC, Side::Buy, 2.0, 100.0, 1, None, None)
            .expect("btc1");
        a.place_market(ETH, Side::Sell, 1.0, 200.0, 1, None, None)
            .expect("eth");
        a.place_market(BTC, Side::Buy, 1.0, 110.0, 1, None, None)
            .expect("btc2");
        assert!(a.close_position(btc1, 120.0, 2));
        assert_eq!(a.balance, 10_040.0);
        let last = a.history.last().expect("close fill");
        assert_eq!(last.kind, "close");
        assert_eq!(last.pnl, 40.0);
        assert_eq!(last.price, 120.0);
        assert_eq!(a.positions.len(), 2);
        assert!(!a.close_position(btc1, 120.0, 3));
        assert!(!a.close_position(9_999, 120.0, 3));
        assert!(!a.close_position(a.positions[0].id, f64::NAN, 3));

        a.close_all(BTC, 130.0, 4);
        assert_eq!(a.positions.len(), 1);
        assert_eq!(a.positions[0].symbol, ETH);
        assert_eq!(a.balance, 10_060.0);
        assert_eq!(a.realized_pnl(), 60.0);
        a.close_all("NOPE", 1.0, 5);
        assert_eq!(a.positions.len(), 1);
    }

    #[test]
    fn on_price_ignores_other_symbols() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .expect("open");
        a.place_pending(BTC, Side::Buy, OrderType::Limit, 1.0, 90.0, 1, None, None)
            .expect("order");
        a.on_price(ETH, 200.0, 50.0, 150.0, 2);
        assert_eq!(a.positions.len(), 1);
        assert_eq!(a.orders.len(), 1);
        assert_eq!(a.balance, 10_000.0);
    }

    #[test]
    fn triggered_order_can_hit_stop_on_same_candle() {
        let mut a = acct();
        a.place_pending(
            BTC,
            Side::Buy,
            OrderType::Limit,
            1.0,
            95.0,
            1,
            Some(90.0),
            Some(120.0),
        )
        .expect("order");
        a.on_price(BTC, 96.0, 89.0, 91.0, 2);
        // Step 1 fills the limit at 95; step 2 checks SL/TP and stops out at 90.
        assert!(a.orders.is_empty());
        assert!(a.positions.is_empty());
        assert_eq!(a.history.len(), 2);
        assert_eq!(a.history[0].kind, "order");
        assert_eq!(a.history[1].kind, "sl");
        assert_eq!(a.history[1].price, 90.0);
        assert_eq!(a.history[1].pnl, -5.0);
        assert_eq!(a.balance, 9_995.0);
    }

    #[test]
    fn non_finite_price_update_is_ignored() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .expect("open");
        a.on_price(BTC, 120.0, 90.0, f64::NAN, 2);
        assert_eq!(a.positions.len(), 1);
        assert_eq!(a.balance, 10_000.0);
        // Non-finite high/low fall back to the price without panicking.
        a.on_price(BTC, f64::NAN, f64::NAN, 100.0, 3);
        assert_eq!(a.positions.len(), 1);
    }

    #[test]
    fn account_serde_roundtrip() {
        let mut a = acct();
        a.place_market(BTC, Side::Buy, 1.0, 100.0, 1, Some(95.0), Some(110.0))
            .expect("open");
        a.place_pending(ETH, Side::Sell, OrderType::Stop, 2.0, 190.0, 5, None, None)
            .expect("order");
        let json = serde_json::to_string(&a).expect("serialize");
        let back: PaperAccount = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, a);
    }
}

/// Price range that appeared since the previous live update. A forming candle's
/// high/low include trades from before an order existed, so an extreme only
/// counts when it moved since `prev`.
pub fn fresh_range(prev: Option<&crate::Candle>, cur: &crate::Candle) -> (f64, f64) {
    match prev {
        Some(p) if p.ts == cur.ts => (
            if cur.high > p.high { cur.high } else { cur.close },
            if cur.low < p.low { cur.low } else { cur.close },
        ),
        Some(p) if cur.ts > p.ts => (cur.high, cur.low),
        _ => (cur.close, cur.close),
    }
}

#[cfg(test)]
mod fresh_range_tests {
    use super::fresh_range;
    use crate::Candle;
    fn c(ts: i64, high: f64, low: f64, close: f64) -> Candle {
        Candle { ts, open: close, high, low, close, volume: 1.0 }
    }
    #[test]
    fn old_wick_is_ignored() {
        let prev = c(1, 110.0, 90.0, 100.0);
        assert_eq!(fresh_range(Some(&prev), &c(1, 110.0, 90.0, 101.0)), (101.0, 101.0));
        assert_eq!(fresh_range(None, &c(1, 110.0, 90.0, 100.0)), (100.0, 100.0));
    }
    #[test]
    fn new_wick_is_kept() {
        let prev = c(1, 110.0, 90.0, 100.0);
        assert_eq!(fresh_range(Some(&prev), &c(1, 115.0, 85.0, 100.0)), (115.0, 85.0));
        assert_eq!(fresh_range(Some(&prev), &c(2, 103.0, 97.0, 100.0)), (103.0, 97.0));
    }
}
