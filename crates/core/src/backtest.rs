//! Deterministic, candle-based backtesting primitives.
//!
//! Signals are supplied by the caller; this module deliberately contains no
//! strategy assumptions or I/O. If both SL and TP are touched in one candle,
//! the stop is assumed to fill first (conservative OHLC-only ordering).

use serde::{Deserialize, Serialize};

use crate::{Candle, Side};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct BacktestConfig {
    pub initial_balance: f64,
    /// Round-trip costs are charged per side, in basis points of notional.
    pub spread_bps: f64,
    pub slippage_bps: f64,
    pub commission_bps: f64,
}

impl Default for BacktestConfig {
    fn default() -> Self {
        Self {
            initial_balance: 10_000.0,
            spread_bps: 0.0,
            slippage_bps: 0.0,
            commission_bps: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct BacktestSignal {
    pub entry_index: usize,
    pub side: Side,
    pub qty: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BacktestTrade {
    pub entry_ts: i64,
    pub exit_ts: i64,
    pub side: Side,
    pub qty: f64,
    pub entry_price: f64,
    pub exit_price: f64,
    pub gross_pnl: f64,
    pub costs: f64,
    pub net_pnl: f64,
    pub exit_reason: String,
    pub balance_after: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EquityPoint {
    pub ts: i64,
    pub balance: f64,
    pub drawdown: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BacktestReport {
    pub initial_balance: f64,
    pub final_balance: f64,
    pub net_profit: f64,
    pub return_pct: f64,
    pub max_drawdown: f64,
    pub max_drawdown_pct: f64,
    pub total_trades: usize,
    pub winning_trades: usize,
    pub losing_trades: usize,
    pub win_rate_pct: f64,
    /// None when there are no losing trades (undefined / effectively infinite).
    pub profit_factor: Option<f64>,
    /// Balance after each completed trade, suitable for an equity curve.
    pub equity_curve: Vec<EquityPoint>,
    pub trades: Vec<BacktestTrade>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BacktestError {
    InvalidConfig,
    InvalidCandles,
    InvalidSignal,
}

fn valid_config(c: BacktestConfig) -> bool {
    c.initial_balance.is_finite()
        && c.initial_balance > 0.0
        && c.spread_bps.is_finite()
        && c.spread_bps >= 0.0
        && c.slippage_bps.is_finite()
        && c.slippage_bps >= 0.0
        && c.commission_bps.is_finite()
        && c.commission_bps >= 0.0
}

fn valid_candles(candles: &[Candle]) -> bool {
    !candles.is_empty()
        && candles.iter().all(|c| {
            c.open.is_finite()
                && c.high.is_finite()
                && c.low.is_finite()
                && c.close.is_finite()
                && c.open > 0.0
                && c.high >= c.low
                && c.high >= c.open.max(c.close)
                && c.low <= c.open.min(c.close)
                && c.volume.is_finite()
                && c.volume >= 0.0
        })
        && candles.windows(2).all(|w| w[0].ts < w[1].ts)
}

/// Run a single-position-at-a-time backtest over ordered OHLC candles.
pub fn run_backtest(
    candles: &[Candle],
    signals: &[BacktestSignal],
    config: BacktestConfig,
) -> Result<BacktestReport, BacktestError> {
    if !valid_config(config) {
        return Err(BacktestError::InvalidConfig);
    }
    if !valid_candles(candles) {
        return Err(BacktestError::InvalidCandles);
    }
    if signals.iter().any(|s| {
        s.entry_index >= candles.len()
            || !s.qty.is_finite()
            || s.qty <= 0.0
            || s.stop_loss.is_some_and(|p| !p.is_finite() || p <= 0.0)
            || s.take_profit.is_some_and(|p| !p.is_finite() || p <= 0.0)
    }) {
        return Err(BacktestError::InvalidSignal);
    }

    let mut sorted = signals.to_vec();
    sorted.sort_by_key(|s| s.entry_index);
    let mut trades = Vec::new();
    let mut equity_curve = vec![EquityPoint {
        ts: candles[0].ts,
        balance: config.initial_balance,
        drawdown: 0.0,
    }];
    let mut balance = config.initial_balance;
    let mut peak = balance;
    let mut max_dd: f64 = 0.0;
    let mut max_dd_pct: f64 = 0.0;
    let mut gross_wins = 0.0;
    let mut gross_losses = 0.0;
    let mut cursor = 0usize;
    // A single simulated account can hold only one position at a time.
    // Signals arriving before (or on) the previous exit candle are ignored.
    let mut last_exit_index: Option<usize> = None;

    while cursor < sorted.len() {
        let signal = sorted[cursor];
        cursor += 1;
        if last_exit_index.is_some_and(|last| signal.entry_index <= last) {
            continue;
        }
        let entry_candle = candles[signal.entry_index];
        let raw_entry = entry_candle.open;
        let half_cost = (config.spread_bps / 2.0 + config.slippage_bps) / 10_000.0;
        let entry_price = match signal.side {
            Side::Buy => raw_entry * (1.0 + half_cost),
            Side::Sell => raw_entry * (1.0 - half_cost),
        };
        let sl_valid = signal
            .stop_loss
            .map(|sl| match signal.side {
                Side::Buy => sl < entry_price,
                Side::Sell => sl > entry_price,
            })
            .unwrap_or(true);
        let tp_valid = signal
            .take_profit
            .map(|tp| match signal.side {
                Side::Buy => tp > entry_price,
                Side::Sell => tp < entry_price,
            })
            .unwrap_or(true);
        if !sl_valid || !tp_valid {
            return Err(BacktestError::InvalidSignal);
        }

        let mut exit_price = candles.last().expect("non-empty candles").close;
        let mut exit_index = candles.len() - 1;
        let mut exit_reason = "end_of_data".to_string();
        for (i, candle) in candles.iter().enumerate().skip(signal.entry_index) {
            let sl_hit = signal
                .stop_loss
                .map(|sl| match signal.side {
                    Side::Buy => candle.low <= sl,
                    Side::Sell => candle.high >= sl,
                })
                .unwrap_or(false);
            let tp_hit = signal
                .take_profit
                .map(|tp| match signal.side {
                    Side::Buy => candle.high >= tp,
                    Side::Sell => candle.low <= tp,
                })
                .unwrap_or(false);
            if sl_hit {
                exit_price = signal.stop_loss.unwrap();
                exit_index = i;
                exit_reason = "stop_loss".into();
                break;
            }
            if tp_hit {
                exit_price = signal.take_profit.unwrap();
                exit_index = i;
                exit_reason = "take_profit".into();
                break;
            }
        }

        last_exit_index = Some(exit_index);
        let raw_exit = exit_price;
        exit_price = match signal.side {
            Side::Buy => raw_exit * (1.0 - half_cost),
            Side::Sell => raw_exit * (1.0 + half_cost),
        };
        let direction = if signal.side == Side::Buy { 1.0 } else { -1.0 };
        let gross_pnl = (exit_price - entry_price) * signal.qty * direction;
        let commission_rate = config.commission_bps / 10_000.0;
        let costs = (entry_price + exit_price) * signal.qty * commission_rate;
        let net_pnl = gross_pnl - costs;
        balance += net_pnl;
        peak = peak.max(balance);
        let dd = (peak - balance).max(0.0);
        equity_curve.push(EquityPoint {
            ts: candles[exit_index].ts,
            balance,
            drawdown: dd,
        });
        max_dd = max_dd.max(dd);
        if peak > 0.0 {
            max_dd_pct = max_dd_pct.max(dd / peak * 100.0);
        }
        if net_pnl > 0.0 {
            gross_wins += net_pnl;
        } else if net_pnl < 0.0 {
            gross_losses += net_pnl.abs();
        }
        trades.push(BacktestTrade {
            entry_ts: entry_candle.ts,
            exit_ts: candles[exit_index].ts,
            side: signal.side,
            qty: signal.qty,
            entry_price,
            exit_price,
            gross_pnl,
            costs,
            net_pnl,
            exit_reason,
            balance_after: balance,
        });
    }

    let wins = trades.iter().filter(|t| t.net_pnl > 0.0).count();
    let losses = trades.iter().filter(|t| t.net_pnl < 0.0).count();
    let count = trades.len();
    Ok(BacktestReport {
        initial_balance: config.initial_balance,
        final_balance: balance,
        net_profit: balance - config.initial_balance,
        return_pct: (balance / config.initial_balance - 1.0) * 100.0,
        max_drawdown: max_dd,
        max_drawdown_pct: max_dd_pct,
        total_trades: count,
        winning_trades: wins,
        losing_trades: losses,
        win_rate_pct: if count == 0 {
            0.0
        } else {
            wins as f64 / count as f64 * 100.0
        },
        profit_factor: if gross_losses == 0.0 {
            None
        } else {
            Some(gross_wins / gross_losses)
        },
        equity_curve,
        trades,
    })
}

/// Parameters for a simple moving-average crossover strategy.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct SmaCrossConfig {
    pub fast_period: usize,
    pub slow_period: usize,
    pub qty: f64,
    /// Stop distance from the next candle's open, as a fraction (0.01 = 1%).
    pub stop_loss_pct: Option<f64>,
    /// Target distance from the next candle's open, as a fraction.
    pub take_profit_pct: Option<f64>,
}

/// Build non-lookahead SMA crossover signals. A crossover confirmed at candle
/// close is entered at the following candle's open.
pub fn sma_crossover_signals(
    candles: &[Candle],
    config: SmaCrossConfig,
) -> Result<Vec<BacktestSignal>, BacktestError> {
    if config.fast_period == 0
        || config.slow_period <= config.fast_period
        || !config.qty.is_finite()
        || config.qty <= 0.0
        || config
            .stop_loss_pct
            .is_some_and(|v| !v.is_finite() || v <= 0.0 || v >= 1.0)
        || config
            .take_profit_pct
            .is_some_and(|v| !v.is_finite() || v <= 0.0 || v >= 1.0)
        || !valid_candles(candles)
    {
        return Err(BacktestError::InvalidSignal);
    }
    if candles.len() <= config.slow_period {
        return Ok(Vec::new());
    }

    let sma = |end: usize, period: usize| -> f64 {
        candles[end + 1 - period..=end]
            .iter()
            .map(|c| c.close)
            .sum::<f64>()
            / period as f64
    };

    let mut signals = Vec::new();
    let mut previous_diff: Option<f64> = None;
    for index in (config.slow_period - 1)..candles.len() - 1 {
        let diff = sma(index, config.fast_period) - sma(index, config.slow_period);
        if let Some(prev) = previous_diff {
            let side = if prev <= 0.0 && diff > 0.0 {
                Some(Side::Buy)
            } else if prev >= 0.0 && diff < 0.0 {
                Some(Side::Sell)
            } else {
                None
            };
            if let Some(side) = side {
                // The signal is known only after this candle closes.
                let entry_index = index + 1;
                let entry = candles[entry_index].open;
                let (stop_loss, take_profit) = match side {
                    Side::Buy => (
                        config.stop_loss_pct.map(|p| entry * (1.0 - p)),
                        config.take_profit_pct.map(|p| entry * (1.0 + p)),
                    ),
                    Side::Sell => (
                        config.stop_loss_pct.map(|p| entry * (1.0 + p)),
                        config.take_profit_pct.map(|p| entry * (1.0 - p)),
                    ),
                };
                signals.push(BacktestSignal {
                    entry_index,
                    side,
                    qty: config.qty,
                    stop_loss,
                    take_profit,
                });
            }
        }
        previous_diff = Some(diff);
    }
    Ok(signals)
}

/// Shared risk settings for indicator-driven strategies.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct StrategyRiskConfig {
    pub qty: f64,
    pub stop_loss_pct: Option<f64>,
    pub take_profit_pct: Option<f64>,
}

fn risk_levels(side: Side, entry: f64, risk: StrategyRiskConfig) -> (Option<f64>, Option<f64>) {
    match side {
        Side::Buy => (
            risk.stop_loss_pct.map(|p| entry * (1.0 - p)),
            risk.take_profit_pct.map(|p| entry * (1.0 + p)),
        ),
        Side::Sell => (
            risk.stop_loss_pct.map(|p| entry * (1.0 + p)),
            risk.take_profit_pct.map(|p| entry * (1.0 - p)),
        ),
    }
}

fn valid_risk(risk: StrategyRiskConfig) -> bool {
    risk.qty.is_finite()
        && risk.qty > 0.0
        && risk
            .stop_loss_pct
            .is_none_or(|p| p.is_finite() && p > 0.0 && p < 1.0)
        && risk
            .take_profit_pct
            .is_none_or(|p| p.is_finite() && p > 0.0 && p < 1.0)
}

/// EMA crossover strategy. A cross is confirmed at close and entered next bar.
pub fn ema_crossover_signals(
    candles: &[Candle],
    fast_period: usize,
    slow_period: usize,
    risk: StrategyRiskConfig,
) -> Result<Vec<BacktestSignal>, BacktestError> {
    if fast_period == 0
        || slow_period <= fast_period
        || !valid_risk(risk)
        || !valid_candles(candles)
    {
        return Err(BacktestError::InvalidSignal);
    }
    if candles.len() <= slow_period {
        return Ok(Vec::new());
    }
    let alpha_fast = 2.0 / (fast_period as f64 + 1.0);
    let alpha_slow = 2.0 / (slow_period as f64 + 1.0);
    let mut fast = candles[0].close;
    let mut slow = candles[0].close;
    let mut previous: Option<f64> = None;
    let mut signals = Vec::new();
    for i in 1..candles.len() {
        fast += alpha_fast * (candles[i].close - fast);
        slow += alpha_slow * (candles[i].close - slow);
        let diff = fast - slow;
        if let Some(prev) = previous {
            let side = if prev <= 0.0 && diff > 0.0 {
                Some(Side::Buy)
            } else if prev >= 0.0 && diff < 0.0 {
                Some(Side::Sell)
            } else {
                None
            };
            if let Some(side) = side {
                if i + 1 < candles.len() {
                    let entry = candles[i + 1].open;
                    let (stop_loss, take_profit) = risk_levels(side, entry, risk);
                    signals.push(BacktestSignal {
                        entry_index: i + 1,
                        side,
                        qty: risk.qty,
                        stop_loss,
                        take_profit,
                    });
                }
            }
        }
        previous = Some(diff);
    }
    Ok(signals)
}

/// RSI threshold-reversal strategy using a simple rolling gain/loss average.
/// Buy when RSI crosses up out of oversold; sell when it crosses down from overbought.
pub fn rsi_reversal_signals(
    candles: &[Candle],
    period: usize,
    oversold: f64,
    overbought: f64,
    risk: StrategyRiskConfig,
) -> Result<Vec<BacktestSignal>, BacktestError> {
    if period < 2
        || !oversold.is_finite()
        || !overbought.is_finite()
        || oversold <= 0.0
        || overbought >= 100.0
        || oversold >= overbought
        || !valid_risk(risk)
        || !valid_candles(candles)
    {
        return Err(BacktestError::InvalidSignal);
    }
    if candles.len() <= period + 1 {
        return Ok(Vec::new());
    }
    let mut values = vec![None; candles.len()];
    for i in period..candles.len() {
        let mut gains = 0.0;
        let mut losses = 0.0;
        for j in (i - period + 1)..=i {
            let change = candles[j].close - candles[j - 1].close;
            if change > 0.0 {
                gains += change;
            } else {
                losses -= change;
            }
        }
        let avg_gain = gains / period as f64;
        let avg_loss = losses / period as f64;
        values[i] = Some(if avg_loss == 0.0 {
            100.0
        } else if avg_gain == 0.0 {
            0.0
        } else {
            100.0 - 100.0 / (1.0 + avg_gain / avg_loss)
        });
    }
    let mut signals = Vec::new();
    for i in period + 1..candles.len() - 1 {
        let prev = values[i - 1].unwrap_or(50.0);
        let current = values[i].unwrap_or(50.0);
        let side = if prev <= oversold && current > oversold {
            Some(Side::Buy)
        } else if prev >= overbought && current < overbought {
            Some(Side::Sell)
        } else {
            None
        };
        if let Some(side) = side {
            let entry = candles[i + 1].open;
            let (stop_loss, take_profit) = risk_levels(side, entry, risk);
            signals.push(BacktestSignal {
                entry_index: i + 1,
                side,
                qty: risk.qty,
                stop_loss,
                take_profit,
            });
        }
    }
    Ok(signals)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(ts: i64, open: f64, high: f64, low: f64, close: f64) -> Candle {
        Candle {
            ts,
            open,
            high,
            low,
            close,
            volume: 1.0,
        }
    }

    #[test]
    fn sma_crossover_enters_on_next_candle_without_lookahead() {
        let candles = vec![
            c(1, 10.0, 10.0, 10.0, 10.0),
            c(2, 9.0, 9.0, 9.0, 9.0),
            c(3, 8.0, 8.0, 8.0, 8.0),
            c(4, 9.0, 9.0, 9.0, 9.0),
            c(5, 12.0, 12.0, 12.0, 12.0),
            c(6, 13.0, 13.0, 13.0, 13.0),
        ];
        let signals = sma_crossover_signals(
            &candles,
            SmaCrossConfig {
                fast_period: 2,
                slow_period: 3,
                qty: 1.0,
                stop_loss_pct: Some(0.02),
                take_profit_pct: Some(0.04),
            },
        )
        .unwrap();
        assert!(!signals.is_empty());
        assert!(signals.iter().all(|s| s.entry_index > 0));
        assert!(signals
            .iter()
            .all(|s| s.stop_loss.is_some() && s.take_profit.is_some()));
    }

    #[test]
    fn sma_crossover_rejects_invalid_periods() {
        let candles = vec![c(1, 10.0, 10.0, 10.0, 10.0), c(2, 11.0, 11.0, 11.0, 11.0)];
        let result = sma_crossover_signals(
            &candles,
            SmaCrossConfig {
                fast_period: 5,
                slow_period: 3,
                qty: 1.0,
                stop_loss_pct: None,
                take_profit_pct: None,
            },
        );
        assert_eq!(result, Err(BacktestError::InvalidSignal));
    }

    #[test]
    fn ema_crossover_emits_next_bar_entries() {
        let candles = vec![
            c(1, 10.0, 10.0, 10.0, 10.0),
            c(2, 9.0, 9.0, 9.0, 9.0),
            c(3, 8.0, 8.0, 8.0, 8.0),
            c(4, 9.0, 9.0, 9.0, 9.0),
            c(5, 12.0, 12.0, 12.0, 12.0),
            c(6, 13.0, 13.0, 13.0, 13.0),
        ];
        let risk = StrategyRiskConfig {
            qty: 1.0,
            stop_loss_pct: Some(0.01),
            take_profit_pct: Some(0.02),
        };
        let signals = ema_crossover_signals(&candles, 2, 3, risk).unwrap();
        assert!(!signals.is_empty());
        assert!(signals
            .iter()
            .all(|s| s.entry_index > 0 && s.stop_loss.is_some()));
    }

    #[test]
    fn rsi_reversal_rejects_invalid_thresholds() {
        let candles = vec![c(1, 10.0, 10.0, 10.0, 10.0), c(2, 11.0, 11.0, 11.0, 11.0)];
        let risk = StrategyRiskConfig {
            qty: 1.0,
            stop_loss_pct: None,
            take_profit_pct: None,
        };
        assert_eq!(
            rsi_reversal_signals(&candles, 14, 70.0, 30.0, risk),
            Err(BacktestError::InvalidSignal)
        );
    }

    #[test]
    fn strategy_builders_reject_take_profit_at_or_above_100_percent() {
        let candles = vec![
            c(1, 10.0, 10.0, 10.0, 10.0),
            c(2, 9.0, 9.0, 9.0, 9.0),
            c(3, 8.0, 8.0, 8.0, 8.0),
            c(4, 9.0, 9.0, 9.0, 9.0),
        ];
        let sma = sma_crossover_signals(
            &candles,
            SmaCrossConfig {
                fast_period: 1,
                slow_period: 2,
                qty: 1.0,
                stop_loss_pct: None,
                take_profit_pct: Some(1.0),
            },
        );
        assert_eq!(sma, Err(BacktestError::InvalidSignal));

        let risk = StrategyRiskConfig {
            qty: 1.0,
            stop_loss_pct: None,
            take_profit_pct: Some(1.0),
        };
        assert_eq!(
            ema_crossover_signals(&candles, 1, 2, risk),
            Err(BacktestError::InvalidSignal)
        );
        assert_eq!(
            rsi_reversal_signals(&candles, 2, 30.0, 70.0, risk),
            Err(BacktestError::InvalidSignal)
        );
    }

    #[test]
    fn checks_stop_and_target_on_entry_candle() {
        let candles = vec![
            c(1, 100.0, 112.0, 89.0, 105.0),
            c(2, 105.0, 106.0, 104.0, 105.0),
        ];
        let signals = vec![BacktestSignal {
            entry_index: 0,
            side: Side::Buy,
            qty: 1.0,
            stop_loss: Some(90.0),
            take_profit: Some(110.0),
        }];
        let report = run_backtest(&candles, &signals, BacktestConfig::default()).unwrap();
        assert_eq!(report.trades[0].exit_reason, "stop_loss");
        assert_eq!(report.trades[0].exit_ts, candles[0].ts);
    }

    #[test]
    fn backtest_closes_at_take_profit_and_reports_metrics() {
        let candles = vec![
            c(1, 100.0, 101.0, 99.0, 100.0),
            c(2, 100.0, 112.0, 99.0, 110.0),
        ];
        let signals = vec![BacktestSignal {
            entry_index: 0,
            side: Side::Buy,
            qty: 1.0,
            stop_loss: Some(90.0),
            take_profit: Some(110.0),
        }];
        let report = run_backtest(&candles, &signals, BacktestConfig::default()).unwrap();
        assert_eq!(report.total_trades, 1);
        assert_eq!(report.trades[0].exit_reason, "take_profit");
        assert!((report.net_profit - 10.0).abs() < 1e-9);
        assert_eq!(report.win_rate_pct, 100.0);
    }

    #[test]
    fn equity_curve_starts_at_initial_balance_and_tracks_closed_trades() {
        let candles = vec![
            c(1, 100.0, 101.0, 99.0, 100.0),
            c(2, 100.0, 112.0, 99.0, 110.0),
        ];
        let signals = vec![BacktestSignal {
            entry_index: 0,
            side: Side::Buy,
            qty: 1.0,
            stop_loss: None,
            take_profit: Some(110.0),
        }];
        let report = run_backtest(&candles, &signals, BacktestConfig::default()).unwrap();
        assert_eq!(report.equity_curve.len(), 2);
        assert_eq!(report.equity_curve[0].balance, 10_000.0);
        assert_eq!(report.equity_curve[1].balance, report.final_balance);
    }

    #[test]
    fn stop_loss_wins_when_same_candle_hits_stop_and_target() {
        let candles = vec![
            c(1, 100.0, 101.0, 99.0, 100.0),
            c(2, 100.0, 112.0, 88.0, 105.0),
        ];
        let signals = vec![BacktestSignal {
            entry_index: 0,
            side: Side::Buy,
            qty: 1.0,
            stop_loss: Some(90.0),
            take_profit: Some(110.0),
        }];
        let report = run_backtest(&candles, &signals, BacktestConfig::default()).unwrap();
        assert_eq!(report.trades[0].exit_reason, "stop_loss");
        assert!((report.net_profit + 10.0).abs() < 1e-9);
    }

    #[test]
    fn costs_are_deducted_from_trade_results() {
        let candles = vec![
            c(1, 100.0, 101.0, 99.0, 100.0),
            c(2, 100.0, 112.0, 99.0, 110.0),
        ];
        let signals = vec![BacktestSignal {
            entry_index: 0,
            side: Side::Buy,
            qty: 1.0,
            stop_loss: None,
            take_profit: Some(110.0),
        }];
        let config = BacktestConfig {
            commission_bps: 10.0,
            ..BacktestConfig::default()
        };
        let report = run_backtest(&candles, &signals, config).unwrap();
        assert!(report.net_profit < 10.0);
        assert!(report.trades[0].costs > 0.0);
    }

    #[test]
    fn ignores_signals_while_a_position_is_open() {
        let candles = vec![
            c(1, 100.0, 101.0, 99.0, 100.0),
            c(2, 100.0, 101.0, 99.0, 100.0),
            c(3, 100.0, 112.0, 99.0, 110.0),
            c(4, 110.0, 111.0, 109.0, 110.0),
        ];
        let signals = vec![
            BacktestSignal {
                entry_index: 0,
                side: Side::Buy,
                qty: 1.0,
                stop_loss: None,
                take_profit: Some(110.0),
            },
            BacktestSignal {
                entry_index: 1,
                side: Side::Sell,
                qty: 1.0,
                stop_loss: None,
                take_profit: None,
            },
        ];
        let report = run_backtest(&candles, &signals, BacktestConfig::default()).unwrap();
        assert_eq!(report.total_trades, 1);
        assert_eq!(report.trades[0].exit_reason, "take_profit");
    }

    #[test]
    fn empty_backtest_starts_equity_curve_at_first_candle() {
        let candles = vec![
            c(10, 100.0, 101.0, 99.0, 100.0),
            c(20, 101.0, 102.0, 100.0, 101.0),
        ];
        let report = run_backtest(&candles, &[], BacktestConfig::default()).unwrap();
        assert_eq!(report.total_trades, 0);
        assert_eq!(report.equity_curve.len(), 1);
        assert_eq!(report.equity_curve[0].ts, 10);
        assert_eq!(report.profit_factor, None);
    }

    #[test]
    fn rejects_bad_signal_and_bad_market_data() {
        let candles = vec![c(1, 100.0, 101.0, 99.0, 100.0)];
        let bad = vec![BacktestSignal {
            entry_index: 4,
            side: Side::Buy,
            qty: 1.0,
            stop_loss: None,
            take_profit: None,
        }];
        assert_eq!(
            run_backtest(&candles, &bad, BacktestConfig::default()),
            Err(BacktestError::InvalidSignal)
        );
        let malformed = vec![c(1, 100.0, 90.0, 95.0, 100.0)];
        assert_eq!(
            run_backtest(&malformed, &[], BacktestConfig::default()),
            Err(BacktestError::InvalidCandles)
        );
    }
}
