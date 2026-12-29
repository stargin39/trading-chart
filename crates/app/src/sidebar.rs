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
    Rect, RichText, Sense, Stroke, Ui,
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
        .default_width(390.0)
        .width_range(320.0..=480.0)
        .resizable(true)
        .frame(frame)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            crate::watchlist_panel::watchlist_compact(ui, app, &th);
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

// ---------------------------------------------------------------------------- details

fn fmt_or_dash(v: f64, dec: usize, valid: bool) -> String {
    if valid && v > 0.0 {
        fmt_price(v, dec)
    } else {
        "—".to_string()
    }
}

fn details_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    if app.in_backtest() {
        ui.label("Live quotes are hidden during a backtest.");
        return;
    }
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
        let Some(a) = app.alerts.iter().find(|a| a.id == id).cloned() else { continue; };
        let row_width = ui.available_width();
        let (row, response) = ui.allocate_exact_size(vec2(row_width, 29.0), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(row, CornerRadius::same(2), th.p.selected);
        }
        let status_color = if a.triggered { th.p.warning } else { th.p.up };
        ui.painter().circle_filled(pos2(row.left() + 8.0, row.center().y), 3.2, status_color);
        ui.painter().text(
            pos2(row.left() + 18.0, row.center().y),
            Align2::LEFT_CENTER,
            format!("{} · {}", symbol_info(&a.symbol).pair_label(), a.condition.label()),
            font(10.0, true),
            th.p.text,
        );
        ui.painter().text(
            pos2(row.right() - 6.0, row.center().y),
            Align2::RIGHT_CENTER,
            format!("{}{}", if a.triggered { "TRIGGERED · " } else { "" }, fmt_price_auto(a.price)),
            font(10.0, true),
            if a.triggered { th.p.warning } else { th.p.text },
        );
        ui.painter().line_segment([row.left_bottom(), row.right_bottom()], Stroke::new(1.0, th.p.border));
        let hint = if a.message.trim().is_empty() {
            format!("{} · {}", a.condition.label(), fmt_price_auto(a.price))
        } else {
            format!("{} · {}", a.condition.label(), a.message)
        };
        response.on_hover_text(hint).context_menu(|ui| {
            ui.set_min_width(150.0);
            label(ui, &format!("{} · {}", symbol_info(&a.symbol).pair_label(), fmt_price_auto(a.price)), 10.5, true, th.p.text);
            ui.separator();
            if a.triggered && ui.button("Re-arm alert").clicked() {
                rearm = Some(a.id);
                ui.close();
            }
            if ui.button("Delete alert").clicked() {
                delete = Some(a.id);
                ui.close();
            }
        });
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
        label(ui, "PAPER ACCOUNT HISTORY", 10.0, true, th.p.text_faint);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if btn_small(ui, "← Trade", false, true, th).clicked() {
                app.right_tab = RightTab::Paper;
                app.mark_dirty();
            }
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
    let history = app.paper.history.clone();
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
    let paper_history_search_id = Id::new("paper_history_search");
    let mut paper_history_search = ui.ctx().data(|d| d.get_temp::<String>(paper_history_search_id).unwrap_or_default());
    let paper_history_kind_id = Id::new("paper_history_kind");
    let mut paper_history_kind = ui.ctx().data(|d| d.get_temp::<String>(paper_history_kind_id).unwrap_or_else(|| "All".into()));
    ui.horizontal(|ui| {
        label(ui, "Search", 9.0, false, th.p.text_muted);
        let response = ui.add_sized([ui.available_width(), 25.0],
            egui::TextEdit::singleline(&mut paper_history_search).hint_text("Symbol, type or note…"));
        if response.changed() {
            ui.ctx().data_mut(|d| d.insert_temp(paper_history_search_id, paper_history_search.clone()));
        }
    });
    ui.horizontal(|ui| {
        label(ui, "Type", 9.0, false, th.p.text_muted);
        egui::ComboBox::from_id_salt(paper_history_kind_id)
            .selected_text(&paper_history_kind)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                for choice in ["All", "Trades", "Orders", "Account"] {
                    if ui.selectable_value(&mut paper_history_kind, choice.to_string(), choice).changed() {
                        ui.ctx().data_mut(|d| d.insert_temp(paper_history_kind_id, paper_history_kind.clone()));
                    }
                }
            });
    });
    let needle = paper_history_search.trim().to_ascii_lowercase();
    let matching_history: Vec<&Fill> = history.iter().rev().filter(|fill| {
        let cash_flow = matches!(fill.kind.as_str(), "balance" | "reset");
        let text_match = needle.is_empty()
            || fill.symbol.to_ascii_lowercase().contains(&needle)
            || fill.kind.to_ascii_lowercase().contains(&needle)
            || fill.note.as_deref().unwrap_or("").to_ascii_lowercase().contains(&needle)
            || fill.id.to_string().contains(&needle);
        let type_match = match paper_history_kind.as_str() {
            "Trades" => !cash_flow && !matches!(fill.kind.as_str(), "order"),
            "Orders" => fill.kind == "order",
            "Account" => cash_flow,
            _ => true,
        };
        text_match && type_match
    }).collect();
    if history.is_empty() {
        empty_note(ui, th, "No paper activity yet. Orders, fills and account changes will appear here.");
    } else if matching_history.is_empty() {
        empty_note(ui, th, "No paper activity matches these filters.");
    }
    for fill in matching_history {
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
            ("add", Side::Buy) => ("ADD VOLUME · BUY", th.p.buy),
            ("add", Side::Sell) => ("ADD VOLUME · SELL", th.p.sell),
            (_, Side::Buy) => ("BUY", th.p.buy),
            (_, Side::Sell) => ("SELL", th.p.sell),
        };
        let cash_flow = matches!(fill.kind.as_str(), "balance" | "reset");
        let row_width = ui.available_width();
        let (row, response) = ui.allocate_exact_size(vec2(row_width, 29.0), Sense::hover());
        if response.hovered() {
            ui.painter().rect_filled(row, CornerRadius::same(2), th.p.selected);
        }
        let symbol = if cash_flow { "ACCOUNT".to_string() } else { symbol_info(&fill.symbol).ticker().to_string() };
        ui.painter().text(
            pos2(row.left() + 5.0, row.center().y),
            Align2::LEFT_CENTER,
            format!("{kind}  {symbol}"),
            font(9.5, true),
            color,
        );
        let value = if cash_flow {
            format!("{} USD", fmt_price(fill.price, 2))
        } else {
            format!("{} @ {}", fmt_qty(fill.qty), fmt_price_auto(fill.price))
        };
        ui.painter().text(
            pos2(row.left() + row_width * 0.53, row.center().y),
            Align2::LEFT_CENTER,
            value,
            font(9.5, false),
            th.p.text_muted,
        );
        let pnl_color = if fill.pnl > 0.0 { th.p.up } else if fill.pnl < 0.0 { th.p.down } else { th.p.text_faint };
        ui.painter().text(
            pos2(row.right() - 5.0, row.center().y),
            Align2::RIGHT_CENTER,
            if cash_flow { fmt_utc_datetime(fill.ts) } else if fill.pnl == 0.0 { fmt_utc_datetime(fill.ts) } else { format!("{} · {}", signed_money(fill.pnl), fmt_utc_datetime(fill.ts)) },
            font(9.0, false),
            pnl_color,
        );
        ui.painter().line_segment([row.left_bottom(), row.right_bottom()], Stroke::new(1.0, th.p.border));
    }

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        label(ui, "BROKER HISTORY", 10.0, true, th.p.text_faint);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label(ui, &format!("{} records", app.broker_history.len()), 9.5, false, th.p.text_muted);
        });
    });
    if !app.broker_connected {
        label(ui, "Connect OANDA from the Account tab to load broker transactions.", 9.5, false, th.p.text_muted);
    } else if app.broker_history.is_empty() {
        label(ui, "No broker transactions loaded. Refresh the account from the Account tab.", 9.5, false, th.p.text_muted);
    } else {
        let filter_id = Id::new("broker_history_filter");
        let mut filter = ui.ctx().data(|d| d.get_temp::<String>(filter_id).unwrap_or_default());
        let kind_id = Id::new("broker_history_kind");
        let mut kind_filter = ui.ctx().data(|d| d.get_temp::<String>(kind_id).unwrap_or_else(|| "All".to_string()));
        let from_id = Id::new("broker_history_from_date");
        let to_id = Id::new("broker_history_to_date");
        let mut from_date = ui.ctx().data(|d| d.get_temp::<String>(from_id).unwrap_or_default());
        let mut to_date = ui.ctx().data(|d| d.get_temp::<String>(to_id).unwrap_or_default());
        ui.horizontal(|ui| {
            label(ui, "Search", 9.0, false, th.p.text_muted);
            let response = ui.add_sized([ui.available_width(), 25.0], egui::TextEdit::singleline(&mut filter).hint_text("Symbol, transaction type, ID…"));
            if response.changed() {
                ui.ctx().data_mut(|d| d.insert_temp(filter_id, filter.clone()));
            }
        });
        ui.horizontal(|ui| {
            label(ui, "Type", 9.0, false, th.p.text_muted);
            egui::ComboBox::from_id_salt(kind_id)
                .selected_text(&kind_filter)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for choice in ["All", "Orders", "Fills", "Financing", "Other"] {
                        if ui.selectable_value(&mut kind_filter, choice.to_string(), choice).changed() {
                            ui.ctx().data_mut(|d| d.insert_temp(kind_id, kind_filter.clone()));
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            label(ui, "From", 9.0, false, th.p.text_muted);
            let response = ui.add_sized([ui.available_width() * 0.5 - 4.0, 25.0],
                egui::TextEdit::singleline(&mut from_date).hint_text("YYYY-MM-DD"));
            if response.changed() { ui.ctx().data_mut(|d| d.insert_temp(from_id, from_date.clone())); }
            label(ui, "To", 9.0, false, th.p.text_muted);
            let response = ui.add_sized([ui.available_width(), 25.0],
                egui::TextEdit::singleline(&mut to_date).hint_text("YYYY-MM-DD"));
            if response.changed() { ui.ctx().data_mut(|d| d.insert_temp(to_id, to_date.clone())); }
        });
        let dates_valid = valid_iso_date_filter(&from_date) && valid_iso_date_filter(&to_date)
            && (from_date.is_empty() || to_date.is_empty() || from_date <= to_date);
        ui.horizontal(|ui| {
            if btn_small(ui, "Clear filters", false, true, th).clicked() {
                filter.clear(); kind_filter = "All".into(); from_date.clear(); to_date.clear();
                ui.ctx().data_mut(|d| {
                    d.insert_temp(filter_id, filter.clone());
                    d.insert_temp(kind_id, kind_filter.clone());
                    d.insert_temp(from_id, from_date.clone());
                    d.insert_temp(to_id, to_date.clone());
                });
            }
            if !dates_valid {
                label(ui, "Use valid YYYY-MM-DD dates; From must not exceed To.", 9.0, false, th.p.warning);
            }
        });
        let needle = filter.trim().to_ascii_lowercase();
        let matching: Vec<&rchart_broker::BrokerTransaction> = app.broker_history.iter()
            .filter(|item| item.matches_filter(&needle))
            .filter(|item| {
                if !dates_valid { return false; }
                let date = item.time.get(0..10).unwrap_or("");
                (from_date.is_empty() || date >= from_date.as_str())
                    && (to_date.is_empty() || date <= to_date.as_str())
            })
            .filter(|item| {
                let kind = item.kind.to_ascii_uppercase();
                match kind_filter.as_str() {
                    "Orders" => kind.contains("ORDER") && !kind.contains("FILL"),
                    "Fills" => kind.contains("FILL") || kind.contains("TRADE"),
                    "Financing" => kind.contains("FINANCING") || kind.contains("INTEREST"),
                    "Other" => !(kind.contains("ORDER") || kind.contains("FILL") || kind.contains("TRADE") || kind.contains("FINANCING") || kind.contains("INTEREST")),
                    _ => true,
                }
            })
            .collect();
        label(ui, &format!("{} matching transactions", matching.len()), 9.0, false, th.p.text_faint);
        for item in matching.iter().take(100) {
            let width = ui.available_width();
            let (rect, response) = ui.allocate_exact_size(vec2(width, 31.0), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(2), th.p.selected);
            }
            ui.painter().text(
                pos2(rect.left() + 5.0, rect.center().y),
                Align2::LEFT_CENTER,
                &item.summary(),
                font(9.0, false),
                th.p.text,
            );
            ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, th.p.border));
        }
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

