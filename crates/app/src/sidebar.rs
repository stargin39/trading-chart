//! Right sidebar (watchlist, symbol details, alerts, paper trading) and the
//! floating toolbar for the selected drawing.

use crate::chart_drawings::screen_pts;
use crate::chart_geo::Geom;
use crate::dialogs::Dialog;
use crate::icons::Icon;
use crate::state::{fmt_balance_input, App, PaperContract, RightTab};
use crate::theme::{font, parse_color, with_alpha, Theme};
use crate::widgets::*;
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, CornerRadius, Frame, Id, Layout, Margin, Order,
    Rect, Sense, Stroke, Ui,
};
use rchart_core::{
    fmt_price, fmt_price_auto, fmt_utc_date, fmt_utc_datetime, fmt_volume, Candle, DrawingKind,
    Fill, OrderType, Side,
};
use rchart_data::{symbol_info, validate_contract_qty};

pub fn right_sidebar(ctx: &Context, app: &mut App) {
    if !app.right_open {
        return;
    }
    let th = app.th.clone();
    let frame = Frame::new()
        .fill(th.p.panel)
        .stroke(Stroke::new(1.0, th.p.border))
        .inner_margin(Margin::symmetric(0, 0));
    egui::SidePanel::right("rchart_sidebar")
        .default_width(292.0)
        .width_range(260.0..=360.0)
        .resizable(true)
        .frame(frame)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            compact_watchlist(ui, app, &th);
            hsep(ui, &th);
            // tabs
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
            let tw = rect.width() / RightTab::ALL.len() as f32;
            for (i, tab) in RightTab::ALL.iter().enumerate() {
                let tr = egui::Rect::from_min_size(
                    pos2(rect.left() + i as f32 * tw, rect.top()),
                    vec2(tw, rect.height()),
                );
                let resp = ui.interact(tr, ui.id().with(("rtab", i)), Sense::click());
                let active = app.right_tab == *tab;
                let col = if active || resp.hovered() {
                    th.p.text
                } else {
                    th.p.text_muted
                };
                ui.painter().text(
                    tr.center(),
                    Align2::CENTER_CENTER,
                    tab.label(),
                    font(12.5, active),
                    col,
                );
                if active {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            pos2(tr.left() + 14.0, tr.bottom() - 2.5),
                            pos2(tr.right() - 14.0, tr.bottom()),
                        ),
                        CornerRadius::same(1),
                        th.p.accent,
                    );
                }
                if resp.clicked() && !active {
                    app.right_tab = *tab;
                    app.mark_dirty();
                }
            }
            hsep(ui, &th);
            Frame::new()
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| match app.right_tab {
                            RightTab::Details => details_tab(ui, app, &th),
                            RightTab::Alerts => alerts_tab(ui, app, &th),
                            RightTab::Paper => paper_tab(ui, app, &th),
                            RightTab::History => paper_history_tab(ui, app, &th),
                            RightTab::Broker => broker_tab(ui, app, &th),
                        });
                });
        });
}

fn kv(ui: &mut Ui, k: &str, v: &str, th: &Theme) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
    let split = rect.left() + w * 0.48;
    let key_clip = Rect::from_min_max(rect.min, pos2(split - 4.0, rect.bottom()));
    let value_clip = Rect::from_min_max(pos2(split + 4.0, rect.top()), rect.max);
    ui.painter().with_clip_rect(key_clip).text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        k,
        font(12.0, false),
        th.p.text_muted,
    );
    ui.painter().with_clip_rect(value_clip).text(
        pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        v,
        font(12.0, true),
        th.p.text,
    );
}

fn empty_note(ui: &mut Ui, th: &Theme, text: &str) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(text)
                .font(font(12.0, false))
                .color(th.p.text_muted),
        );
    });
    ui.add_space(12.0);
}

// ---------------------------------------------------------------------------- compact watchlist

fn compact_watchlist(ui: &mut Ui, app: &mut App, th: &Theme) {
    ui.horizontal(|ui| {
        label(ui, "WATCHLIST", 10.0, true, th.p.text_faint);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if btn_small(ui, "+", false, true, th).on_hover_text("Add symbol").clicked() {
                app.dialog = Dialog::Search;
                app.search_autofocus = true;
                app.search_query.clear();
                app.search_class = "all".to_string();
            }
        });
    });
    let mut selected = None;
    egui::ScrollArea::vertical()
        .id_salt("right_dock_watchlist")
        .max_height(190.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for sym in app.watchlist.clone() {
                let info = symbol_info(&sym);
                let price = app.tickers.get(&sym).map(|t| t.last);
                let active = sym.eq_ignore_ascii_case(&app.symbol);
                let (rect, resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), 25.0),
                    Sense::click(),
                );
                if active || resp.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(4),
                        if active { th.p.selected } else { th.p.hover },
                    );
                }
                ui.painter().text(
                    pos2(rect.left() + 7.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    info.ticker(),
                    font(11.0, active),
                    if active { th.p.sel_text } else { th.p.text },
                );
                ui.painter().text(
                    pos2(rect.right() - 7.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    price.map(|p| fmt_price(p, info.price_decimals())).unwrap_or_else(|| "—".into()),
                    font(10.5, false),
                    th.p.text_muted,
                );
                if resp.clicked() {
                    selected = Some(sym);
                }
            }
        });
    if let Some(sym) = selected {
        let tf = app.timeframe;
        app.apply_symbol(sym, tf);
    }
}

// ---------------------------------------------------------------------------- details

fn fmt_or_dash(v: f64, dec: usize, valid: bool) -> String {
    if valid && v > 0.0 {
        fmt_price(v, dec)
    } else {
        "—".to_string()
    }
}

