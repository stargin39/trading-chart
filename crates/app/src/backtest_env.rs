//! Manual-replay backtest workspace: date, then capital, then the environment.
//! Fills only ever use the newest revealed bar, so rewinding gives no hindsight.
use super::*;
use std::sync::mpsc::Receiver;

const DEFAULT_WARMUP_BARS: i64 = 300;
const MONTHLY_WARMUP_BARS: i64 = 100;

/// Monthly candles span calendar months, not fixed 30-day bars. Use a smaller
/// lookback for MN1 so recent dates remain inside the public archive window,
/// while retaining enough history for the default long-lookback indicators.
fn warmup_bars(tf: Timeframe) -> i64 {
    if tf == Timeframe::MN1 {
        MONTHLY_WARMUP_BARS
    } else {
        DEFAULT_WARMUP_BARS
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BtSession {
    pub start_ts: i64,
    pub cursor_ts: i64,
    pub return_account: usize,
}

pub struct BtWizard {
    name: String,
    step: u8,
    date: String,
    capital: String,
    error: Option<String>,
}

pub struct BtJob {
    start_ms: i64,
    rx: Receiver<Result<Vec<Candle>, String>>,
}

/// A cached replay is safe only when it contains both the requested warm-up
/// boundary and at least one candle at/after the selected start date.
fn cached_history_covers(
    first_ts: Option<i64>,
    last_ts: Option<i64>,
    from_ms: i64,
    start_ms: i64,
) -> bool {
    matches!((first_ts, last_ts), (Some(first), Some(last)) if first <= from_ms && last >= start_ms)
}

/// `YYYY-MM-DD` to UTC midnight in milliseconds.
fn parse_day(s: &str) -> Option<i64> {
    let mut it = s.trim().split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    if it.next().is_some() || !(1970..=2100).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let len = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if d < 1 || d > len[(m - 1) as usize] {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y / 400, y % 400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400_000)
}

impl App {
    pub fn in_backtest(&self) -> bool {
        self.active_workspace
            .and_then(|i| self.workspaces.get(i))
            .is_some_and(|w| w.backtest.is_some())
    }

    pub fn account_is_backtest(&self) -> bool {
        self.workspaces
            .iter()
            .any(|w| w.backtest.is_some() && w.account_index == Some(self.active_paper))
    }

    pub(super) fn replay_price(&self) -> Option<f64> {
        if !self.replay.active {
            return None;
        }
        self.candles.get(self.bt_max).map(|c| c.close)
    }

    /// Trade timestamps: the close of the newest revealed bar in a backtest.
    pub fn clock_ms(&self) -> i64 {
        if self.in_backtest() {
            if let Some(c) = self.candles.get(self.bt_max) {
                return c.ts + self.timeframe.as_secs() * 1000;
            }
        }
        now_ms()
    }

    pub fn open_bt_wizard(&mut self, name: String) {
        self.new_workspace_open = false;
        self.bt_wizard = Some(BtWizard {
            name,
            step: 1,
            date: String::new(),
            capital: "10000".into(),
            error: None,
        });
    }

    fn load_history(&mut self, start_ms: i64) {
        let (symbol, tf) = (self.symbol.clone(), self.timeframe);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let warmup = warmup_bars(tf);
            let from = (start_ms - warmup * tf.as_secs() * 1000).max(0);
            let end = now_ms();
            let result = fetch_klines_range(&symbol, tf, from, end, 100_000)
                .and_then(|candles| {
                    let first_ts = candles.first().map(|c| c.ts);
                    let last_ts = candles.last().map(|c| c.ts);
                    if cached_history_covers(first_ts, last_ts, from, start_ms) {
                        Ok(candles)
                    } else {
                        Err(format!(
                            "The provider did not return the full requested warm-up range for {symbol} ({WARMUP_BARS} bars before the selected date)."
                        ))
                    }
                })
                .or_else(|error| {
                    eprintln!("backtest history: {error}");
                    let mut cached = load_cached_klines(&symbol, tf).unwrap_or_default();
                    cached.sort_by_key(|c| c.ts);
                    cached.dedup_by_key(|c| c.ts);
                    let first_ts = cached.first().map(|c| c.ts);
                    let last_ts = cached.last().map(|c| c.ts);
                    if cached_history_covers(first_ts, last_ts, from, start_ms) {
                        Ok(cached)
                    } else {
                        Err(format!(
                            "Historical range download is unavailable for {symbol}, and its local cache does not cover the selected date plus {warmup} warm-up bars. Choose a date inside the cached history or use a provider with historical-data access."
                        ))
                    }
                });
            let _ = tx.send(result);
        });
        self.bt_job = Some(BtJob { start_ms, rx });
    }

    /// Re-open the active backtest workspace at its saved bar.
    pub fn enter_backtest(&mut self) {
        let Some(ws) = self.active_workspace.and_then(|i| self.workspaces.get(i)).cloned() else {
            return;
        };
        let Some(session) = ws.backtest else { return };
        let Some(account) = ws.account_index.filter(|a| *a < self.paper_accounts.len()) else {
            self.bt_failed = true;
            self.toast("This backtest has no practice account");
            return;
        };
        if account != self.active_paper {
            self.switch_paper_account(account);
        }
        self.replay.active = false;
        self.replay.playing = false;
        self.candles.clear();
        self.dialog = Dialog::None;
        self.right_open = true;
        self.right_tab = RightTab::Paper;
        self.broker_order_route = false;
        self.load_history(session.start_ts);
    }

    /// Save the cursor and hand the chart and account back to live mode.
    pub fn leave_backtest(&mut self) {
        self.bt_job = None;
        if !self.in_backtest() {
            return;
        }
        let back = self
            .active_workspace
            .and_then(|i| self.workspaces[i].backtest.as_ref())
            .map(|s| s.return_account);
        self.replay.active = false;
        self.replay.playing = false;
        self.active_workspace = None;
        if let Some(account) = back {
            self.switch_paper_account(account);
        }
        self.candles.clear();
        let (symbol, tf) = (self.symbol.clone(), self.timeframe);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let candles = fetch_klines_cached(&symbol, tf, 1000)
                .unwrap_or_else(|_| load_cached_klines(&symbol, tf).unwrap_or_default());
            let _ = tx.send((symbol, candles));
        });
        self.bt_live_rx = Some(rx);
        self.recompute_indicators();
    }

    fn show_history(&mut self, candles: Vec<Candle>, cursor_ts: i64) {
        let pos = candles
            .iter()
            .rposition(|c| c.ts <= cursor_ts)
            .unwrap_or(0);
        self.candles = candles;
        self.load_error = None;
        self.replay.active = true;
        self.replay.playing = false;
        self.replay.pos = pos;
        self.bt_max = pos;
        self.right_edge = pos as f64 + 6.0;
        self.frozen_range = None;
        self.recompute_indicators();
    }

    /// Called every frame: applies finished history loads.
    pub fn poll_backtest(&mut self) {
        if let Some((symbol, candles)) = self.bt_live_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.bt_live_rx = None;
            if symbol == self.symbol && !self.in_backtest() {
                self.candles = candles;
                self.fit_pending = true;
                self.recompute_indicators();
            }
        }
        // After a restart the saved workspace is active but not yet loaded.
        if self.in_backtest() && !self.replay.active && self.bt_job.is_none() && !self.bt_failed {
            self.enter_backtest();
        }
        let Some(result) = self.bt_job.as_ref().and_then(|j| j.rx.try_recv().ok()) else {
            return;
        };
        let start_ms = self.bt_job.take().map_or(0, |j| j.start_ms);
        let result = result.and_then(|c| {
            if c.iter().any(|x| x.ts >= start_ms) && c.iter().any(|x| x.ts <= start_ms) {
                Ok(c)
            } else {
                Err("The available history does not cover that date.".to_string())
            }
        });
        match (result, self.bt_wizard.take()) {
            (Ok(candles), Some(wizard)) => {
                let capital = parse_num(&wizard.capital).unwrap_or(10_000.0);
                let name = if wizard.name.is_empty() || wizard.name == self.symbol {
                    format!("Backtest {} {}", self.symbol, wizard.date)
                } else {
                    wizard.name
                };
                let return_account = self.active_paper;
                self.create_workspace(name.clone(), WorkspaceKind::Backtesting);
                self.new_paper_account(name, capital);
                if let Some(ws) = self.active_workspace.and_then(|i| self.workspaces.get_mut(i)) {
                    ws.account_index = Some(self.active_paper);
                    ws.backtest = Some(BtSession {
                        start_ts: start_ms,
                        cursor_ts: start_ms,
                        return_account,
                    });
                }
                self.dialog = Dialog::None;
                self.right_open = true;
                self.right_tab = RightTab::Paper;
                self.show_history(candles, start_ms);
                self.mark_dirty();
            }
            (Ok(candles), None) => {
                let cursor = self
                    .active_workspace
                    .and_then(|i| self.workspaces.get(i))
                    .and_then(|w| w.backtest.as_ref())
                    .map(|s| s.cursor_ts);
                if let Some(cursor) = cursor {
                    self.show_history(candles, cursor);
                }
            }
            (Err(error), Some(mut wizard)) => {
                wizard.error = Some(error);
                self.bt_wizard = Some(wizard);
            }
            (Err(error), None) => {
                self.bt_failed = true;
                self.toast(error);
            }
        }
    }

    /// Evaluate stops and targets on each newly revealed bar, once.
    pub(super) fn backtest_reveal(&mut self) {
        if !self.in_backtest() || self.replay.pos <= self.bt_max {
            return;
        }
        self.bt_max = self.replay.pos;
        let Some(c) = self.candles.get(self.bt_max).cloned() else {
            return;
        };
        let symbol = self.symbol.clone();
        let ts = self.clock_ms();
        let _ = self.paper.on_price(&symbol, c.high, c.low, c.close, ts);
        if let Some(s) = self
            .active_workspace
            .and_then(|i| self.workspaces.get_mut(i))
            .and_then(|w| w.backtest.as_mut())
        {
            s.cursor_ts = c.ts;
        }
        self.mark_dirty();
    }

    /// The two-step setup: start date, then capital.
    pub fn backtest_wizard_ui(&mut self, ctx: &egui::Context) {
        let loading = self.bt_job.is_some();
        let today = now_ms();
        let label = format!("{} · {} (from the current chart)", self.symbol, self.timeframe.label());
        let Some(w) = self.bt_wizard.as_mut() else { return };
        let (mut cancel, mut start) = (false, None);
        egui::Window::new("New backtest")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(label);
                if !symbol_info(&self.symbol).is_crypto() {
                    ui.small(format!(
                        "Public UTC archive covers M5 and higher through {}; M1 uses the recent Dukascopy rolling file. Backtest prices are midpoint approximations; spread and slippage are not modeled separately.",
                        rchart_data::evtradelabs::latest_closed_year()
                    ));
                }
                ui.add_space(8.0);
                if loading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Loading history…");
                    });
                } else if w.step == 1 {
                    ui.strong("Step 1 of 2 · Start date (YYYY-MM-DD)");
                    ui.text_edit_singleline(&mut w.date);
                    ui.horizontal(|ui| {
                        for (text, days) in [("1 week ago", 7), ("1 month", 30), ("3 months", 90), ("1 year", 365)] {
                            if ui.button(text).clicked() {
                                w.date = fmt_day(today - days * 86_400_000);
                            }
                        }
                    });
                } else {
                    ui.strong("Step 2 of 2 · Initial capital (USD)");
                    ui.text_edit_singleline(&mut w.capital);
                    ui.horizontal(|ui| {
                        for v in ["1000", "10000", "100000"] {
                            if ui.button(v).clicked() {
                                w.capital = v.into();
                            }
                        }
                    });
                }
                if let Some(e) = &w.error {
                    ui.colored_label(egui::Color32::from_rgb(255, 107, 104), e);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    if loading {
                        return;
                    }
                    if w.step == 2 && ui.button("Back").clicked() {
                        w.step = 1;
                    }
                    let next = if w.step == 1 { "Next" } else { "Confirm and start" };
                    if ui.button(next).clicked() {
                        w.error = None;
                        match parse_day(&w.date).filter(|d| *d < today - 86_400_000) {
                            None => w.error = Some("Enter a past date as YYYY-MM-DD.".into()),
                            Some(_) if w.step == 1 => w.step = 2,
                            Some(day) => match parse_num(&w.capital).filter(|v| v.is_finite() && *v > 0.0) {
                                Some(_) => start = Some(day),
                                None => w.error = Some("Capital must be a positive number.".into()),
                            },
                        }
                    }
                });
            });
        if cancel {
            self.bt_wizard = None;
            self.bt_job = None;
        } else if let Some(day) = start {
            self.load_history(day);
        }
    }
}

