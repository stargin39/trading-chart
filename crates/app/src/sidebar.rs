//! Right sidebar (watchlist, symbol details, alerts, paper trading) and the
//! floating toolbar for the selected drawing.

use crate::chart_drawings::screen_pts;
use crate::chart_geo::Geom;
use crate::dialogs::Dialog;
use crate::icons::Icon;
use crate::state::{App, RightTab};
use crate::theme::{font, parse_color, with_alpha, Theme};
use crate::widgets::*;
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, CornerRadius, Frame, Id, Layout, Margin, Order,
    Sense, Stroke, Ui,
};
use rchart_core::{
    fmt_price, fmt_price_auto, fmt_utc_date, fmt_utc_datetime, fmt_volume, Candle, DrawingKind,
    OrderType, Side,
};
use rchart_data::symbol_info;
use std::collections::HashMap;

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
        .exact_width(306.0)
        .resizable(false)
        .frame(frame)
        .show(ctx, |ui| {
            // tabs
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
            let tw = rect.width() / 4.0;
            for (i, tab) in RightTab::ALL.iter().enumerate() {
                let tr = egui::Rect::from_min_size(pos2(rect.left() + i as f32 * tw, rect.top()), vec2(tw, rect.height()));
                let resp = ui.interact(tr, ui.id().with(("rtab", i)), Sense::click());
                let active = app.right_tab == *tab;
                let col = if active || resp.hovered() { th.p.text } else { th.p.text_muted };
                ui.painter().text(tr.center(), Align2::CENTER_CENTER, tab.label(), font(12.5, active), col);
                if active {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(pos2(tr.left() + 14.0, tr.bottom() - 2.5), pos2(tr.right() - 14.0, tr.bottom())),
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
                        });
                });
        });
}

fn kv(ui: &mut Ui, k: &str, v: &str, th: &Theme) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
    ui.painter().text(pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER, k, font(12.0, false), th.p.text_muted);
    ui.painter().text(pos2(rect.right(), rect.center().y), Align2::RIGHT_CENTER, v, font(12.0, true), th.p.text);
}

fn empty_note(ui: &mut Ui, th: &Theme, text: &str) {
    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(text).font(font(12.0, false)).color(th.p.text_muted));
    });
    ui.add_space(12.0);
}

// ---------------------------------------------------------------------------- details

fn fmt_or_dash(v: f64, dec: usize, valid: bool) -> String {
    if valid && v > 0.0 { fmt_price(v, dec) } else { "—".to_string() }
}

fn details_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    let info = symbol_info(&app.symbol);
    let dec = info.price_decimals();
    let ticker = app.tickers.get(&app.symbol).cloned();
    let last = app.current_price();
    label(ui, &info.pair_label(), 17.0, true, th.p.text);
    label(ui, &info.description, 11.5, false, th.p.text_muted);
    ui.add_space(8.0);
    match last {
        Some(p) => label(ui, &fmt_price(p, dec), 26.0, true, th.p.text),
        None => label(ui, "—", 26.0, true, th.p.text_faint),
    };
    if let Some(t) = &ticker {
        let col = if t.change_pct >= 0.0 { th.p.up } else { th.p.down };
        label(ui, &format!("{}{:.2}%  over 24h", if t.change_pct >= 0.0 { "+" } else { "" }, t.change_pct), 12.5, true, col);
    }
    ui.add_space(10.0);
    hsep(ui, th);
    ui.add_space(6.0);
    let t = ticker.as_ref();
    let valid = t.map(|t| t.high > 0.0).unwrap_or(false);
    let rows: Vec<(&str, String)> = vec![
        ("24h High", fmt_or_dash(t.map(|t| t.high).unwrap_or(0.0), dec, valid)),
        ("24h Low", fmt_or_dash(t.map(|t| t.low).unwrap_or(0.0), dec, valid)),
        ("24h Volume (base)", match t { Some(t) if t.volume > 0.0 => format!("{} {}", fmt_volume(t.volume), info.base), _ => "—".into() }),
        ("24h Turnover (quote)", match t { Some(t) if t.quote_volume > 0.0 => format!("{} USDT", fmt_volume(t.quote_volume)), _ => "—".into() }),
        ("24h Change", match t { Some(t) if valid => format!("{}{:.2}%", if t.change_pct >= 0.0 { "+" } else { "" }, t.change_pct), _ => "—".into() }),
        ("Exchange", "Binance Spot".to_string()),
        ("Quote currency", info.quote.clone()),
        ("Price decimals", format!("{}", dec)),
        ("Tick size", format!("{:.*}", (dec + 2).min(8), info.tick_size)),
        ("Timeframe", app.timeframe.label().to_string()),
        ("Chart type", app.chart_type.label().to_string()),
        ("Candles loaded", format!("{}", app.candles.len())),
        ("Data range", match (app.candles.first(), app.candles.last()) {
            (Some(a), Some(b)) => format!("{} → {}", fmt_utc_date(a.ts), fmt_utc_date(b.ts)),
            _ => "—".to_string(),
        }),
        ("Data source", "Binance public REST + WS".to_string()),
        ("Stream", app.stream_status.clone()),
        ("Indicators", format!("{}", app.indicators.len())),
        ("Drawings", format!("{}", app.drawings.drawings.len())),
    ];
    for (k, v) in rows {
        kv(ui, k, &v, th);
    }
    ui.add_space(10.0);
    if app.loading {
        label(ui, "Refreshing history from Binance…", 11.0, false, th.p.text_muted);
    }
    if let Some(e) = &app.load_error {
        ui.add_space(4.0);
        label(ui, e, 11.0, false, th.p.warning);
    }
}