fn details_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    let info = symbol_info(&app.symbol);
    let dec = info.price_decimals();
    let ticker = app.tickers.get(&app.symbol).cloned();
    let last = app.current_price();
    let crypto = info.is_crypto();
    let window = if crypto { "24h" } else { "day" };

    // ---- instrument header: round badge + ticker + description
    let w = ui.available_width();
    let (hr, _) = ui.allocate_exact_size(vec2(w, 44.0), Sense::hover());
    paint_symbol_badge(
        ui.painter(),
        pos2(hr.left() + 17.0, hr.center().y),
        15.0,
        &info,
    );
    ui.painter().text(
        pos2(hr.left() + 42.0, hr.top() + 14.0),
        Align2::LEFT_CENTER,
        info.ticker(),
        font(15.0, true),
        th.p.text,
    );
    let desc = truncate_to_width(
        ui.painter(),
        &info.description,
        font(11.0, false),
        (w - 42.0).max(60.0),
    );
    ui.painter().text(
        pos2(hr.left() + 42.0, hr.top() + 31.0),
        Align2::LEFT_CENTER,
        desc,
        font(11.0, false),
        th.p.text_muted,
    );

    ui.add_space(6.0);

    ui.add_space(6.0);
    match last {
        Some(p) => label(ui, &fmt_price(p, dec), 26.0, true, th.p.text),
        None => label(ui, "—", 26.0, true, th.p.text_faint),
    };
    ui.add_space(2.0);
    if let Some(t) = &ticker {
        let col = if t.change_pct >= 0.0 {
            th.p.up
        } else {
            th.p.down
        };
        let sign = if t.change_pct >= 0.0 { "+" } else { "-" };
        let prev = if (1.0 + t.change_pct / 100.0).abs() > 1e-9 {
            t.last / (1.0 + t.change_pct / 100.0)
        } else {
            t.last
        };
        let diff = t.last - prev;
        let diff_txt = if diff >= 0.0 {
            format!("+{}", fmt_price(diff, dec.min(6)))
        } else {
            format!("-{}", fmt_price(-diff, dec.min(6)))
        };
        ui.horizontal(|ui| {
            label(
                ui,
                &format!("{diff_txt}  ({sign}{:.2}%)", t.change_pct.abs()),
                12.5,
                true,
                col,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                label(ui, window, 11.0, false, th.p.text_faint);
            });
        });
    }
    ui.add_space(10.0);
    hsep(ui, th);
    ui.add_space(8.0);

    let t = ticker.as_ref();
    let valid = t.map(|t| t.high > 0.0).unwrap_or(false);
    // ---- day range bar (low ── marker ── high)
    if let (Some(lo), Some(hi), Some(px)) = (
        t.map(|t| t.low).filter(|v| *v > 0.0),
        t.map(|t| t.high).filter(|v| *v > 0.0),
        last,
    ) {
        let rw = ui.available_width();
        let (rr, _) = ui.allocate_exact_size(vec2(rw, 34.0), Sense::hover());
        let lx = rr.left() + 8.0;
        let rx = rr.right() - 8.0;
        let ly = rr.center().y + 5.0;
        ui.painter().text(
            pos2(rr.left(), rr.top() + 8.0),
            Align2::LEFT_CENTER,
            format!("{} range", window),
            font(11.0, false),
            th.p.text_muted,
        );
        ui.painter().text(
            pos2(rr.right(), rr.top() + 8.0),
            Align2::RIGHT_CENTER,
            format!("{} – {}", fmt_price(lo, dec), fmt_price(hi, dec)),
            font(11.0, false),
            th.p.text_muted,
        );
        ui.painter()
            .line_segment([pos2(lx, ly), pos2(rx, ly)], Stroke::new(2.0, th.p.border));
        let frac = ((px - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
        let mx = lx + (rx - lx) * frac;
        ui.painter().circle_filled(pos2(mx, ly), 4.0, th.p.accent);
        ui.add_space(4.0);
    }

    let rows: Vec<(String, String)> = vec![
        (
            format!("{window} high"),
            fmt_or_dash(t.map(|t| t.high).unwrap_or(0.0), dec, valid),
        ),
        (
            format!("{window} low"),
            fmt_or_dash(t.map(|t| t.low).unwrap_or(0.0), dec, valid),
        ),
        (
            "Volume (base)".to_string(),
            match t {
                Some(t) if t.volume > 0.0 => format!("{} {}", fmt_volume(t.volume), info.base),
                _ => "—".into(),
            },
        ),
        (
            "Turnover (quote)".to_string(),
            match t {
                Some(t) if t.quote_volume > 0.0 => format!(
                    "{} {}",
                    fmt_volume(t.quote_volume),
                    if crypto {
                        "USDT".to_string()
                    } else {
                        info.base.clone()
                    }
                ),
                _ => "—".into(),
            },
        ),
        (
            format!("{window} change"),
            match t {
                Some(t) if valid => format!(
                    "{}{:.2}%",
                    if t.change_pct >= 0.0 { "+" } else { "" },
                    t.change_pct
                ),
                _ => "—".into(),
            },
        ),
        ("Exchange".to_string(), info.venue_label()),
        ("Asset class".to_string(), info.class_name().to_string()),
        ("Quote currency".to_string(), info.quote.clone()),
        (
            "Tick size".to_string(),
            format!("{:.*}", (dec + 2).min(8), info.tick_size),
        ),
        ("Timeframe".to_string(), app.timeframe.label().to_string()),
        ("Chart type".to_string(), app.chart_type.label().to_string()),
        (
            "Candles loaded".to_string(),
            format!("{}", app.candles.len()),
        ),
        (
            "Data range".to_string(),
            match (app.candles.first(), app.candles.last()) {
                (Some(a), Some(b)) => format!("{} – {}", fmt_utc_date(a.ts), fmt_utc_date(b.ts)),
                _ => "—".to_string(),
            },
        ),
        (
            "Data source".to_string(),
            if crypto {
                "Binance public REST + WS".to_string()
            } else {
                "Biquote public REST (polling)".to_string()
            },
        ),
        ("Stream".to_string(), app.stream_status.clone()),
        (
            "Indicators".to_string(),
            format!("{}", app.indicators.len()),
        ),
        (
            "Drawings".to_string(),
            format!("{}", app.drawings.drawings.len()),
        ),
    ];
    for (k, v) in &rows {
        kv(ui, k, v, th);
    }
    ui.add_space(10.0);
    if app.loading {
        label(
            ui,
            &format!(
                "Refreshing history from {}…",
                if crypto { "Binance" } else { "Biquote" }
            ),
            11.0,
            false,
            th.p.text_muted,
        );
    }
    if let Some(e) = &app.load_error {
        ui.add_space(4.0);
        label(ui, e, 11.0, false, th.p.warning);
    }
}

// ---------------------------------------------------------------------------- alerts

pub(crate) fn alerts_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    let w = ui.available_width();
    let pair = symbol_info(&app.symbol).pair_label();
    if btn_primary(
        ui,
        &format!("+  Create alert for {pair}"),
        th.p.accent,
        Color32::WHITE,
        w,
        32.0,
        true,
    )
    .clicked()
    {
        app.alert_price_input.clear();
        if let Some(p) = app.current_price() {
            let dec = symbol_info(&app.symbol).price_decimals();
            app.alert_price_input = fmt_price(p, dec).replace(',', "");
        }
        app.alert_message_input.clear();
        app.alert_condition = rchart_core::AlertCondition::Crossing;
        app.dialog = Dialog::Alert;
    }
    ui.add_space(8.0);
    if app.alerts.is_empty() {
        empty_note(
            ui,
            th,
            "No active alerts.\nCreate one to get notified when price crosses a level.",
        );
    }
    let ids: Vec<u64> = app.alerts.iter().rev().map(|a| a.id).collect();
    let mut delete: Option<u64> = None;
    let mut rearm: Option<u64> = None;
    for id in ids {
        let Some(a) = app.alerts.iter().find(|a| a.id == id).cloned() else {
            continue;
        };
        Frame::new()
            .fill(th.p.panel_alt)
            .stroke(Stroke::new(1.0, th.p.border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let col = if a.triggered { th.p.warning } else { th.p.up };
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.5, col);
                    label(
                        ui,
                        &format!(
                            "{}  ·  {}",
                            symbol_info(&a.symbol).pair_label(),
                            a.condition.label()
                        ),
                        12.5,
                        true,
                        th.p.text,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label(ui, &fmt_price_auto(a.price), 12.5, true, th.p.text);
                    });
                });
                ui.add_space(2.0);
                if a.triggered {
                    label(
                        ui,
                        &format!(
                            "Triggered {} at {}",
                            a.triggered_at.map(fmt_utc_datetime).unwrap_or_default(),
                            a.triggered_price
                                .map(fmt_price_auto)
                                .unwrap_or_else(|| "—".into())
                        ),
                        11.0,
                        false,
                        th.p.warning,
                    );
                } else {
                    label(
                        ui,
                        "Watching live price ticks…",
                        11.0,
                        false,
                        th.p.text_muted,
                    );
                }
                if !a.message.trim().is_empty() {
                    label(
                        ui,
                        &format!("\"{}\"", a.message),
                        11.0,
                        false,
                        th.p.text_muted,
                    );
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if a.triggered && btn_small(ui, "Re-arm", false, true, th).clicked() {
                        rearm = Some(a.id);
                    }
                    if btn_small(ui, "Delete", false, true, th).clicked() {
                        delete = Some(a.id);
                    }
                });
            });
        ui.add_space(6.0);
    }
    if let Some(id) = rearm {
        app.rearm_alert(id);
    }
    if let Some(id) = delete {
        app.delete_alert(id);
    }
    alert_history_section(ui, app, th);
}

fn alert_history_section(ui: &mut Ui, app: &mut App, th: &Theme) {
    ui.add_space(12.0);
    hsep(ui, th);
    ui.add_space(8.0);
    let mut clear = false;
    ui.horizontal(|ui| {
        label(ui, "RECENT TRIGGERS", 10.0, true, th.p.text_faint);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !app.alert_history.is_empty() && btn_small(ui, "Clear", false, true, th).clicked() {
                clear = true;
            }
        });
    });
    if clear {
        app.alert_history.clear();
        app.mark_dirty();
    }
    if app.alert_history.is_empty() {
        empty_note(ui, th, "No triggered alerts yet.");
        return;
    }
    for event in app.alert_history.iter().rev().take(20) {
        Frame::new()
            .fill(th.p.panel_alt)
            .stroke(Stroke::new(1.0, th.p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(9, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                label(ui, &event.symbol, 11.5, true, th.p.text);
                label(ui, &event.message, 11.0, false, th.p.text_muted);
                label(
                    ui,
                    &fmt_utc_datetime(event.timestamp),
                    10.0,
                    false,
                    th.p.text_faint,
                );
            });
        ui.add_space(5.0);
    }
}

// ---------------------------------------------------------------------------- paper trading

fn side_name(s: Side) -> &'static str {
    match s {
        Side::Buy => "Buy",
        Side::Sell => "Sell",
    }
}

fn otype_name(t: OrderType) -> &'static str {
    match t {
        OrderType::Market => "Market",
        OrderType::Limit => "Limit",
        OrderType::Stop => "Stop",
    }
}

fn kv_colored(ui: &mut Ui, k: &str, v: &str, col: Color32, th: &Theme) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
    ui.painter().text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        k,
        font(11.5, false),
        th.p.text_muted,
    );
    ui.painter().text(
        pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        v,
        font(11.5, true),
        col,
    );
}

fn signed_money(v: f64) -> String {
    format!(
        "{}{}",
        if v >= 0.0 { "+" } else { "-" },
        fmt_price(v.abs(), 2)
    )
}

