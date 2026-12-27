//! Left watchlist panel, laid out like a TradingView watchlist: sectioned by asset
//! class with Symbol / Last / Chg / Chg% columns and round instrument badges.

use crate::dialogs::Dialog;
use crate::icons::{paint_icon, Icon};
use crate::state::App;
use crate::theme::{font, Theme};
use crate::widgets::{icon_btn, paint_symbol_badge, truncate_to_width};
use egui::{
    pos2, vec2, Align2, Color32, Context, CornerRadius, Frame, Margin, Rect, Sense, Stroke,
};
use rchart_core::fmt_price;
use rchart_data::{class_order, symbol_info};

const LAST_COL: f32 = 88.0;
const CHG_COL: f32 = 46.0;
const PCT_COL: f32 = 6.0;

fn empty_note(ui: &mut egui::Ui, th: &Theme, text: &str) {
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

fn fmt_change(v: f64, dec: usize) -> String {
    let d = dec.min(6);
    if v > 0.0 {
        format!("+{}", fmt_price(v, d))
    } else if v < 0.0 {
        format!("-{}", fmt_price(-v, d))
    } else {
        fmt_price(0.0, d)
    }
}

pub fn watchlist(ctx: &Context, app: &mut App) {
    let th = app.th.clone();
    let frame = Frame::new().fill(th.p.panel).inner_margin(Margin::same(0));
    egui::SidePanel::left("rchart_watchlist")
        .default_width(220.0)
        .min_width(185.0)
        .max_width(320.0)
        .resizable(true)
        .frame(frame)
        .show(ctx, |ui| {
            // right hairline
            let full = ui.max_rect();
            ui.painter().line_segment(
                [
                    pos2(full.right() - 0.5, full.top()),
                    pos2(full.right() - 0.5, full.bottom()),
                ],
                Stroke::new(1.0, th.p.border),
            );

            // ---- header
            let w = ui.available_width();
            let (hr, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
            ui.painter().text(
                pos2(hr.left() + 12.0, hr.center().y),
                Align2::LEFT_CENTER,
                "Watchlist",
                font(14.0, true),
                th.p.text,
            );
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(Rect::from_min_max(
                    pos2(hr.right() - 36.0, hr.top() + 5.0),
                    pos2(hr.right() - 4.0, hr.bottom() - 5.0),
                )),
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_btn(
                            ui,
                            Icon::Plus,
                            "Add symbol to watchlist (symbol search)",
                            false,
                            true,
                            &th,
                            28.0,
                        )
                        .on_hover_text("Add symbol — open symbol search")
                        .clicked()
                        {
                            app.dialog = Dialog::Search;
                            app.search_autofocus = true;
                            app.search_query.clear();
                            app.search_class = "all".to_string();
                        }
                    });
                },
            );

            // ---- column header
            let (cr, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
            let cy = cr.center().y;
            let hf = font(10.5, false);
            ui.painter().text(
                pos2(cr.left() + 12.0, cy),
                Align2::LEFT_CENTER,
                "Symbol",
                hf.clone(),
                th.p.text_muted,
            );
            ui.painter().text(
                pos2(cr.right() - LAST_COL, cy),
                Align2::RIGHT_CENTER,
                "Last",
                hf.clone(),
                th.p.text_muted,
            );
            ui.painter().text(
                pos2(cr.right() - CHG_COL, cy),
                Align2::RIGHT_CENTER,
                "Chg",
                hf.clone(),
                th.p.text_muted,
            );
            ui.painter().text(
                pos2(cr.right() - PCT_COL, cy),
                Align2::RIGHT_CENTER,
                "Chg%",
                hf,
                th.p.text_muted,
            );
            let (sep, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
            ui.painter()
                .rect_filled(sep, CornerRadius::same(0), th.p.border);

            // ---- filter
            let q = app.watch_filter.trim().to_lowercase();
            let items: Vec<String> = app
                .watchlist
                .iter()
                .filter(|s| {
                    if q.is_empty() {
                        return true;
                    }
                    let info = symbol_info(s);
                    info.symbol.to_lowercase().contains(&q)
                        || info.ticker().to_lowercase().contains(&q)
                        || info.base.to_lowercase().contains(&q)
                        || info.display.to_lowercase().contains(&q)
                        || info.description.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();

            if items.is_empty() {
                empty_note(ui, &th, "No symbols match your search.");
                return;
            }

            // ---- group by asset class in terminal order
            let mut classes: Vec<String> = items.iter().map(|s| symbol_info(s).class).collect();
            classes.sort_by_key(|c| class_order(c));
            classes.dedup();

            let mut open: Option<String> = None;
            let mut remove: Option<String> = None;
            let mut alert: Option<(String, f64)> = None;

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let w = ui.available_width();
                    for class in &classes {
                        let members: Vec<&String> = items
                            .iter()
                            .filter(|s| &symbol_info(s).class == class)
                            .collect();
                        let heading = symbol_info(members[0]).class_heading();
                        let (gr, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
                        crate::widgets::paint_chevron_down(
                            ui.painter(),
                            pos2(gr.left() + 13.0, gr.center().y + 1.0),
                            3.6,
                            th.p.text_muted,
                            1.3,
                        );
                        ui.painter().text(
                            pos2(gr.left() + 22.0, gr.center().y + 1.0),
                            Align2::LEFT_CENTER,
                            heading,
                            font(10.5, true),
                            th.p.text_muted,
                        );

                        for sym in members {
                            let info = symbol_info(sym);
                            let t = app.tickers.get(sym);
                            let last = t.map(|t| t.last).filter(|v| *v > 0.0);
                            let change = t.map(|t| t.change_pct);
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(w, 40.0), Sense::click());
                            let active = *sym == app.symbol;
                            if active {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(0),
                                    th.p.selected,
                                );
                            } else if resp.hovered() {
                                ui.painter()
                                    .rect_filled(rect, CornerRadius::same(0), th.p.hover);
                            }

                            // round instrument badge
                            paint_symbol_badge(
                                ui.painter(),
                                pos2(rect.left() + 21.0, rect.center().y),
                                11.0,
                                &info,
                            );

                            // ticker + muted description
                            let tick_col = if active { th.p.sel_text } else { th.p.text };
                            ui.painter().text(
                                pos2(rect.left() + 39.0, rect.top() + 14.0),
                                Align2::LEFT_CENTER,
                                info.ticker(),
                                font(12.5, active),
                                tick_col,
                            );
                            let desc_w = (rect.width() - LAST_COL - 39.0 - 8.0).max(30.0);
                            let desc = truncate_to_width(
                                ui.painter(),
                                &info.description,
                                font(10.0, false),
                                desc_w,
                            );
                            ui.painter().text(
                                pos2(rect.left() + 39.0, rect.top() + 28.0),
                                Align2::LEFT_CENTER,
                                desc,
                                font(10.0, false),
                                if active {
                                    th.p.text_muted
                                } else {
                                    th.p.text_faint
                                },
                            );

                            // last price
                            let price_txt = last
                                .map(|v| fmt_price(v, info.price_decimals()))
                                .unwrap_or_else(|| "—".to_string());
                            ui.painter().text(
                                pos2(rect.right() - LAST_COL, rect.center().y),
                                Align2::RIGHT_CENTER,
                                price_txt,
                                font(12.0, false),
                                if active { th.p.sel_text } else { th.p.text },
                            );

                            // change and change percent (coloured like the terminal candles)
                            let (chg_txt, pct_txt, change_col) = match (last, change) {
                                (Some(price), Some(c)) => {
                                    let prev = if (1.0 + c / 100.0).abs() > 1e-9 {
                                        price / (1.0 + c / 100.0)
                                    } else {
                                        price
                                    };
                                    let diff = price - prev;
                                    (
                                        fmt_change(diff, info.price_decimals()),
                                        format!(
                                            "{}{:.2}%",
                                            if c >= 0.0 { "+" } else { "-" },
                                            c.abs()
                                        ),
                                        if c > 0.0 {
                                            th.p.up
                                        } else if c < 0.0 {
                                            th.p.down
                                        } else {
                                            th.p.text
                                        },
                                    )
                                }
                                _ => ("—".to_string(), "—".to_string(), th.p.text_faint),
                            };
                            ui.painter().text(
                                pos2(rect.right() - CHG_COL, rect.center().y),
                                Align2::RIGHT_CENTER,
                                chg_txt,
                                font(11.5, false),
                                change_col,
                            );
                            ui.painter().text(
                                pos2(rect.right() - PCT_COL, rect.center().y),
                                Align2::RIGHT_CENTER,
                                pct_txt,
                                font(11.5, false),
                                change_col,
                            );

                            if resp.clicked() {
                                open = Some(sym.clone());
                            }
                            let s2 = sym.clone();
                            resp.context_menu(|ui| {
                                if ui.button("Open chart").clicked() {
                                    open = Some(s2.clone());
                                    ui.close_menu();
                                }
                                if ui.button("Add alert at last price").clicked() {
                                    if let Some(price) = last {
                                        alert = Some((s2.clone(), price));
                                    }
                                    ui.close_menu();
                                }
                                if ui.button("Remove from watchlist").clicked() {
                                    remove = Some(s2.clone());
                                    ui.close_menu();
                                }
                            });
                        }
                    }
                    ui.add_space(6.0);
                });

            if let Some(s) = open {
                let tf = app.timeframe;
                app.apply_symbol(s, tf);
            }
            if let Some(s) = remove {
                app.toggle_watch(&s);
            }
            if let Some((s, price)) = alert {
                let dec = symbol_info(&s).price_decimals();
                app.alert_price_input = fmt_price(price, dec).replace(',', "");
                app.alert_message_input.clear();
                app.alert_condition = rchart_core::AlertCondition::Crossing;
                app.dialog = Dialog::Alert;
            }

            // ---- footer
            let (fr, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
            ui.painter().line_segment(
                [
                    pos2(fr.left(), fr.top() + 0.5),
                    pos2(fr.right(), fr.top() + 0.5),
                ],
                Stroke::new(1.0, th.p.border),
            );
            ui.painter().text(
                pos2(fr.left() + 11.0, fr.center().y + 1.0),
                Align2::LEFT_CENTER,
                format!(
                    "Data by Biquote & Binance  ·  {} symbols",
                    app.watchlist.len()
                ),
                font(10.0, false),
                th.p.text_faint,
            );
        });
}

#[allow(dead_code)]
fn unused_guard(_p: &egui::Painter, _c: Color32) {
    let _ = paint_icon;
}