// ---------------------------------------------------------------------------- alerts

fn alerts_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    let w = ui.available_width();
    let pair = symbol_info(&app.symbol).pair_label();
    if btn_primary(ui, &format!("+  Create alert for {pair}"), th.p.accent, Color32::WHITE, w, 32.0, true).clicked() {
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
        empty_note(ui, th, "No alerts yet.\nCreate one to get notified when price crosses a level.");
        return;
    }
    let ids: Vec<u64> = app.alerts.iter().rev().map(|a| a.id).collect();
    let mut delete: Option<u64> = None;
    let mut rearm: Option<u64> = None;
    for id in ids {
        let Some(a) = app.alerts.iter().find(|a| a.id == id).cloned() else { continue };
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
                    label(ui, &format!("{}  ·  {}", symbol_info(&a.symbol).pair_label(), a.condition.label()), 12.5, true, th.p.text);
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
                            a.triggered_price.map(fmt_price_auto).unwrap_or_else(|| "—".into())
                        ),
                        11.0,
                        false,
                        th.p.warning,
                    );
                } else {
                    label(ui, "Watching live price ticks…", 11.0, false, th.p.text_muted);
                }
                if !a.message.trim().is_empty() {
                    label(ui, &format!("\"{}\"", a.message), 11.0, false, th.p.text_muted);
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

fn paper_tab(ui: &mut Ui, app: &mut App, th: &Theme) {
    let w = ui.available_width();
    // ---------------- summary
    let mut prices: HashMap<String, f64> = HashMap::new();
    for p in &app.paper.positions {
        if let Some(px) = app.symbol_price(&p.symbol) {
            prices.insert(p.symbol.clone(), px);
        }
    }
    let unreal = app.paper.unrealized_all(&prices);
    let equity = app.paper.equity(&prices);
    let realized = app.paper.realized_pnl();
    let pnl_col = |v: f64| if v > 0.0 { th.p.up } else if v < 0.0 { th.p.down } else { th.p.text };
    Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            label(ui, "PAPER ACCOUNT · USDT", 10.0, true, th.p.text_faint);
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                label(ui, &fmt_price(equity, 2), 20.0, true, th.p.text);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    label(ui, &format!("{}{}", if unreal >= 0.0 { "+" } else { "" }, fmt_price(unreal, 2)), 12.5, true, pnl_col(unreal));
                });
            });
            kv(ui, "Balance", &format!("{} USDT", fmt_price(app.paper.balance, 2)), th);
            kv(ui, "Unrealized P&L", &format!("{}{}", if unreal >= 0.0 { "+" } else { "" }, fmt_price(unreal, 2)), th);
            kv(ui, "Realized P&L", &format!("{}{}", if realized >= 0.0 { "+" } else { "" }, fmt_price(realized, 2)), th);
        });
    ui.add_space(10.0);

    // ---------------- order form
    label(ui, "PAPER ORDER", 10.0, true, th.p.text_faint);
    ui.add_space(4.0);
    let buy = app.paper_side == Side::Buy;
    let half = (w - 6.0) * 0.5;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let r_buy = if buy {
            btn_primary(ui, "Buy / Long", th.p.buy, Color32::from_rgb(10, 20, 18), half, 30.0, true)
        } else {
            let r = btn_w(ui, "Buy / Long", half, false, true, th);
            if r.clicked() {
                app.paper_side = Side::Buy;
            }
            r
        };
        let _ = r_buy;
        let sell = !buy;
        if sell {
            btn_primary(ui, "Sell / Short", th.p.sell, Color32::WHITE, half, 30.0, true);
        } else {
            let r = btn_w(ui, "Sell / Short", half, false, true, th);
            if r.clicked() {
                app.paper_side = Side::Sell;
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
        if let Some(p) = app.current_price() {
            let dec = symbol_info(&app.symbol).price_decimals();
            app.paper_price = format!("{:.*}", dec, p);
        }
    }
    let base = symbol_info(&app.symbol).base.clone();
    ui.horizontal(|ui| {
        label(ui, &format!("Quantity ({base})"), 12.0, false, th.p.text_muted);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            text_field(ui, &mut app.paper_qty, "0.00", 140.0, th);
        });
    });
    if app.paper_type != OrderType::Market {
        let t = if app.paper_type == OrderType::Limit { "Limit price" } else { "Stop price" };
        ui.horizontal(|ui| {
            label(ui, &format!("{t} (USDT)"), 12.0, false, th.p.text_muted);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                text_field(ui, &mut app.paper_price, "0.00", 140.0, th);
            });
        });
    }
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
    ui.add_space(6.0);
    let (btn_col, btn_txt, btn_fg) = if app.paper_side == Side::Buy {
        (th.p.buy, format!("Place paper BUY {}", base), Color32::from_rgb(10, 20, 18))
    } else {
        (th.p.sell, format!("Place paper SELL {}", base), Color32::WHITE)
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
    label(ui, &format!("OPEN POSITIONS ({})", app.paper.positions.len()), 10.0, true, th.p.text_faint);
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
                    ui.painter().rect_filled(tag_rect, CornerRadius::same(4), with_alpha(side_col, 0.18));
                    ui.painter().text(tag_rect.center(), Align2::CENTER_CENTER, if long { "LONG" } else { "SHORT" }, font(10.0, true), side_col);
                    label(ui, &format!("{}  {} @ {}", symbol_info(&pos.symbol).pair_label(), rchart_core::fmt_qty(pos.qty), fmt_price_auto(pos.entry)), 12.0, true, th.p.text);
                });
                ui.horizontal(|ui| {
                    label(ui, &format!("{}{:.2} ({}{:.2}%)", if pnl >= 0.0 { "+" } else { "" }, pnl, if pnl_pct >= 0.0 { "+" } else { "" }, pnl_pct), 12.0, true, pnl_col(pnl));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_small(ui, "Close", false, true, th).clicked() {
                            close_id = Some(pos.id);
                        }
                    });
                });
                if pos.stop_loss.is_some() || pos.take_profit.is_some() {
                    label(
                        ui,
                        &format!(
                            "SL {}   TP {}",
                            pos.stop_loss.map(fmt_price_auto).unwrap_or_else(|| "—".into()),
                            pos.take_profit.map(fmt_price_auto).unwrap_or_else(|| "—".into())
                        ),
                        10.5,
                        false,
                        th.p.text_muted,
                    );
                }
            });
        ui.add_space(5.0);
    }
    if let Some(id) = close_id {
        app.close_paper_position(id);
    }
    ui.add_space(6.0);

    // ---------------- pending orders
    label(ui, &format!("PENDING ORDERS ({})", app.paper.orders.len()), 10.0, true, th.p.text_faint);
    ui.add_space(4.0);
    let mut cancel_id: Option<u64> = None;
    if app.paper.orders.is_empty() {
        label(ui, "No pending orders.", 11.5, false, th.p.text_muted);
    }
    for o in app.paper.orders.clone() {
        let col = if o.side == Side::Buy { th.p.buy } else { th.p.sell };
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
                        &format!("{} {}  {}  @ {}", otype_name(o.order_type), side_name(o.side), rchart_core::fmt_qty(o.qty), fmt_price_auto(o.price)),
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
            app.mark_dirty();
            app.toast("Pending order cancelled");
        }
    }
    ui.add_space(6.0);

    // ---------------- history
    if !app.paper.history.is_empty() {
        label(ui, "RECENT FILLS", 10.0, true, th.p.text_faint);
        ui.add_space(4.0);
        let hist = &app.paper.history;
        for f in hist.iter().rev().take(8) {
            let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
            let side_col = if f.side == Side::Buy { th.p.buy } else { th.p.sell };
            ui.painter().text(pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER, format!("{} {} {} @ {}", f.kind.to_uppercase(), side_name(f.side), rchart_core::fmt_qty(f.qty), fmt_price_auto(f.price)), font(11.0, false), th.p.text);
            let (txt, col) = if f.pnl != 0.0 {
                (format!("{}{:.2}", if f.pnl > 0.0 { "+" } else { "" }, f.pnl), pnl_col(f.pnl))
            } else {
                (side_col_label(f.side, th).0, side_col_label(f.side, th).1)
            };
            ui.painter().text(pos2(rect.right(), rect.center().y), Align2::RIGHT_CENTER, txt, font(11.0, true), col);
            let _ = side_col;
        }
        ui.add_space(6.0);
    }

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if btn_small(ui, "Reset paper account", false, true, th).clicked() {
            app.reset_paper();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            label(ui, "Simulated funds only", 10.5, false, th.p.text_faint);
        });
    });
}