fn fmt_qty(q: f64) -> String {
    if !q.is_finite() {
        return String::new();
    }
    // Zero renders as "0" (matches core `fmt_qty`); only non-finite values
    // stay blank.
    let s = format!("{:.6}", q);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// P&L values of the closed trades shown in the Paper History headline:
/// every partial or complete exit of the current session (since the last
/// account reset), matching core `realized_pnl` so the two tabs agree.
fn closed_session_pnls(history: &[Fill]) -> Vec<f64> {
    history
        .iter()
        .rev()
        .take_while(|f| f.kind != "reset")
        .filter(|f| {
            matches!(
                f.kind.as_str(),
                "close" | "sl" | "tp" | "tp_partial" | "partial_close"
            )
        })
        .map(|f| f.pnl)
        .collect()
}

fn paper_history_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    ui.horizontal(|ui| {
        if btn_small(ui, "← Back to Paper", false, true, th).clicked() {
            app.right_tab = RightTab::Paper;
            app.mark_dirty();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label(
                ui,
                &format!("{} records", app.paper.history.len()),
                10.5,
                false,
                th.p.text_muted,
            );
        });
    });
    ui.add_space(8.0);
    let history: Vec<_> = app.paper.history.iter().filter(|f| matches!(f.kind.as_str(), "close" | "sl" | "tp" | "tp_partial" | "partial_close")).cloned().collect();
    let closed = closed_session_pnls(&history);
    let wins = closed.iter().filter(|p| **p > 0.0).count();
    let net: f64 = closed.iter().sum();
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                label(
                    ui,
                    &format!("Closed trades {}", closed.len()),
                    10.5,
                    false,
                    th.p.text_muted,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label(
                        ui,
                        &format!(
                            "Win rate {:.0}%",
                            if closed.is_empty() {
                                0.0
                            } else {
                                wins as f64 / closed.len() as f64 * 100.0
                            }
                        ),
                        10.5,
                        false,
                        th.p.text_muted,
                    );
                });
            });
            label(
                ui,
                &format!("Net P&L {}", signed_money(net)),
                15.0,
                true,
                if net >= 0.0 { th.p.up } else { th.p.down },
            );
        });
    ui.add_space(8.0);
    if history.is_empty() {
        empty_note(
            ui,
            th,
            "No paper activity yet. Orders, fills and account changes will appear here.",
        );
        return;
    }
    for fill in history.iter().rev() {
        let (kind, color) = match (fill.kind.as_str(), fill.side) {
            ("balance", _) => ("BALANCE", th.p.accent),
            ("reset", _) => ("RESET", th.p.warning),
            ("open", Side::Buy) => ("BUY OPEN", th.p.buy),
            ("open", Side::Sell) => ("SELL OPEN", th.p.sell),
            ("order", Side::Buy) => ("BUY FILL", th.p.buy),
            ("order", Side::Sell) => ("SELL FILL", th.p.sell),
            ("close", _) => ("CLOSE", th.p.accent),
            ("sl", _) => ("STOP LOSS", th.p.down),
            ("tp", _) => ("TAKE PROFIT", th.p.up),
            ("tp_partial", _) => ("TAKE PROFIT (PART)", th.p.up),
            ("partial_close", _) => ("PARTIAL CLOSE", th.p.accent),
            (_, Side::Buy) => ("BUY", th.p.buy),
            (_, Side::Sell) => ("SELL", th.p.sell),
        };
        let cash_flow = matches!(fill.kind.as_str(), "balance" | "reset");
        Frame::new()
            .fill(th.p.panel_alt)
            .stroke(Stroke::new(1.0, th.p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(9, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    label(ui, kind, 10.5, true, color);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        label(ui, &fmt_utc_datetime(fill.ts), 9.5, false, th.p.text_faint);
                    });
                });
                if cash_flow {
                    // Deposits, withdrawals and resets are cash flows, not
                    // trades: show them as old → new balance like the Paper
                    // tab's inline history instead of a trade with P&L.
                    label(
                        ui,
                        &format!(
                            "{} → {} USD",
                            fmt_price(fill.price - fill.pnl, 2),
                            fmt_price(fill.price, 2)
                        ),
                        11.0,
                        false,
                        th.p.text,
                    );
                } else {
                    let symbol = symbol_info(&fill.symbol).ticker().to_string();
                    label(
                        ui,
                        &format!(
                            "{} · Qty {} · Price {}",
                            symbol,
                            fmt_qty(fill.qty),
                            fmt_price_auto(fill.price)
                        ),
                        11.0,
                        false,
                        th.p.text,
                    );
                    if fill.pnl != 0.0 {
                        label(
                            ui,
                            &format!("P&L {}", signed_money(fill.pnl)),
                            11.0,
                            true,
                            if fill.pnl >= 0.0 { th.p.up } else { th.p.down },
                        );
                    }
                }
            });
        ui.add_space(5.0);
    }
}

fn risk_settings_panel(ui: &mut Ui, app: &mut App, th: &Theme) {
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "ACCOUNT RISK CONTROLS", 10.0, true, th.p.text_faint);
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                label(ui, "Stale quote (ms)", 10.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.stale_threshold_input, "60000", 90.0, th);
                });
            });
            ui.horizontal(|ui| {
                label(ui, "Max risk / trade", 10.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.max_risk_input, "0.02", 90.0, th);
                });
            });
            ui.horizontal(|ui| {
                label(ui, "Daily loss limit", 10.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.daily_loss_input, "0.05", 90.0, th);
                });
            });
            ui.horizontal(|ui| {
                label(ui, "Margin call %", 10.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.margin_call_input, "100", 90.0, th);
                });
            });
            label(
                ui,
                "Risk and daily-loss values use fractions: 0.02 = 2%, 0.05 = 5%.",
                9.5,
                false,
                th.p.text_faint,
            );
        });
}

