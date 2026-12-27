//! `rchart-core`: pure domain logic for RustChart.
//!
//! No I/O, networking or UI dependencies. Modules cover timeframes and candle
//! aggregation, technical indicators, drawings, paper trading, alerts and
//! formatting helpers. The public API follows
//! `/home/stapa/OpenBot/Shared/rustchart-specs/CORE_API.md`.

pub mod account_mode;
pub mod alerts;
pub mod backtest;
pub mod candles;
pub mod drawings;
pub mod fmt;
pub mod indicators;
pub mod paper;
pub mod time;
pub mod tool_settings;

pub use alerts::{evaluate_alerts, Alert, AlertCondition};
pub use backtest::{
    ema_crossover_signals, rsi_reversal_signals, run_backtest, sma_crossover_signals,
    BacktestConfig, BacktestError, BacktestReport, BacktestSignal, BacktestTrade, EquityPoint,
    SmaCrossConfig, StrategyRiskConfig,
};
pub use candles::{aggregate, heikin_ashi, merge_live_candle, Candle, Ts};
pub use drawings::{
    fib_extension_price, fib_label, fib_price, gann_price, measure_info, position_risk_reward,
    ChartPoint, Drawing, DrawingKind, DrawingStore, FIB_EXT_LEVELS, FIB_LEVELS, GANN_RATIOS,
};
pub use fmt::{
    decimals_for, fmt_pct, fmt_price, fmt_price_auto, fmt_qty, fmt_signed, fmt_utc_date,
    fmt_utc_datetime, fmt_utc_time, fmt_volume, nice_ticks, ts_to_ymd, ymd_to_ts,
};
pub use indicators::{
    compute_indicator, default_params, indicator_def, indicator_defs, IndicatorCategory,
    IndicatorDef, OutputSpec, ParamSpec, Plot, PlotKind,
};
pub use paper::{Fill, OrderType, PaperAccount, PendingOrder, Position, Side};
pub use time::{align_ts, Timeframe};

pub use tool_settings::{
    calculate_position_size, CalculatorSettings, ChannelAlertSettings, FibonacciSettings,
    LineAlertSettings, MeasureSettings, PositionSettings, PositionSize, PositionSizeError,
    PositionSizeInput, PriceAlertSettings, ToolSettings,
};
pub use paper::fresh_range;