fn fmt_day(ms: i64) -> String {
    {
            let days = ms.div_euclid(86_400_000) + 719_468;
            let era = days / 146_097;
            let doe = days % 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let y = yoe + era * 400 + i64::from(m <= 2);
            format!("{y:04}-{m:02}-{d:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monthly_backtests_use_archive_compatible_warmup() {
        assert_eq!(warmup_bars(Timeframe::MN1), 100);
        assert_eq!(warmup_bars(Timeframe::W1), 300);
        assert_eq!(warmup_bars(Timeframe::D1), 300);
        assert_eq!(warmup_bars(Timeframe::H1), 300);
    }

    #[test]
    fn cached_history_must_cover_warmup_and_selected_date() {
        assert!(cached_history_covers(Some(100), Some(500), 100, 400));
        assert!(!cached_history_covers(Some(101), Some(500), 100, 400));
        assert!(!cached_history_covers(Some(100), Some(399), 100, 400));
        assert!(!cached_history_covers(None, Some(500), 100, 400));
    }

    #[test]
    fn dates_round_trip_and_reject_nonsense() {
        assert_eq!(parse_day("1970-01-02"), Some(86_400_000));
        for d in ["2024-02-29", "2026-03-01", "2025-12-31"] {
            assert_eq!(fmt_day(parse_day(d).unwrap()), d);
        }
        for d in ["2026-02-29", "2026-13-01", "yesterday", "2026-1"] {
            assert_eq!(parse_day(d), None);
        }
    }
}