fn paper_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    let w = ui.available_width();
    let prices = app.paper_prices();
    let unreal = app.paper.unrealized_all(&prices);
    let equity = app.paper.equity(&prices);
    let realized = app.paper.realized_pnl();
    let margin_used = app.paper.margin_used_at(&prices);
    let free_margin = app.paper.free_margin(&prices);
    let margin_level = app.paper.margin_level(&prices);
    let available = app.paper_available();
    let initial = app.paper.initial_balance;
    let contract = PaperContract::new(&app.symbol);

    // ---- paper account selector
    ui.horizontal(|ui| {
        label(ui, "Account", 10.0, true, th.p.text_faint);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if btn_small(ui, "+ New", false, true, th).clicked() {
                app.new_paper_account(
                    format!("Account {}", app.paper_accounts.len() + 1),
                    10_000.0,
                );
            }
        });
    });
    let names: Vec<(usize, String)> = app
        .paper_account_names
        .iter()
        .enumerate()
        .map(|(i, n)| (i, n.clone()))
        .collect();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (i, name) in names {
            let active = i == app.active_paper;
            if btn_small(ui, &name, active, true, th).clicked() && !active {
                app.switch_paper_account(i);
            }
        }
    });
    ui.add_space(6.0);
    risk_settings_panel(ui, app, th);
    ui.add_space(8.0);
    let pnl_col = |v: f64| {
        if v > 0.0 {
            th.p.up
        } else if v < 0.0 {
            th.p.down
        } else {
            th.p.text
        }
    };

    // ---------------- summary
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                label(ui, "PAPER ACCOUNT · USD", 10.0, true, th.p.text_faint);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let pct = if initial > 0.0 {
                        (equity - initial) / initial * 100.0
                    } else {
                        0.0
                    };
                    label(
                        ui,
                        &format!("{}{:.2}%", if pct >= 0.0 { "+" } else { "" }, pct),
                        10.5,
                        true,
                        pnl_col(pct),
                    );
                });
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                label(ui, &fmt_price(equity, 2), 20.0, true, th.p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let bg = with_alpha(pnl_col(unreal), 0.16);
                    let txt = signed_money(unreal);
                    let g =
                        ui.painter()
                            .layout_no_wrap(txt.clone(), font(11.0, true), pnl_col(unreal));
                    let (r, _) =
                        ui.allocate_exact_size(vec2(g.size().x + 14.0, 20.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(4), bg);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        txt,
                        font(11.0, true),
                        pnl_col(unreal),
                    );
                    let _ = g;
                });
            });
            ui.add_space(2.0);
            kv(
                ui,
                "Balance",
                &format!("{} USD", fmt_price(app.paper.balance, 2)),
                th,
            );
            kv_colored(
                ui,
                "Unrealized P&L",
                &signed_money(unreal),
                pnl_col(unreal),
                th,
            );
            kv_colored(
                ui,
                "Realized P&L",
                &signed_money(realized),
                pnl_col(realized),
                th,
            );
            kv(
                ui,
                "Margin used",
                &format!("{} USD", fmt_price(margin_used, 2)),
                th,
            );
            kv(
                ui,
                "Buying power",
                &format!("{} USD", fmt_price(available, 2)),
                th,
            );
            kv(
                ui,
                "Free margin",
                &format!("{} USD", fmt_price(free_margin, 2)),
                th,
            );
            kv(
                ui,
                "Margin level",
                &margin_level
                    .map(|v| format!("{:.1}%", v))
                    .unwrap_or_else(|| "—".into()),
                th,
            );
            if let Some(ml) = margin_level {
                if ml < 100.0 {
                    label(
                        ui,
                        "Margin call: free margin exhausted",
                        10.5,
                        true,
                        th.p.down,
                    );
                } else if ml < 150.0 {
                    label(ui, "Low margin: reduce exposure", 10.0, false, th.p.warning);
                }
            }
        });
    ui.add_space(8.0);

    // ---------------- balance adjustment / reset
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "ACCOUNT BALANCE", 10.0, true, th.p.text_faint);
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                text_field(ui, &mut app.paper_balance_input, "10000", 118.0, th);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_w(ui, "Apply balance", 102.0, false, true, th)
                        .on_hover_text("Apply a deposit or withdrawal and record it in account history")
                        .clicked()
                    {
                        app.adjust_paper_balance_from_input();
                    }
                });
            });
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (label_txt, preset) in [("50", 50.0), ("1,000", 1_000.0), ("10,000", 10_000.0), ("100,000", 100_000.0)] {
                    if btn_small(ui, label_txt, false, true, th).clicked() {
                        app.paper_balance_input = fmt_balance_input(preset);
                        app.paper_confirm_reset = false;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if btn_w(ui, "Reset account", 112.0, false, true, th)
                    .on_hover_text("Clear active positions and orders, set a new starting balance, and preserve history")
                    .clicked()
                {
                    app.paper_confirm_reset = true;
                }
                label(ui, "Reset is recorded; history is kept.", 10.0, false, th.p.text_faint);
            });
            if app.paper_confirm_reset {
                ui.add_space(4.0);
                let npos = app.paper.positions.len();
                let nord = app.paper.orders.len();
                label(
                    ui,
                    &format!("This clears {npos} open position(s) and {nord} pending order(s). Previous history will be preserved. Continue?"),
                    10.5,
                    false,
                    th.p.warning,
                );
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    if btn_primary(ui, "Confirm reset", th.p.down, Color32::WHITE, 110.0, 24.0, true).clicked() {
                        app.reset_paper_from_input();
                    }
                    if btn_small(ui, "Cancel", false, true, th).clicked() {
                        app.paper_confirm_reset = false;
                    }
                });
            }
        });
    ui.add_space(8.0);

    // ---------------- risk / position-size calculator
    let calc_entry = crate::state::parse_num(&app.paper_calc_entry)
        .filter(|v| v.is_finite() && *v > 0.0)
        .or(app.current_price());
    let calc_stop =
        crate::state::parse_num(&app.paper_calc_stop).filter(|v| v.is_finite() && *v > 0.0);
    let risk_pct = crate::state::parse_num(&app.paper_risk_percent)
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 100.0);
    let rr = crate::state::parse_num(&app.paper_calc_rr).filter(|v| v.is_finite() && *v > 0.0);
    let calc = match (calc_entry, calc_stop, risk_pct, rr) {
        (Some(entry), Some(stop), Some(pct), Some(rr_value))
            if (entry - stop).abs() > f64::EPSILON
                && ((app.paper_side == Side::Buy && stop < entry)
                    || (app.paper_side == Side::Sell && stop > entry)) =>
        {
            let risk_cash = app.paper.balance * pct / 100.0;
            let base_qty = risk_cash / (entry - stop).abs();
            let target = if app.paper_side == Side::Buy {
                entry + (entry - stop).abs() * rr_value
            } else {
                entry - (entry - stop).abs() * rr_value
            };
            let qty_input = contract.base_to_qty(base_qty);
            let min_ok = validate_contract_qty(contract.spec.as_ref(), base_qty).is_ok();
            Some((
                risk_cash,
                base_qty,
                qty_input,
                target,
                base_qty * entry,
                min_ok,
            ))
        }
        _ => None,
    };
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "RISK & CAPITAL CALCULATOR", 10.0, true, th.p.text_faint);
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                label(ui, "Direction", 12.0, false, th.p.text_muted);
                if btn_small(ui, "Long", app.paper_side == Side::Buy, true, th).clicked() {
                    app.paper_side = Side::Buy;
                }
                if btn_small(ui, "Short", app.paper_side == Side::Sell, true, th).clicked() {
                    app.paper_side = Side::Sell;
                }
            });
            ui.horizontal(|ui| {
                label(ui, "Risk %", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_risk_percent, "1", 90.0, th);
                });
            });
            ui.horizontal(|ui| {
                label(ui, "Entry price", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_calc_entry, "Live price", 110.0, th);
                });
            });
            ui.horizontal(|ui| {
                label(ui, "Stop loss", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_calc_stop, "Required", 110.0, th);
                });
            });
            ui.horizontal(|ui| {
                label(ui, "Reward / risk", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_calc_rr, "2", 90.0, th);
                });
            });
            ui.add_space(3.0);
            if let Some((risk_cash, base_qty, qty_input, target, notional, min_ok)) = calc {
                kv_colored(ui, "Maximum planned loss", &format!("{} USD", fmt_price(risk_cash, 2)), th.p.down, th);
                kv(ui, "Position quantity (base)", &fmt_qty(base_qty), th);
                if contract.spec.is_some() && contract.contract_size != 1.0 {
                    kv(ui, "Contracts", &fmt_qty(qty_input), th);
                }
                kv(ui, "Estimated notional", &format!("{} USD", fmt_price(notional, 2)), th);
                kv(ui, "Take-profit price", &fmt_price_auto(target), th);
                let apply_width = ui.available_width();
                if btn_w(ui, "Apply size, entry & SL/TP to order", apply_width, false, true, th).clicked() {
                    if min_ok {
                        let entry = calc_entry.unwrap_or_default();
                        let stop = calc_stop.unwrap_or_default();
                        app.paper_qty = fmt_qty(qty_input);
                        app.paper_sl = fmt_price_auto(stop);
                        app.paper_tp = fmt_price_auto(target);
                        app.paper_price = fmt_price_auto(entry);
                        if app.paper_type == OrderType::Market {
                            app.paper_market_custom = true;
                        }
                        app.paper_msg = None;
                    } else {
                        app.paper_msg = Some((
                            "Calculated size is below the symbol's minimum order quantity".into(),
                            false,
                        ));
                    }
                }
            } else {
                label(ui, "Enter a valid stop, risk % (0–100) and reward/risk to calculate size.", 10.5, false, th.p.text_faint);
            }
            match &contract.spec {
                Some(s) => label(
                    ui,
                    &format!(
                        "Contract size {} · Tick value {} · Min qty {}",
                        fmt_qty(s.contract_size),
                        fmt_qty(s.tick_value),
                        fmt_qty(s.min_qty)
                    ),
                    9.5,
                    false,
                    th.p.text_faint,
                ),
                None => label(
                    ui,
                    "Contract specs unavailable for this market. Quantity is in base units (1:1); no broker/contract was assumed.",
                    9.5,
                    false,
                    th.p.warning,
                ),
            }
            if let Some((_, _, _, _, _, min_ok)) = calc {
                if !min_ok {
                    label(ui, "Calculated size is below the minimum order quantity.", 10.5, false, th.p.down);
                }
            }
        });
    ui.add_space(10.0);

    // ---------------- order form
    let cur_ticker = symbol_info(&app.symbol).ticker().to_string();
    let cur_price = app.current_price();
    ui.horizontal(|ui| {
        label(ui, "PAPER ORDER", 10.0, true, th.p.text_faint);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let px = cur_price
                .map(|p| fmt_price_auto(p))
                .unwrap_or_else(|| "—".into());
            label(
                ui,
                &format!("{cur_ticker}  {px}"),
                11.0,
                true,
                th.p.text_muted,
            );
        });
    });
    ui.add_space(4.0);
    let buy = app.paper_side == Side::Buy;
    let half = (w - 6.0) * 0.5;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if buy {
            btn_primary(
                ui,
                "Buy / Long",
                th.p.buy,
                Color32::from_rgb(10, 20, 18),
                half,
                30.0,
                true,
            );
        } else {
            let r = btn_w(ui, "Buy / Long", half, false, true, th);
            if r.clicked() {
                app.paper_side = Side::Buy;
                app.paper_msg = None;
            }
        }
        if !buy {
            btn_primary(
                ui,
                "Sell / Short",
                th.p.sell,
                Color32::WHITE,
                half,
                30.0,
                true,
            );
        } else {
            let r = btn_w(ui, "Sell / Short", half, false, true, th);
            if r.clicked() {
                app.paper_side = Side::Sell;
                app.paper_msg = None;
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        label(ui, "Order type", 12.0, false, th.p.text_muted);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            egui::ComboBox::from_id_salt("paper_otype")
                .width(130.0)
                .selected_text(otype_name(app.paper_type))
                .show_ui(ui, |ui| {
                    for ot in [OrderType::Market, OrderType::Limit, OrderType::Stop] {
                        ui.selectable_value(&mut app.paper_type, ot, otype_name(ot));
                    }
                });
        });
    });
    if app.paper_type != OrderType::Market && app.paper_price.is_empty() {
        if let Some(p) = cur_price {
            let dec = symbol_info(&app.symbol).price_decimals();
            app.paper_price = format!("{:.*}", dec, p);
        }
    }
    let base = symbol_info(&app.symbol).base.clone();
    let contract = PaperContract::new(&app.symbol);
    if app.paper_type == OrderType::Market {
        ui.horizontal(|ui| {
            ui.checkbox(&mut app.paper_market_custom, "Use manual execution price");
        });
        if app.paper_market_custom {
            ui.horizontal(|ui| {
                label(ui, "Execution price", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_price, "Manual price", 140.0, th);
                });
            });
        } else {
            label(
                ui,
                "Market orders use the current live price.",
                10.0,
                false,
                th.p.text_faint,
            );
        }
    } else {
        let t = if app.paper_type == OrderType::Limit {
            "Limit price"
        } else {
            "Stop price"
        };
        ui.horizontal(|ui| {
            label(ui, &format!("{t} (USD)"), 12.0, false, th.p.text_muted);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                text_field(ui, &mut app.paper_price, "0.00", 140.0, th);
            });
        });
    }
    match &contract.spec {
        Some(s) => label(
            ui,
            &format!(
                "Contract size {} · Min qty {} base units",
                fmt_qty(s.contract_size),
                fmt_qty(s.min_qty)
            ),
            9.5,
            false,
            th.p.text_faint,
        ),
        None => label(
            ui,
            "Contract specs unavailable: quantity is in base units (1:1); no broker/contract was assumed.",
            9.5,
            false,
            th.p.warning,
        ),
    }
    ui.horizontal(|ui| {
        label(
            ui,
            &format!("{} ({base})", contract.qty_label()),
            12.0,
            false,
            th.p.text_muted,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            text_field(ui, &mut app.paper_qty, "0.00", 140.0, th);
        });
    });
    // quick sizing: 25% / 50% / 75% / Max of buying power
    let ref_price = if app.paper_type == OrderType::Market {
        if app.paper_market_custom {
            crate::state::parse_num(&app.paper_price).filter(|p| *p > 0.0)
        } else {
            cur_price
        }
    } else {
        crate::state::parse_num(&app.paper_price)
            .filter(|p| *p > 0.0)
            .or(cur_price)
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        label(ui, "Size", 11.0, false, th.p.text_faint);
        for (txt, frac) in [("25%", 0.25f64), ("50%", 0.50), ("75%", 0.75), ("Max", 1.0)] {
            if btn_small(ui, txt, false, true, th)
                .on_hover_text("Set quantity from available buying power")
                .clicked()
            {
                if let Some(px) = ref_price {
                    let avail_now = app.paper_available();
                    let base_qty = avail_now * frac / px;
                    let q = fmt_qty(contract.base_to_qty(base_qty));
                    if !q.is_empty() {
                        app.paper_qty = q;
                        app.paper_msg = None;
                    }
                }
            }
        }
    });
    ui.horizontal(|ui| {
        label(ui, "Stop loss", 12.0, false, th.p.text_muted);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            text_field(ui, &mut app.paper_sl, "optional", 110.0, th);
        });
    });
    ui.horizontal(|ui| {
        label(ui, "Take profit", 12.0, false, th.p.text_muted);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            text_field(ui, &mut app.paper_tp, "optional", 110.0, th);
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        label(
            ui,
            "PARTIAL TAKE-PROFIT LADDER",
            10.0,
            true,
            th.p.text_faint,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label(
                ui,
                &format!("{}/4", app.paper_tp_levels.len()),
                10.0,
                false,
                th.p.text_muted,
            );
        });
    });
    let mut remove_tp_level = None;
    for (index, (target_price, target_qty)) in app.paper_tp_levels.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            label(
                ui,
                &format!("TP{}", index + 1),
                11.0,
                false,
                th.p.text_muted,
            );
            text_field(ui, target_price, "Target price", 92.0, th);
            text_field(ui, target_qty, "Exit qty", 72.0, th);
            if btn_small(ui, "×", false, true, th).clicked() {
                remove_tp_level = Some(index);
            }
        });
    }
    if let Some(index) = remove_tp_level {
        app.paper_tp_levels.remove(index);
    }
    if app.paper_tp_levels.len() < 4 && btn_small(ui, "+ Add TP level", false, true, th).clicked() {
        app.paper_tp_levels.push((String::new(), String::new()));
    }
    if !app.paper_tp_levels.is_empty() {
        let allocated: f64 = app
            .paper_tp_levels
            .iter()
            .filter_map(|(_, qty)| crate::state::parse_num(qty))
            .filter(|qty| *qty > 0.0)
            .sum();
        let order_qty = crate::state::parse_num(&app.paper_qty).unwrap_or(0.0);
        let remaining = (order_qty - allocated).max(0.0);
        label(
            ui,
            &format!(
                "Allocated: {} · Unallocated: {}",
                fmt_qty(allocated),
                fmt_qty(remaining)
            ),
            10.0,
            false,
            if allocated > order_qty {
                th.p.down
            } else {
                th.p.text_faint
            },
        );
        label(
            ui,
            "Targets are validated and attached before the order is submitted.",
            9.5,
            false,
            th.p.text_faint,
        );
    }
    // estimated order value vs buying power
    {
        let qty_v = crate::state::parse_num(&app.paper_qty).filter(|q| *q > 0.0);
        let qty_base = qty_v
            .map(|q| contract.qty_to_base(q))
            .filter(|q| q.is_finite() && *q > 0.0);
        let est = match (qty_base, ref_price) {
            (Some(q), Some(p)) => q * p,
            _ => 0.0,
        };
        let over = est > available + 1e-6;
        ui.add_space(2.0);
        kv_colored(
            ui,
            "Est. value",
            &format!("{} USD", fmt_price(est.max(0.0), 2)),
            if over { th.p.down } else { th.p.text },
            th,
        );
        if over {
            label(ui, "Exceeds buying power", 10.5, false, th.p.down);
        }
    }
    ui.add_space(5.0);
    let (btn_col, btn_txt, btn_fg) = if app.paper_side == Side::Buy {
        (
            th.p.buy,
            format!("Place paper BUY {}", base),
            Color32::from_rgb(10, 20, 18),
        )
    } else {
        (
            th.p.sell,
            format!("Place paper SELL {}", base),
            Color32::WHITE,
        )
    };
    if btn_primary(ui, &btn_txt, btn_col, btn_fg, w, 32.0, true).clicked() {
        app.place_paper_order();
    }
    if let Some((msg, ok)) = &app.paper_msg {
        ui.add_space(4.0);
        label(ui, msg, 11.0, false, if *ok { th.p.up } else { th.p.down });
    }
    ui.add_space(10.0);

    // ---------------- positions
    ui.horizontal(|ui| {
        label(
            ui,
            &format!("OPEN POSITIONS ({})", app.paper.positions.len()),
            10.0,
            true,
            th.p.text_faint,
        );
        if !app.paper.positions.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_small(ui, "Close all", false, true, th).clicked() {
                    app.close_all_paper();
                }
            });
        }
    });
    ui.add_space(4.0);
    let mut close_id: Option<u64> = None;
    if app.paper.positions.is_empty() {
        label(ui, "No open paper positions.", 11.5, false, th.p.text_muted);
    }
    for pos in app.paper.positions.clone() {
        let price = app.symbol_price(&pos.symbol).unwrap_or(pos.entry);
        let pnl = app.paper.position_pnl(&pos, price);
        let margin = (pos.entry * pos.qty).abs().max(1e-9);
        let pnl_pct = pnl / margin * 100.0;
        let long = pos.side == Side::Buy;
        let side_col = if long { th.p.buy } else { th.p.sell };
        Frame::new()
            .fill(th.p.panel_alt)
            .stroke(Stroke::new(1.0, th.p.border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (tag_rect, _) = ui.allocate_exact_size(vec2(42.0, 18.0), Sense::hover());
                    ui.painter().rect_filled(
                        tag_rect,
                        CornerRadius::same(4),
                        with_alpha(side_col, 0.18),
                    );
                    ui.painter().text(
                        tag_rect.center(),
                        Align2::CENTER_CENTER,
                        if long { "LONG" } else { "SHORT" },
                        font(10.0, true),
                        side_col,
                    );
                    label(
                        ui,
                        &format!(
                            "{}  {}",
                            symbol_info(&pos.symbol).pair_label(),
                            rchart_core::fmt_qty(pos.qty)
                        ),
                        12.0,
                        true,
                        th.p.text,
                    );
                });
                ui.add_space(1.0);
                ui.horizontal(|ui| {
                    label(
                        ui,
                        &format!(
                            "Entry {} · Last {}",
                            fmt_price_auto(pos.entry),
                            fmt_price_auto(price)
                        ),
                        10.5,
                        false,
                        th.p.text_muted,
                    );
                });
                ui.horizontal(|ui| {
                    label(
                        ui,
                        &format!(
                            "{}{:.2} ({}{:.2}%)",
                            if pnl >= 0.0 { "+" } else { "" },
                            pnl,
                            if pnl_pct >= 0.0 { "+" } else { "" },
                            pnl_pct
                        ),
                        12.0,
                        true,
                        pnl_col(pnl),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_small(ui, "Close", false, true, th).clicked() {
                            close_id = Some(pos.id);
                        }
                    });
                });
                // Position protection controls.
                ui.horizontal(|ui| {
                    if btn_small(ui, "Break-even", false, true, th).clicked() {
                        if app.paper.move_stop_to_breakeven(pos.id, price, crate::state::now_ms()) {
                            app.mark_dirty();
                            app.toast("Stop moved to break-even");
                        } else {
                            app.paper_msg = Some(("Break-even requires a profitable position and a less protective stop".into(), false));
                        }
                    }
                    let mut distance = ui.ctx().data(|d| {
                        d.get_temp::<String>(Id::new(("trailing_distance", pos.id))).unwrap_or_default()
                    });
                    text_field(ui, &mut distance, "Trail distance", 88.0, th);
                    ui.ctx().data_mut(|d| d.insert_temp(Id::new(("trailing_distance", pos.id)), distance.clone()));
                    if btn_small(ui, "Trail", false, true, th).clicked() {
                        if let Some(distance) = crate::state::parse_num(&distance) {
                            if app.paper.update_trailing_stop(pos.id, price, distance, crate::state::now_ms()) {
                                app.mark_dirty();
                                app.toast("Trailing stop updated");
                            } else {
                                app.paper_msg = Some(("Invalid trailing distance or stop would not improve".into(), false));
                            }
                        }
                    }
                });

                // Multi-target partial exits (up to four levels).
                ui.horizontal(|ui| {
                    label(ui, &format!("TP ladder ({})", pos.take_profits.len()), 10.0, true, th.p.text_muted);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_small(ui, "Edit targets", false, true, th).clicked() {
                            let values: Vec<(String, String)> = pos.take_profits.iter()
                                .map(|t| (fmt_price_auto(t.price), fmt_qty(t.qty))).collect();
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(Id::new(("tp_ladder_open", pos.id)), true);
                                d.insert_temp(Id::new(("tp_ladder_values", pos.id)), values);
                            });
                        }
                    });
                });
                if ui.ctx().data(|d| d.get_temp::<bool>(Id::new(("tp_ladder_open", pos.id))).unwrap_or(false)) {
                    let mut values = ui.ctx().data(|d| d.get_temp::<Vec<(String, String)>>(Id::new(("tp_ladder_values", pos.id))).unwrap_or_default());
                    let mut remove_index = None;
                    for (index, (price, qty)) in values.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            label(ui, &format!("TP {}", index + 1), 10.0, false, th.p.text_muted);
                            text_field(ui, price, "Price", 82.0, th);
                            text_field(ui, qty, "Qty", 58.0, th);
                            if btn_small(ui, "×", false, true, th).clicked() {
                                remove_index = Some(index);
                            }
                        });
                    }
                    if let Some(index) = remove_index {
                        values.remove(index);
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(Id::new(("tp_ladder_values", pos.id)), values.clone()));
                    ui.horizontal(|ui| {
                        if values.len() < 4 && btn_small(ui, "+ Add level", false, true, th).clicked() {
                            values.push((String::new(), String::new()));
                            ui.ctx().data_mut(|d| d.insert_temp(Id::new(("tp_ladder_values", pos.id)), values.clone()));
                        }
                        if btn_small(ui, "Apply ladder", false, true, th).clicked() {
                            let mut targets = Vec::new();
                            let mut valid = true;
                            for (price, qty) in &values {
                                match crate::state::parse_num(price).zip(crate::state::parse_num(qty)) {
                                    Some(pair) => targets.push(pair),
                                    None => { valid = false; break; }
                                }
                            }
                            if valid && targets.len() == values.len() {
                                if app.paper.set_take_profit_ladder(pos.id, targets) {
                                    app.mark_dirty();
                                    app.toast("Take-profit ladder saved");
                                    ui.ctx().data_mut(|d| d.insert_temp(Id::new(("tp_ladder_open", pos.id)), false));
                                } else {
                                    app.paper_msg = Some(("Invalid TP ladder: check direction, order and total quantity".into(), false));
                                }
                            } else {
                                app.paper_msg = Some(("Enter both price and quantity for every target".into(), false));
                            }
                        }
                        if btn_small(ui, "Cancel", false, true, th).clicked() {
                            ui.ctx().data_mut(|d| d.insert_temp(Id::new(("tp_ladder_open", pos.id)), false));
                        }
                    });
                }
                if app.paper_editing == Some(pos.id) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        text_field(ui, &mut app.paper_edit_sl, "SL", 70.0, th);
                        text_field(ui, &mut app.paper_edit_tp, "TP", 70.0, th);
                        if btn_small(ui, "Apply", false, true, th).clicked() {
                            let sl = crate::state::optional_num(&app.paper_edit_sl);
                            let tp = crate::state::optional_num(&app.paper_edit_tp);
                            app.amend_paper_position(pos.id, sl, tp);
                            app.paper_editing = None;
                        }
                        if btn_small(ui, "Cancel", false, true, th).clicked() {
                            app.paper_editing = None;
                        }
                    });
                    ui.horizontal(|ui| {
                        let mut size_text = ui.ctx().data(|d| d.get_temp::<String>(Id::new(("position_size", pos.id))).unwrap_or_else(|| fmt_qty(pos.qty)));
                        text_field(ui, &mut size_text, "New size", 78.0, th);
                        ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_size", pos.id)), size_text.clone()));
                        if btn_small(ui, "Apply size", false, true, th).clicked() {
                            if let (Some(qty), Some(price)) = (crate::state::parse_num(&size_text), app.symbol_price(&pos.symbol)) {
                                if app.paper.resize_position(pos.id, qty, price, crate::state::now_ms()) {
                                    app.mark_dirty();
                                    app.toast("Position size updated");
                                    ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_size", pos.id)), fmt_qty(qty)));
                                } else {
                                    app.paper_msg = Some(("Invalid position size".into(), false));
                                }
                            } else {
                                app.paper_msg = Some(("Enter a valid size and wait for a quote".into(), false));
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        text_field(ui, &mut app.paper_partial_qty, "Partial qty", 70.0, th);
                        if btn_small(ui, "Partial close", false, true, th).clicked() {
                            if let Some(q) = crate::state::parse_num(&app.paper_partial_qty) {
                                if let Some(price) = app.current_price() {
                                    let ts = crate::state::now_ms();
                                    if app.paper.close_position_partial(pos.id, q, price, ts) {
                                        app.mark_dirty();
                                        app.toast("Partial close");
                                        app.paper_partial_qty.clear();
                                    } else {
                                        app.paper_msg =
                                            Some(("Invalid partial quantity".into(), false));
                                    }
                                }
                            }
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        if pos.stop_loss.is_some() || pos.take_profit.is_some() {
                            label(
                                ui,
                                &format!(
                                    "SL {}   TP {}",
                                    pos.stop_loss
                                        .map(fmt_price_auto)
                                        .unwrap_or_else(|| "—".into()),
                                    pos.take_profit
                                        .map(fmt_price_auto)
                                        .unwrap_or_else(|| "—".into())
                                ),
                                10.0,
                                false,
                                th.p.text_muted,
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if btn_small(ui, "Edit", false, true, th).clicked() {
                                app.paper_editing = Some(pos.id);
                                app.paper_edit_sl =
                                    pos.stop_loss.map(fmt_price_auto).unwrap_or_default();
                                app.paper_edit_tp =
                                    pos.take_profit.map(fmt_price_auto).unwrap_or_default();
                            }
                        });
                    });
                }
            });
        ui.add_space(5.0);
    }
    if let Some(id) = close_id {
        app.close_paper_position(id);
    }
    ui.add_space(6.0);

    // ---------------- pending orders
    ui.horizontal(|ui| {
        label(
            ui,
            &format!("PENDING ORDERS ({})", app.paper.orders.len()),
            10.0,
            true,
            th.p.text_faint,
        );
        if !app.paper.orders.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_small(ui, "Cancel all", false, true, th).clicked() {
                    app.cancel_all_paper_orders();
                }
            });
        }
    });
    ui.add_space(4.0);
    let mut cancel_id: Option<u64> = None;
    if app.paper.orders.is_empty() {
        label(ui, "No pending orders.", 11.5, false, th.p.text_muted);
    }
    for o in app.paper.orders.clone() {
        let col = if o.side == Side::Buy {
            th.p.buy
        } else {
            th.p.sell
        };
        Frame::new()
            .fill(th.p.panel_alt)
            .stroke(Stroke::new(1.0, th.p.border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    label(
                        ui,
                        &format!(
                            "{} {}  {} {} @ {}",
                            otype_name(o.order_type),
                            symbol_info(&o.symbol).pair_label(),
                            side_name(o.side),
                            rchart_core::fmt_qty(o.qty),
                            fmt_price_auto(o.price)
                        ),
                        11.5,
                        true,
                        col,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_small(ui, "Cancel", false, true, th).clicked() {
                            cancel_id = Some(o.id);
                        }
                    });
                });
            });
        ui.add_space(4.0);
    }
    if let Some(id) = cancel_id {
        if app.paper.cancel_order(id) {
            app.paper_msg = None;
            app.mark_dirty();
            app.toast("Pending order cancelled");
        }
    }
    ui.add_space(6.0);

    // ---------------- trade history (full, scrollable)
    let hist_total = app.paper.history.len();
    let session_start = app
        .paper
        .history
        .iter()
        .rposition(|f| f.kind == "reset")
        .unwrap_or(0);
    let closed: Vec<f64> = app
        .paper
        .history
        .iter()
        .skip(session_start)
        .filter(|f| matches!(f.kind.as_str(), "close" | "sl" | "tp" | "tp_partial"))
        .map(|f| f.pnl)
        .collect();
    let wins = closed.iter().filter(|p| **p > 0.0).count();
    let win_rate = if closed.is_empty() {
        0.0
    } else {
        wins as f64 / closed.len() as f64 * 100.0
    };
    let net_closed: f64 = closed.iter().sum();
    ui.horizontal(|ui| {
        label(
            ui,
            &format!("HISTORY ({hist_total})"),
            10.0,
            true,
            th.p.text_faint,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !closed.is_empty() {
                label(
                    ui,
                    &format!("Win rate {win_rate:.0}% · {} closed", closed.len()),
                    10.0,
                    false,
                    th.p.text_faint,
                );
            }
        });
    });
    ui.add_space(4.0);
    if hist_total == 0 {
        label(
            ui,
            "No trades yet. Filled orders and closed positions will appear here.",
            11.5,
            false,
            th.p.text_muted,
        );
    } else {
        // summary strip
        Frame::new()
            .fill(th.p.panel_alt)
            .stroke(Stroke::new(1.0, th.p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    label(
                        ui,
                        &format!("Fills {hist_total}"),
                        10.5,
                        false,
                        th.p.text_muted,
                    );
                    label(
                        ui,
                        &format!("Trades {}", closed.len()),
                        10.5,
                        false,
                        th.p.text_muted,
                    );
                    label(ui, &format!("Wins {wins}"), 10.5, false, th.p.up);
                    let net_txt = format!("Net {}", signed_money(net_closed));
                    label(ui, &net_txt, 10.5, true, pnl_col(net_closed));
                });
            });
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("paper_history_scroll")
            .max_height(260.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for f in app.paper.history.iter().rev() {
                    let (kind_txt, kind_col) = match (f.kind.as_str(), f.side) {
                        ("balance", _) => ("BALANCE CHANGE", th.p.accent),
                        ("reset", _) => ("ACCOUNT RESET", th.p.warning),
                        ("open", Side::Buy) => ("BUY OPEN", th.p.buy),
                        ("open", Side::Sell) => ("SELL OPEN", th.p.sell),
                        ("order", Side::Buy) => ("BUY FILL", th.p.buy),
                        ("order", Side::Sell) => ("SELL FILL", th.p.sell),
                        ("close", _) => ("CLOSE", th.p.accent),
                        ("sl", _) => ("STOP LOSS", th.p.down),
                        ("tp", _) => ("TAKE PROFIT", th.p.up),
                        (_, Side::Buy) => ("BUY", th.p.buy),
                        (_, Side::Sell) => ("SELL", th.p.sell),
                    };
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(4), th.p.hover);
                    }
                    let sym = if matches!(f.kind.as_str(), "balance" | "reset") {
                        "ACCOUNT".to_string()
                    } else {
                        symbol_info(&f.symbol).ticker().to_string()
                    };
                    let top = if matches!(f.kind.as_str(), "balance" | "reset") {
                        format!("{kind_txt}  {sym}")
                    } else {
                        format!("{kind_txt}  {sym}  {}", rchart_core::fmt_qty(f.qty))
                    };
                    ui.painter().text(
                        pos2(rect.left() + 4.0, rect.top() + 11.0),
                        Align2::LEFT_CENTER,
                        top,
                        font(11.0, true),
                        kind_col,
                    );
                    let when = fmt_utc_datetime(f.ts);
                    let bottom = if matches!(f.kind.as_str(), "balance" | "reset") {
                        format!(
                            "{} → {} USD  ·  {}",
                            fmt_price(f.price - f.pnl, 2),
                            fmt_price(f.price, 2),
                            when
                        )
                    } else {
                        format!("@ {}  ·  {}", fmt_price_auto(f.price), when)
                    };
                    ui.painter().text(
                        pos2(rect.left() + 4.0, rect.top() + 25.0),
                        Align2::LEFT_CENTER,
                        bottom,
                        font(10.0, false),
                        th.p.text_muted,
                    );
                    let (txt, col) = if f.kind == "open" || f.kind == "order" {
                        ("—".to_string(), th.p.text_faint)
                    } else if f.kind == "reset" {
                        ("RESET".to_string(), th.p.warning)
                    } else {
                        (
                            format!("{}{:.2}", if f.pnl >= 0.0 { "+" } else { "" }, f.pnl),
                            pnl_col(f.pnl),
                        )
                    };
                    ui.painter().text(
                        pos2(rect.right() - 4.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        txt,
                        font(11.0, true),
                        col,
                    );
                    ui.painter().line_segment(
                        [
                            pos2(rect.left() + 4.0, rect.bottom() - 0.5),
                            pos2(rect.right() - 4.0, rect.bottom() - 0.5),
                        ],
                        Stroke::new(1.0, with_alpha(th.p.border, 0.7)),
                    );
                }
            });
    }
    ui.add_space(8.0);
}