fn side_col_label(s: Side, th: &Theme) -> (String, Color32) {
    match s {
        Side::Buy => ("BUY".to_string(), th.p.buy),
        Side::Sell => ("SELL".to_string(), th.p.text_muted),
    }
}

// ---------------------------------------------------------------------------- floating drawing toolbar

pub fn drawing_toolbar(ctx: &Context, app: &mut App, geom: &Geom, data: &[Candle], area: egui::Rect) {
    if app.hide_drawings {
        return;
    }
    let Some(id) = app.selected else { return };
    let Some(d) = app.drawings.get(id) else { return };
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
    let est_w = 330.0;
    let mut x = (min_x + max_x) * 0.5 - est_w * 0.5;
    x = x.clamp(area.left() + 8.0, (area.right() - est_w - 8.0).max(area.left() + 8.0));
    let mut y = min_y - 46.0;
    if y < area.top() + 6.0 {
        y = max_y + 10.0;
    }
    y = y.clamp(area.top() + 6.0, (area.bottom() - 54.0).max(area.top() + 6.0));

    let th = app.th.clone();
    let palette = ["#4c8dff", "#ff9f43", "#f6465d", "#1fc7a0", "#b388ff", "#f7d154", "#22d3ee", "#e2e8f0"];
    let d_color = d.color.clone();
    let d_locked = d.locked;
    let d_kind = d.kind;
    let mut color_change: Option<&'static str> = None;
    let mut lock_toggle = false;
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
                .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(90) })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        for hexc in palette {
                            let sel = d_color.eq_ignore_ascii_case(hexc);
                            if swatch(ui, parse_color(hexc), sel, &th, 20.0).on_hover_text("Line colour").clicked() {
                                color_change = Some(hexc);
                            }
                        }
                        vsep(ui, &th, 26.0);
                        if icon_btn(ui, if d_locked { Icon::Lock } else { Icon::Unlock }, if d_locked { "Unlock drawing" } else { "Lock drawing" }, d_locked, true, &th, 26.0).clicked() {
                            lock_toggle = true;
                        }
                        if d_kind == DrawingKind::TextNote && btn_small(ui, "Edit text", false, true, &th).clicked() {
                            edit = true;
                        }
                        if icon_btn(ui, Icon::Save, "Duplicate drawing", false, true, &th, 26.0).clicked() {
                            dup = true;
                        }
                        if icon_btn(ui, Icon::Trash, "Delete drawing (Del)", false, true, &th, 26.0).clicked() {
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
                DrawingKind::ParallelChannel | DrawingKind::Rectangle | DrawingKind::Ellipse | DrawingKind::FibRetracement
            );
            d.fill_color = if filled { Some(format!("{}33", hexc.trim_start_matches('#'))) } else { None };
        }
        app.mark_dirty();
    }
    if lock_toggle {
        if let Some(d) = app.drawings.get_mut(id) {
            d.locked = !d.locked;
            let msg = if d.locked { "Drawing locked" } else { "Drawing unlocked" };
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
