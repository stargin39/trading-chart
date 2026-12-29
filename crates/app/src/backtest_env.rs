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

/// Compute a conservative lookback that guarantees the requested number of
/// monthly candles despite calendar months being longer than the nominal 30d.
fn warmup_start_ms(start_ms: i64, tf: Timeframe) -> i64 {
    let bar_ms = if tf == Timeframe::MN1 {
        31 * 86_400_000
    } else {
        tf.as_secs().saturating_mul(1000)
    };
    start_ms.saturating_sub(warmup_bars(tf).saturating_mul(bar_ms)).max(0)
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

/// Allow for candle-bucket alignment when the requested warm-up boundary
/// falls inside a weekly/monthly candle. Daily and intraday crypto bars are
/// aligned to UTC and should cover the exact boundary; non-crypto feeds also
/// get a small weekend/holiday allowance.
fn warmup_gap_tolerance(tf: Timeframe, is_crypto: bool) -> i64 {
    match tf {
        Timeframe::W1 | Timeframe::MN1 => tf.as_secs().saturating_mul(1000) as i64,
        _ if is_crypto => 0,
        _ => 3 * 86_400_000,
    }
}

/// Merge a validated range into the on-disk cache. Freshly downloaded candles
/// win on duplicate timestamps; retaining older and newer cached candles means
/// a backtest download also improves future offline replay availability.
fn merge_history_cache(mut fresh: Vec<Candle>, mut cached: Vec<Candle>) -> Vec<Candle> {
    // Fresh data comes first so it wins when a cached partial candle has the
    // same timestamp as a newly downloaded completed candle.
    fresh.append(&mut cached);
    fresh.sort_by_key(|c| c.ts);
    fresh.dedup_by_key(|c| c.ts);
    fresh
}

/// A cached replay is safe only when it reaches back to the requested warm-up
/// boundary (allowing for a weekend/holiday closure) and contains at least one
/// candle at/after the selected start date.
fn cached_history_covers(
    first_ts: Option<i64>,
    last_ts: Option<i64>,
    from_ms: i64,
    start_ms: i64,
    tf: Timeframe,
    is_crypto: bool,
) -> bool {
    let tolerance = warmup_gap_tolerance(tf, is_crypto);
    matches!(
        (first_ts, last_ts),
        (Some(first), Some(last))
            if first <= from_ms.saturating_add(tolerance) && last >= start_ms
    )
}

/// `YYYY-MM-DD` to UTC midnight in milliseconds.
fn parse_day(s: &str) -> Option<i64> {
    let mut it = s.trim().split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    if it.next().is_some() || !(1970..=2100).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let len = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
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
        let is_crypto = symbol_info(&symbol).is_crypto();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let warmup = warmup_bars(tf);
            let from = warmup_start_ms(start_ms, tf);
            let end = now_ms();
            let result = fetch_klines_range(&symbol, tf, from, end, 100_000)
                .and_then(|candles| {
                    let cached = load_cached_klines(&symbol, tf).unwrap_or_default();
                    let merged = merge_history_cache(candles, cached);
                    let first_ts = merged.first().map(|c| c.ts);
                    let last_ts = merged.last().map(|c| c.ts);
                    if cached_history_covers(first_ts, last_ts, from, start_ms, tf, is_crypto) {
                        // Only persist a range after the combined data has passed
                        // the warm-up/date coverage check.
                        let _ = save_cached_klines(&symbol, tf, &merged);
                        Ok(merged)
                    } else {
                        Err(format!(
                            "The provider returned incomplete history for {symbol}: expected coverage from {} ({warmup} warm-up bars) through the selected date.",
                            rchart_core::fmt_utc_date(from)
                        ))
                    }
                })
                .or_else(|error| {
                    eprintln!("backtest history: {error}");
                    let cached = merge_history_cache(
                        Vec::new(),
                        load_cached_klines(&symbol, tf).unwrap_or_default(),
                    );
                    let first_ts = cached.first().map(|c| c.ts);
                    let last_ts = cached.last().map(|c| c.ts);
                    if cached_history_covers(first_ts, last_ts, from, start_ms, tf, is_crypto) {
                        Ok(cached)
                    } else {
                        Err(format!(
                            "Historical range download failed for {symbol}: {error}. Local cache does not cover the selected date plus {warmup} warm-up bars."
                        ))
                    }
                });
            let _ = tx.send(result);
        });
        self.bt_job = Some(BtJob { start_ms, rx });
    }

    /// Re-open the active backtest workspace at its saved bar.
    pub fn enter_backtest(&mut self) {
        let Some(ws) = self
            .active_workspace
            .and_then(|i| self.workspaces.get(i))
            .cloned()
        else {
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
        self.loading = false;
        self.load_error = None;
        self.last_price = None;
        self.last_price_at = None;
        self.bt_live_rx = None;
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
        let linked = |account: usize| {
            self.workspaces
                .iter()
                .any(|w| w.backtest.is_some() && w.account_index == Some(account))
        };
        let live_account = back
            .filter(|&account| account < self.paper_accounts.len() && !linked(account))
            .or_else(|| (0..self.paper_accounts.len()).find(|&account| !linked(account)))
            .or(back)
            .filter(|&account| account < self.paper_accounts.len());
        if let Some(account) = live_account {
            self.switch_paper_account(account);
        }
        self.candles.clear();
        self.loading = true;
        self.load_error = None;
        self.last_price = None;
        self.last_price_at = None;
        self.bt_live_rx = None;
        let (symbol, tf) = (self.symbol.clone(), self.timeframe);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let candles = fetch_klines_cached(&symbol, tf, 1000)
                .unwrap_or_else(|_| load_cached_klines(&symbol, tf).unwrap_or_default());
            let _ = tx.send((symbol, tf, candles));
        });
        self.bt_live_rx = Some(rx);
        self.recompute_indicators();
    }

    fn show_history(&mut self, candles: Vec<Candle>, cursor_ts: i64) {
        let pos = candles.iter().rposition(|c| c.ts <= cursor_ts).unwrap_or(0);
        self.candles = candles;
        self.loading = false;
        self.load_error = None;
        self.last_price = None;
        self.last_price_at = None;
        self.bt_live_rx = None;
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
        match self.bt_live_rx.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok((symbol, tf, candles))) => {
                self.bt_live_rx = None;
                if symbol == self.symbol && tf == self.timeframe && !self.in_backtest() {
                    self.loading = false;
                    if !candles.is_empty() {
                        self.load_error = None;
                        self.last_price = candles.last().map(|c| c.close);
                        self.last_price_at = self.last_price.map(|_| std::time::Instant::now());
                        self.candles = candles;
                    } else if self.candles.is_empty() {
                        self.load_error = Some("No live candles available for this symbol.".into());
                    }
                    self.fit_pending = true;
                    self.frozen_range = None;
                    self.recompute_indicators();
                }
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.bt_live_rx = None;
                if !self.in_backtest() {
                    self.loading = false;
                }
            }
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) | None => {}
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
                self.create_workspace(name.clone(), WorkspaceKind::Backtesting);
                // create_workspace leaves any previous backtest first, restoring
                // the live account. Capture it before the new backtest account.
                let return_account = self.active_paper;
                self.new_paper_account(name, capital);
                if let Some(ws) = self
                    .active_workspace
                    .and_then(|i| self.workspaces.get_mut(i))
                {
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
        let label = format!(
            "{} · {} (from the current chart)",
            self.symbol,
            self.timeframe.label()
        );
        let Some(w) = self.bt_wizard.as_mut() else {
            return;
        };
        let (mut cancel, mut start) = (false, None);
        egui::Window::new("New backtest")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(label);
                let info = symbol_info(&self.symbol);
                if !info.is_crypto() {
                    if rchart_data::evtradelabs::supports_symbol(&self.symbol) {
                        ui.small(format!(
                            "Public UTC archive covers M5 and higher through {}; the current year uses Dukascopy's public rolling feed (M1 is rolling only). Backtest prices are midpoint approximations; spread and slippage are not modeled separately.",
                            rchart_data::evtradelabs::latest_closed_year()
                        ));
                    } else {
                        ui.small(
                            "This symbol is not in the deep public UTC archive; backtests use the public rolling feed where available, so older dates may be unavailable. Prices may be approximations; spread and slippage are not modeled.",
                        );
                    }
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
    fn monthly_warmup_uses_conservative_calendar_span() {
        let start = rchart_core::ymd_to_ts(2026, 12, 29);
        let from = warmup_start_ms(start, Timeframe::MN1);
        assert_eq!(start - from, 100 * 31 * 86_400_000);
        assert_eq!(
            warmup_start_ms(start, Timeframe::H1),
            start - 300 * 3_600_000
        );
    }

    #[test]
    fn monthly_backtests_use_archive_compatible_warmup() {
        assert_eq!(warmup_bars(Timeframe::MN1), 100);
        assert_eq!(warmup_bars(Timeframe::W1), 300);
        assert_eq!(warmup_bars(Timeframe::D1), 300);
        assert_eq!(warmup_bars(Timeframe::H1), 300);
    }

    #[test]
    fn downloaded_history_merges_with_cache_and_prefers_fresh_duplicates() {
        let candle = |ts, close| Candle {
            ts,
            open: close,
            high: close,
            low: close,
            close,
            volume: 1.0,
        };
        let merged = merge_history_cache(
            vec![candle(2, 20.0), candle(3, 30.0)],
            vec![candle(1, 10.0), candle(2, 2.0)],
        );
        assert_eq!(merged.iter().map(|c| c.ts).collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(merged[1].close, 20.0);
    }

    #[test]
    fn cached_history_must_cover_warmup_and_selected_date() {
        let day = 86_400_000i64;
        let from = 100 * day;
        let start = 400 * day;
        assert!(cached_history_covers(
            Some(from),
            Some(500 * day),
            from,
            start,
            Timeframe::H1,
            false
        ));
        // A weekend/holiday closure can delay the first candle by up to 3 days.
        assert!(cached_history_covers(
            Some(from + 3 * day),
            Some(500 * day),
            from,
            start,
            Timeframe::H1,
            false
        ));
        assert!(cached_history_covers(
            Some(from + 3 * day),
            Some(500 * day),
            from,
            start,
            Timeframe::D1,
            false
        ));
        // Anything further than a long weekend is a truncated warm-up.
        assert!(!cached_history_covers(
            Some(from + 3 * day + 1),
            Some(500 * day),
            from,
            start,
            Timeframe::H1,
            false
        ));
        assert!(!cached_history_covers(
            Some(from + day),
            Some(500 * day),
            from,
            start,
            Timeframe::H1,
            true
        ));
        // Weekly/monthly bars are bucketed from calendar boundaries. The
        // first candle can legitimately open after a non-aligned warm-up date.
        assert!(cached_history_covers(
            Some(from + 1),
            Some(500 * day),
            from,
            start,
            Timeframe::W1,
            false
        ));
        assert!(cached_history_covers(
            Some(from + 1),
            Some(500 * day),
            from,
            start,
            Timeframe::MN1,
            false
        ));
        assert!(cached_history_covers(
            Some(from + 6 * day),
            Some(500 * day),
            from,
            start,
            Timeframe::W1,
            true
        ));
        assert!(!cached_history_covers(
            Some(from + 8 * day),
            Some(500 * day),
            from,
            start,
            Timeframe::W1,
            true
        ));
        // The selected date must still be covered.
        assert!(!cached_history_covers(
            Some(from),
            Some(start - 1),
            from,
            start,
            Timeframe::H1,
            false
        ));
        assert!(!cached_history_covers(
            None,
            Some(500 * day),
            from,
            start,
            Timeframe::H1,
            false
        ));
    }

    fn test_ws(
        id: u64,
        kind: WorkspaceKind,
        account: Option<usize>,
        backtest: Option<BtSession>,
    ) -> Workspace {
        Workspace {
            id,
            name: format!("ws {id}"),
            kind,
            symbol: "XAUUSD".into(),
            timeframe: Timeframe::H1,
            account_index: account,
            chart_type: None,
            indicators: Vec::new(),
            drawings: Vec::new(),
            created_at: 0,
            backtest,
        }
    }

    #[test]
    fn wizard_started_inside_backtest_returns_to_live_account() {
        let mut app = App::new_inner();
        app.symbol = "XAUUSD".into();
        app.timeframe = Timeframe::H1;
        app.paper_accounts = vec![
            PaperAccount::new(10_000.0),
            PaperAccount::new(11_000.0),
            PaperAccount::new(12_000.0),
        ];
        app.paper_account_names = vec!["Live".into(), "Other".into(), "Old backtest".into()];
        app.workspaces = vec![test_ws(
            1,
            WorkspaceKind::Backtesting,
            Some(2),
            Some(BtSession {
                start_ts: 1,
                cursor_ts: 1,
                return_account: 0,
            }),
        )];
        app.active_workspace = Some(0);
        app.active_paper = 2;
        app.paper = app.paper_accounts[2].clone();
        let start_ms = rchart_core::ymd_to_ts(2024, 3, 1);
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Ok(vec![
            Candle {
                ts: start_ms - 3_600_000,
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: 1.0,
                volume: 1.0,
            },
            Candle {
                ts: start_ms + 3_600_000,
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: 1.1,
                volume: 1.0,
            },
        ]))
        .unwrap();
        app.bt_job = Some(BtJob { start_ms, rx });
        app.bt_wizard = Some(BtWizard {
            name: "New run".into(),
            step: 2,
            date: "2024-03-01".into(),
            capital: "5000".into(),
            error: None,
        });

        app.poll_backtest();

        assert_eq!(app.workspaces.len(), 2);
        assert_eq!(app.active_workspace, Some(1));
        assert_eq!(app.paper_accounts.len(), 4);
        assert_eq!(app.active_paper, 3);
        let new_ws = &app.workspaces[1];
        assert_eq!(new_ws.account_index, Some(3));
        assert_eq!(
            new_ws.backtest.as_ref().unwrap().return_account,
            0,
            "the new backtest must return to the live account, not the previous backtest account"
        );
        assert!(app.in_backtest());
        assert!(app.replay.active);
        assert!(!app.loading);
        assert!(app.last_price.is_none());
    }

    #[test]
    fn live_restore_result_clears_loading_and_stale_errors() {
        let mut app = App::new_inner();
        app.symbol = "XAUUSD".into();
        app.timeframe = Timeframe::H1;
        app.loading = true;
        app.load_error = Some("old error".into());
        app.last_price = None;
        app.candles.clear();
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send((
            "XAUUSD".into(),
            Timeframe::H1,
            vec![Candle {
                ts: 1,
                open: 1.0,
                high: 1.2,
                low: 0.9,
                close: 1.1,
                volume: 2.0,
            }],
        ))
        .unwrap();
        app.bt_live_rx = Some(rx);
        app.fit_pending = false;

        app.poll_backtest();

        assert!(app.bt_live_rx.is_none());
        assert!(!app.loading);
        assert!(app.load_error.is_none());
        assert_eq!(app.candles.len(), 1);
        assert_eq!(app.last_price, Some(1.1));
        assert!(app.last_price_at.is_some());
        assert!(app.fit_pending);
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