fn side_col_label(s: Side, th: &Theme) -> (String, Color32) {
    match s {
        Side::Buy => ("BUY".to_string(), th.p.buy),
        Side::Sell => ("SELL".to_string(), th.p.text_muted),
    }
}

// ---------------------------------------------------------------------------- floating drawing toolbar

pub fn drawing_toolbar(
    ctx: &Context,
    app: &mut App,
    geom: &Geom,
    data: &[Candle],
    area: egui::Rect,
) {
    if app.hide_drawings {
        return;
    }
    let Some(id) = app.selected else { return };
    let Some(d) = app.drawings.get(id) else {
        return;
    };
    let tf = app.timeframe;
    let pts = screen_pts(geom, data, tf, d);
    if pts.is_empty() {
        return;
    }
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for p in &pts {
        if !p.x.is_finite() || !p.y.is_finite() {
            continue;
        }
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    if !min_x.is_finite() {
        return;
    }
    let est_w = (if matches!(
        d.kind,
        DrawingKind::TrendLine | DrawingKind::Ray | DrawingKind::ExtendedLine
    ) {
        360.0f32
    } else {
        330.0f32
    })
    .min((area.width() - 16.0).max(200.0));
    let mut x = (min_x + max_x) * 0.5 - est_w * 0.5;
    x = x.clamp(
        area.left() + 8.0,
        (area.right() - est_w - 8.0).max(area.left() + 8.0),
    );
    let mut y = min_y - 46.0;
    if y < area.top() + 6.0 {
        y = max_y + 10.0;
    }
    y = y.clamp(
        area.top() + 6.0,
        (area.bottom() - 92.0).max(area.top() + 6.0),
    );

    let th = app.th.clone();
    let palette = [
        "#4c8dff", "#ff9f43", "#f6465d", "#1fc7a0", "#b388ff", "#f7d154", "#22d3ee", "#e2e8f0",
    ];
    let d_color = d.color.clone();
    let d_locked = d.locked;
    let d_kind = d.kind;
    let d_alert_enabled = d.alert_enabled;
    let d_points = d.points.clone();
    let mut color_change: Option<&'static str> = None;
    let mut lock_toggle = false;
    let mut alert_toggle = false;
    let mut open_position_calculator = false;
    let mut edit = false;
    let mut delete = false;
    let mut dup = false;

    egui::Area::new(Id::new("rchart_draw_toolbar"))
        .order(Order::Foreground)
        .fixed_pos(pos2(x, y))
        .show(ctx, |ui| {
            Frame::new()
                .fill(th.p.elevated)
                .stroke(Stroke::new(1.0, th.p.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 5))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 4],
                    blur: 14,
                    spread: 0,
                    color: Color32::from_black_alpha(90),
                })
                .show(ui, |ui| {
                    ui.set_max_width((area.width() - 16.0).max(200.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        let show_color = !matches!(
                            d_kind,
                            DrawingKind::LongPosition
                                | DrawingKind::ShortPosition
                                | DrawingKind::Measure
                        );
                        if show_color {
                            for hexc in palette {
                                let sel = d_color.eq_ignore_ascii_case(hexc);
                                if swatch(ui, parse_color(hexc), sel, &th, 20.0)
                                    .on_hover_text("Line colour")
                                    .clicked()
                                {
                                    color_change = Some(hexc);
                                }
                            }
                            vsep(ui, &th, 26.0);
                        }
                        if matches!(
                            d_kind,
                            DrawingKind::TrendLine
                                | DrawingKind::Ray
                                | DrawingKind::ExtendedLine
                                | DrawingKind::HorizontalLine
                                | DrawingKind::HorizontalRay
                                | DrawingKind::ParallelChannel
                        ) {
                            if icon_btn(
                                ui,
                                Icon::Bell,
                                if d_alert_enabled {
                                    "Disable price-touch alert"
                                } else {
                                    "Enable price-touch alert"
                                },
                                d_alert_enabled,
                                true,
                                &th,
                                26.0,
                            )
                            .clicked()
                            {
                                alert_toggle = true;
                            }
                        }
                        if matches!(
                            d_kind,
                            DrawingKind::LongPosition | DrawingKind::ShortPosition
                        ) {
                            if icon_btn(
                                ui,
                                Icon::Calculator,
                                "Calculate position size from this entry and stop",
                                false,
                                true,
                                &th,
                                26.0,
                            )
                            .clicked()
                            {
                                open_position_calculator = true;
                            }
                        }
                        if icon_btn(
                            ui,
                            if d_locked { Icon::Lock } else { Icon::Unlock },
                            if d_locked {
                                "Unlock drawing"
                            } else {
                                "Lock drawing"
                            },
                            d_locked,
                            true,
                            &th,
                            26.0,
                        )
                        .clicked()
                        {
                            lock_toggle = true;
                        }
                        if d_kind == DrawingKind::TextNote
                            && btn_small(ui, "Edit text", false, true, &th).clicked()
                        {
                            edit = true;
                        }
                        if icon_btn(ui, Icon::Save, "Duplicate drawing", false, true, &th, 26.0)
                            .clicked()
                        {
                            dup = true;
                        }
                        if icon_btn(
                            ui,
                            Icon::Trash,
                            "Delete drawing (Del)",
                            false,
                            true,
                            &th,
                            26.0,
                        )
                        .clicked()
                        {
                            delete = true;
                        }
                    });
                });
        });

    if let Some(hexc) = color_change {
        app.push_undo();
        if let Some(d) = app.drawings.get_mut(id) {
            d.color = hexc.to_string();
            let filled = matches!(
                d.kind,
                DrawingKind::ParallelChannel
                    | DrawingKind::Rectangle
                    | DrawingKind::Ellipse
                    | DrawingKind::Triangle
                    | DrawingKind::FibRetracement
            );
            d.fill_color = if filled {
                Some(format!("{}33", hexc.trim_start_matches('#')))
            } else {
                None
            };
        }
        app.mark_dirty();
    }
    if alert_toggle {
        app.push_undo();
        let enabled = if let Some(d) = app.drawings.get_mut(id) {
            d.alert_enabled = !d.alert_enabled;
            d.alert_enabled
        } else {
            false
        };
        app.drawing_alert_states.remove(&id);
        app.mark_dirty();
        app.toast(if enabled {
            "Price-touch alert enabled"
        } else {
            "Price-touch alert disabled"
        });
    }
    if open_position_calculator {
        if d_points.len() >= 2 {
            app.paper_side = if d_kind == DrawingKind::LongPosition {
                rchart_core::Side::Buy
            } else {
                rchart_core::Side::Sell
            };
            app.paper_calc_entry = rchart_core::fmt_price_auto(d_points[0].price);
            app.paper_calc_stop = rchart_core::fmt_price_auto(d_points[1].price);
            app.paper_risk_percent = format!("{}", app.tool_settings.position.risk_percent);
            app.paper_calc_rr = format!("{}", app.tool_settings.position.reward_risk);
            app.paper_calc_contract_size = crate::state::PaperContract::new(&app.symbol)
                .spec
                .map(|spec| format!("{}", spec.contract_size))
                .unwrap_or_default();
            app.dialog = Dialog::RiskCalculator;
        }
    }
    if lock_toggle {
        if let Some(d) = app.drawings.get_mut(id) {
            d.locked = !d.locked;
            let msg = if d.locked {
                "Drawing locked"
            } else {
                "Drawing unlocked"
            };
            app.mark_dirty();
            app.toast(msg);
        }
    }
    if edit {
        if let Some(d) = app.drawings.get(id) {
            app.text_dialog_value = d.text.clone();
            app.text_edit_id = Some(id);
            app.dialog = Dialog::TextNote;
        }
    }
    if dup {
        if let Some(orig) = app.drawings.get(id).cloned() {
            app.push_undo();
            let mut copy = orig;
            copy.id = 0;
            for p in &mut copy.points {
                p.ts += tf.as_secs() as f64 * 1000.0 * 3.0;
            }
            let new_id = app.drawings.add(copy);
            app.selected = Some(new_id);
            app.mark_dirty();
            app.toast("Drawing duplicated");
        }
    }
    if delete {
        app.delete_selected();
    }
}