pub fn paper_order_ticket(ui: &mut Ui, app: &mut App, th: &Theme) {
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
    ui.horizontal(|ui| {
        label(ui, "ROUTE", 10.0, true, th.p.text_faint);
        if btn_small(ui, "Paper", !app.broker_order_route, true, th).clicked() { app.broker_order_route = false; app.paper_msg = None; }
        let broker_ready = app.broker_connected && app.broker_practice;
        if btn_small(ui, "OANDA Practice", app.broker_order_route, true, th).clicked() && broker_ready { app.broker_order_route = true; app.paper_msg = None; }
        if app.broker_order_route && !broker_ready { app.broker_order_route = false; }
    });
    if app.broker_order_route {
        label(ui, "Demo execution only · OANDA Practice · Live trading is disabled.", 9.5, false, th.p.warning);
    }
    let cur_ticker = symbol_info(&app.symbol).ticker().to_string();
    let cur_price = app.current_price();
    ui.horizontal(|ui| {
        label(ui, if app.broker_order_route { "OANDA PRACTICE ORDER" } else { "PAPER ORDER" }, 10.0, true, th.p.text_faint);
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
                if app.in_backtest() { "Market orders fill at the latest replay bar." } else { "Market orders use the current live price." },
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
    // Paper buying-power presets must never size an OANDA order.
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
    if app.broker_order_route {
        label(ui, "OANDA Practice: enter quantity in broker units. Paper buying-power presets are disabled.", 9.5, false, th.p.warning);
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            label(ui, "Size", 11.0, false, th.p.text_faint);
            for (txt, frac) in [("25%", 0.25f64), ("50%", 0.50), ("75%", 0.75), ("Max", 1.0)] {
                if btn_small(ui, txt, false, true, th)
                    .on_hover_text("Set quantity from available Paper buying power")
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
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui_with_layout(
            vec2((w - 8.0) * 0.5, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new("SL").size(10.5).color(th.p.text_muted));
                text_field(ui, &mut app.paper_sl, "Optional", ui.available_width(), th);
            },
        );
        ui.allocate_ui_with_layout(
            vec2((w - 8.0) * 0.5, 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new("TP").size(10.5).color(th.p.text_muted));
                text_field(ui, &mut app.paper_tp, "Optional", ui.available_width(), th);
            },
        );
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
    // Notional can be estimated for either route, but only Paper has a
    // locally verified buying-power model in this ticket.
    {
        let qty_v = crate::state::parse_num(&app.paper_qty).filter(|q| *q > 0.0);
        let qty_base = qty_v
            .map(|q| contract.qty_to_base(q))
            .filter(|q| q.is_finite() && *q > 0.0);
        let est = match (qty_base, ref_price) {
            (Some(q), Some(p)) => q * p,
            _ => 0.0,
        };
        ui.add_space(2.0);
        kv(
            ui,
            "Est. notional",
            &format!("{} USD", fmt_price(est.max(0.0), 2)),
            th,
        );
        if app.broker_order_route {
            label(ui, "Broker margin and available funds are not validated here; check OANDA before submitting.", 9.5, false, th.p.warning);
        } else if est > available + 1e-6 {
            label(ui, "Exceeds Paper buying power", 10.5, false, th.p.down);
        }
    }
    ui.add_space(5.0);
    let (btn_col, btn_txt, btn_fg) = if app.paper_side == Side::Buy {
        (
            th.p.buy,
            format!("Place {} BUY {}", if app.broker_order_route { "OANDA Practice" } else { "paper" }, base),
            Color32::from_rgb(10, 20, 18),
        )
    } else {
        (
            th.p.sell,
            format!("Place {} SELL {}", if app.broker_order_route { "OANDA Practice" } else { "paper" }, base),
            Color32::WHITE,
        )
    };
    if btn_primary(ui, &btn_txt, btn_col, btn_fg, w, 32.0, true).clicked() {
        if app.broker_order_route && !app.in_backtest() { app.submit_oanda_practice_order(); } else { app.place_paper_order(); }
    }
    if let Some((msg, ok)) = &app.paper_msg {
        ui.add_space(4.0);
        label(ui, msg, 11.0, false, if *ok { th.p.up } else { th.p.down });
    }
    ui.add_space(10.0);

    }

fn paper_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    // The Trade dock is intentionally positions-only. Order entry lives in
    // its own ticket so the open-position manager stays compact and focused.
    let pnl_col = |v: f64| {
        if v > 0.0 {
            th.p.up
        } else if v < 0.0 {
            th.p.down
        } else {
            th.p.text
        }
    };
// ---------------- positions
    ui.horizontal(|ui| {
        label(
            ui,
            &format!("OPEN POSITIONS ({})", app.paper.positions.len()),
            10.0,
            true,
            th.p.text_faint,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if btn_small(ui, "New order", true, true, th).clicked() {
                app.dialog = Dialog::OrderTicket;
            }
            if !app.paper.positions.is_empty()
                && btn_small(ui, "Close all", false, true, th).clicked()
            {
                app.close_all_paper();
            }
        });
    });
    ui.add_space(3.0);
    // Column labels align with the compact position rows below.
    let header_width = ui.available_width();
    let (header_rect, _) = ui.allocate_exact_size(vec2(header_width, 18.0), Sense::hover());
    ui.painter().text(
        pos2(header_rect.left() + 5.0, header_rect.center().y),
        Align2::LEFT_CENTER,
        "SIDE / SYMBOL · SIZE",
        font(8.5, true),
        th.p.text_faint,
    );
    ui.painter().text(
        pos2(header_rect.left() + header_width * 0.53, header_rect.center().y),
        Align2::LEFT_CENTER,
        "ENTRY",
        font(8.5, true),
        th.p.text_faint,
    );
    ui.painter().text(
        pos2(header_rect.right() - 5.0, header_rect.center().y),
        Align2::RIGHT_CENTER,
        "P&L",
        font(8.5, true),
        th.p.text_faint,
    );
    let mut close_id: Option<u64> = None;
    if app.paper.positions.is_empty() {
        label(ui, "No open paper positions.", 11.5, false, th.p.text_muted);
    }
    for pos in app.paper.positions.clone() {
        let price = app.symbol_price(&pos.symbol).unwrap_or(pos.entry);
        let pnl = app.paper.position_pnl(&pos, price);
        let long = pos.side == Side::Buy;
        let side_col = if long { th.p.buy } else { th.p.sell };
        // MetaTrader-style compact terminal row: one line, no position card.
        let row_width = ui.available_width();
        let (row_rect, row_response) =
            ui.allocate_exact_size(vec2(row_width, 29.0), Sense::click());
        if row_response.hovered() {
            ui.painter().rect_filled(row_rect, CornerRadius::same(2), th.p.selected);
        }
        let side_rect = Rect::from_min_size(
            row_rect.min + vec2(3.0, 6.0),
            vec2(38.0, 17.0),
        );
        ui.painter().rect_filled(side_rect, CornerRadius::same(3), with_alpha(side_col, 0.18));
        ui.painter().text(
            side_rect.center(),
            Align2::CENTER_CENTER,
            if long { "BUY" } else { "SELL" },
            font(9.0, true),
            side_col,
        );
        let symbol = symbol_info(&pos.symbol).pair_label();
        let col_symbol = row_rect.left() + 47.0;
        let col_entry = row_rect.left() + row_width * 0.53;
        let col_pnl = row_rect.right() - 5.0;
        ui.painter().text(
            pos2(col_symbol, row_rect.center().y),
            Align2::LEFT_CENTER,
            format!("{}  {}", symbol, rchart_core::fmt_qty(pos.qty)),
            font(10.5, true),
            th.p.text,
        );
        ui.painter().text(
            pos2(col_entry, row_rect.center().y),
            Align2::LEFT_CENTER,
            fmt_price(pos.entry, symbol_info(&pos.symbol).price_decimals()),
            font(10.0, false),
            th.p.text_muted,
        );
        ui.painter().text(
            pos2(col_pnl, row_rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{}{}", if pnl >= 0.0 { "+" } else { "" }, fmt_price(pnl, 2)),
            font(10.5, true),
            pnl_col(pnl),
        );
        ui.painter().line_segment(
            [row_rect.left_bottom(), row_rect.right_bottom()],
            Stroke::new(1.0, th.p.border),
        );
        let row_response = row_response.on_hover_text("Right-click to manage this position");
        row_response.context_menu(|ui| {
            ui.set_min_width(170.0);
            label(ui, &format!("{} · {}", symbol, rchart_core::fmt_qty(pos.qty)), 11.0, true, th.p.text);
            ui.separator();
            if ui.button("Modify SL / TP").clicked() {
                app.paper_editing = Some(pos.id);
                app.paper_edit_sl = pos.stop_loss.map(fmt_price_auto).unwrap_or_default();
                app.paper_edit_tp = pos.take_profit.map(fmt_price_auto).unwrap_or_default();
                ui.close();
            }
            if ui.button("Move stop to break-even").clicked() {
                if app.paper.move_stop_to_breakeven(pos.id, price, app.clock_ms()) {
                    app.mark_dirty();
                    app.toast("Stop moved to break-even");
                } else {
                    app.paper_msg = Some(("Break-even requires a profitable position and a less protective stop".into(), false));
                }
                ui.close();
            }
            if ui.button("Change volume").clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_volume_open", pos.id)), true));
                ui.close();
            }
            if ui.button("Partial close").clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_partial_open", pos.id)), true));
                ui.close();
            }
            if ui.button("Close position").clicked() {
                close_id = Some(pos.id);
                ui.close();
            }
        });
        if app.paper_editing == Some(pos.id) {
            let mut close_editor = false;
            let mut apply_editor = false;
            egui::Window::new("Modify Position · SL / TP")
                .id(Id::new(("modify_position_window", pos.id)))
                .collapsible(false)
                .resizable(false)
                .default_width(340.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(320.0);
                    label(ui, &format!("{} · {} {}", symbol, if long { "BUY" } else { "SELL" }, fmt_qty(pos.qty)), 11.0, true, th.p.text);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("STOP LOSS").size(9.0).strong().color(th.p.text_muted));
                        text_field(ui, &mut app.paper_edit_sl, "Leave empty to remove", 190.0, th);
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("TAKE PROFIT").size(9.0).strong().color(th.p.text_muted));
                        text_field(ui, &mut app.paper_edit_tp, "Leave empty to remove", 190.0, th);
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        apply_editor = btn_primary(ui, "Apply changes", th.p.accent, Color32::WHITE, 150.0, 30.0, true).clicked();
                        close_editor = btn_small(ui, "Cancel", false, true, th).clicked();
                    });
                });
            if apply_editor {
                let sl = crate::state::optional_num(&app.paper_edit_sl);
                let tp = crate::state::optional_num(&app.paper_edit_tp);
                app.amend_paper_position(pos.id, sl, tp);
                app.paper_editing = None;
            } else if close_editor {
                app.paper_editing = None;
            }
        }
        if ui.ctx().data(|d| d.get_temp::<bool>(Id::new(("position_volume_open", pos.id))).unwrap_or(false)) {
            let mut volume = ui.ctx().data(|d| d.get_temp::<String>(Id::new(("position_volume", pos.id))).unwrap_or_else(|| fmt_qty(pos.qty)));
            let mut apply_volume = false;
            let mut cancel_volume = false;
            egui::Window::new("Change Position Volume")
                .id(Id::new(("position_volume_window", pos.id)))
                .collapsible(false)
                .resizable(false)
                .default_width(300.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(280.0);
                    label(ui, &format!("{} · {} · current {}", symbol, if long { "BUY" } else { "SELL" }, fmt_qty(pos.qty)), 10.5, true, th.p.text);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        label(ui, "NEW VOLUME", 9.0, true, th.p.text_muted);
                        text_field(ui, &mut volume, "Volume", 125.0, th);
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        apply_volume = btn_primary(ui, "Apply volume", th.p.accent, Color32::WHITE, 140.0, 30.0, true).clicked();
                        cancel_volume = btn_small(ui, "Cancel", false, true, th).clicked();
                    });
                });
            ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_volume", pos.id)), volume.clone()));
            if apply_volume {
                if let Some(qty) = crate::state::parse_num(&volume) {
                    app.resize_paper_position(pos.id, qty);
                    if app.paper_msg.as_ref().is_some_and(|(_, ok)| *ok) {
                        ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_volume_open", pos.id)), false));
                    }
                } else {
                    app.paper_msg = Some(("Enter a valid positive volume".into(), false));
                }
            } else if cancel_volume {
                ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_volume_open", pos.id)), false));
            }
        }
        if ui.ctx().data(|d| d.get_temp::<bool>(Id::new(("position_partial_open", pos.id))).unwrap_or(false)) {
            let mut partial_qty = ui.ctx().data(|d| d.get_temp::<String>(Id::new(("position_partial_qty", pos.id))).unwrap_or_default());
            let mut apply_partial = false;
            let mut cancel_partial = false;
            egui::Window::new("Partially Close Position")
                .id(Id::new(("position_partial_window", pos.id)))
                .collapsible(false)
                .resizable(false)
                .default_width(300.0)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(280.0);
                    label(ui, &format!("{} · {} · open {}", symbol, if long { "BUY" } else { "SELL" }, fmt_qty(pos.qty)), 10.5, true, th.p.text);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        label(ui, "CLOSE QUANTITY", 9.0, true, th.p.text_muted);
                        text_field(ui, &mut partial_qty, "Quantity", 125.0, th);
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        apply_partial = btn_primary(ui, "Close amount", th.p.sell, Color32::WHITE, 140.0, 30.0, true).clicked();
                        cancel_partial = btn_small(ui, "Cancel", false, true, th).clicked();
                    });
                });
            ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_partial_qty", pos.id)), partial_qty.clone()));
            if apply_partial {
                if let Some(qty) = crate::state::parse_num(&partial_qty) {
                    app.paper_partial_qty = partial_qty;
                    app.partial_close_paper_position(pos.id, qty);
                    if app.paper_msg.as_ref().is_some_and(|(_, ok)| *ok) {
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(Id::new(("position_partial_qty", pos.id)), String::new());
                            d.insert_temp(Id::new(("position_partial_open", pos.id)), false);
                        });
                    }
                } else {
                    app.paper_msg = Some(("Enter a valid partial quantity".into(), false));
                }
            } else if cancel_partial {
                ui.ctx().data_mut(|d| d.insert_temp(Id::new(("position_partial_open", pos.id)), false));
            }
        }
        ui.add_space(3.0);
    }
    if let Some(id) = close_id {
        app.close_paper_position(id);
    }
    ui.add_space(5.0);

    // ---------------- connected OANDA Practice positions
    if app.broker_connected && app.broker_practice {
        ui.horizontal(|ui| {
            label(ui, &format!("OANDA PRACTICE POSITIONS ({})", app.broker_open_trades.len()), 10.0, true, th.p.text_faint);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_small(ui, "Refresh", false, true, th).clicked() { app.broker_connect(); }
            });
        });
        if app.broker_open_trades.is_empty() {
            label(ui, "No open OANDA Practice trades.", 10.5, false, th.p.text_muted);
        }
        let mut close_oanda: Option<String> = None;
        let mut partial_oanda: Option<(String, f64)> = None;
        let mut modify_oanda: Option<(String, Option<f64>, Option<f64>)> = None;
        for trade in app.broker_open_trades.clone() {
            let long = trade.is_long();
            let side_color = if long { th.p.buy } else { th.p.sell };
            let instrument = trade.instrument.replace('_', "");
            let width = ui.available_width();
            let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
            if response.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(2), th.p.selected); }
            let tag = Rect::from_min_size(rect.min + vec2(3.0, 5.5), vec2(38.0, 17.0));
            ui.painter().rect_filled(tag, CornerRadius::same(3), with_alpha(side_color, 0.18));
            ui.painter().text(tag.center(), Align2::CENTER_CENTER, if long { "BUY" } else { "SELL" }, font(9.0, true), side_color);
            ui.painter().text(pos2(rect.left() + 47.0, rect.center().y), Align2::LEFT_CENTER,
                format!("{}  {}", instrument, fmt_qty(trade.quantity())), font(10.5, true), th.p.text);
            ui.painter().text(pos2(rect.left() + width * 0.53, rect.center().y), Align2::LEFT_CENTER,
                fmt_price_auto(trade.entry_price), font(10.0, false), th.p.text_muted);
            ui.painter().text(pos2(rect.right() - 5.0, rect.center().y), Align2::RIGHT_CENTER,
                format!("{}{}", if trade.unrealized_pl >= 0.0 { "+" } else { "" }, fmt_price(trade.unrealized_pl, 2)),
                font(10.5, true), pnl_col(trade.unrealized_pl));
            ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, th.p.border));
            response.on_hover_text(format!("OANDA trade #{} · right-click to manage", trade.id)).context_menu(|ui| {
                ui.set_min_width(180.0);
                label(ui, &format!("{} · #{}", instrument, trade.id), 10.5, true, th.p.text);
                ui.separator();
                if ui.button("Modify SL / TP").clicked() {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(Id::new(("oanda_sl", trade.id.clone())), trade.stop_loss.map(fmt_price_auto).unwrap_or_default());
                        d.insert_temp(Id::new(("oanda_tp", trade.id.clone())), trade.take_profit.map(fmt_price_auto).unwrap_or_default());
                        d.insert_temp(Id::new(("oanda_modify_open", trade.id.clone())), true);
                    });
                    ui.close();
                }
                if ui.button("Partial close").clicked() {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(Id::new(("oanda_partial_qty", trade.id.clone())), fmt_qty(trade.quantity() * 0.5));
                        d.insert_temp(Id::new(("oanda_partial_open", trade.id.clone())), true);
                    });
                    ui.close();
                }
                if ui.button("Close position").clicked() { close_oanda = Some(trade.id.clone()); ui.close(); }
            });
            let modify_key = Id::new(("oanda_modify_open", trade.id.clone()));
            if ui.ctx().data(|d| d.get_temp::<bool>(modify_key).unwrap_or(false)) {
                let mut sl = ui.ctx().data(|d| d.get_temp::<String>(Id::new(("oanda_sl", trade.id.clone()))).unwrap_or_default());
                let mut tp = ui.ctx().data(|d| d.get_temp::<String>(Id::new(("oanda_tp", trade.id.clone()))).unwrap_or_default());
                let mut apply = false; let mut cancel = false;
                egui::Window::new(format!("OANDA · Modify #{}", trade.id)).id(Id::new(("oanda_modify_window", trade.id.clone())))
                    .collapsible(false).resizable(false).default_width(330.0).show(ui.ctx(), |ui| {
                        ui.set_min_width(310.0);
                        ui.horizontal(|ui| { label(ui, "STOP LOSS", 9.0, true, th.p.text_muted); text_field(ui, &mut sl, "Empty removes SL", 190.0, th); });
                        ui.horizontal(|ui| { label(ui, "TAKE PROFIT", 9.0, true, th.p.text_muted); text_field(ui, &mut tp, "Empty removes TP", 190.0, th); });
                        ui.horizontal(|ui| { apply = btn_primary(ui, "Apply", th.p.accent, Color32::WHITE, 100.0, 28.0, true).clicked(); cancel = btn_small(ui, "Cancel", false, true, th).clicked(); });
                    });
                ui.ctx().data_mut(|d| { d.insert_temp(Id::new(("oanda_sl", trade.id.clone())), sl.clone()); d.insert_temp(Id::new(("oanda_tp", trade.id.clone())), tp.clone()); });
                if apply {
                    let parsed_sl = crate::state::optional_num(&sl); let parsed_tp = crate::state::optional_num(&tp);
                    if (!sl.trim().is_empty() && parsed_sl.is_none()) || (!tp.trim().is_empty() && parsed_tp.is_none()) {
                        app.paper_msg = Some(("SL/TP must be valid positive prices.".into(), false));
                    } else { modify_oanda = Some((trade.id.clone(), parsed_sl, parsed_tp)); ui.ctx().data_mut(|d| d.insert_temp(modify_key, false)); }
                } else if cancel { ui.ctx().data_mut(|d| d.insert_temp(modify_key, false)); }
            }
            let partial_key = Id::new(("oanda_partial_open", trade.id.clone()));
            if ui.ctx().data(|d| d.get_temp::<bool>(partial_key).unwrap_or(false)) {
                let mut qty = ui.ctx().data(|d| d.get_temp::<String>(Id::new(("oanda_partial_qty", trade.id.clone()))).unwrap_or_default());
                let mut apply = false; let mut cancel = false;
                egui::Window::new(format!("OANDA · Partial close #{}", trade.id)).id(Id::new(("oanda_partial_window", trade.id.clone())))
                    .collapsible(false).resizable(false).default_width(300.0).show(ui.ctx(), |ui| {
                        ui.set_min_width(280.0);
                        label(ui, &format!("Open quantity: {}", fmt_qty(trade.quantity())), 10.0, false, th.p.text_muted);
                        ui.horizontal(|ui| { label(ui, "CLOSE QTY", 9.0, true, th.p.text_muted); text_field(ui, &mut qty, "Quantity", 130.0, th); });
                        ui.horizontal(|ui| { apply = btn_primary(ui, "Close amount", th.p.sell, Color32::WHITE, 130.0, 28.0, true).clicked(); cancel = btn_small(ui, "Cancel", false, true, th).clicked(); });
                    });
                ui.ctx().data_mut(|d| d.insert_temp(Id::new(("oanda_partial_qty", trade.id.clone())), qty.clone()));
                if apply {
                    match crate::state::parse_num(&qty) {
                        Some(value) if value.is_finite() && value > 0.0 && value < trade.quantity() => {
                            partial_oanda = Some((trade.id.clone(), value));
                            ui.ctx().data_mut(|d| d.insert_temp(partial_key, false));
                        }
                        _ => app.paper_msg = Some(("Partial-close quantity must be positive and smaller than the open quantity.".into(), false)),
                    }
                } else if cancel { ui.ctx().data_mut(|d| d.insert_temp(partial_key, false)); }
            }
        }
        if let Some(id) = close_oanda { app.oanda_close_trade(&id); }
        if let Some((id, qty)) = partial_oanda { app.oanda_reduce_trade(&id, qty); }
        if let Some((id, sl, tp)) = modify_oanda { app.oanda_modify_trade_protection(&id, sl, tp); }
        ui.add_space(6.0);
    }

    // ---------------- OANDA working orders
    if app.broker_connected && app.broker_practice {
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            label(ui, &format!("OANDA PENDING ({})", app.broker_pending_orders.len()), 10.0, true, th.p.text_faint);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_small(ui, "Refresh", false, true, th).clicked() { app.broker_connect(); }
            });
        });
        if app.broker_pending_orders.is_empty() {
            label(ui, "No OANDA working orders.", 9.5, false, th.p.text_muted);
        }
        let mut cancel_broker_order: Option<String> = None;
        let mut edit_broker_order: Option<rchart_broker::BrokerPendingOrder> = None;
        for order in app.broker_pending_orders.clone() {
            let width = ui.available_width();
            let (rect, response) = ui.allocate_exact_size(vec2(width, 27.0), Sense::click());
            if response.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(2), th.p.selected); }
            let side_color = if order.side == "BUY" { th.p.buy } else { th.p.sell };
            ui.painter().text(pos2(rect.left() + 5.0, rect.center().y), Align2::LEFT_CENTER,
                format!("{}  {}", order.order_type, order.instrument.replace('_', "")), font(9.5, true), side_color);
            ui.painter().text(pos2(rect.left() + width * 0.55, rect.center().y), Align2::LEFT_CENTER,
                format!("{} {}", order.side, fmt_qty(order.quantity)), font(9.5, false), th.p.text_muted);
            ui.painter().text(pos2(rect.right() - 5.0, rect.center().y), Align2::RIGHT_CENTER,
                order.price.map(fmt_price_auto).unwrap_or_else(|| "—".into()), font(9.5, true), th.p.text);
            ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, th.p.border));
            response.on_hover_text(format!("OANDA order #{} · right-click to manage", order.id)).context_menu(|ui| {
                label(ui, &format!("{} · #{}", order.instrument, order.id), 10.0, true, th.p.text);
                ui.separator();
                if matches!(order.order_type.as_str(), "LIMIT" | "STOP") && ui.button("Modify pending order…").clicked() {
                    edit_broker_order = Some(order.clone());
                    ui.close();
                }
                if ui.button("Cancel pending order").clicked() {
                    cancel_broker_order = Some(order.id.clone());
                    ui.close();
                }
            });
        }
        if let Some(order) = edit_broker_order {
            let dialog_id = Id::new(("oanda_edit_pending_order", order.id.clone()));
            let mut quantity = ui.ctx().data(|d| d.get_temp::<String>(dialog_id.with("quantity")))
                .unwrap_or_else(|| fmt_qty(order.quantity));
            let mut price = ui.ctx().data(|d| d.get_temp::<String>(dialog_id.with("price")))
                .unwrap_or_else(|| order.price.map(fmt_price_auto).unwrap_or_default());
            let mut stop_loss = ui.ctx().data(|d| d.get_temp::<String>(dialog_id.with("stop_loss")))
                .unwrap_or_else(|| order.stop_loss.map(fmt_price_auto).unwrap_or_default());
            let mut take_profit = ui.ctx().data(|d| d.get_temp::<String>(dialog_id.with("take_profit")))
                .unwrap_or_else(|| order.take_profit.map(fmt_price_auto).unwrap_or_default());
            let mut open = true;
            let mut apply = false;
            let mut cancel_dialog = false;
            egui::Window::new(format!("Modify OANDA order · #{}", order.id))
                .id(dialog_id)
                .open(&mut open)
                .resizable(false)
                .default_width(350.0)
                .show(ui.ctx(), |ui| {
                    label(ui, &format!("{} · {} {}", order.instrument.replace('_', ""), order.side, order.order_type), 10.0, true, th.p.text_muted);
                    ui.add_space(6.0);
                    label(ui, "QUANTITY (BROKER UNITS)", 9.0, true, th.p.text_faint);
                    ui.text_edit_singleline(&mut quantity);
                    label(ui, "ENTRY PRICE", 9.0, true, th.p.text_faint);
                    ui.text_edit_singleline(&mut price);
                    ui.columns(2, |cols| {
                        label(&mut cols[0], "STOP LOSS", 9.0, true, th.p.text_faint);
                        cols[0].text_edit_singleline(&mut stop_loss);
                        label(&mut cols[1], "TAKE PROFIT", 9.0, true, th.p.text_faint);
                        cols[1].text_edit_singleline(&mut take_profit);
                    });
                    label(ui, "Leave SL/TP blank to remove that protection.", 9.0, false, th.p.text_muted);
                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        apply = btn_primary(ui, "Replace order", th.p.accent, Color32::WHITE, 125.0, 28.0, true).clicked();
                        if btn_small(ui, "Cancel", false, true, th).clicked() { cancel_dialog = true; }
                    });
                });
            if cancel_dialog { open = false; }
            ui.ctx().data_mut(|d| {
                d.insert_temp(dialog_id.with("quantity"), quantity.clone());
                d.insert_temp(dialog_id.with("price"), price.clone());
                d.insert_temp(dialog_id.with("stop_loss"), stop_loss.clone());
                d.insert_temp(dialog_id.with("take_profit"), take_profit.clone());
            });
            if apply {
                let parse_optional = |value: &str| {
                    if value.trim().is_empty() { Some(None) }
                    else { crate::state::parse_num(value).filter(|v| v.is_finite() && *v > 0.0).map(Some) }
                };
                match (
                    crate::state::parse_num(&quantity),
                    crate::state::parse_num(&price),
                    parse_optional(&stop_loss),
                    parse_optional(&take_profit),
                ) {
                    (Some(qty), Some(entry), Some(sl), Some(tp))
                        if qty.is_finite() && qty > 0.0 && entry.is_finite() && entry > 0.0 => {
                        app.oanda_replace_pending_order(&order.id, &order.order_type, &order.side, qty, entry, sl, tp);
                        ui.ctx().data_mut(|d| {
                            d.remove::<String>(dialog_id.with("quantity"));
                            d.remove::<String>(dialog_id.with("price"));
                            d.remove::<String>(dialog_id.with("stop_loss"));
                            d.remove::<String>(dialog_id.with("take_profit"));
                        });
                    }
                    _ => app.paper_msg = Some(("Enter positive quantity/price values; SL and TP must be blank or positive.".into(), false)),
                }
            }
            if !open {
                ui.ctx().data_mut(|d| {
                    d.remove::<String>(dialog_id.with("quantity"));
                    d.remove::<String>(dialog_id.with("price"));
                    d.remove::<String>(dialog_id.with("stop_loss"));
                    d.remove::<String>(dialog_id.with("take_profit"));
                });
            }
        }
        if let Some(id) = cancel_broker_order { app.oanda_cancel_pending_order(&id); }
    }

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
    ui.add_space(3.0);
    let pending_width = ui.available_width();
    let (pending_header, _) = ui.allocate_exact_size(vec2(pending_width, 17.0), Sense::hover());
    ui.painter().text(
        pos2(pending_header.left() + 5.0, pending_header.center().y),
        Align2::LEFT_CENTER,
        "TYPE / SYMBOL",
        font(8.5, true),
        th.p.text_faint,
    );
    ui.painter().text(
        pos2(pending_header.left() + pending_width * 0.53, pending_header.center().y),
        Align2::LEFT_CENTER,
        "SIDE · SIZE",
        font(8.5, true),
        th.p.text_faint,
    );
    ui.painter().text(
        pos2(pending_header.right() - 5.0, pending_header.center().y),
        Align2::RIGHT_CENTER,
        "PRICE",
        font(8.5, true),
        th.p.text_faint,
    );
    let mut cancel_id: Option<u64> = None;
    if app.paper.orders.is_empty() {
        label(ui, "No pending orders.", 11.0, false, th.p.text_muted);
    }
    for o in app.paper.orders.clone() {
        let col = if o.side == Side::Buy { th.p.buy } else { th.p.sell };
        let row_width = ui.available_width();
        let (row_rect, response) = ui.allocate_exact_size(vec2(row_width, 27.0), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(row_rect, CornerRadius::same(2), th.p.selected);
        }
        let symbol = symbol_info(&o.symbol).pair_label();
        ui.painter().text(
            pos2(row_rect.left() + 5.0, row_rect.center().y),
            Align2::LEFT_CENTER,
            format!("{} {}", otype_name(o.order_type), symbol),
            font(10.0, true),
            col,
        );
        ui.painter().text(
            pos2(row_rect.left() + row_width * 0.53, row_rect.center().y),
            Align2::LEFT_CENTER,
            format!("{} {}", side_name(o.side), rchart_core::fmt_qty(o.qty)),
            font(10.0, false),
            th.p.text_muted,
        );
        ui.painter().text(
            pos2(row_rect.right() - 5.0, row_rect.center().y),
            Align2::RIGHT_CENTER,
            fmt_price_auto(o.price),
            font(10.0, true),
            th.p.text,
        );
        ui.painter().line_segment(
            [row_rect.left_bottom(), row_rect.right_bottom()],
            Stroke::new(1.0, th.p.border),
        );
        response.context_menu(|ui| {
            ui.set_min_width(150.0);
            label(ui, &format!("{} · {}", symbol, rchart_core::fmt_qty(o.qty)), 10.5, true, th.p.text);
            ui.separator();
            if ui.button("Cancel pending order").clicked() {
                cancel_id = Some(o.id);
                ui.close();
            }
        });
    }
    if let Some(id) = cancel_id {
        if app.paper.cancel_order(id) {
            app.paper_msg = None;
            app.mark_dirty();
            app.toast("Pending order cancelled");
        }
    }
    ui.add_space(6.0);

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
    // Paper is the default execution destination. Broker registration is a
    // separate flow so credentials do not clutter the account overview.
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            label(ui, "ACCOUNTS", 11.0, true, th.p.text);
            label(ui, "Choose the account used for new orders", 10.0, false, th.p.text_muted);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if btn_primary(ui, "+ Register broker", th.p.accent, Color32::WHITE, 124.0, 29.0, true).clicked() {
                app.dialog = Dialog::BrokerRegister;
            }
        });
    });
    ui.add_space(10.0);

    let prices = app.paper_prices();
    let equity = app.paper.equity(&prices);
    let unrealized = app.paper.unrealized_all(&prices);
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.accent))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                label(ui, "PAPER ACCOUNT", 11.0, true, th.p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label(ui, "DEFAULT · ACTIVE", 9.0, true, th.p.up);
                });
            });
            ui.add_space(5.0);
            let names: Vec<(usize, String)> = app.paper_account_names.iter().enumerate()
                .map(|(i, n)| (i, n.clone())).collect();
            egui::ComboBox::from_id_salt("account_paper_selector")
                .selected_text(app.paper_account_names.get(app.active_paper).cloned().unwrap_or_else(|| "Paper account".into()))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for (i, name) in names {
                        if ui.selectable_label(i == app.active_paper, name).clicked() && i != app.active_paper {
                            app.switch_paper_account(i);
                        }
                    }
                });
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                label(&mut cols[0], "BALANCE", 9.0, true, th.p.text_faint);
                label(&mut cols[1], "EQUITY", 9.0, true, th.p.text_faint);
                label(&mut cols[0], &fmt_price(app.paper.balance, 2), 17.0, true, th.p.text);
                label(&mut cols[1], &fmt_price(equity, 2), 17.0, true, if unrealized >= 0.0 { th.p.up } else { th.p.down });
            });
            hsep(ui, th);
            ui.add_space(4.0);
            kv_colored(ui, "Floating P&L", &signed_money(unrealized), if unrealized >= 0.0 { th.p.up } else { th.p.down }, th);
            kv(ui, "Open positions", &app.paper.positions.len().to_string(), th);
            kv(ui, "Pending orders", &app.paper.orders.len().to_string(), th);
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                if btn_small(ui, "+ New Paper account", false, true, th).clicked() {
                    app.new_paper_account(format!("Paper {}", app.paper_accounts.len() + 1), 10_000.0);
                }
                if btn_small(ui, "Open Order Ticket", true, true, th).clicked() {
                    app.right_tab = RightTab::Paper;
                    app.dialog = Dialog::OrderTicket;
                    app.mark_dirty();
                }
            });
        });

    ui.add_space(12.0);
    label(ui, "REGISTERED BROKERS", 10.0, true, th.p.text_faint);
    ui.add_space(4.0);
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                label(ui, "OANDA v20", 11.0, true, th.p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label(ui, if app.broker_connected { "CONNECTED" } else { "NOT CONNECTED" }, 9.0, true, if app.broker_connected { th.p.up } else { th.p.text_muted });
                });
            });
            if app.broker_connected {
                ui.add_space(4.0);
                label(ui, if app.broker_practice { "Practice environment" } else { "Live · data only" }, 9.5, false, th.p.text_muted);
                kv(ui, "Balance", &fmt_price(app.broker_balance, 2), th);
                kv(ui, "Equity", &fmt_price(app.broker_equity, 2), th);
                kv(ui, "Open instruments", &app.broker_positions.len().to_string(), th);
                ui.add_space(4.0);
                if btn_small(ui, "Refresh account & history", false, true, th).clicked() {
                    app.broker_connect();
                }
                egui::CollapsingHeader::new(format!("Recent broker activity ({})", app.broker_history.len()))
                    .default_open(false)
                    .show(ui, |ui| {
                        if app.broker_history.is_empty() {
                            label(ui, "No transaction history returned.", 9.5, false, th.p.text_muted);
                        } else {
                            for item in app.broker_history.iter().take(12) {
                                label(ui, &item.summary(), 9.0, false, th.p.text_muted);
                                hsep(ui, th);
                            }
                        }
                    });
            }
            ui.add_space(5.0);
            egui::CollapsingHeader::new("Connection settings")
                .default_open(false)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        label(ui, "Environment", 10.0, false, th.p.text_muted);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if btn_small(ui, if app.broker_practice { "Practice" } else { "Live" }, true, true, th).clicked() {
                                app.broker_practice = !app.broker_practice;
                            }
                        });
                    });
                    if !app.broker_accounts.is_empty() {
                        let mut selected = app.broker_selected.min(app.broker_accounts.len() - 1);
                        let selected_label = app.broker_accounts.get(selected).cloned().unwrap_or_else(|| "Select account".into());
                        let mut changed = false;
                        egui::ComboBox::from_id_salt("oanda_account_selector")
                            .selected_text(selected_label)
                            .width(ui.available_width())
                            .show_ui(ui, |ui| {
                                for (index, account_id) in app.broker_accounts.iter().enumerate() {
                                    changed |= ui.selectable_value(&mut selected, index, account_id).changed();
                                }
                            });
                        if changed {
                            app.broker_selected = selected;
                            app.broker_account_id = app.broker_accounts[selected].clone();
                            app.broker_connect();
                        }
                    }
                    label(ui, "ACCOUNT ID", 9.0, true, th.p.text_faint);
                    text_field(ui, &mut app.broker_account_id, "Account ID", ui.available_width(), th);
                    label(ui, "ACCESS TOKEN", 9.0, true, th.p.text_faint);
                    text_field(ui, &mut app.broker_token_input, "OANDA API token", ui.available_width(), th);
                    ui.horizontal(|ui| {
                        if btn_w(ui, "Connect", ui.available_width() * 0.5 - 3.0, false, true, th).clicked() { app.broker_connect(); }
                        if btn_w(ui, "Disconnect", ui.available_width() * 0.5 - 3.0, false, true, th).clicked() { app.broker_disconnect(); }
                    });
                    if btn_small(ui, "Delete saved token", false, true, th).clicked() { app.broker_delete_token(); }
                    label(ui, &app.broker_status, 9.0, false, th.p.text_muted);
                });
        });
    ui.add_space(5.0);
    label(ui, "MT5, cTrader and FIX registration interfaces are planned; live broker routing is not enabled in this build.", 9.0, false, th.p.warning);
}

fn valid_iso_date_filter(value: &str) -> bool {
    if value.is_empty() { return true; }
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' { return false; }
    if !bytes.iter().enumerate().all(|(i, byte)| i == 4 || i == 7 || byte.is_ascii_digit()) {
        return false;
    }
    let year = value[0..4].parse::<u32>().ok();
    let month = value[5..7].parse::<u32>().ok();
    let day = value[8..10].parse::<u32>().ok();
    let (Some(year), Some(month), Some(day)) = (year, month, day) else { return false; };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day >= 1 && day <= days
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broker_history_date_filter_accepts_real_calendar_dates_only() {
        assert!(valid_iso_date_filter(""));
        assert!(valid_iso_date_filter("2024-02-29"));
        assert!(valid_iso_date_filter("2026-12-29"));
        assert!(!valid_iso_date_filter("2025-02-29"));
        assert!(!valid_iso_date_filter("2026-13-01"));
        assert!(!valid_iso_date_filter("2026-04-31"));
        assert!(!valid_iso_date_filter("2026/04/30"));
    }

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
