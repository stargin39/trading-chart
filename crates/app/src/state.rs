//! Application state, persistence, data-flow and domain glue for RustChart.

use crate::dialogs::Dialog;
use crate::theme::{Theme, ThemeMode};
use crate::tools::{Tool, ToolGroup};
use rchart_broker::{
    BrokerAccountId, BrokerAdapter, BrokerExecution, BrokerOrderType, BrokerPendingOrder,
    BrokerPosition, BrokerSide, BrokerTransaction, CredentialStore, ExecutionEnvironment,
    OandaBroker, OrderRequest, TimeInForce,
};
use rchart_core::{
    evaluate_alerts, fmt_price, fmt_price_auto, fmt_qty, merge_live_candle, Alert, AlertCondition,
    BacktestReport, Candle, ChartPoint, Drawing, DrawingKind, DrawingStore, Fill, IndicatorDef,
    OrderType, PaperAccount, PendingOrder, Plot, Position, Side, Timeframe, ToolSettings, Ts,
};
use rchart_data::{
    config_dir, default_watchlist, fetch_klines, fetch_klines_cached, fetch_klines_range,
    fetch_tickers, load_cached_klines, save_cached_klines, spawn_stream, symbol_info,
    validate_contract_qty, ContractSpec, StreamEvent, StreamHandle, Ticker,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[path = "backtest_env.rs"]
mod backtest_env;
use backtest_env::{BtJob, BtSession, BtWizard};

pub const HISTORY_LIMIT: usize = 1000;
pub const DEFAULT_BALANCE: f64 = 10_000.0;

fn default_stale_threshold() -> i64 {
    60000
}
fn default_max_risk() -> f64 {
    0.02
}
fn default_daily_loss() -> f64 {
    0.05
}
fn default_margin_call() -> f64 {
    100.0
}
fn default_next_workspace_id() -> u64 {
    1
}

pub fn now_ms() -> Ts {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Major forex sessions expressed in UTC: Tokyo 00–09, London 07–16,
/// New York 12–21. This is a market-session indicator, not an exchange calendar.
fn market_session_label(timestamp_ms: i64) -> String {
    let day = timestamp_ms.div_euclid(86_400_000);
    let weekday = (day + 4).rem_euclid(7); // Sunday = 0
    if weekday == 0 || weekday == 6 {
        return "Forex weekend".into();
    }
    let hour = timestamp_ms.rem_euclid(86_400_000) / 3_600_000;
    let mut active = Vec::new();
    if (0..9).contains(&hour) {
        active.push("Tokyo");
    }
    if (7..16).contains(&hour) {
        active.push("London");
    }
    if (12..21).contains(&hour) {
        active.push("New York");
    }
    if active.is_empty() {
        "Session transition".into()
    } else {
        active.join(" + ")
    }
}

fn parse_utc_date_ms(input: &str) -> Option<i64> {
    let mut parts = input.trim().split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some()
        || !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
    {
        return None;
    }
    let ts = rchart_core::ymd_to_ts(year, month, day);
    (rchart_core::ts_to_ymd(ts) == (year, month, day)).then_some(ts)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ChartType {
    Candles,
    Hollow,
    HeikinAshi,
    Bars,
    Line,
    Area,
}

impl ChartType {
    pub const ALL: [ChartType; 6] = [
        ChartType::Candles,
        ChartType::Hollow,
        ChartType::HeikinAshi,
        ChartType::Bars,
        ChartType::Line,
        ChartType::Area,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ChartType::Candles => "Candles",
            ChartType::Hollow => "Hollow candles",
            ChartType::HeikinAshi => "Heikin Ashi",
            ChartType::Bars => "Bars",
            ChartType::Line => "Line",
            ChartType::Area => "Area",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PaperSection {
    #[default]
    Overview,
    OrderTicket,
    Positions,
    Orders,
    History,
}

impl PaperSection {
    pub const ALL: [PaperSection; 5] = [
        PaperSection::Overview,
        PaperSection::OrderTicket,
        PaperSection::Positions,
        PaperSection::Orders,
        PaperSection::History,
    ];
    pub fn label(self) -> &'static str {
        match self {
            PaperSection::Overview => "Overview",
            PaperSection::OrderTicket => "Order",
            PaperSection::Positions => "Positions",
            PaperSection::Orders => "Orders",
            PaperSection::History => "History",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum RightTab {
    Details,
    Alerts,
    Paper,
    History,
    Broker,
}

impl RightTab {
    /// The right dock is an execution workspace, not a symbol-details panel.
    /// Keep the user-facing order stable: open trades, closed trades, alerts, account.
    pub const ALL: [RightTab; 4] = [
        RightTab::Paper,
        RightTab::History,
        RightTab::Alerts,
        RightTab::Broker,
    ];
    pub fn label(self) -> &'static str {
        match self {
            RightTab::Details => "Details",
            RightTab::Alerts => "Alerts",
            RightTab::Paper => "Trade",
            RightTab::History => "History",
            RightTab::Broker => "Account",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpanPreset {
    D1,
    D5,
    M1,
    M3,
    M6,
    Ytd,
    Y1,
    Y5,
    All,
}

impl SpanPreset {
    pub const ALL: [SpanPreset; 9] = [
        SpanPreset::D1,
        SpanPreset::D5,
        SpanPreset::M1,
        SpanPreset::M3,
        SpanPreset::M6,
        SpanPreset::Ytd,
        SpanPreset::Y1,
        SpanPreset::Y5,
        SpanPreset::All,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SpanPreset::D1 => "1D",
            SpanPreset::D5 => "5D",
            SpanPreset::M1 => "1M",
            SpanPreset::M3 => "3M",
            SpanPreset::M6 => "6M",
            SpanPreset::Ytd => "YTD",
            SpanPreset::Y1 => "1Y",
            SpanPreset::Y5 => "5Y",
            SpanPreset::All => "All",
        }
    }
    /// Span in milliseconds relative to the last candle; None means "everything".
    pub fn span_ms(self, last_ts: Ts) -> Option<i64> {
        const DAY: i64 = 86_400_000;
        match self {
            SpanPreset::D1 => Some(DAY),
            SpanPreset::D5 => Some(5 * DAY),
            SpanPreset::M1 => Some(30 * DAY),
            SpanPreset::M3 => Some(90 * DAY),
            SpanPreset::M6 => Some(180 * DAY),
            SpanPreset::Ytd => {
                let (y, _, _) = rchart_core::ts_to_ymd(last_ts);
                Some((last_ts - rchart_core::ymd_to_ts(y, 1, 1)).max(DAY))
            }
            SpanPreset::Y1 => Some(365 * DAY),
            SpanPreset::Y5 => Some(5 * 365 * DAY),
            SpanPreset::All => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub color: egui::Color32,
    pub born: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlertHistoryEntry {
    pub timestamp: Ts,
    pub symbol: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct ReplayState {
    pub active: bool,
    pub pos: usize,
    pub playing: bool,
    pub speed: f32,
    pub last_step: f64,
}

impl Default for ReplayState {
    fn default() -> Self {
        Self {
            active: false,
            pos: 0,
            playing: false,
            speed: 2.0,
            last_step: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DraftState {
    pub kind: DrawingKind,
    pub points: Vec<ChartPoint>,
    pub start_px: Option<egui::Pos2>,
}

#[derive(Clone, Debug)]
pub struct DragState {
    pub id: u64,
    pub handle: Option<usize>,
    /// Pointer position at drag start.
    pub start: egui::Pos2,
    /// Drawing anchors at drag start.
    pub orig: Vec<ChartPoint>,
    pub moved: bool,
}

pub enum FetchMsg {
    Klines {
        seq: u64,
        symbol: String,
        tf: Timeframe,
        result: Result<Vec<Candle>, String>,
    },
    Tickers {
        result: Result<Vec<Ticker>, String>,
    },
    Spark {
        symbol: String,
        result: Result<Vec<Candle>, String>,
    },
    BacktestRange {
        request_id: u64,
        strategy_lab: bool,
        symbol: String,
        tf: Timeframe,
        result: Result<Vec<Candle>, String>,
    },
}

#[derive(Clone)]
pub struct IndicatorInstance {
    pub def: IndicatorDef,
    pub params: BTreeMap<String, f64>,
    pub colors: Vec<usize>,
    pub visible: bool,
    pub plots: Vec<Plot>,
}

impl IndicatorInstance {
    pub fn new(id: &str) -> Option<Self> {
        let def = rchart_core::indicator_def(id)?;
        let params = rchart_core::default_params(id);
        let colors = def.outputs.iter().map(|o| o.color_slot).collect();
        Some(Self {
            def,
            params,
            colors,
            visible: true,
            plots: Vec::new(),
        })
    }

    pub fn recompute(&mut self, candles: &[Candle]) {
        match rchart_core::compute_indicator(&self.def.id, candles, &self.params) {
            Some(p) => self.plots = p,
            None => self.plots.clear(),
        }
    }

    pub fn color_idx(&self, plot_i: usize, slot: usize) -> usize {
        self.colors.get(plot_i).copied().unwrap_or(slot)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedIndicator {
    pub id: String,
    pub params: BTreeMap<String, f64>,
    pub colors: Vec<usize>,
    pub visible: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PersistedLayout {
    pub version: u32,
    pub theme: ThemeMode,
    pub symbol: String,
    pub timeframe: Timeframe,
    pub chart_type: ChartType,
    pub watchlist: Vec<String>,
    pub indicators: Vec<PersistedIndicator>,
    /// Drawings of the active symbol (kept for backwards compatibility).
    pub drawings: Vec<Drawing>,
    /// Auto-saved drawings per symbol.
    #[serde(default)]
    pub drawings_by_symbol: HashMap<String, DrawingStore>,
    pub alerts: Vec<Alert>,
    #[serde(default)]
    pub alert_history: Vec<AlertHistoryEntry>,
    pub paper: Option<PaperAccount>,
    #[serde(default)]
    pub paper_accounts: Vec<PaperAccount>,
    #[serde(default)]
    pub active_paper: usize,
    #[serde(default)]
    pub paper_account_names: Vec<String>,
    #[serde(default)]
    pub workspaces: Vec<Workspace>,
    #[serde(default)]
    pub active_workspace: Option<usize>,
    #[serde(default = "default_next_workspace_id")]
    pub next_workspace_id: u64,
    #[serde(default = "default_stale_threshold")]
    pub stale_threshold_ms: i64,
    #[serde(default = "default_max_risk")]
    pub max_risk_per_trade: f64,
    #[serde(default = "default_daily_loss")]
    pub daily_loss_limit: f64,
    #[serde(default = "default_margin_call")]
    pub margin_call_threshold: f64,
    pub right_tab: RightTab,
    pub right_open: bool,
    pub magnet: bool,
    pub show_grid: bool,
    pub log_scale: bool,
    pub pct_scale: bool,
    pub show_last_price: bool,
    pub sub_pane_heights: Vec<f32>,
    pub next_alert_id: u64,
    #[serde(default)]
    pub tool_settings: ToolSettings,
}

impl Default for PersistedLayout {
    fn default() -> Self {
        Self {
            version: 4,
            theme: ThemeMode::Dark,
            symbol: "BTCUSDT".to_string(),
            timeframe: Timeframe::H1,
            chart_type: ChartType::Candles,
            watchlist: default_watchlist().into_iter().map(|s| s.symbol).collect(),
            indicators: vec![PersistedIndicator {
                id: "volume".to_string(),
                params: [("ma_length".to_string(), 20.0)].into_iter().collect(),
                colors: vec![0, 1],
                visible: true,
            }],
            drawings: Vec::new(),
            drawings_by_symbol: HashMap::new(),
            alerts: Vec::new(),
            alert_history: Vec::new(),
            paper: None,
            paper_accounts: Vec::new(),
            active_paper: 0,
            paper_account_names: Vec::new(),
            workspaces: Vec::new(),
            active_workspace: None,
            next_workspace_id: 1,
            stale_threshold_ms: 60000,
            max_risk_per_trade: 0.02,
            daily_loss_limit: 0.05,
            margin_call_threshold: 100.0,
            right_tab: RightTab::Paper,
            right_open: true,
            magnet: false,
            show_grid: true,
            log_scale: false,
            pct_scale: false,
            show_last_price: true,
            sub_pane_heights: Vec::new(),
            next_alert_id: 0,
            tool_settings: ToolSettings::default(),
        }
    }
}

/// Contract/lot assumptions for the paper account. The engine keeps order
/// quantities in base units; this type converts the user-facing contract
/// quantity and enforces the symbol's minimum when a spec is available.
#[derive(Clone)]
pub struct PaperContract {
    pub spec: Option<ContractSpec>,
    pub contract_size: f64,
}

impl PaperContract {
    pub fn new(symbol: &str) -> Self {
        let mut spec = symbol_info(symbol).contract_spec();
        let mut contract_size = spec.as_ref().map(|s| s.contract_size).unwrap_or(1.0);
        if !contract_size.is_finite() || contract_size <= 0.0 {
            spec = None;
            contract_size = 1.0;
        }
        Self {
            spec,
            contract_size,
        }
    }

    pub fn qty_to_base(&self, qty: f64) -> f64 {
        if self.spec.is_some() && self.contract_size > 0.0 {
            qty * self.contract_size
        } else {
            qty
        }
    }

    pub fn base_to_qty(&self, qty: f64) -> f64 {
        if self.spec.is_some() && self.contract_size > 0.0 {
            qty / self.contract_size
        } else {
            qty
        }
    }

    pub fn qty_label(&self) -> &'static str {
        match self.spec.as_ref() {
            Some(s) if s.contract_size != 1.0 => "Quantity (contracts)",
            _ => "Quantity (base units)",
        }
    }

    pub fn spec_label(&self) -> Option<String> {
        self.spec.as_ref().map(|s| {
            format!(
                "Contract size {} · Tick value {} · Min qty {}",
                fmt_qty(s.contract_size),
                fmt_qty(s.tick_value),
                fmt_qty(s.min_qty)
            )
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum WorkspaceKind {
    TradingAccount,
    Chart,
    Backtesting,
    StrategyLab,
}

impl WorkspaceKind {
    pub fn label(self) -> &'static str {
        match self {
            WorkspaceKind::TradingAccount => "Trading Account",
            WorkspaceKind::Chart => "Chart",
            WorkspaceKind::Backtesting => "Backtesting",
            WorkspaceKind::StrategyLab => "Strategy Lab",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workspace {
    pub id: u64,
    pub name: String,
    pub kind: WorkspaceKind,
    pub symbol: String,
    pub timeframe: Timeframe,
    pub account_index: Option<usize>,
    #[serde(default)]
    pub chart_type: Option<ChartType>,
    #[serde(default)]
    pub indicators: Vec<PersistedIndicator>,
    #[serde(default)]
    pub drawings: Vec<Drawing>,
    pub created_at: i64,
    #[serde(default)]
    pub backtest: Option<BtSession>,
}

#[derive(Clone, Debug)]
pub struct BacktestUiState {
    pub strategy_mode: String,
    pub rsi_period: String,
    pub rsi_oversold: String,
    pub rsi_overbought: String,
    pub fast_period: String,
    pub slow_period: String,
    pub qty: String,
    pub stop_loss_pct: String,
    pub take_profit_pct: String,
    pub initial_balance: String,
    pub spread_bps: String,
    pub slippage_bps: String,
    pub commission_bps: String,
    pub start_index: usize,
    pub end_index: usize,
    pub range_start_date: String,
    pub range_end_date: String,
    pub range_candles: Vec<Candle>,
    pub range_symbol: String,
    pub range_timeframe: Timeframe,
    pub range_loading: bool,
    pub range_error: Option<String>,
    pub range_request_id: u64,
    pub report: Option<BacktestReport>,
    pub error: Option<String>,
}

impl Default for BacktestUiState {
    fn default() -> Self {
        Self {
            strategy_mode: "SMA".into(),
            rsi_period: "14".into(),
            rsi_oversold: "30".into(),
            rsi_overbought: "70".into(),
            fast_period: "9".into(),
            slow_period: "21".into(),
            qty: "1".into(),
            stop_loss_pct: "1".into(),
            take_profit_pct: "2".into(),
            initial_balance: "10000".into(),
            spread_bps: "0".into(),
            slippage_bps: "0".into(),
            commission_bps: "0".into(),
            start_index: 0,
            end_index: 0,
            range_start_date: "2024-01-01".into(),
            range_end_date: "2024-12-31".into(),
            range_candles: Vec::new(),
            range_symbol: String::new(),
            range_timeframe: Timeframe::H1,
            range_loading: false,
            range_error: None,
            range_request_id: 0,
            report: None,
            error: None,
        }
    }
}

/// Apply an async historical-range response to one section's state.
/// Responses for stale request IDs are ignored, so a slow download cannot
/// overwrite a newer range or leak between Historical Backtest and Strategy Lab.
fn apply_backtest_range_msg(
    target: &mut BacktestUiState,
    request_id: u64,
    symbol: String,
    tf: Timeframe,
    result: Result<Vec<Candle>, String>,
) {
    if request_id != target.range_request_id {
        return;
    }
    target.range_loading = false;
    target.report = None;
    target.error = None;
    target.start_index = 0;
    target.end_index = 0;
    match result {
        Ok(candles) if candles.len() >= 2 => {
            target.range_candles = candles;
            target.range_symbol = symbol;
            target.range_timeframe = tf;
            target.start_index = 0;
            target.end_index = target.range_candles.len() - 1;
            target.range_error = None;
        }
        Ok(_) => {
            target.range_candles.clear();
            target.range_symbol.clear();
            target.range_error = Some("The selected range returned fewer than two candles.".into());
        }
        Err(error) => {
            target.range_candles.clear();
            target.range_symbol.clear();
            target.range_error = Some(error);
        }
    }
}

pub struct App {
    // theme & chrome
    pub th: Theme,
    pub backdrop: crate::backdrop::Backdrop,
    pub right_tab: RightTab,
    pub right_open: bool,
    pub dialog: Dialog,
    pub start: Instant,
    pub toasts: Vec<Toast>,
    pub fullscreen: bool,
    // market / chart
    pub symbol: String,
    pub timeframe: Timeframe,
    pub chart_type: ChartType,
    pub candles: Vec<Candle>,
    pub loading: bool,
    pub load_error: Option<String>,
    pub live_connected: bool,
    pub stream_status: String,
    /// Currently active global FX sessions, evaluated against UTC market hours.
    pub market_session: String,
    pub tickers: HashMap<String, Ticker>,
    pub last_seen: HashMap<String, f64>,
    pub watchlist: Vec<String>,
    pub watch_filter: String,
    pub watch_candles: HashMap<String, Vec<Candle>>,
    pub paper: PaperAccount,
    pub paper_accounts: Vec<PaperAccount>,
    pub paper_account_names: Vec<String>,
    pub active_paper: usize,
    // channels / workers
    pub data_tx: Sender<FetchMsg>,
    pub data_rx: Receiver<FetchMsg>,
    pub stream_tx: Sender<StreamEvent>,
    pub stream_rx: Receiver<StreamEvent>,
    pub stream: Option<StreamHandle>,
    pub seq: u64,
    pub bt_wizard: Option<BtWizard>,
    bt_job: Option<BtJob>,
    bt_live_rx: Option<Receiver<(String, Timeframe, Vec<Candle>)>>,
    bt_max: usize,
    bt_failed: bool,
    last_stream_candle: Option<(String, Timeframe, Candle)>,
    // view
    pub bar_width: f32,
    pub right_edge: f64,
    pub plot_w: f32,
    pub fit_pending: bool,
    pub pending_span: Option<SpanPreset>,
    pub auto_scale: bool,
    pub frozen_range: Option<(f64, f64)>,
    /// User-set sub-pane heights (None = auto-computed).
    pub sub_pane_heights: Vec<f32>,
    /// Active sub-pane divider drag: (pane index, start pointer y, start heights).
    pub sub_pane_drag: Option<(usize, f32, Vec<f32>)>,
    // drawings / tools
    pub tool: Tool,
    /// Open tool-section flyout: (group, top-left anchor position).
    pub tool_flyout: Option<(ToolGroup, egui::Pos2)>,
    /// Last tool used inside each toolbar section (shown as the section icon).
    pub group_last: [Tool; ToolGroup::ALL.len()],
    pub drawings: DrawingStore,
    /// Per-drawing alert edge state; prevents repeated notifications while price remains at a level.
    pub drawing_alert_states: HashMap<u64, (u64, u8)>,
    pub tool_settings: ToolSettings,
    /// Saved drawing books for other symbols (active symbol lives in `drawings`).
    pub drawing_books: HashMap<String, DrawingStore>,
    pub undo: Vec<Vec<Drawing>>,
    pub redo: Vec<Vec<Drawing>>,
    pub selected: Option<u64>,
    pub draft: Option<DraftState>,
    pub drag: Option<DragState>,
    pub panning: bool,
    pub pan_last: Option<egui::Pos2>,
    pub magnet: bool,
    pub hide_drawings: bool,
    pub lock_drawings: bool,
    pub ctx_price: Option<f64>,
    /// Price range frozen for the duration of a drawing drag (avoids autoscale feedback).
    pub drag_range: Option<(f64, f64)>,
    /// Active drag on the price axis: (start pointer, pmin, pmax).
    pub axis_drag: Option<(egui::Pos2, f64, f64)>,
    /// Id of the text note being edited in the text dialog (None = creating a new one).
    pub text_edit_id: Option<u64>,
    // indicators
    pub indicators: Vec<IndicatorInstance>,
    // alerts
    pub alerts: Vec<Alert>,
    pub alert_history: Vec<AlertHistoryEntry>,
    pub next_alert_id: u64,
    pub last_price: Option<f64>,
    pub last_price_at: Option<std::time::Instant>,
    // replay
    pub replay: ReplayState,
    // paper form
    pub paper_section: PaperSection,
    pub paper_side: Side,
    pub paper_type: OrderType,
    pub paper_qty: String,
    pub paper_price: String,
    /// When enabled, market orders use the manually entered execution price.
    pub paper_market_custom: bool,
    pub paper_sl: String,
    pub paper_tp: String,
    /// Optional pre-submission partial take-profit ladder (price, UI quantity).
    pub paper_tp_levels: Vec<(String, String)>,
    pub paper_msg: Option<(String, bool)>,
    /// Starting-balance input for the paper account reset/budget control.
    pub paper_balance_input: String,
    /// Two-step confirmation for resetting a non-empty paper account.
    pub paper_confirm_reset: bool,
    /// Inputs for the risk / position-size calculator.
    pub paper_risk_percent: String,
    pub paper_calc_entry: String,
    pub paper_calc_stop: String,
    pub paper_calc_rr: String,
    /// Broker-defined units represented by one lot; blank when unknown.
    pub paper_calc_contract_size: String,
    pub paper_editing: Option<u64>,
    pub paper_edit_sl: String,
    pub paper_edit_tp: String,
    pub paper_partial_qty: String,
    pub workspaces: Vec<Workspace>,
    pub active_workspace: Option<usize>,
    pub next_workspace_id: u64,
    pub new_workspace_open: bool,
    pub new_workspace_name: String,
    pub new_workspace_kind: WorkspaceKind,
    pub backtest_ui: BacktestUiState,
    /// Independent strategy-lab configuration, range data and report.
    pub strategy_lab_ui: BacktestUiState,
    // broker
    pub broker_practice: bool,
    /// False by default: order tickets route to Paper until explicitly switched.
    pub broker_order_route: bool,
    pub broker_token_input: String,
    pub broker_account_id: String,
    pub broker_status: String,
    pub broker_connected: bool,
    pub broker_accounts: Vec<String>,
    pub broker_selected: usize,
    pub broker_balance: f64,
    pub broker_equity: f64,
    pub broker_positions: Vec<String>,
    pub broker_open_trades: Vec<BrokerPosition>,
    pub broker_pending_orders: Vec<BrokerPendingOrder>,
    pub broker_history: Vec<BrokerTransaction>,
    // risk settings
    pub stale_threshold_ms: i64,
    pub max_risk_per_trade: f64,
    pub daily_loss_limit: f64,
    pub margin_call_threshold: f64,
    pub stale_threshold_input: String,
    pub max_risk_input: String,
    pub daily_loss_input: String,
    pub margin_call_input: String,
    // dialog form state
    pub search_query: String,
    /// Asset-class filter in the quick-search dialog ("all", "stocks", "forex", …).
    pub search_class: String,
    pub search_autofocus: bool,
    pub ind_query: String,
    pub alert_condition: AlertCondition,
    pub alert_price_input: String,
    pub alert_message_input: String,
    pub text_dialog_value: String,
    // settings
    pub show_grid: bool,
    pub log_scale: bool,
    pub pct_scale: bool,
    pub show_last_price: bool,
    // persistence
    pub dirty: bool,
    pub last_persist: f64,
    pub last_saved_json: String,
    // screenshot
    pub pending_shot: bool,
    pub last_shot_path: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let mut app = Self::new_inner();
        app.load_persisted();
        app.th.apply(&cc.egui_ctx);
        app.initial_load();
        app
    }

    /// In-memory defaults used before layout restoration (and by unit tests).
    fn new_inner() -> Self {
        let (data_tx, data_rx) = std::sync::mpsc::channel();
        let (stream_tx, stream_rx) = std::sync::mpsc::channel();
        let def = PersistedLayout::default();
        Self {
            th: Theme::from_mode(def.theme),
            backdrop: crate::backdrop::Backdrop::new(),
            right_tab: def.right_tab,
            right_open: def.right_open,
            dialog: Dialog::None,
            start: Instant::now(),
            toasts: Vec::new(),
            fullscreen: false,
            symbol: def.symbol.clone(),
            timeframe: def.timeframe,
            chart_type: def.chart_type,
            candles: Vec::new(),
            loading: false,
            load_error: None,
            live_connected: false,
            stream_status: "connecting".to_string(),
            market_session: market_session_label(now_ms()),
            tickers: HashMap::new(),
            last_seen: HashMap::new(),
            watchlist: def.watchlist.clone(),
            watch_filter: String::new(),
            watch_candles: HashMap::new(),
            paper: PaperAccount::new(DEFAULT_BALANCE),
            paper_accounts: vec![PaperAccount::new(DEFAULT_BALANCE)],
            paper_account_names: vec!["Default".to_string()],
            active_paper: 0,
            workspaces: Vec::new(),
            active_workspace: None,
            next_workspace_id: 1,
            stale_threshold_ms: 60000,
            max_risk_per_trade: 0.02,
            daily_loss_limit: 0.05,
            margin_call_threshold: 100.0,
            stale_threshold_input: "60000".to_string(),
            max_risk_input: "0.02".to_string(),
            daily_loss_input: "0.05".to_string(),
            margin_call_input: "100".to_string(),
            data_tx,
            data_rx,
            stream_tx,
            stream_rx,
            stream: None,
            seq: 0,
            bt_wizard: None,
            bt_job: None,
            bt_live_rx: None,
            bt_max: 0,
            bt_failed: false,
            last_stream_candle: None,
            bar_width: 8.0,
            right_edge: 0.0,
            plot_w: 800.0,
            fit_pending: true,
            pending_span: None,
            auto_scale: true,
            frozen_range: None,
            sub_pane_drag: None,
            tool: Tool::Cursor,
            tool_flyout: None,
            group_last: ToolGroup::ALL.map(|g| g.default_tool()),
            drawings: DrawingStore::default(),
            tool_settings: def.tool_settings.clone(),
            drawing_alert_states: HashMap::new(),
            drawing_books: HashMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            selected: None,
            draft: None,
            drag: None,
            panning: false,
            pan_last: None,
            magnet: def.magnet,
            hide_drawings: false,
            lock_drawings: false,
            ctx_price: None,
            drag_range: None,
            axis_drag: None,
            text_edit_id: None,
            indicators: Vec::new(),
            alerts: Vec::new(),
            alert_history: Vec::new(),
            next_alert_id: def.next_alert_id,
            last_price: None,
            last_price_at: None,
            replay: ReplayState::default(),
            paper_section: PaperSection::Overview,
            paper_side: Side::Buy,
            paper_type: OrderType::Market,
            paper_qty: "0.01".to_string(),
            paper_price: String::new(),
            paper_market_custom: false,
            paper_sl: String::new(),
            paper_tp: String::new(),
            paper_tp_levels: Vec::new(),
            paper_msg: None,
            paper_balance_input: fmt_balance_input(DEFAULT_BALANCE),
            paper_confirm_reset: false,
            paper_risk_percent: "1".to_string(),
            paper_calc_entry: String::new(),
            paper_calc_stop: String::new(),
            paper_calc_rr: "2".to_string(),
            paper_calc_contract_size: String::new(),
            paper_editing: None,
            paper_edit_sl: String::new(),
            paper_edit_tp: String::new(),
            paper_partial_qty: String::new(),
            new_workspace_open: false,
            new_workspace_name: String::new(),
            new_workspace_kind: WorkspaceKind::Chart,
            backtest_ui: BacktestUiState::default(),
            strategy_lab_ui: BacktestUiState::default(),
            broker_practice: true,
            broker_order_route: false,
            broker_token_input: String::new(),
            broker_account_id: String::new(),
            broker_status: "Disconnected".to_string(),
            broker_connected: false,
            broker_accounts: Vec::new(),
            broker_selected: 0,
            broker_balance: 0.0,
            broker_equity: 0.0,
            broker_positions: Vec::new(),
            broker_open_trades: Vec::new(),
            broker_pending_orders: Vec::new(),
            broker_history: Vec::new(),
            search_query: String::new(),
            search_class: "all".to_string(),
            search_autofocus: false,
            ind_query: String::new(),
            alert_condition: AlertCondition::Crossing,
            alert_price_input: String::new(),
            alert_message_input: String::new(),
            text_dialog_value: String::new(),
            show_grid: def.show_grid,
            log_scale: def.log_scale,
            pct_scale: def.pct_scale,
            show_last_price: def.show_last_price,
            sub_pane_heights: def.sub_pane_heights.clone(),
            dirty: false,
            last_persist: 0.0,
            last_saved_json: String::new(),
            pending_shot: false,
            last_shot_path: None,
        }
    }

    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Refresh the active global forex-session label.
    pub fn refresh_market_session(&mut self) {
        self.market_session = if symbol_info(&self.symbol).is_crypto() {
            "24/7 Market".into()
        } else {
            market_session_label(now_ms())
        };
    }

    fn initial_load(&mut self) {
        let sym = self.symbol.clone();
        let tf = self.timeframe;
        let saved_active = self.active_workspace.take();
        self.apply_symbol(sym, tf);
        if self.workspaces.is_empty() {
            self.workspaces.push(Workspace {
                id: self.next_workspace_id,
                name: self.symbol.clone(),
                kind: WorkspaceKind::Chart,
                symbol: self.symbol.clone(),
                timeframe: self.timeframe,
                account_index: Some(self.active_paper),
                chart_type: Some(self.chart_type),
                indicators: self
                    .indicators
                    .iter()
                    .map(|i| PersistedIndicator {
                        id: i.def.id.clone(),
                        params: i.params.clone(),
                        colors: i.colors.clone(),
                        visible: i.visible,
                    })
                    .collect(),
                drawings: self.drawings.snapshot(),
                created_at: now_ms(),
                backtest: None,
            });
            self.next_workspace_id += 1;
            self.active_workspace = Some(0);
            self.mark_dirty();
        } else {
            let active = saved_active.unwrap_or(0).min(self.workspaces.len() - 1);
            self.switch_workspace(active);
        }
    }

    // ------------------------------------------------------------------ persistence

    fn load_persisted(&mut self) {
        let path = config_dir().join("layout.json");
        let Ok(s) = std::fs::read_to_string(&path) else {
            return;
        };
        let Ok(l) = serde_json::from_str::<PersistedLayout>(&s) else {
            return;
        };
        // Layout v1 shipped with a light theme and a crypto-only watchlist. Migrate to
        // the dark terminal default and pull in the broad-market symbols so forex,
        // indices and Nasdaq names are visible right away.
        let legacy = l.version < 2;
        self.th = Theme::from_mode(if legacy { ThemeMode::Dark } else { l.theme });
        self.symbol = if l.symbol.is_empty() {
            "BTCUSDT".into()
        } else {
            l.symbol
        };
        self.timeframe = l.timeframe;
        self.chart_type = l.chart_type;
        if !l.watchlist.is_empty() {
            self.watchlist = l.watchlist;
        }
        if legacy {
            for d in default_watchlist() {
                if !self.watchlist.contains(&d.symbol) {
                    self.watchlist.push(d.symbol);
                }
            }
            self.mark_dirty();
        }
        self.indicators = l
            .indicators
            .iter()
            .filter_map(|pi| {
                let mut inst = IndicatorInstance::new(&pi.id)?;
                for (k, v) in &pi.params {
                    inst.params.insert(k.clone(), *v);
                }
                if !pi.colors.is_empty() {
                    inst.colors = pi.colors.clone();
                }
                inst.visible = pi.visible;
                Some(inst)
            })
            .collect();
        // Per-symbol drawing books (v3). Older layouts stored a single global
        // drawing list that belonged to the saved symbol — migrate it there.
        let mut books = l.drawings_by_symbol;
        if books.is_empty() && !l.drawings.is_empty() {
            let mut ds = DrawingStore::default();
            ds.restore(l.drawings);
            books.insert(self.symbol.clone(), ds);
        }
        self.drawings = books.remove(&self.symbol).unwrap_or_default();
        self.drawings.next_id = self
            .drawings
            .drawings
            .iter()
            .map(|d| d.id)
            .max()
            .map(|m| m + 1)
            .unwrap_or(1);
        self.drawing_books = books;
        self.undo.clear();
        self.redo.clear();
        self.alerts = l.alerts;
        self.alert_history = l.alert_history;
        self.tool_settings = l.tool_settings;
        if !l.paper_accounts.is_empty() {
            self.paper_accounts = l.paper_accounts;
            self.active_paper = l
                .active_paper
                .min(self.paper_accounts.len().saturating_sub(1));
            self.paper = self.paper_accounts[self.active_paper].clone();
        } else if let Some(p) = l.paper {
            if p.validate() {
                self.paper = p.clone();
                self.paper_accounts = vec![p];
                self.paper_account_names = vec!["Default".to_string()];
                self.active_paper = 0;
            } else {
                self.paper = PaperAccount::new(self.paper.initial_balance.max(1.0));
                self.toast("Paper account data was invalid and was reset");
            }
        }
        if !l.paper_account_names.is_empty()
            && l.paper_account_names.len() == self.paper_accounts.len()
        {
            self.paper_account_names = l.paper_account_names;
        }
        if self.paper_account_names.len() != self.paper_accounts.len() {
            self.paper_account_names = (0..self.paper_accounts.len())
                .map(|i| {
                    if i == 0 {
                        "Default".to_string()
                    } else {
                        format!("Account {}", i + 1)
                    }
                })
                .collect();
        }
        self.workspaces = l.workspaces;
        sanitize_workspace_accounts(
            &mut self.workspaces,
            self.paper_accounts.len(),
            self.active_paper,
        );
        self.active_workspace = l
            .active_workspace
            .filter(|&idx| idx < self.workspaces.len());
        self.next_workspace_id = l.next_workspace_id.max(
            self.workspaces
                .iter()
                .map(|w| w.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        );
        self.paper_balance_input = fmt_balance_input(self.paper.initial_balance);
        // v4 introduces the Trade-first dock; migrate existing v3 layouts once.
        self.right_tab = if l.version < 4 || l.right_tab == RightTab::Details {
            RightTab::Paper
        } else {
            l.right_tab
        };
        self.right_open = if l.version < 4 { true } else { l.right_open };
        self.magnet = l.magnet;
        self.show_grid = l.show_grid;
        self.log_scale = l.log_scale;
        self.pct_scale = l.pct_scale;
        self.show_last_price = l.show_last_price;
        self.sub_pane_heights = l.sub_pane_heights.clone();
        self.next_alert_id = l
            .next_alert_id
            .max(self.alerts.iter().map(|a| a.id).max().unwrap_or(0));
        self.last_saved_json = s;
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn persist(&mut self) {
        self.capture_active_workspace();
        // Auto-save drawings: keep every symbol's book plus the active one.
        let active_snapshot = self.drawings.snapshot();
        let mut books = self.drawing_books.clone();
        books.insert(
            self.symbol.clone(),
            DrawingStore {
                drawings: active_snapshot.clone(),
                next_id: self.drawings.next_id,
            },
        );
        if let Ok(v) = self.stale_threshold_input.parse::<i64>() {
            self.stale_threshold_ms = v;
        }
        if let Ok(v) = self.max_risk_input.parse::<f64>() {
            self.max_risk_per_trade = v;
        }
        if let Ok(v) = self.daily_loss_input.parse::<f64>() {
            self.daily_loss_limit = v;
        }
        if let Ok(v) = self.margin_call_input.parse::<f64>() {
            self.margin_call_threshold = v;
        }
        if !self.paper_accounts.is_empty() && self.active_paper < self.paper_accounts.len() {
            self.paper_accounts[self.active_paper] = self.paper.clone();
        }
        let layout = PersistedLayout {
            version: 4,
            theme: self.th.mode,
            symbol: self.symbol.clone(),
            timeframe: self.timeframe,
            chart_type: self.chart_type,
            watchlist: self.watchlist.clone(),
            indicators: self
                .indicators
                .iter()
                .map(|i| PersistedIndicator {
                    id: i.def.id.clone(),
                    params: i.params.clone(),
                    colors: i.colors.clone(),
                    visible: i.visible,
                })
                .collect(),
            drawings: active_snapshot,
            drawings_by_symbol: books,
            alerts: self.alerts.clone(),
            alert_history: self.alert_history.clone(),
            paper: Some(self.paper.clone()),
            paper_accounts: self.paper_accounts.clone(),
            active_paper: self.active_paper,
            paper_account_names: self.paper_account_names.clone(),
            workspaces: self.workspaces.clone(),
            active_workspace: self.active_workspace,
            next_workspace_id: self.next_workspace_id,
            stale_threshold_ms: self.stale_threshold_ms,
            max_risk_per_trade: self.max_risk_per_trade,
            daily_loss_limit: self.daily_loss_limit,
            margin_call_threshold: self.margin_call_threshold,
            right_tab: self.right_tab,
            right_open: self.right_open,
            magnet: self.magnet,
            show_grid: self.show_grid,
            log_scale: self.log_scale,
            pct_scale: self.pct_scale,
            show_last_price: self.show_last_price,
            sub_pane_heights: self.sub_pane_heights.clone(),
            next_alert_id: self.next_alert_id,
            tool_settings: self.tool_settings.clone(),
        };
        if let Ok(s) = serde_json::to_string_pretty(&layout) {
            if s != self.last_saved_json {
                let dir = config_dir();
                let _ = std::fs::create_dir_all(&dir);
                let path = dir.join("layout.json");
                // Keep a safe backup of the previous file before overwriting.
                if path.exists() {
                    let _ = std::fs::copy(&path, dir.join("layout.json.bak"));
                }
                let tmp = path.with_extension("json.tmp");
                if std::fs::write(&tmp, &s).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
                    self.last_saved_json = s;
                }
            }
        }
        self.dirty = false;
    }

    pub fn maybe_persist(&mut self) {
        if self.dirty && self.now() - self.last_persist > 0.4 {
            self.persist();
            self.last_persist = self.now();
        }
    }

    // ------------------------------------------------------------------ toasts

    pub fn record_alert_history(&mut self, symbol: String, message: String, timestamp: Ts) {
        self.alert_history.push(AlertHistoryEntry {
            timestamp,
            symbol,
            message,
        });
        if self.alert_history.len() > 100 {
            let excess = self.alert_history.len() - 100;
            self.alert_history.drain(0..excess);
        }
        self.mark_dirty();
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        let color = self.th.p.accent;
        self.toast_colored(text, color);
    }

    pub fn toast_colored(&mut self, text: impl Into<String>, color: egui::Color32) {
        let now = self.now();
        self.toasts.push(Toast {
            text: text.into(),
            color,
            born: now,
        });
        if self.toasts.len() > 5 {
            let drop = self.toasts.len() - 5;
            self.toasts.drain(0..drop);
        }
    }

    // ------------------------------------------------------------------ market data flow

    /// Human readable live-data label for the active symbol's venue.
    pub fn live_source_label(&self) -> String {
        let info = symbol_info(&self.symbol);
        if info.is_crypto() {
            "Live · Binance Spot".to_string()
        } else {
            format!("Live · Biquote {}", info.exchange_tag())
        }
    }

    pub fn apply_symbol(&mut self, symbol: String, tf: Timeframe) {
        let sym = symbol.to_ascii_uppercase();
        let changed = sym != self.symbol || tf != self.timeframe;
        if self.in_backtest() {
            if changed || self.replay.active {
                self.toast("Symbol and timeframe are fixed for this backtest");
            }
            return;
        }
        let symbol_changed = sym != self.symbol;
        if symbol_changed {
            // Stash the current symbol's drawings and load the target symbol's book.
            let old = self.symbol.clone();
            let active = std::mem::take(&mut self.drawings);
            if !active.drawings.is_empty() || active.next_id > 0 {
                self.drawing_books.insert(old, active);
            } else {
                self.drawing_books.remove(&old);
            }
            self.drawings = self.drawing_books.remove(&sym).unwrap_or_default();
            if self.drawings.next_id == 0 {
                self.drawings.next_id = self
                    .drawings
                    .drawings
                    .iter()
                    .map(|d| d.id)
                    .max()
                    .map(|m| m + 1)
                    .unwrap_or(1);
            }
            self.undo.clear();
            self.redo.clear();
            self.text_edit_id = None;
        }
        self.symbol = sym.clone();
        self.timeframe = tf;
        self.replay.active = false;
        self.replay.playing = false;
        self.tool = Tool::Cursor;
        self.tool_flyout = None;
        self.draft = None;
        self.drag = None;
        self.panning = false;
        self.selected = None;
        self.load_error = None;
        self.loading = true;
        self.bt_live_rx = None;
        self.seq += 1;
        let seq = self.seq;
        self.candles.clear();
        self.last_price = None;
        self.alert_price_input.clear();
        if let Some(c) = load_cached_klines(&sym, tf) {
            self.last_price = c.last().map(|x| x.close);
            self.last_price_at = self.last_price.map(|_| std::time::Instant::now());
            self.candles = c;
        }
        self.fit_pending = true;
        self.pending_span = None;
        self.frozen_range = None;
        self.auto_scale = true;
        self.recompute_indicators();
        self.restart_stream();
        let tx = self.data_tx.clone();
        let sym_thread = sym.clone();
        let _ = std::thread::Builder::new()
            .name("rchart-klines".into())
            .spawn(move || {
                let result = fetch_klines_cached(&sym_thread, tf, HISTORY_LIMIT);
                let _ = tx.send(FetchMsg::Klines {
                    seq,
                    symbol: sym_thread,
                    tf,
                    result,
                });
            });
        if changed {
            // Historical ranges and reports belong to the previous symbol/timeframe.
            // Invalidate in-flight requests so late responses cannot repopulate stale data.
            for ui in [&mut self.backtest_ui, &mut self.strategy_lab_ui] {
                ui.range_candles.clear();
                ui.range_symbol.clear();
                ui.range_loading = false;
                ui.range_error = None;
                ui.range_request_id = ui.range_request_id.wrapping_add(1);
                ui.report = None;
                ui.error = None;
                ui.start_index = 0;
                ui.end_index = 0;
            }
            self.mark_dirty();
        }
        if !self.watchlist.contains(&sym) {
            // keep the watchlist as-is; loading a symbol does not auto-add it
        }
    }

    pub fn restart_stream(&mut self) {
        // Dropping the old handle signals its thread to exit; it is intentionally not joined
        // here so the UI never blocks on the network.
        self.stream = None;
        let mut syms = self.watchlist.clone();
        let extras: Vec<String> = self
            .paper
            .positions
            .iter()
            .map(|p| p.symbol.clone())
            .chain(self.paper.orders.iter().map(|o| o.symbol.clone()))
            .collect();
        for s in extras {
            if !syms.iter().any(|w| w.eq_ignore_ascii_case(&s)) {
                syms.push(s);
            }
        }
        let handle = spawn_stream(
            self.symbol.clone(),
            self.timeframe,
            syms,
            self.stream_tx.clone(),
        );
        self.stream = Some(handle);
        self.live_connected = false;
        self.stream_status = "connecting".to_string();
    }

    pub fn fetch_backtest_range(&mut self) {
        // The dialog renderer always edits backtest_ui. Strategy Lab temporarily
        // swaps its independent state into that slot, then restores it after
        // rendering; the response is routed by this flag once the swap is done.
        let strategy_lab = self.dialog == Dialog::StrategyLab;
        let Some(start_ms) = parse_utc_date_ms(&self.backtest_ui.range_start_date) else {
            self.backtest_ui.range_error =
                Some("Start date must use YYYY-MM-DD and be a valid calendar date.".into());
            return;
        };
        let Some(end_day_ms) = parse_utc_date_ms(&self.backtest_ui.range_end_date) else {
            self.backtest_ui.range_error =
                Some("End date must use YYYY-MM-DD and be a valid calendar date.".into());
            return;
        };
        let end_ms = end_day_ms.saturating_add(86_400_000 - 1);
        if end_ms < start_ms {
            self.backtest_ui.range_error =
                Some("End date must be on or after the start date.".into());
            return;
        }
        let symbol = self.symbol.clone();
        let tf = self.timeframe;
        let tx = self.data_tx.clone();
        self.backtest_ui.range_request_id = self.backtest_ui.range_request_id.wrapping_add(1);
        let request_id = self.backtest_ui.range_request_id;
        self.backtest_ui.range_loading = true;
        self.backtest_ui.range_error = None;
        self.backtest_ui.range_candles.clear();
        self.backtest_ui.range_symbol.clear();
        self.backtest_ui.report = None;
        if let Err(error) = std::thread::Builder::new()
            .name("rchart-backtest-range".into())
            .spawn(move || {
                let result = fetch_klines_range(&symbol, tf, start_ms, end_ms, 100_000);
                let _ = tx.send(FetchMsg::BacktestRange {
                    request_id,
                    strategy_lab,
                    symbol,
                    tf,
                    result,
                });
            })
        {
            self.backtest_ui.range_loading = false;
            self.backtest_ui.range_error =
                Some(format!("Could not start historical download: {error}"));
        }
    }

    pub fn refetch_tickers(&mut self) {
        let syms = self.watchlist.clone();
        if syms.is_empty() {
            return;
        }
        let tx = self.data_tx.clone();
        let _ = std::thread::Builder::new()
            .name("rchart-tickers".into())
            .spawn(move || {
                let result = fetch_tickers(&syms);
                let _ = tx.send(FetchMsg::Tickers { result });
            });
    }

    /// Fetch a short candle history for every watchlist row so the panel can
    /// draw a mini sparkline. Failures are silently ignored.
    pub fn spawn_watch_spark(&mut self) {
        let syms: Vec<String> = self.watchlist.clone();
        if syms.is_empty() {
            return;
        }
        let tf = self.timeframe;
        let tx = self.data_tx.clone();
        let _ = std::thread::Builder::new()
            .name("rchart-watch-spark".into())
            .spawn(move || {
                for sym in syms {
                    let result = fetch_klines(&sym, tf, 160);
                    let _ = tx.send(FetchMsg::Spark {
                        symbol: sym,
                        result,
                    });
                }
            });
    }

    pub fn recompute_indicators(&mut self) {
        let pos = self.replay.pos;
        let active = self.replay.active;
        let data: &[Candle] = if active && !self.candles.is_empty() {
            &self.candles[..=pos.min(self.candles.len() - 1)]
        } else {
            &self.candles
        };
        for inst in &mut self.indicators {
            inst.recompute(data);
        }
    }

    pub fn pump_messages(&mut self) {
        while let Ok(msg) = self.data_rx.try_recv() {
            match msg {
                FetchMsg::Klines {
                    seq,
                    symbol,
                    tf,
                    result,
                } => {
                    if seq != self.seq
                        || symbol != self.symbol
                        || tf != self.timeframe
                        || self.in_backtest()
                    {
                        continue;
                    }
                    self.loading = false;
                    match result {
                        Ok(cs) if !cs.is_empty() => {
                            self.last_price = cs.last().map(|x| x.close);
                            self.last_price_at = self.last_price.map(|_| std::time::Instant::now());
                            self.candles = cs;
                            let _ = save_cached_klines(&symbol, tf, &self.candles);
                            self.load_error = None;
                            self.fit_pending = true;
                            self.frozen_range = None;
                            self.recompute_indicators();
                        }
                        Ok(_) => {
                            if self.candles.is_empty() {
                                self.load_error = Some(
                                    "The data provider returned no candles for this symbol.".into(),
                                );
                            }
                        }
                        Err(e) => {
                            if self.candles.is_empty() {
                                self.load_error = Some(e);
                            } else {
                                self.load_error =
                                    Some(format!("Offline — showing cached data ({e})"));
                            }
                        }
                    }
                }
                FetchMsg::BacktestRange {
                    request_id,
                    strategy_lab,
                    symbol,
                    tf,
                    result,
                } => {
                    let target = if strategy_lab {
                        &mut self.strategy_lab_ui
                    } else {
                        &mut self.backtest_ui
                    };
                    apply_backtest_range_msg(target, request_id, symbol, tf, result);
                }
                FetchMsg::Tickers { result } => {
                    if let Ok(list) = result {
                        for t in list {
                            self.tickers.insert(t.symbol.clone(), t);
                        }
                    }
                }
                FetchMsg::Spark { symbol, result } => {
                    if let Ok(cs) = result {
                        if !cs.is_empty() {
                            self.watch_candles.insert(symbol, cs);
                        }
                    }
                }
            }
        }
        while let Ok(ev) = self.stream_rx.try_recv() {
            self.handle_stream(ev);
        }
    }

    fn handle_stream(&mut self, ev: StreamEvent) {
        match ev {
            StreamEvent::Connected => {
                self.live_connected = true;
                self.stream_status = "live".to_string();
            }
            StreamEvent::Disconnected(e) => {
                self.live_connected = false;
                self.stream_status = format!("reconnecting… ({e})");
            }
            StreamEvent::Kline {
                symbol,
                candle,
                closed: _,
            } => {
                if symbol != self.symbol || self.in_backtest() {
                    return;
                }
                let prev_n = self.candles.len();
                merge_live_candle(&mut self.candles, candle.clone());
                let new_n = self.candles.len();
                if !self.replay.active {
                    if new_n > prev_n && self.right_edge >= prev_n as f64 + 4.5 {
                        self.right_edge += (new_n - prev_n) as f64;
                    }
                    self.recompute_indicators();
                }
                let t = self.tickers.entry(symbol.clone()).or_default();
                t.symbol = symbol.clone();
                t.last = candle.close;
                if t.high <= 0.0 {
                    t.high = candle.high;
                    t.low = candle.low;
                    t.volume = candle.volume;
                }
                let prev = match &self.last_stream_candle {
                    Some((s, tf, c)) if *s == symbol && *tf == self.timeframe => Some(c),
                    _ => None,
                };
                let (high, low) = rchart_core::fresh_range(prev, &candle);
                self.last_stream_candle = Some((symbol.clone(), self.timeframe, candle.clone()));
                self.on_price_event(&symbol, high, low, candle.close, now_ms());
            }
            StreamEvent::Ticker(t) => {
                let real = t.high > 0.0 && t.low > 0.0;
                if real {
                    self.tickers.insert(t.symbol.clone(), t.clone());
                    // Tickers carry rolling 24h high/low — never feed those into
                    // pending orders / SL / TP or they would trigger on old wicks.
                    self.on_price_event(&t.symbol, t.last, t.last, t.last, now_ms());
                } else {
                    let e = self.tickers.entry(t.symbol.clone()).or_default();
                    e.symbol = t.symbol.clone();
                    e.last = t.last;
                }
            }
        }
    }

    pub fn on_price_event(&mut self, symbol: &str, high: f64, low: f64, last: f64, ts: Ts) {
        if !last.is_finite() || last <= 0.0 {
            return;
        }
        let prev = self.last_seen.insert(symbol.to_string(), last);
        if symbol == self.symbol {
            self.last_price = Some(last);
            self.last_price_at = Some(std::time::Instant::now());
        }
        if !self.replay.active && !self.account_is_backtest() {
            let (h, l) = if high > 0.0 && low > 0.0 {
                (high.max(last), low.min(last))
            } else {
                (last, last)
            };
            let had_positions = !self.paper.positions.is_empty();
            let had_orders = !self.paper.orders.is_empty();
            let history_before = self.paper.history.len();
            self.paper.on_price(symbol, h, l, last, ts);
            let new_fills = self
                .paper
                .history
                .get(history_before..)
                .unwrap_or(&[])
                .to_vec();
            for fill in new_fills {
                let sound = match fill.kind.as_str() {
                    "sl" => Some(crate::sounds::SoundKind::StopLoss),
                    "tp" | "tp_partial" => Some(crate::sounds::SoundKind::TakeProfit),
                    "order" | "open" => Some(crate::sounds::SoundKind::OrderFilled),
                    "close" | "partial_close" => Some(crate::sounds::SoundKind::PositionClosed),
                    _ => None,
                };
                if let Some(sound) = sound {
                    crate::sounds::play(sound);
                }
            }
            if had_positions || had_orders {
                self.mark_dirty();
            }
        }
        let triggered = evaluate_alerts(&mut self.alerts, symbol, prev, last, ts);
        self.evaluate_drawing_alerts(symbol, high, low, last, prev, ts);
        for id in triggered {
            if let Some((sym, cond, price, msg)) =
                self.alerts.iter().find(|a| a.id == id).map(|a| {
                    (
                        a.symbol.clone(),
                        a.condition.label().to_string(),
                        a.price,
                        a.message.clone(),
                    )
                })
            {
                let text = if msg.trim().is_empty() {
                    format!("Alert triggered: {sym} {cond} {}", fmt_price_auto(price))
                } else {
                    format!("Alert {sym}: {msg}")
                };
                let color = self.th.p.warning;
                self.record_alert_history(sym.clone(), text.clone(), ts);
                self.toast_colored(text, color);
                crate::sounds::play(crate::sounds::SoundKind::PriceAlert);
                self.mark_dirty();
            }
        }
    }

    fn evaluate_drawing_alerts(
        &mut self,
        symbol: &str,
        high: f64,
        low: f64,
        last: f64,
        prev: Option<f64>,
        ts: Ts,
    ) {
        if symbol != self.symbol || self.replay.active {
            return;
        }
        let drawings = self.drawings.drawings.clone();
        let settings = self.tool_settings.clone();
        let mut notices = Vec::new();
        let mut play_sound = false;
        let mut seen = std::collections::HashSet::new();
        for drawing in drawings
            .iter()
            .filter(|d| d.visible && !d.points.is_empty())
        {
            seen.insert(drawing.id);
            let signature = drawing_alert_signature(drawing);
            let state_entry = self.drawing_alert_states.entry(drawing.id).or_insert((signature, 0));
            if state_entry.0 != signature {
                *state_entry = (signature, 0);
            }
            let state = &mut state_entry.1;
            let p = &drawing.points;
            match drawing.kind {
                DrawingKind::TrendLine | DrawingKind::Ray | DrawingKind::ExtendedLine
                    if p.len() >= 2 =>
                {
                    let dt = p[1].ts - p[0].ts;
                    if dt.abs() <= f64::EPSILON {
                        continue;
                    }
                    let now_ts = ts as f64;
                    let in_range = match drawing.kind {
                        DrawingKind::TrendLine => {
                            now_ts >= p[0].ts.min(p[1].ts) && now_ts <= p[0].ts.max(p[1].ts)
                        }
                        DrawingKind::Ray => {
                            if dt > 0.0 {
                                now_ts >= p[0].ts
                            } else {
                                now_ts <= p[0].ts
                            }
                        }
                        DrawingKind::ExtendedLine => true,
                        _ => false,
                    };
                    if !in_range {
                        *state = 0;
                        continue;
                    }
                    let level = p[0].price + (now_ts - p[0].ts) / dt * (p[1].price - p[0].price);
                    if !level.is_finite() {
                        continue;
                    }
                    let touched = low <= level && high >= level;
                    if touched
                        && (drawing.alert_enabled || settings.trend_line.alert_on_touch)
                        && (*state & 1 == 0)
                    {
                        notices.push(format!(
                            "{} · Trend line touched at {}",
                            symbol,
                            fmt_price_auto(level)
                        ));
                        if settings.trend_line.sound {
                            play_sound = true;
                        }
                    }
                    if touched {
                        *state |= 1;
                    } else {
                        *state &= !1;
                    }
                    let crossed = prev
                        .map(|v| (v < level && last >= level) || (v > level && last <= level))
                        .unwrap_or(false);
                    if crossed && settings.trend_line.alert_on_break && (*state & 2 == 0) {
                        notices.push(format!(
                            "{} · Trend line broken at {}",
                            symbol,
                            fmt_price_auto(last)
                        ));
                        if settings.trend_line.sound {
                            play_sound = true;
                        }
                    }
                    if crossed {
                        *state |= 2;
                    } else if !touched {
                        *state &= !2;
                    }
                }
                DrawingKind::HorizontalLine | DrawingKind::HorizontalRay
                    if drawing.alert_enabled || settings.horizontal_line.alert_on_touch =>
                {
                    let level = p[0].price;
                    let touched = low <= level && high >= level;
                    if touched && *state & 1 == 0 {
                        notices.push(format!(
                            "{} · Horizontal level touched at {}",
                            symbol,
                            fmt_price_auto(level)
                        ));
                        if settings.horizontal_line.sound {
                            play_sound = true;
                        }
                    }
                    if touched {
                        *state |= 1;
                    } else {
                        *state &= !1;
                    }
                }
                DrawingKind::ParallelChannel if p.len() >= 3 => {
                    let dt = p[1].ts - p[0].ts;
                    if dt.abs() <= f64::EPSILON {
                        continue;
                    }
                    let base = p[0].price + (ts as f64 - p[0].ts) / dt * (p[1].price - p[0].price);
                    // The third anchor may be at a different timestamp from the first.
                    // Measure its vertical displacement from the baseline at that timestamp,
                    // so alert boundaries match the parallel channel rendered through p[2].
                    let Some(offset) = parallel_channel_price_offset(p) else {
                        continue;
                    };
                    let a = base.min(base + offset);
                    let b = base.max(base + offset);
                    let upper_touch = low <= b && high >= b;
                    let lower_touch = low <= a && high >= a;
                    if upper_touch
                        && (drawing.alert_enabled || settings.channel.alert_on_upper_touch)
                        && *state & 1 == 0
                    {
                        notices.push(format!(
                            "{} · Channel upper boundary touched at {}",
                            symbol,
                            fmt_price_auto(b)
                        ));
                        if settings.channel.sound {
                            play_sound = true;
                        }
                    }
                    if lower_touch
                        && (drawing.alert_enabled || settings.channel.alert_on_lower_touch)
                        && *state & 2 == 0
                    {
                        notices.push(format!(
                            "{} · Channel lower boundary touched at {}",
                            symbol,
                            fmt_price_auto(a)
                        ));
                        if settings.channel.sound {
                            play_sound = true;
                        }
                    }
                    if upper_touch {
                        *state |= 1;
                    } else {
                        *state &= !1;
                    }
                    if lower_touch {
                        *state |= 2;
                    } else {
                        *state &= !2;
                    }
                    if settings.channel.alert_on_breakout {
                        if let Some(direction) = channel_breakout(state, prev, last, a, b) {
                            notices.push(format!(
                                "{} · Channel {} breakout at {}",
                                symbol,
                                direction,
                                fmt_price_auto(last)
                            ));
                            if settings.channel.sound {
                                play_sound = true;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.drawing_alert_states.retain(|id, _| seen.contains(id));
        let alert_color = self.th.p.warning;
        for notice in notices {
            self.record_alert_history(symbol.to_string(), notice.clone(), ts);
            self.toast_colored(notice, alert_color);
            self.mark_dirty();
        }
        if play_sound {
            crate::sounds::play(crate::sounds::SoundKind::DrawingAlert);
        }
    }
}

/// Vertical price displacement of a parallel channel's third anchor from its baseline.
fn parallel_channel_price_offset(points: &[ChartPoint]) -> Option<f64> {
    let [a, b, third, ..] = points else {
        return None;
    };
    let dt = b.ts - a.ts;
    if !dt.is_finite() || dt.abs() <= f64::EPSILON {
        return None;
    }
    let baseline_at_third =
        a.price + (third.ts - a.ts) / dt * (b.price - a.price);
    let offset = third.price - baseline_at_third;
    offset.is_finite().then_some(offset)
}

/// Fingerprint alert-relevant drawing geometry so editing a drawing re-arms its alerts.
fn drawing_alert_signature(drawing: &Drawing) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    drawing.kind.hash(&mut hasher);
    drawing.alert_enabled.hash(&mut hasher);
    for point in &drawing.points {
        point.ts.to_bits().hash(&mut hasher);
        point.price.to_bits().hash(&mut hasher);
    }
    hasher.finish()
}

/// Decide whether a parallel-channel breakout notice should be emitted.
///
/// `state` bit 4 latches the current excursion with hysteresis: once a
/// breakout has fired, the price must move back inside the channel by a
/// quarter of its width before another breakout can fire, so a price
/// wobbling on the boundary cannot repeat the alert on every tick. There is
/// no alarm on the very first update (no previous close to compare against)
/// and none while the price simply stays outside a latched excursion.
/// Returns the direction label ("upside"/"downside") or None when quiet.
fn channel_breakout(
    state: &mut u8,
    prev: Option<f64>,
    last: f64,
    lower: f64,
    upper: f64,
) -> Option<&'static str> {
    let inside = last >= lower && last <= upper;
    let margin = (upper - lower).abs() * 0.25;
    let deep_inside = last >= lower + margin && last <= upper - margin;
    let latched = *state & 4 != 0;
    let fired = match (prev, latched) {
        (None, _) => None,
        (Some(_), true) => None,
        (Some(p), false) => {
            let was_inside = p >= lower && p <= upper;
            if was_inside && !inside {
                if last > upper {
                    Some("upside")
                } else if last < lower {
                    Some("downside")
                } else {
                    None
                }
            } else {
                None
            }
        }
    };
    if fired.is_some() {
        *state |= 4;
    } else if deep_inside {
        *state &= !4;
    }
    fired
}

/// Whether the sum of a pre-submission TP ladder fits within the order's
/// base-unit quantity (within a float tolerance).
fn tp_ladder_within_order(order_qty: f64, targets: &[(f64, f64)]) -> bool {
    let total: f64 = targets.iter().map(|(_, qty)| qty).sum();
    total.is_finite() && total <= order_qty + 1e-9
}

impl App {
    pub fn current_price(&self) -> Option<f64> {
        if self.in_backtest() {
            return self.replay_price();
        }
        self.last_price
            .or_else(|| self.tickers.get(&self.symbol).map(|t| t.last))
            .or_else(|| self.candles.last().map(|c| c.close))
    }

    pub fn price_is_stale(&self, max_age: std::time::Duration) -> bool {
        if self.in_backtest() {
            return false;
        }
        match self.last_price_at {
            Some(t) => t.elapsed() > max_age,
            None => false,
        }
    }

    pub fn symbol_price(&self, sym: &str) -> Option<f64> {
        if self.in_backtest() {
            return self.replay_price().filter(|_| sym == self.symbol);
        }
        if sym == self.symbol {
            if let Some(p) = self.last_price {
                return Some(p);
            }
        }
        self.tickers.get(sym).map(|t| t.last).filter(|p| *p > 0.0)
    }

    // ------------------------------------------------------------------ watchlist

    pub fn toggle_watch(&mut self, sym: &str) {
        let sym = sym.to_ascii_uppercase();
        if let Some(pos) = self.watchlist.iter().position(|s| s == &sym) {
            self.watchlist.remove(pos);
        } else {
            self.watch_candles.remove(&sym);
            self.watchlist.push(sym);
            self.refetch_tickers();
            self.restart_stream();
        }
        self.mark_dirty();
    }

    pub fn in_watchlist(&self, sym: &str) -> bool {
        self.watchlist.iter().any(|s| s.eq_ignore_ascii_case(sym))
    }

    // ------------------------------------------------------------------ indicators

    pub fn add_indicator(&mut self, id: &str) -> bool {
        if self.indicators.len() >= 12 {
            self.toast("Indicator limit reached (12 panes/overlays)");
            return false;
        }
        let Some(mut inst) = IndicatorInstance::new(id) else {
            return false;
        };
        inst.recompute(self.effective_candles_slice());
        let name = inst.def.name.clone();
        self.indicators.push(inst);
        self.toast(format!("Added {name}"));
        self.mark_dirty();
        true
    }

    pub fn remove_indicator(&mut self, idx: usize) {
        if idx < self.indicators.len() {
            let name = self.indicators[idx].def.name.clone();
            self.indicators.remove(idx);
            self.toast(format!("Removed {name}"));
            if let Dialog::IndicatorSettings(i) = self.dialog {
                self.dialog = Dialog::None;
                let _ = i;
            }
            self.mark_dirty();
        }
    }

    /// Toggle the dedicated volume sub-pane (indicator id "volume").
    pub fn toggle_volume(&mut self) {
        if let Some(i) = self.indicators.iter().position(|i| i.def.id == "volume") {
            self.remove_indicator(i);
        } else {
            self.add_indicator("volume");
        }
    }

    pub fn effective_candles_slice(&self) -> &[Candle] {
        if self.replay.active && !self.candles.is_empty() {
            let pos = self.replay.pos.min(self.candles.len() - 1);
            &self.candles[..=pos]
        } else {
            &self.candles
        }
    }

    // ------------------------------------------------------------------ drawings helpers

    /// Select a drawing tool (or cursor), remembering the section's last tool.
    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.draft = None;
        if tool != Tool::Cursor {
            self.selected = None;
        }
        let g = ToolGroup::of(tool);
        self.group_last[g.index()] = tool;
        self.tool_flyout = None;
    }

    /// Tool a section button should represent: the active tool when it belongs
    /// to the section, otherwise the last tool chosen in that section.
    pub fn group_tool(&self, g: ToolGroup) -> Tool {
        if ToolGroup::of(self.tool) == g {
            self.tool
        } else if g == ToolGroup::Cursor {
            Tool::Cursor
        } else {
            let t = self.group_last[g.index()];
            if ToolGroup::of(t) == g {
                t
            } else {
                g.default_tool()
            }
        }
    }

    pub fn push_undo(&mut self) {
        self.undo.push(self.drawings.snapshot());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(self.drawings.snapshot());
            self.drawings.restore(prev);
            if self
                .selected
                .is_some_and(|id| self.drawings.get(id).is_none())
            {
                self.selected = None;
            }
            self.mark_dirty();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.drawings.snapshot());
            self.drawings.restore(next);
            if self
                .selected
                .is_some_and(|id| self.drawings.get(id).is_none())
            {
                self.selected = None;
            }
            self.mark_dirty();
        }
    }

    pub fn delete_selected(&mut self) {
        if let Some(id) = self.selected {
            if self.drawings.get(id).is_some_and(|d| d.locked) {
                self.toast("Drawing is locked — unlock it to delete");
                return;
            }
            self.push_undo();
            if self.drawings.remove(id) {
                self.selected = None;
                self.mark_dirty();
            }
        }
    }

    pub fn clear_drawings(&mut self) {
        if self.drawings.drawings.is_empty() {
            return;
        }
        self.push_undo();
        self.drawings.restore(Vec::new());
        self.selected = None;
        self.draft = None;
        self.toast("All drawings cleared (Ctrl+Z to undo)");
        self.mark_dirty();
    }

    // ------------------------------------------------------------------ alerts

    pub fn create_alert(
        &mut self,
        symbol: String,
        condition: AlertCondition,
        price: f64,
        message: String,
    ) -> Option<u64> {
        if !price.is_finite() || price <= 0.0 {
            return None;
        }
        self.next_alert_id += 1;
        let id = self.next_alert_id;
        let ts = self.clock_ms();
        self.alerts.push(Alert {
            id,
            symbol,
            condition,
            price,
            message,
            created_at: ts,
            triggered: false,
            triggered_at: None,
            enabled: true,
            triggered_price: None,
        });
        self.mark_dirty();
        Some(id)
    }

    pub fn delete_alert(&mut self, id: u64) {
        self.alerts.retain(|a| a.id != id);
        self.mark_dirty();
    }

    pub fn rearm_alert(&mut self, id: u64) {
        if let Some(a) = self.alerts.iter_mut().find(|a| a.id == id) {
            a.triggered = false;
            a.triggered_at = None;
            a.triggered_price = None;
            a.enabled = true;
        }
        self.mark_dirty();
    }

    // ------------------------------------------------------------------ replay

    pub fn enter_replay(&mut self) {
        let n = self.candles.len();
        if n < 5 {
            self.toast("Not enough candles for replay");
            return;
        }
        self.replay.active = true;
        self.replay.playing = false;
        self.replay.pos = n.saturating_sub(80).max(10).min(n - 1);
        self.replay.last_step = self.now();
        self.draft = None;
        self.selected = None;
        self.cursor_reset();
        self.recompute_indicators();
        self.fit_pending = true;
        self.toast("Replay mode — press play or step forward");
    }

    pub fn exit_replay(&mut self) {
        if self.in_backtest() {
            self.toast("Replay stays on in a backtest workspace");
            return;
        }
        self.replay.active = false;
        self.replay.playing = false;
        self.cursor_reset();
        self.recompute_indicators();
        self.fit_pending = true;
    }

    fn cursor_reset(&mut self) {
        self.drag = None;
        self.panning = false;
    }

    pub fn replay_step(&mut self, forward: bool) {
        if !self.replay.active {
            return;
        }
        let n = self.candles.len();
        if n == 0 {
            return;
        }
        let old = self.replay.pos;
        if forward {
            if old + 1 < n {
                self.replay.pos = old + 1;
                if self.right_edge < self.replay.pos as f64 + 6.0 {
                    self.right_edge += 1.0;
                }
            } else {
                self.replay.playing = false;
            }
        } else if old > 0 {
            self.replay.pos = old - 1;
        }
        self.backtest_reveal();
        self.recompute_indicators();
    }

    // ------------------------------------------------------------------ paper trading

    /// Latest prices for every symbol with an open paper position.
    pub fn paper_prices(&self) -> HashMap<String, f64> {
        let mut prices: HashMap<String, f64> = HashMap::new();
        for p in &self.paper.positions {
            if let Some(px) = self.symbol_price(&p.symbol) {
                prices.insert(p.symbol.clone(), px);
            }
        }
        prices
    }

    /// Buying power available for a new order: equity minus margin locked by
    /// open positions and minus the notional of resting pending orders.
    pub fn paper_available(&self) -> f64 {
        let prices = self.paper_prices();
        let reserved: f64 = self
            .paper
            .orders
            .iter()
            .map(|o| (o.qty * o.price).abs())
            .sum();
        (self.paper.available_funds(&prices) - reserved).max(0.0)
    }

    pub fn place_paper_order(&mut self) {
        if self.account_is_backtest() && !self.in_backtest() {
            self.paper_msg = Some((
                "Open its backtest workspace to trade this account".into(),
                false,
            ));
            return;
        }
        let sym = self.symbol.clone();
        let last = self.current_price();
        let contract = PaperContract::new(&sym);
        let qty_input = match parse_num(&self.paper_qty) {
            Some(q) if q > 0.0 => q,
            _ => {
                self.paper_msg = Some(("Quantity must be a positive number".into(), false));
                return;
            }
        };
        let qty = contract.qty_to_base(qty_input);
        if let Err(msg) = validate_contract_qty(contract.spec.as_ref(), qty) {
            self.paper_msg = Some((msg, false));
            return;
        }
        let price = match self.paper_type {
            OrderType::Market if self.paper_market_custom => match parse_num(&self.paper_price) {
                Some(p) if p > 0.0 => p,
                _ => {
                    self.paper_msg = Some(("Enter a valid manual execution price".into(), false));
                    return;
                }
            },
            OrderType::Market => match last {
                Some(p) => p,
                None => {
                    self.paper_msg = Some((
                        "No live price. Enable manual execution price to enter one.".into(),
                        false,
                    ));
                    return;
                }
            },
            _ => match parse_num(&self.paper_price) {
                Some(p) if p > 0.0 => p,
                _ => {
                    self.paper_msg = Some(("Enter a valid trigger price".into(), false));
                    return;
                }
            },
        };
        if !price.is_finite() || price <= 0.0 {
            self.paper_msg = Some(("No valid price for this order".into(), false));
            return;
        }
        if self.paper_type == OrderType::Market
            && !self.paper_market_custom
            && self.price_is_stale(std::time::Duration::from_millis(
                self.stale_threshold_ms as u64,
            ))
        {
            self.paper_msg = Some((
                "Price is stale or unavailable; enable manual execution price.".into(),
                false,
            ));
            return;
        }
        let sl = optional_num(&self.paper_sl);
        let tp = optional_num(&self.paper_tp);
        let mut tp_targets = Vec::new();
        for (index, (price_text, qty_text)) in self.paper_tp_levels.iter().enumerate() {
            if price_text.trim().is_empty() && qty_text.trim().is_empty() {
                continue;
            }
            let Some(target_price) = parse_num(price_text).filter(|v| *v > 0.0) else {
                self.paper_msg = Some((format!("Enter a valid price for TP {}", index + 1), false));
                return;
            };
            let Some(target_qty_input) = parse_num(qty_text).filter(|v| *v > 0.0) else {
                self.paper_msg = Some((
                    format!("Enter a valid quantity for TP {}", index + 1),
                    false,
                ));
                return;
            };
            let target_qty = contract.qty_to_base(target_qty_input);
            if !target_qty.is_finite() || target_qty <= 0.0 {
                self.paper_msg = Some((format!("Invalid quantity for TP {}", index + 1), false));
                return;
            }
            tp_targets.push((target_price, target_qty));
        }
        if !tp_ladder_within_order(qty, &tp_targets) {
            self.paper_msg = Some((
                "The TP ladder quantities must not exceed the order quantity".into(),
                false,
            ));
            return;
        }
        let long = self.paper_side == Side::Buy;
        if let Some(sl) = sl {
            if (long && sl >= price) || (!long && sl <= price) {
                self.paper_msg = Some((
                    if long {
                        "Stop loss for a long must be below the entry / trigger price".into()
                    } else {
                        "Stop loss for a short must be above the entry / trigger price".into()
                    },
                    false,
                ));
                return;
            }
        }
        if let Some(tp) = tp {
            if (long && tp <= price) || (!long && tp >= price) {
                self.paper_msg = Some((
                    if long {
                        "Take profit for a long must be above the entry / trigger price".into()
                    } else {
                        "Take profit for a short must be below the entry / trigger price".into()
                    },
                    false,
                ));
                return;
            }
        }
        if let Some(last_target) = tp_targets.last().map(|(target, _)| *target) {
            if tp.is_some_and(|final_tp| {
                if long {
                    final_tp <= last_target
                } else {
                    final_tp >= last_target
                }
            }) {
                self.paper_msg = Some((
                    "The single take-profit must be beyond the final ladder target".into(),
                    false,
                ));
                return;
            }
        }
        // Enforce the account budget: 1x, no free leverage.
        if self.paper.orders.iter().any(|o| {
            o.symbol == sym
                && o.side == self.paper_side
                && o.order_type == self.paper_type
                && (o.price - price).abs() < 1e-9
        }) {
            self.paper_msg = Some(("An identical resting order already exists".into(), false));
            return;
        }
        let available = self.paper_available();
        let notional = qty * price;
        if notional > available + 1e-6 {
            self.paper_msg = Some((
                format!(
                    "Not enough paper funds: order needs {} USD, available {} USD",
                    fmt_price(notional, 2),
                    fmt_price(available, 2)
                ),
                false,
            ));
            return;
        }
        let ts = self.clock_ms();
        let mut prices = self.paper_prices();
        prices.insert(sym.clone(), price);
        let equity = self.paper.equity(&prices);
        let res = match self.paper_type {
            OrderType::Market => self
                .paper
                .place_market_checked_with_ladder(
                    &sym,
                    self.paper_side,
                    qty,
                    price,
                    ts,
                    sl,
                    tp,
                    equity,
                    1.0,
                    tp_targets.clone(),
                )
                .map(|_| format!("Paper market order filled at {}", fmt_price_auto(price))),
            other => self
                .paper
                .place_pending_checked_with_ladder(
                    &sym,
                    self.paper_side,
                    other,
                    qty,
                    price,
                    ts,
                    sl,
                    tp,
                    equity,
                    1.0,
                    tp_targets.clone(),
                )
                .map(|_| {
                    format!(
                        "Paper {} order placed at {}",
                        if matches!(other, OrderType::Limit) {
                            "limit"
                        } else {
                            "stop"
                        },
                        fmt_price_auto(price)
                    )
                }),
        };
        match res {
            Some(msg) => {
                self.paper_msg = Some((msg.clone(), true));
                if matches!(self.paper_type, OrderType::Market) {
                    crate::sounds::play(crate::sounds::SoundKind::OrderFilled);
                }
                self.toast(msg);
                self.mark_dirty();
                // Make sure price updates reach this symbol even if it is not
                // on the watchlist (so pending orders / SL / TP can trigger).
                if !self.watchlist.iter().any(|w| w.eq_ignore_ascii_case(&sym)) {
                    self.restart_stream();
                }
            }
            None => {
                self.paper_msg = Some(("Order rejected — check the values".into(), false));
            }
        }
    }

    pub fn close_paper_position(&mut self, id: u64) {
        let Some(pos) = self.paper.positions.iter().find(|p| p.id == id).cloned() else {
            return;
        };
        let ts = self.clock_ms();
        let Some(price) = self
            .symbol_price(&pos.symbol)
            .filter(|p| p.is_finite() && *p > 0.0)
        else {
            self.paper_msg = Some((
                "No valid quote is available for this position".into(),
                false,
            ));
            return;
        };
        if self
            .paper
            .quote_is_stale(&pos.symbol, ts, self.stale_threshold_ms.max(1))
        {
            self.paper_msg = Some((
                "Position quote is stale; wait for a fresh price before closing".into(),
                false,
            ));
            return;
        }
        if self.paper.close_position(id, price, ts) {
            self.paper_msg = Some(("Paper position closed".into(), true));
            crate::sounds::play(crate::sounds::SoundKind::PositionClosed);
            self.mark_dirty();
            self.toast("Paper position closed");
        }
    }

    pub fn partial_close_paper_position(&mut self, id: u64, qty: f64) {
        let Some(pos) = self.paper.positions.iter().find(|p| p.id == id).cloned() else {
            return;
        };
        let ts = self.clock_ms();
        let Some(price) = self
            .symbol_price(&pos.symbol)
            .filter(|p| p.is_finite() && *p > 0.0)
        else {
            self.paper_msg = Some((
                "No valid quote is available for this position".into(),
                false,
            ));
            return;
        };
        if self
            .paper
            .quote_is_stale(&pos.symbol, ts, self.stale_threshold_ms.max(1))
        {
            self.paper_msg = Some((
                "Position quote is stale; wait for a fresh price before closing".into(),
                false,
            ));
            return;
        }
        if self.paper.close_position_partial(id, qty, price, ts) {
            self.paper_msg = Some(("Partial close completed".into(), true));
            crate::sounds::play(crate::sounds::SoundKind::PositionClosed);
            self.mark_dirty();
            self.toast("Partial close");
        } else {
            self.paper_msg = Some(("Invalid partial quantity".into(), false));
        }
    }

    pub fn amend_paper_position(&mut self, id: u64, sl: Option<f64>, tp: Option<f64>) {
        let ts = self.clock_ms();
        if self.paper.amend_position(id, sl, tp, ts) {
            self.paper_msg = Some(("Position updated".into(), true));
            self.mark_dirty();
            self.toast("Paper position updated");
        } else {
            self.paper_msg = Some(("Invalid stop loss or take profit".into(), false));
        }
    }

    pub fn resize_paper_position(&mut self, id: u64, new_qty: f64) {
        let Some(pos) = self.paper.positions.iter().find(|p| p.id == id).cloned() else {
            return;
        };
        if !new_qty.is_finite() || new_qty <= 0.0 {
            self.paper_msg = Some(("Volume must be a positive number".into(), false));
            return;
        }
        let contract = PaperContract::new(&pos.symbol);
        if let Err(msg) = validate_contract_qty(contract.spec.as_ref(), new_qty) {
            self.paper_msg = Some((msg, false));
            return;
        }
        let ts = self.clock_ms();
        let Some(price) = self
            .symbol_price(&pos.symbol)
            .filter(|p| p.is_finite() && *p > 0.0)
        else {
            self.paper_msg = Some((
                "No valid quote is available for this position".into(),
                false,
            ));
            return;
        };
        if self
            .paper
            .quote_is_stale(&pos.symbol, ts, self.stale_threshold_ms.max(1))
        {
            self.paper_msg = Some((
                "Position quote is stale; wait for a fresh price before resizing".into(),
                false,
            ));
            return;
        }
        if new_qty > pos.qty {
            let added_notional = (new_qty - pos.qty) * price;
            let available = self.paper_available();
            if !added_notional.is_finite() || added_notional > available + 1e-6 {
                self.paper_msg = Some((
                    format!(
                        "Not enough paper buying power: increase needs {} USD, available {} USD",
                        fmt_price(added_notional.max(0.0), 2),
                        fmt_price(available, 2)
                    ),
                    false,
                ));
                return;
            }
        }
        if self.paper.resize_position(id, new_qty, price, ts) {
            self.paper_msg = Some(("Position volume updated".into(), true));
            if new_qty < pos.qty {
                crate::sounds::play(crate::sounds::SoundKind::PositionClosed);
            }
            self.mark_dirty();
            self.toast("Position volume updated");
        } else {
            self.paper_msg = Some((
                "Invalid volume or the new average entry conflicts with SL/TP".into(),
                false,
            ));
        }
    }

    /// Close every open paper position at its latest known price.
    pub fn close_all_paper(&mut self) {
        let positions = self.paper.positions.clone();
        let ts = self.clock_ms();
        let mut closed = 0usize;
        let mut skipped_stale = 0usize;
        for pos in positions {
            if self
                .paper
                .quote_is_stale(&pos.symbol, ts, self.stale_threshold_ms.max(1))
            {
                skipped_stale += 1;
                continue;
            }
            if let Some(price) = self
                .symbol_price(&pos.symbol)
                .filter(|p| p.is_finite() && *p > 0.0)
            {
                if self.paper.close_position(pos.id, price, ts) {
                    closed += 1;
                }
            }
        }
        if closed > 0 {
            crate::sounds::play(crate::sounds::SoundKind::PositionClosed);
            self.mark_dirty();
            self.toast(format!(
                "Closed {closed} paper position{}{}",
                if closed == 1 { "" } else { "s" },
                if skipped_stale > 0 {
                    format!(" · skipped {skipped_stale} with stale quotes")
                } else {
                    String::new()
                }
            ));
        } else if skipped_stale > 0 {
            self.paper_msg = Some((
                format!("No positions closed: {skipped_stale} quote(s) are stale"),
                false,
            ));
            self.toast("Waiting for fresh prices before closing positions");
        } else {
            self.toast("No fresh live prices available to close positions");
        }
    }

    /// Cancel every pending paper order.
    pub fn cancel_all_paper_orders(&mut self) {
        let n = self.paper.orders.len();
        if n > 0 {
            self.paper.orders.clear();
            self.mark_dirty();
            self.toast(format!(
                "Cancelled {n} pending order{}",
                if n == 1 { "" } else { "s" }
            ));
        }
    }

    /// Change the simulated account balance and record the cash flow in history.
    pub fn adjust_paper_balance(&mut self, new_balance: f64) {
        if self.paper.adjust_balance(new_balance, now_ms()) {
            self.paper_msg = Some((
                "Account balance updated and recorded in history".into(),
                true,
            ));
            self.paper_confirm_reset = false;
            self.paper_balance_input = fmt_balance_input(new_balance);
            self.mark_dirty();
            self.toast(format!(
                "Paper balance updated · {} USD",
                fmt_price(new_balance, 2)
            ));
        } else {
            self.paper_msg = Some((
                "Enter a valid balance different from the current balance".into(),
                false,
            ));
        }
    }

    /// Reset the paper account while preserving its audit history.
    pub fn reset_paper(&mut self, initial_balance: f64) {
        self.close_all_paper();
        // Never discard still-open positions when their symbols lack fresh exit quotes.
        if !self.paper.positions.is_empty() {
            self.paper_msg = Some((
                "Account reset cancelled: close all remaining positions after fresh quotes arrive"
                    .into(),
                false,
            ));
            return;
        }
        if !self.paper.reset(initial_balance, now_ms()) {
            self.paper_msg = Some(("Starting balance must be a positive number".into(), false));
            return;
        }
        self.paper_msg = Some((
            "Account reset. Previous history was preserved.".into(),
            true,
        ));
        self.paper_confirm_reset = false;
        self.paper_balance_input = fmt_balance_input(initial_balance);
        self.mark_dirty();
        self.toast(format!(
            "Paper account reset · {} USD",
            fmt_price(initial_balance, 2)
        ));
    }

    pub fn broker_connect(&mut self) {
        // Keep one encrypted token per OANDA environment. Account IDs are
        // discovered from the provider and selected independently below.
        if !self.broker_token_input.is_empty() {
            if let Err(e) =
                CredentialStore::save_default_token(&self.broker_token_input, self.broker_practice)
            {
                self.broker_status = format!("Keyring error: {}", e);
                return;
            }
        }
        let token = match CredentialStore::load_token_for_environment(
            &self.broker_account_id,
            self.broker_practice,
        ) {
            Ok(Some(t)) => t,
            Ok(None) => {
                self.broker_status = "No OANDA token stored".into();
                return;
            }
            Err(e) => {
                self.broker_status = format!("Keyring error: {}", e);
                return;
            }
        };

        let accounts = match OandaBroker::list_accounts(&token, self.broker_practice) {
            Ok(accounts) => accounts,
            Err(e) => {
                self.broker_connected = false;
                self.broker_status = format!("Account discovery failed: {}", e);
                return;
            }
        };
        self.broker_accounts = accounts;
        if self.broker_account_id.trim().is_empty() {
            let Some(first) = self.broker_accounts.first().cloned() else {
                self.broker_status = "No accessible OANDA accounts".into();
                return;
            };
            self.broker_account_id = first;
        }
        let Some(selected) = self
            .broker_accounts
            .iter()
            .position(|id| id == &self.broker_account_id)
        else {
            self.broker_connected = false;
            self.broker_status = "Selected account is not accessible with this token".into();
            return;
        };
        self.broker_selected = selected;

        let mut broker =
            OandaBroker::new(token, self.broker_account_id.clone(), self.broker_practice);
        match broker.connect() {
            Ok(()) => {
                self.broker_connected = true;
                self.broker_status = "Connected".into();
                if let Ok(acc) = broker.account() {
                    self.broker_balance = acc.balance;
                    self.broker_equity = acc.equity;
                }
                if let Ok(pos) = broker.positions() {
                    self.broker_positions = pos;
                }
                if let Ok(trades) = broker.open_trades() {
                    self.broker_open_trades = trades;
                }
                if let Ok(orders) = broker.pending_orders() {
                    self.broker_pending_orders = orders;
                }
                if let Ok(history) = broker.history() {
                    self.broker_history = history;
                }
                self.broker_token_input.clear();
            }
            Err(e) => {
                self.broker_connected = false;
                self.broker_status = format!("Error: {}", e);
            }
        }
    }

    /// Submit the current ticket to the connected OANDA Practice account.
    /// Live routing is rejected both here and by the provider adapter.
    pub fn submit_oanda_practice_order(&mut self) {
        if self.in_backtest() || self.account_is_backtest() {
            self.paper_msg = Some(("Backtest orders are never sent to a broker".into(), false));
            return;
        }
        if !self.broker_connected || !self.broker_practice {
            self.paper_msg = Some((
                "Connect an OANDA Practice account before sending broker orders.".into(),
                false,
            ));
            return;
        }
        let token = match CredentialStore::load_token_for_environment(&self.broker_account_id, true)
        {
            Ok(Some(token)) => token,
            Ok(None) => {
                self.paper_msg = Some((
                    "OANDA Practice token is missing. Reconnect from Account.".into(),
                    false,
                ));
                return;
            }
            Err(error) => {
                self.paper_msg =
                    Some((format!("Could not read broker credential: {error}"), false));
                return;
            }
        };
        let quantity_input = match parse_num(&self.paper_qty).filter(|v| v.is_finite() && *v > 0.0)
        {
            Some(value) => value,
            None => {
                self.paper_msg = Some(("Quantity must be a positive number.".into(), false));
                return;
            }
        };
        let contract = PaperContract::new(&self.symbol);
        let quantity = contract.qty_to_base(quantity_input);
        let order_type = match self.paper_type {
            OrderType::Market => BrokerOrderType::Market,
            OrderType::Limit => BrokerOrderType::Limit,
            OrderType::Stop => BrokerOrderType::Stop,
        };
        let trigger = if self.paper_type == OrderType::Market {
            None
        } else {
            match parse_num(&self.paper_price).filter(|v| v.is_finite() && *v > 0.0) {
                Some(value) => Some(value),
                None => {
                    self.paper_msg = Some(("Enter a valid pending-order price.".into(), false));
                    return;
                }
            }
        };
        let stop_loss = optional_num(&self.paper_sl);
        let take_profit = optional_num(&self.paper_tp);
        let request = OrderRequest {
            account: BrokerAccountId {
                provider: "oanda".into(),
                account_id: self.broker_account_id.clone(),
            },
            environment: ExecutionEnvironment::Demo,
            symbol: self.symbol.clone(),
            side: if self.paper_side == Side::Buy {
                BrokerSide::Buy
            } else {
                BrokerSide::Sell
            },
            order_type,
            quantity,
            limit_price: trigger,
            stop_loss,
            take_profit,
            time_in_force: if self.paper_type == OrderType::Market {
                TimeInForce::ImmediateOrCancel
            } else {
                TimeInForce::GoodTillCancelled
            },
            client_order_id: None,
        };
        if let Err(error) = request.validate() {
            self.paper_msg = Some((error.to_string(), false));
            return;
        }
        let mut broker = OandaBroker::new(token, self.broker_account_id.clone(), true);
        if let Err(error) = broker.connect() {
            self.broker_connected = false;
            self.broker_status = format!("Reconnect required: {error}");
            self.paper_msg = Some((self.broker_status.clone(), false));
            return;
        }
        match broker.submit_order(request) {
            Ok(receipt) => {
                self.paper_msg = Some((
                    format!(
                        "OANDA Practice order {} · {} · filled {}",
                        receipt.broker_order_id,
                        receipt.status,
                        fmt_qty(receipt.filled_quantity)
                    ),
                    true,
                ));
                self.broker_status =
                    format!("Practice order submitted · {}", receipt.broker_order_id);
                if let Ok(history) = broker.history() {
                    self.broker_history = history;
                }
                if let Ok(positions) = broker.positions() {
                    self.broker_positions = positions;
                }
                if let Ok(trades) = broker.open_trades() {
                    self.broker_open_trades = trades;
                }
                if let Ok(orders) = broker.pending_orders() {
                    self.broker_pending_orders = orders;
                }
                if let Ok(account) = broker.account() {
                    self.broker_balance = account.balance;
                    self.broker_equity = account.equity;
                }
            }
            Err(error) => {
                self.paper_msg = Some((format!("OANDA rejected order: {error}"), false));
                self.broker_status = format!("Order failed: {error}");
            }
        }
    }

    fn with_oanda_practice_execution(&self) -> Result<OandaBroker, String> {
        if !self.broker_connected || !self.broker_practice {
            return Err("Connect an OANDA Practice account first.".into());
        }
        let token = CredentialStore::load_token_for_environment(&self.broker_account_id, true)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "OANDA Practice token is missing.".to_string())?;
        let mut broker = OandaBroker::new(token, self.broker_account_id.clone(), true);
        broker.connect().map_err(|e| e.to_string())?;
        Ok(broker)
    }

    pub fn oanda_close_trade(&mut self, trade_id: &str) {
        let result = self.with_oanda_practice_execution().and_then(|mut broker| {
            let account = BrokerAccountId {
                provider: "oanda".into(),
                account_id: self.broker_account_id.clone(),
            };
            broker
                .close_position(&account, trade_id)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        self.finish_oanda_position_action(result, "Position closed");
    }

    pub fn oanda_reduce_trade(&mut self, trade_id: &str, quantity: f64) {
        let result = self.with_oanda_practice_execution().and_then(|mut broker| {
            let account = BrokerAccountId {
                provider: "oanda".into(),
                account_id: self.broker_account_id.clone(),
            };
            broker
                .reduce_position(&account, trade_id, quantity)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        self.finish_oanda_position_action(result, "Partial close submitted");
    }

    pub fn oanda_modify_trade_protection(
        &mut self,
        trade_id: &str,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    ) {
        let result = self.with_oanda_practice_execution().and_then(|mut broker| {
            let account = BrokerAccountId {
                provider: "oanda".into(),
                account_id: self.broker_account_id.clone(),
            };
            broker
                .modify_position_protection(
                    &account,
                    trade_id,
                    rchart_broker::PositionProtection {
                        stop_loss,
                        take_profit,
                    },
                )
                .map_err(|e| e.to_string())
        });
        self.finish_oanda_position_action(result, "Position protection updated");
    }

    pub fn oanda_replace_pending_order(
        &mut self,
        order_id: &str,
        order_type: &str,
        side: &str,
        quantity: f64,
        price: f64,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    ) {
        let parsed_type = match order_type {
            "LIMIT" => Some(rchart_broker::BrokerOrderType::Limit),
            "STOP" => Some(rchart_broker::BrokerOrderType::Stop),
            _ => None,
        };
        let parsed_side = match side {
            "BUY" => Some(rchart_broker::BrokerSide::Buy),
            "SELL" => Some(rchart_broker::BrokerSide::Sell),
            _ => None,
        };
        let (Some(order_type), Some(side)) = (parsed_type, parsed_side) else {
            self.paper_msg = Some((
                "Only OANDA LIMIT and STOP orders can be modified.".into(),
                false,
            ));
            return;
        };
        let account = BrokerAccountId {
            provider: "oanda".into(),
            account_id: self.broker_account_id.clone(),
        };
        let request = rchart_broker::OrderRequest {
            account: account.clone(),
            environment: rchart_broker::ExecutionEnvironment::Demo,
            symbol: self
                .broker_pending_orders
                .iter()
                .find(|order| order.id == order_id)
                .map(|order| order.instrument.replace('_', ""))
                .unwrap_or_default(),
            side,
            order_type,
            quantity,
            limit_price: Some(price),
            stop_loss,
            take_profit,
            time_in_force: rchart_broker::TimeInForce::GoodTillCancelled,
            client_order_id: None,
        };
        let result = request.validate().map_err(|e| e.to_string()).and_then(|_| {
            self.with_oanda_practice_execution().and_then(|mut broker| {
                broker
                    .replace_pending_order(&account, order_id, request)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            })
        });
        match result {
            Ok(()) => {
                self.paper_msg = Some(("Pending order replaced successfully".into(), true));
                if let Ok(mut broker) = self.with_oanda_practice_execution() {
                    if let Ok(orders) = broker.pending_orders() {
                        self.broker_pending_orders = orders;
                    }
                    if let Ok(history) = broker.history() {
                        self.broker_history = history;
                    }
                }
            }
            Err(error) => {
                self.paper_msg = Some((format!("OANDA order modification failed: {error}"), false))
            }
        }
    }

    pub fn oanda_cancel_pending_order(&mut self, order_id: &str) {
        let result = self.with_oanda_practice_execution().and_then(|mut broker| {
            let account = BrokerAccountId {
                provider: "oanda".into(),
                account_id: self.broker_account_id.clone(),
            };
            broker
                .cancel_order(&account, order_id)
                .map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => {
                self.paper_msg = Some(("Pending order cancelled".into(), true));
                if let Ok(mut broker) = self.with_oanda_practice_execution() {
                    if let Ok(orders) = broker.pending_orders() {
                        self.broker_pending_orders = orders;
                    }
                    if let Ok(history) = broker.history() {
                        self.broker_history = history;
                    }
                }
            }
            Err(error) => {
                self.paper_msg = Some((format!("OANDA order cancellation failed: {error}"), false))
            }
        }
    }

    fn finish_oanda_position_action(&mut self, result: Result<(), String>, success: &str) {
        match result {
            Ok(()) => {
                self.paper_msg = Some((success.into(), true));
                if let Ok(mut broker) = self.with_oanda_practice_execution() {
                    if let Ok(trades) = broker.open_trades() {
                        self.broker_open_trades = trades;
                    }
                    if let Ok(orders) = broker.pending_orders() {
                        self.broker_pending_orders = orders;
                    }
                    if let Ok(positions) = broker.positions() {
                        self.broker_positions = positions;
                    }
                    if let Ok(history) = broker.history() {
                        self.broker_history = history;
                    }
                    if let Ok(account) = broker.account() {
                        self.broker_balance = account.balance;
                        self.broker_equity = account.equity;
                    }
                }
            }
            Err(error) => {
                self.paper_msg = Some((format!("OANDA position action failed: {error}"), false))
            }
        }
    }

    pub fn broker_disconnect(&mut self) {
        self.broker_connected = false;
        self.broker_status = "Disconnected".into();
        self.broker_balance = 0.0;
        self.broker_equity = 0.0;
        self.broker_positions.clear();
        self.broker_open_trades.clear();
        self.broker_pending_orders.clear();
        self.broker_history.clear();
    }

    pub fn broker_delete_token(&mut self) {
        let _ = CredentialStore::delete_token(&self.broker_account_id);
        self.broker_token_input.clear();
        self.broker_status = "Token deleted".into();
    }

    /// Apply the balance field as an external deposit / withdrawal.
    pub fn adjust_paper_balance_from_input(&mut self) {
        match parse_num(&self.paper_balance_input) {
            Some(v) if v.is_finite() && v > 0.0 => self.adjust_paper_balance(v),
            _ => {
                let msg = "Enter a valid balance (e.g. 10000 or 50)".to_string();
                self.paper_msg = Some((msg.clone(), false));
                self.toast_colored(msg, self.th.p.down);
            }
        }
    }

    /// Reset using the balance field; invalid values are rejected.
    pub fn reset_paper_from_input(&mut self) {
        match parse_num(&self.paper_balance_input) {
            Some(v) if v.is_finite() && v > 0.0 => self.reset_paper(v),
            _ => {
                self.paper_confirm_reset = false;
                let msg = "Enter a valid starting balance (e.g. 10000 or 50)".to_string();
                self.paper_msg = Some((msg.clone(), false));
                self.toast_colored(msg, self.th.p.down);
            }
        }
    }

    pub fn switch_paper_account(&mut self, idx: usize) {
        if idx >= self.paper_accounts.len() {
            return;
        }
        if self.in_backtest() {
            let linked = self
                .active_workspace
                .and_then(|i| self.workspaces.get(i))
                .and_then(|w| w.account_index);
            if linked != Some(idx) {
                self.toast("Accounts are locked while in a backtest");
                return;
            }
        }
        if let Ok(v) = self.stale_threshold_input.parse::<i64>() {
            self.stale_threshold_ms = v;
        }
        if let Ok(v) = self.max_risk_input.parse::<f64>() {
            self.max_risk_per_trade = v;
        }
        if let Ok(v) = self.daily_loss_input.parse::<f64>() {
            self.daily_loss_limit = v;
        }
        if let Ok(v) = self.margin_call_input.parse::<f64>() {
            self.margin_call_threshold = v;
        }
        if !self.paper_accounts.is_empty() && self.active_paper < self.paper_accounts.len() {
            self.paper_accounts[self.active_paper] = self.paper.clone();
        }
        self.active_paper = idx;
        self.paper = self.paper_accounts[idx].clone();
        self.paper_balance_input = fmt_balance_input(self.paper.initial_balance);
        self.mark_dirty();
    }

    pub fn new_paper_account(&mut self, name: String, balance: f64) {
        if !balance.is_finite() || balance <= 0.0 {
            return;
        }
        if self.in_backtest() {
            self.toast("Leave the backtest before creating a paper account");
            return;
        }
        if let Ok(v) = self.stale_threshold_input.parse::<i64>() {
            self.stale_threshold_ms = v;
        }
        if let Ok(v) = self.max_risk_input.parse::<f64>() {
            self.max_risk_per_trade = v;
        }
        if let Ok(v) = self.daily_loss_input.parse::<f64>() {
            self.daily_loss_limit = v;
        }
        if let Ok(v) = self.margin_call_input.parse::<f64>() {
            self.margin_call_threshold = v;
        }
        if !self.paper_accounts.is_empty() && self.active_paper < self.paper_accounts.len() {
            self.paper_accounts[self.active_paper] = self.paper.clone();
        }
        self.paper_accounts.push(PaperAccount::new(balance));
        self.paper_account_names.push(name);
        self.active_paper = self.paper_accounts.len() - 1;
        self.paper = self.paper_accounts[self.active_paper].clone();
        self.paper_balance_input = fmt_balance_input(balance);
        self.mark_dirty();
    }

    pub fn create_workspace(&mut self, name: String, kind: WorkspaceKind) {
        self.capture_active_workspace();
        self.leave_backtest();
        let ws = Workspace {
            id: self.next_workspace_id,
            name,
            kind,
            symbol: self.symbol.clone(),
            timeframe: self.timeframe,
            account_index: (kind == WorkspaceKind::TradingAccount).then_some(self.active_paper),
            chart_type: Some(self.chart_type),
            indicators: self
                .indicators
                .iter()
                .map(|i| PersistedIndicator {
                    id: i.def.id.clone(),
                    params: i.params.clone(),
                    colors: i.colors.clone(),
                    visible: i.visible,
                })
                .collect(),
            drawings: self.drawings.snapshot(),
            created_at: now_ms(),
            backtest: None,
        };
        self.next_workspace_id += 1;
        self.workspaces.push(ws);
        self.active_workspace = Some(self.workspaces.len() - 1);
        self.new_workspace_open = false;
        self.new_workspace_name.clear();
        match kind {
            WorkspaceKind::Chart => {
                self.right_tab = RightTab::Paper;
                self.dialog = Dialog::None;
            }
            WorkspaceKind::TradingAccount => {
                self.right_tab = RightTab::Paper;
                self.paper_section = PaperSection::Overview;
                self.dialog = Dialog::None;
            }
            WorkspaceKind::Backtesting => self.dialog = Dialog::Backtest,
            WorkspaceKind::StrategyLab => self.dialog = Dialog::StrategyLab,
        }
        self.mark_dirty();
    }

    fn capture_active_workspace_except(&mut self, excluded: usize) {
        if let Some(active) = self.active_workspace {
            if active < self.workspaces.len() && active != excluded {
                let current = &mut self.workspaces[active];
                if current.name == current.symbol {
                    current.name = self.symbol.clone();
                }
                current.symbol = self.symbol.clone();
                current.timeframe = self.timeframe;
                if current.backtest.is_none() {
                    current.account_index = (current.kind == WorkspaceKind::TradingAccount)
                        .then_some(self.active_paper);
                }
                current.chart_type = Some(self.chart_type);
                current.indicators = self
                    .indicators
                    .iter()
                    .map(|i| PersistedIndicator {
                        id: i.def.id.clone(),
                        params: i.params.clone(),
                        colors: i.colors.clone(),
                        visible: i.visible,
                    })
                    .collect();
                current.drawings = self.drawings.snapshot();
            }
        }
    }

    fn capture_active_workspace(&mut self) {
        if let Some(active) = self.active_workspace {
            if let Some(current) = self.workspaces.get_mut(active) {
                if current.name == current.symbol {
                    current.name = self.symbol.clone();
                }
                current.symbol = self.symbol.clone();
                current.timeframe = self.timeframe;
                if current.backtest.is_none() {
                    current.account_index = (current.kind == WorkspaceKind::TradingAccount)
                        .then_some(self.active_paper);
                }
                current.chart_type = Some(self.chart_type);
                current.indicators = self
                    .indicators
                    .iter()
                    .map(|i| PersistedIndicator {
                        id: i.def.id.clone(),
                        params: i.params.clone(),
                        colors: i.colors.clone(),
                        visible: i.visible,
                    })
                    .collect();
                current.drawings = self.drawings.snapshot();
            }
        }
    }

    /// Activate a workspace, restoring its chart context and linked Paper account.
    /// The outgoing workspace captures the current chart/account before switching.
    pub fn switch_workspace(&mut self, idx: usize) {
        if idx >= self.workspaces.len() || self.active_workspace == Some(idx) && self.in_backtest()
        {
            return;
        }
        self.capture_active_workspace_except(idx);
        self.leave_backtest();
        self.bt_failed = false;
        self.switch_workspace_inner(idx);
        if self.in_backtest() {
            self.enter_backtest();
        }
    }

    fn switch_workspace_inner(&mut self, idx: usize) {
        if idx >= self.workspaces.len() {
            return;
        }
        self.capture_active_workspace_except(idx);

        let target = self.workspaces[idx].clone();
        match target.kind {
            WorkspaceKind::TradingAccount => {
                self.right_open = true;
                self.right_tab = RightTab::Paper;
                self.dialog = Dialog::None;
            }
            WorkspaceKind::Backtesting => {
                self.dialog = Dialog::Backtest;
            }
            WorkspaceKind::StrategyLab => {
                self.dialog = Dialog::StrategyLab;
            }
            WorkspaceKind::Chart => {
                self.dialog = Dialog::None;
            }
        }

        if target.kind == WorkspaceKind::TradingAccount {
            if let Some(account) = target.account_index {
                if account < self.paper_accounts.len() && account != self.active_paper {
                    self.switch_paper_account(account);
                }
            }
        }
        if !target.symbol.is_empty()
            && (target.symbol != self.symbol || target.timeframe != self.timeframe)
        {
            self.apply_symbol(target.symbol.clone(), target.timeframe);
        }
        // Mark the target active only after applying its chart context:
        // apply_symbol refuses to change symbol/timeframe once a backtest
        // workspace is active.
        self.active_workspace = Some(idx);
        if let Some(chart_type) = target.chart_type {
            self.chart_type = chart_type;
        }
        self.indicators = target
            .indicators
            .iter()
            .filter_map(|pi| {
                let mut inst = IndicatorInstance::new(&pi.id)?;
                for (key, value) in &pi.params {
                    inst.params.insert(key.clone(), *value);
                }
                if !pi.colors.is_empty() {
                    inst.colors = pi.colors.clone();
                }
                inst.visible = pi.visible;
                inst.recompute(&self.candles);
                Some(inst)
            })
            .collect();
        self.drawings.restore(target.drawings);
        // Workspace kinds open their own working surface instead of all
        // behaving like a generic chart with a label.
        match target.kind {
            WorkspaceKind::Chart => {
                self.right_tab = RightTab::Paper;
                self.dialog = crate::dialogs::Dialog::None;
            }
            WorkspaceKind::TradingAccount => {
                self.right_tab = RightTab::Paper;
                self.paper_section = PaperSection::Overview;
                self.dialog = crate::dialogs::Dialog::None;
            }
            WorkspaceKind::Backtesting => {
                self.dialog = crate::dialogs::Dialog::Backtest;
            }
            WorkspaceKind::StrategyLab => {
                self.dialog = crate::dialogs::Dialog::StrategyLab;
            }
        }
        self.drawings.next_id = self
            .drawings
            .drawings
            .iter()
            .map(|drawing| drawing.id)
            .max()
            .map(|max_id| max_id.saturating_add(1))
            .unwrap_or(1);
        self.undo.clear();
        self.redo.clear();
        self.selected = None;
        self.mark_dirty();
    }

    pub fn delete_workspace(&mut self, idx: usize) {
        if idx >= self.workspaces.len() {
            return;
        }
        let removed = self.workspaces[idx].clone();
        let active_before = self.active_workspace;
        let removed_active = active_before == Some(idx);
        if removed_active && self.in_backtest() {
            self.leave_backtest();
        }
        self.workspaces.remove(idx);
        let next_active = match active_before {
            None => None,
            Some(_) if self.workspaces.is_empty() => None,
            Some(active) if active == idx => Some(idx.min(self.workspaces.len() - 1)),
            Some(active) if active > idx => Some(active - 1),
            Some(active) => Some(active),
        };
        if removed_active {
            // switch_workspace restores chart context and enters the target
            // workspace's surface; clear the index first so its guard cannot
            // mistake a freshly indexed backtest workspace for the active one.
            self.active_workspace = None;
        } else {
            self.active_workspace = next_active;
        }
        // A backtest workspace owns a dedicated practice account. Remove it
        // with the workspace unless another workspace still references it.
        if let (Some(account), Some(session)) = (removed.account_index, removed.backtest.as_ref()) {
            let still_used = self
                .workspaces
                .iter()
                .any(|w| w.account_index == Some(account));
            if !still_used && account < self.paper_accounts.len() && self.paper_accounts.len() > 1 {
                let linked = |a: usize| {
                    self.workspaces
                        .iter()
                        .any(|w| w.backtest.is_some() && w.account_index == Some(a))
                };
                let fallback = if session.return_account != account
                    && session.return_account < self.paper_accounts.len()
                    && !linked(session.return_account)
                {
                    session.return_account
                } else {
                    (0..self.paper_accounts.len())
                        .find(|&a| a != account && !linked(a))
                        .or_else(|| (0..self.paper_accounts.len()).find(|&a| a != account))
                        .unwrap_or(0)
                };
                self.remove_paper_account_raw(account, fallback);
            }
        }
        if removed_active {
            if let Some(next_active) = next_active {
                self.switch_workspace(next_active);
            }
        }
        self.mark_dirty();
    }

    pub fn delete_paper_account(&mut self, idx: usize) {
        if self.paper_accounts.len() <= 1 || idx >= self.paper_accounts.len() {
            return;
        }
        if self
            .workspaces
            .iter()
            .any(|w| w.backtest.is_some() && w.account_index == Some(idx))
        {
            self.toast("This account belongs to a backtest workspace; delete that workspace first");
            return;
        }
        let linked = |a: usize| {
            self.workspaces
                .iter()
                .any(|w| w.backtest.is_some() && w.account_index == Some(a))
        };
        let fallback = (0..self.paper_accounts.len())
            .find(|&a| a != idx && !linked(a))
            .or_else(|| (0..self.paper_accounts.len()).find(|&a| a != idx))
            .unwrap_or(0);
        self.remove_paper_account_raw(idx, fallback);
        self.mark_dirty();
    }

    /// Remove a paper account and reindex all workspace and backtest session
    /// references. `fallback` is an index in the pre-removal account list (other
    /// than `idx`) used when the removed account was active or a return target.
    fn remove_paper_account_raw(&mut self, idx: usize, fallback: usize) {
        if idx >= self.paper_accounts.len() || self.paper_accounts.len() <= 1 {
            return;
        }
        let old_len = self.paper_accounts.len();
        let new_len = old_len - 1;
        let mut fallback = fallback.min(old_len - 1);
        if fallback == idx {
            fallback = if idx == 0 { 1 } else { 0 };
        }
        let fallback_new = if fallback > idx {
            fallback - 1
        } else {
            fallback
        };
        let fallback_new = fallback_new.min(new_len - 1);
        for workspace in &mut self.workspaces {
            if let Some(session) = workspace.backtest.as_mut() {
                session.return_account = if session.return_account == idx {
                    fallback_new
                } else if session.return_account > idx {
                    session.return_account - 1
                } else {
                    session.return_account.min(new_len - 1)
                };
            }
            workspace.account_index = match workspace.account_index {
                Some(account) if account == idx => None,
                Some(account) if account > idx => Some(account - 1),
                Some(account) if account >= new_len => None,
                other => other,
            };
        }
        self.paper_accounts.remove(idx);
        self.paper_account_names.remove(idx);
        if self.active_paper > idx {
            self.active_paper -= 1;
        } else if self.active_paper == idx {
            self.active_paper = fallback_new;
        }
        self.active_paper = self.active_paper.min(new_len - 1);
        self.paper = self.paper_accounts[self.active_paper].clone();
        self.paper_balance_input = fmt_balance_input(self.paper.initial_balance);
    }
}

/// Validate workspace/account references restored from layout.json.
fn sanitize_workspace_accounts(
    workspaces: &mut [Workspace],
    account_count: usize,
    active_paper: usize,
) {
    if account_count == 0 {
        for workspace in workspaces {
            workspace.account_index = None;
            workspace.backtest = None;
        }
        return;
    }
    for workspace in workspaces.iter_mut() {
        workspace.account_index = workspace.account_index.filter(|&idx| idx < account_count);
    }
    let mut linked = vec![false; account_count];
    for workspace in workspaces.iter_mut() {
        if workspace.backtest.is_some() {
            match workspace.account_index {
                Some(account) if !linked[account] => linked[account] = true,
                _ => workspace.backtest = None,
            }
        }
    }
    // Live workspaces must never stay bound to a backtest's dedicated account.
    for workspace in workspaces.iter_mut() {
        if workspace.backtest.is_none()
            && workspace
                .account_index
                .is_some_and(|account| linked[account])
        {
            workspace.account_index = None;
        }
    }
    let live_fallback = if active_paper < account_count && !linked[active_paper] {
        active_paper
    } else {
        (0..account_count)
            .find(|&account| !linked[account])
            .unwrap_or(active_paper.min(account_count - 1))
    };
    for workspace in workspaces.iter_mut() {
        if let Some(session) = workspace.backtest.as_mut() {
            if session.return_account >= account_count || linked[session.return_account] {
                session.return_account = live_fallback;
            }
        }
    }
}

/// Format an account size for text inputs: no decimals for whole numbers.
pub fn fmt_balance_input(v: f64) -> String {
    if !v.is_finite() || v <= 0.0 {
        return String::new();
    }
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{:.2}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Parse a decimal number allowing thousands separators and spaces.
pub fn parse_num(s: &str) -> Option<f64> {
    let cleaned: String = s
        .chars()
        .filter(|c| !matches!(c, ',' | '_' | ' '))
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn optional_num(s: &str) -> Option<f64> {
    parse_num(s).filter(|v| *v > 0.0)
}

/// Register the bold family (DejaVu Sans Bold if present on the system, else egui default).
pub fn setup_fonts(ctx: &egui::Context) {
    const ROBOTO_REGULAR: &[u8] = include_bytes!("../assets/Roboto-Regular.ttf");
    const ROBOTO_BOLD: &[u8] = include_bytes!("../assets/Roboto-Bold.ttf");

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "roboto".to_string(),
        std::sync::Arc::new(egui::FontData::from_static(ROBOTO_REGULAR)),
    );
    fonts.font_data.insert(
        "roboto-bold".to_string(),
        std::sync::Arc::new(egui::FontData::from_static(ROBOTO_BOLD)),
    );
    // Regular UI text: Roboto first, egui defaults as glyph fallback (symbols/arrows).
    let prop = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    prop.insert(0, "roboto".to_string());
    // Bold family: Roboto Bold first, then Roboto Regular + defaults as fallback.
    let fallbacks = prop.clone();
    let bold = fonts
        .families
        .entry(egui::FontFamily::Name("bold".into()))
        .or_default();
    bold.clear();
    bold.push("roboto-bold".to_string());
    for f in fallbacks {
        if !bold.contains(&f) {
            bold.push(f);
        }
    }
    ctx.set_fonts(fonts);
    ctx.request_repaint_after(Duration::from_millis(100));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_contract_converts_between_contracts_and_base_units() {
        let crypto = PaperContract::new("BTCUSDT");
        let spec = crypto.spec.as_ref().expect("crypto spec");
        assert_eq!(spec.contract_size, 1.0);
        assert_eq!(crypto.qty_to_base(0.5), 0.5);
        assert_eq!(crypto.base_to_qty(0.5), 0.5);

        let forex = PaperContract::new("EURUSD");
        assert!(forex.spec.is_none());
        assert_eq!(forex.qty_to_base(2.5), 2.5);
        assert_eq!(forex.base_to_qty(2.5), 2.5);

        let future = PaperContract {
            spec: Some(ContractSpec {
                contract_size: 100.0,
                tick_value: 1.0,
                min_qty: 100.0,
                source: "test".into(),
            }),
            contract_size: 100.0,
        };
        assert_eq!(future.qty_to_base(1.5), 150.0);
        assert_eq!(future.base_to_qty(150.0), 1.5);
        assert_eq!(future.qty_label(), "Quantity (contracts)");
        assert!(validate_contract_qty(future.spec.as_ref(), 150.0).is_ok());
        assert!(validate_contract_qty(future.spec.as_ref(), 99.0).is_err());
    }

    #[test]
    fn utc_date_parser_accepts_leap_days_and_rejects_invalid_calendar_dates() {
        assert_eq!(
            parse_utc_date_ms("2024-02-29"),
            Some(rchart_core::ymd_to_ts(2024, 2, 29))
        );
        assert!(parse_utc_date_ms("2023-02-29").is_none());
        assert!(parse_utc_date_ms("2024-02-30").is_none());
        assert!(parse_utc_date_ms("2024-13-01").is_none());
        assert!(parse_utc_date_ms("2024-02-29-extra").is_none());
    }

    #[test]
    fn missing_contract_spec_is_base_units_and_not_enforced() {
        let forex = PaperContract::new("EURUSD");
        assert!(forex.spec.is_none());
        assert_eq!(forex.qty_to_base(123.456), 123.456);
        assert_eq!(forex.base_to_qty(123.456), 123.456);
        assert!(validate_contract_qty(forex.spec.as_ref(), 1.0).is_ok());
    }

    #[test]
    fn channel_alert_offset_uses_third_anchor_timestamp() {
        let points = [
            ChartPoint { ts: 0.0, price: 100.0 },
            ChartPoint { ts: 10.0, price: 110.0 },
            ChartPoint { ts: 10.0, price: 130.0 },
        ];
        // Baseline is 110 at the third anchor's timestamp, so the channel
        // offset is 20 (not the incorrect 30 measured from the first anchor).
        assert_eq!(parallel_channel_price_offset(&points), Some(20.0));
    }

    #[test]
    fn drawing_alert_signature_changes_when_geometry_or_alert_toggle_changes() {
        let mut drawing = Drawing::new(
            1,
            DrawingKind::HorizontalLine,
            vec![ChartPoint { ts: 1.0, price: 100.0 }],
            "#ffffff",
        );
        let original = drawing_alert_signature(&drawing);
        drawing.points[0].price = 101.0;
        assert_ne!(original, drawing_alert_signature(&drawing));
        let moved = drawing_alert_signature(&drawing);
        drawing.alert_enabled = true;
        assert_ne!(moved, drawing_alert_signature(&drawing));
    }

    #[test]
    fn channel_breakout_has_no_false_alarm_on_the_first_update() {
        let mut state = 0u8;
        // Price starts outside the channel: no baseline, so no alarm.
        assert_eq!(channel_breakout(&mut state, None, 110.0, 90.0, 100.0), None);
        assert_eq!(state & 4, 0);
        // Still outside with a baseline: it never was inside, so no alarm.
        assert_eq!(
            channel_breakout(&mut state, Some(110.0), 111.0, 90.0, 100.0),
            None
        );
    }

    #[test]
    fn channel_breakout_fires_once_per_excursion_and_survives_boundary_wobble() {
        let mut state = 0u8;
        // Inside -> above the upper boundary: one upside alarm.
        assert_eq!(
            channel_breakout(&mut state, Some(99.0), 101.0, 90.0, 100.0),
            Some("upside")
        );
        // Staying outside must not repeat the alert.
        assert_eq!(
            channel_breakout(&mut state, Some(101.0), 103.0, 90.0, 100.0),
            None
        );
        // Wobbling just across the boundary stays within the hysteresis band,
        // so it must not re-arm the alert either.
        assert_eq!(
            channel_breakout(&mut state, Some(103.0), 99.5, 90.0, 100.0),
            None
        );
        assert_eq!(
            channel_breakout(&mut state, Some(99.5), 100.5, 90.0, 100.0),
            None
        );
        assert_eq!(
            channel_breakout(&mut state, Some(100.5), 99.5, 90.0, 100.0),
            None
        );
        assert_eq!(state & 4, 4);
        // Only a move deep inside the channel re-arms the alert.
        assert_eq!(
            channel_breakout(&mut state, Some(99.5), 95.0, 90.0, 100.0),
            None
        );
        assert_eq!(state & 4, 0);
        assert_eq!(
            channel_breakout(&mut state, Some(95.0), 101.0, 90.0, 100.0),
            Some("upside")
        );
    }

    #[test]
    fn channel_breakout_reports_downside_and_zero_width_channels() {
        let mut state = 0u8;
        assert_eq!(
            channel_breakout(&mut state, Some(91.0), 89.0, 90.0, 100.0),
            Some("downside")
        );
        assert_eq!(
            channel_breakout(&mut state, Some(89.0), 88.0, 90.0, 100.0),
            None
        );
        // Zero-width channel: leaving the line is still a breakout, and any
        // return to the line re-arms it.
        let mut state = 0u8;
        assert_eq!(
            channel_breakout(&mut state, Some(100.0), 100.5, 100.0, 100.0),
            Some("upside")
        );
        assert_eq!(
            channel_breakout(&mut state, Some(100.5), 100.0, 100.0, 100.0),
            None
        );
        assert_eq!(
            channel_breakout(&mut state, Some(100.0), 100.5, 100.0, 100.0),
            Some("upside")
        );
    }

    #[test]
    fn tp_ladder_quantities_must_fit_the_order_quantity() {
        assert!(tp_ladder_within_order(1.0, &[]));
        assert!(tp_ladder_within_order(1.0, &[(110.0, 0.5), (120.0, 0.5)]));
        assert!(tp_ladder_within_order(1.0, &[(110.0, 0.999_999_9)]));
        assert!(!tp_ladder_within_order(1.0, &[(110.0, 0.7), (120.0, 0.5)]));
        assert!(!tp_ladder_within_order(1.0, &[(110.0, f64::NAN)]));
    }

    fn test_ws(
        id: u64,
        kind: WorkspaceKind,
        symbol: &str,
        account: Option<usize>,
        backtest: Option<BtSession>,
    ) -> Workspace {
        Workspace {
            id,
            name: format!("{symbol} {id}"),
            kind,
            symbol: symbol.into(),
            timeframe: Timeframe::H1,
            account_index: account,
            chart_type: None,
            indicators: Vec::new(),
            drawings: Vec::new(),
            created_at: 0,
            backtest,
        }
    }

    fn test_app_with_accounts(count: usize) -> App {
        let mut app = App::new_inner();
        app.symbol = "XAUUSD".into();
        app.timeframe = Timeframe::H1;
        app.paper_accounts = (0..count)
            .map(|i| PaperAccount::new(10_000.0 + i as f64))
            .collect();
        app.paper_account_names = (0..count).map(|i| format!("Account {i}")).collect();
        app.paper = app.paper_accounts[0].clone();
        app.active_paper = 0;
        app
    }

    #[test]
    fn backtest_rejects_symbol_timeframe_replay_and_account_changes() {
        let mut app = test_app_with_accounts(3);
        app.workspaces = vec![test_ws(
            1,
            WorkspaceKind::Backtesting,
            "XAUUSD",
            Some(2),
            Some(BtSession {
                start_ts: 0,
                cursor_ts: 0,
                return_account: 0,
            }),
        )];
        app.active_workspace = Some(0);
        app.next_workspace_id = 2;
        app.active_paper = 2;
        app.paper = app.paper_accounts[2].clone();
        app.candles = vec![range_candle(1), range_candle(3600_000)];
        app.replay.active = true;
        app.replay.pos = 1;
        app.bt_max = 1;
        let seq_before = app.seq;

        app.apply_symbol("EURUSD".into(), Timeframe::H1);
        assert_eq!(app.symbol, "XAUUSD");
        assert_eq!(app.timeframe, Timeframe::H1);
        assert!(app.replay.active);
        assert_eq!(app.seq, seq_before);

        // Even while history is still loading (replay inactive), reloading the
        // chart must not replace the fixed backtest symbol/timeframe.
        app.replay.active = false;
        app.apply_symbol("EURUSD".into(), Timeframe::H1);
        assert_eq!(app.symbol, "XAUUSD");
        app.apply_symbol("XAUUSD".into(), Timeframe::H1);
        assert_eq!(app.seq, seq_before);

        // The linked backtest account is locked while replaying.
        app.switch_paper_account(0);
        assert_eq!(app.active_paper, 2);
        let accounts_before = app.paper_accounts.len();
        app.new_paper_account("Sneaky".into(), 5_000.0);
        assert_eq!(app.paper_accounts.len(), accounts_before);
        assert_eq!(app.active_paper, 2);
        // Selecting the linked account itself stays harmless.
        app.switch_paper_account(2);
        assert_eq!(app.active_paper, 2);
    }

    #[test]
    fn deleting_an_inactive_backtest_workspace_removes_its_dedicated_account() {
        let mut app = test_app_with_accounts(3);
        app.workspaces = vec![
            test_ws(1, WorkspaceKind::Chart, "XAUUSD", Some(0), None),
            test_ws(
                2,
                WorkspaceKind::Backtesting,
                "XAUUSD",
                Some(2),
                Some(BtSession {
                    start_ts: 0,
                    cursor_ts: 0,
                    return_account: 0,
                }),
            ),
            test_ws(3, WorkspaceKind::TradingAccount, "EURUSD", Some(1), None),
        ];
        app.active_workspace = Some(0);
        app.next_workspace_id = 4;

        app.delete_workspace(1);
        assert_eq!(app.workspaces.len(), 2);
        assert_eq!(app.workspaces[0].account_index, Some(0));
        assert_eq!(app.workspaces[1].account_index, Some(1));
        assert_eq!(app.paper_accounts.len(), 2);
        assert_eq!(app.paper_account_names.len(), 2);
        assert_eq!(app.active_paper, 0);
        assert_eq!(app.active_workspace, Some(0));
        assert_eq!(app.paper.initial_balance, 10_000.0);

        // Deleting the active live workspace switches to the next workspace
        // and keeps account references aligned.
        app.delete_workspace(0);
        assert_eq!(app.workspaces.len(), 1);
        assert_eq!(app.active_workspace, Some(0));
        assert_eq!(app.active_paper, 1);
        assert_eq!(app.workspaces[0].account_index, Some(1));
    }

    #[test]
    fn deleting_return_account_keeps_backtest_returning_to_a_live_account() {
        let mut app = test_app_with_accounts(3);
        app.workspaces = vec![test_ws(
            1,
            WorkspaceKind::Backtesting,
            "XAUUSD",
            Some(1),
            Some(BtSession {
                start_ts: 0,
                cursor_ts: 0,
                return_account: 0,
            }),
        )];
        app.active_workspace = Some(0);
        app.active_paper = 0;
        app.paper = app.paper_accounts[0].clone();

        app.delete_paper_account(0);
        assert_eq!(app.paper_accounts.len(), 2);
        assert_eq!(app.paper_account_names, vec!["Account 1", "Account 2"]);
        assert_eq!(app.workspaces[0].account_index, Some(0));
        assert_eq!(
            app.workspaces[0].backtest.as_ref().unwrap().return_account,
            1,
            "return target must move to the surviving live account, not the linked backtest account"
        );
        assert_eq!(app.active_paper, 1);
        assert_eq!(app.paper.initial_balance, 10_002.0);
    }

    #[test]
    fn restored_layout_sanitizes_invalid_account_links_and_return_targets() {
        let mut workspaces = vec![
            test_ws(
                1,
                WorkspaceKind::Backtesting,
                "XAUUSD",
                Some(1),
                Some(BtSession {
                    start_ts: 0,
                    cursor_ts: 0,
                    return_account: 1,
                }),
            ),
            test_ws(
                2,
                WorkspaceKind::Backtesting,
                "EURUSD",
                Some(2),
                Some(BtSession {
                    start_ts: 0,
                    cursor_ts: 0,
                    return_account: 99,
                }),
            ),
            test_ws(3, WorkspaceKind::Chart, "XAUUSD", Some(7), None),
            // Missing/invalid or duplicated practice-account links cannot
            // remain active backtest sessions.
            test_ws(
                4,
                WorkspaceKind::Backtesting,
                "GBPUSD",
                None,
                Some(BtSession {
                    start_ts: 0,
                    cursor_ts: 0,
                    return_account: 0,
                }),
            ),
            test_ws(
                5,
                WorkspaceKind::Backtesting,
                "USDJPY",
                Some(2),
                Some(BtSession {
                    start_ts: 0,
                    cursor_ts: 0,
                    return_account: 0,
                }),
            ),
            test_ws(6, WorkspaceKind::Chart, "EURUSD", Some(1), None),
        ];
        sanitize_workspace_accounts(&mut workspaces, 3, 1);
        assert_eq!(workspaces[0].account_index, Some(1));
        assert_eq!(workspaces[0].backtest.as_ref().unwrap().return_account, 0);
        assert_eq!(workspaces[1].account_index, Some(2));
        assert_eq!(workspaces[1].backtest.as_ref().unwrap().return_account, 0);
        assert_eq!(workspaces[2].account_index, None);
        assert!(workspaces[3].backtest.is_none());
        assert!(workspaces[4].backtest.is_none());
        assert_eq!(workspaces[5].account_index, None);
    }

    #[test]
    fn initial_load_enters_restored_active_backtest_workspace() {
        let mut app = test_app_with_accounts(2);
        app.symbol = "XAUUSD".into();
        app.timeframe = Timeframe::H1;
        app.workspaces = vec![
            test_ws(1, WorkspaceKind::Chart, "XAUUSD", Some(0), None),
            test_ws(
                2,
                WorkspaceKind::Backtesting,
                "EURUSD",
                Some(1),
                Some(BtSession {
                    start_ts: 0,
                    cursor_ts: 0,
                    return_account: 0,
                }),
            ),
        ];
        let mut target = app.workspaces[1].clone();
        target.timeframe = Timeframe::H4;
        app.workspaces[1] = target;
        app.active_workspace = Some(1);
        app.next_workspace_id = 3;

        app.initial_load();

        assert_eq!(app.symbol, "EURUSD");
        assert_eq!(app.timeframe, Timeframe::H4);
        assert_eq!(app.active_workspace, Some(1));
        assert!(app.in_backtest());
        assert_eq!(app.active_paper, 1);
        assert!(!app.replay.active);
        assert!(!app.loading);
        assert!(app.bt_job.is_some());
    }

    #[test]
    fn switching_to_backtest_workspace_applies_symbol_before_lock() {
        let mut app = test_app_with_accounts(2);
        app.symbol = "XAUUSD".into();
        app.timeframe = Timeframe::H1;
        app.workspaces = vec![
            test_ws(1, WorkspaceKind::Chart, "XAUUSD", Some(0), None),
            test_ws(
                2,
                WorkspaceKind::Backtesting,
                "EURUSD",
                Some(1),
                Some(BtSession {
                    start_ts: 0,
                    cursor_ts: 0,
                    return_account: 0,
                }),
            ),
        ];
        let mut target = app.workspaces[1].clone();
        target.timeframe = Timeframe::H4;
        app.workspaces[1] = target;
        app.active_workspace = Some(0);
        app.next_workspace_id = 3;

        app.switch_workspace(1);

        assert_eq!(app.symbol, "EURUSD");
        assert_eq!(app.timeframe, Timeframe::H4);
        assert_eq!(app.active_workspace, Some(1));
        assert!(app.in_backtest());
        assert_eq!(app.active_paper, 1);
        assert!(!app.replay.active);
        assert!(!app.loading);
    }
}

fn range_candle(ts: i64) -> Candle {
    Candle {
        ts,
        open: 1.0,
        high: 2.0,
        low: 0.5,
        close: 1.5,
        volume: 10.0,
    }
}

#[test]
fn historical_range_responses_are_isolated_and_stale_results_are_ignored() {
    let mut backtest = BacktestUiState::default();
    let mut strategy_lab = BacktestUiState::default();
    backtest.range_request_id = 1;
    backtest.range_loading = true;
    strategy_lab.range_request_id = 1;
    strategy_lab.range_loading = true;

    apply_backtest_range_msg(
        &mut strategy_lab,
        1,
        "BTCUSDT".into(),
        Timeframe::H1,
        Ok(vec![range_candle(1), range_candle(2)]),
    );
    assert_eq!(strategy_lab.range_candles.len(), 2);
    assert_eq!(strategy_lab.range_symbol, "BTCUSDT");
    assert!(!strategy_lab.range_loading);
    assert!(backtest.range_loading);
    assert!(backtest.range_candles.is_empty());

    strategy_lab.range_request_id = 2;
    strategy_lab.range_loading = true;
    apply_backtest_range_msg(
        &mut strategy_lab,
        1,
        "BTCUSDT".into(),
        Timeframe::H1,
        Err("stale failure".into()),
    );
    assert_eq!(strategy_lab.range_candles.len(), 2);
    assert!(strategy_lab.range_loading);
    assert!(strategy_lab.range_error.is_none());

    backtest.report = Some(rchart_core::BacktestReport {
        initial_balance: 100.0,
        final_balance: 100.0,
        net_profit: 0.0,
        return_pct: 0.0,
        max_drawdown: 0.0,
        max_drawdown_pct: 0.0,
        total_trades: 0,
        winning_trades: 0,
        losing_trades: 0,
        win_rate_pct: 0.0,
        profit_factor: None,
        equity_curve: Vec::new(),
        trades: Vec::new(),
    });
    apply_backtest_range_msg(
        &mut backtest,
        1,
        "BTCUSDT".into(),
        Timeframe::H1,
        Err("API down".into()),
    );
    assert!(backtest.report.is_none());
    assert_eq!(backtest.start_index, 0);
    assert_eq!(backtest.end_index, 0);
    assert_eq!(backtest.range_error.as_deref(), Some("API down"));
    assert_eq!(strategy_lab.range_candles.len(), 2);
}

// Re-export some core types for convenience in sibling modules.
pub type _Fill = Fill;
pub type _Position = Position;
pub type _PendingOrder = PendingOrder;