fn broker_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    let w = ui.available_width();
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            label(
                ui,
                "BROKER CONNECTION (READ-ONLY)",
                10.0,
                true,
                th.p.text_faint,
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                label(ui, "Mode", 11.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_small(
                        ui,
                        if app.broker_practice {
                            "Practice"
                        } else {
                            "Live"
                        },
                        true,
                        true,
                        th,
                    )
                    .clicked()
                    {
                        app.broker_practice = !app.broker_practice;
                    }
                });
            });
            ui.add_space(4.0);
            label(ui, "ACCOUNT ID", 10.0, true, th.p.text_faint);
            let field_width = ui.available_width();
            text_field(
                ui,
                &mut app.broker_account_id,
                "Enter broker account ID",
                field_width,
                th,
            );
            ui.add_space(6.0);
            label(ui, "ACCESS TOKEN", 10.0, true, th.p.text_faint);
            let field_width = ui.available_width();
            text_field(
                ui,
                &mut app.broker_token_input,
                "Paste access token",
                field_width,
                th,
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if btn_w(ui, "Connect", w / 2.0 - 4.0, false, true, th).clicked() {
                    app.broker_connect();
                }
                if btn_w(ui, "Disconnect", w / 2.0 - 4.0, false, true, th).clicked() {
                    app.broker_disconnect();
                }
            });
            ui.horizontal(|ui| {
                if btn_small(ui, "Delete token", false, true, th).clicked() {
                    app.broker_delete_token();
                }
            });
            ui.add_space(4.0);
            kv(ui, "Status", &app.broker_status, th);
            if app.broker_connected {
                label(
                    ui,
                    "REAL READ-ONLY (no order execution)",
                    10.0,
                    true,
                    th.p.warning,
                );
                kv(
                    ui,
                    "Balance",
                    &format!("{} ", fmt_price(app.broker_balance, 2)),
                    th,
                );
                kv(
                    ui,
                    "Equity",
                    &format!("{} ", fmt_price(app.broker_equity, 2)),
                    th,
                );
                for p in &app.broker_positions {
                    label(ui, p, 10.0, false, th.p.text);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(kind: &str, pnl: f64) -> Fill {
        Fill {
            id: 0,
            symbol: "BTCUSDT".into(),
            side: Side::Buy,
            qty: 1.0,
            price: 100.0,
            ts: 1,
            pnl,
            kind: kind.into(),
            note: None,
        }
    }

    #[test]
    fn history_stats_count_partial_closes_within_the_current_session() {
        let history = vec![
            fill("open", 0.0),
            fill("partial_close", 200.0),
            fill("close", -100.0),
        ];
        let closed = closed_session_pnls(&history);
        assert_eq!(closed, vec![-100.0, 200.0]);
        assert!((closed.iter().sum::<f64>() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn history_stats_stop_at_the_last_account_reset() {
        let history = vec![
            fill("close", 2_000.0), // previous session
            fill("reset", 0.0),
            fill("sl", -50.0),
        ];
        let closed = closed_session_pnls(&history);
        assert_eq!(closed, vec![-50.0], "pre-reset trades must not be counted");
    }

    #[test]
    fn local_fmt_qty_renders_zero_not_blank() {
        assert_eq!(fmt_qty(0.0), "0");
        assert_eq!(fmt_qty(2.0), "2");
        assert_eq!(fmt_qty(0.25), "0.25");
    }
}
