//! Left watchlist panel, laid out like a TradingView watchlist: sectioned by asset
//! class with compact Symbol / Last columns and round instrument badges.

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

const LAST_COL: f32 = 82.0;

fn glass(base: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha)
}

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

pub fn watchlist(ctx: &Context, app: &mut App) {
    let th = app.th.clone();
    let frame = Frame::new()
        .fill(glass(th.p.panel, 238))
        .stroke(Stroke::new(1.0, glass(th.p.border, 190)))
        .inner_margin(Margin::same(0));
    egui::SidePanel::right("rchart_watchlist")
        .default_width(224.0)
        .min_width(180.0)
        .max_width(280.0)
        .resizable(true)
        .frame(frame)
        .show(ctx, |ui| {
            // right hairline
            let full = ui.max_rect();
            ui.painter().line_segment(
                [
                    pos2(full.left() + 0.5, full.top()),
                    pos2(full.left() + 0.5, full.bottom()),
                ],
                Stroke::new(1.0, th.p.border),
            );

            // ---- header
            let w = ui.available_width();
            let (hr, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
            ui.painter().line_segment(
                [pos2(hr.left() + 12.0, hr.top() + 1.0), pos2(hr.left() + 52.0, hr.top() + 1.0)],
                Stroke::new(2.0, th.p.accent),
            );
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
            let (cr, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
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
                pos2(cr.right() - 12.0, cy),
                Align2::RIGHT_CENTER,
                "Last",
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
                        let (gr, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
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
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(w, 44.0), Sense::click());
                            let active = *sym == app.symbol;
                            let row_rect = rect.shrink2(vec2(5.0, 2.0));
                            if active {
                                ui.painter().rect_filled(row_rect, CornerRadius::same(7), glass(th.p.accent, 42));
                                ui.painter().rect_stroke(row_rect, CornerRadius::same(7), Stroke::new(1.0, glass(th.p.accent, 105)), egui::StrokeKind::Inside);
                                ui.painter().rect_filled(
                                    Rect::from_min_max(pos2(row_rect.left(), row_rect.top() + 8.0), pos2(row_rect.left() + 2.0, row_rect.bottom() - 8.0)),
                                    CornerRadius::same(2), th.p.accent,
                                );
                            } else if resp.hovered() {
                                ui.painter().rect_filled(row_rect, CornerRadius::same(7), glass(th.p.hover, 190));
                                ui.painter().rect_stroke(row_rect, CornerRadius::same(7), Stroke::new(1.0, glass(th.p.border, 150)), egui::StrokeKind::Inside);
                            }

                            // round instrument badge
                            paint_symbol_badge(
                                ui.painter(),
                                pos2(rect.left() + 21.0, rect.center().y),
                                11.0,
                                &info,
                            );

                            // Keep the ticker inside its own column; hide secondary text
                            // when the user narrows the watchlist.
                            let tick_col = if active { th.p.sel_text } else { th.p.text };
                            let compact = rect.width() < 252.0;
                            let ticker_left = rect.left() + if compact { 34.0 } else { 39.0 };
                            let ticker_right = rect.right() - LAST_COL - 12.0;
                            let ticker_width = (ticker_right - ticker_left).max(24.0);
                            let ticker = truncate_to_width(
                                ui.painter(),
                                info.ticker(),
                                font(12.5, active),
                                ticker_width,
                            );
                            ui.painter().text(
                                pos2(
                                    ticker_left,
                                    rect.center().y + if compact { 0.0 } else { -6.0 },
                                ),
                                Align2::LEFT_CENTER,
                                ticker,
                                font(12.5, active),
                                tick_col,
                            );
                            if !compact {
                                let desc_w = (ticker_right - ticker_left).max(24.0);
                                let desc = truncate_to_width(
                                    ui.painter(),
                                    &info.description,
                                    font(9.5, false),
                                    desc_w,
                                );
                                ui.painter().text(
                                    pos2(ticker_left, rect.center().y + 9.0),
                                    Align2::LEFT_CENTER,
                                    desc,
                                    font(9.5, false),
                                    th.p.text_faint,
                                );
                            }

                            // last price
                            let price_txt = last
                                .map(|v| fmt_price(v, info.price_decimals()))
                                .unwrap_or_else(|| "—".to_string());
                            // The price column is `LAST_COL` wide and ends 12px
                            // from the row edge; clamp the text to that budget so
                            // a long price cannot run over the ticker text.
                            let price_txt = truncate_to_width(
                                ui.painter(),
                                &price_txt,
                                font(12.0, false),
                                LAST_COL - 2.0,
                            );
                            ui.painter().text(
                                pos2(rect.right() - 13.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                price_txt,
                                font(11.5, true),
                                if active { th.p.sel_text } else if t.map(|v| v.change_pct >= 0.0).unwrap_or(false) { th.p.up } else { th.p.text },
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
                format!("{} instruments  ·  Public data", app.watchlist.len()),
                font(10.0, false),
                th.p.text_faint,
            );
        });
}

#[allow(dead_code)]
fn unused_guard(_p: &egui::Painter, _c: Color32) {
    let _ = paint_icon;
}

/// Compact watchlist content embedded at the top of the right trading dock.
pub fn watchlist_compact(ui: &mut egui::Ui, app: &mut App, th: &Theme) {
    if app.in_backtest() {
        Frame::new()
            .fill(glass(th.p.panel_alt, 185))
            .stroke(Stroke::new(1.0, glass(th.p.border, 180)))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Live prices are hidden during a backtest.").color(th.p.text_muted));
            });
        return;
    }

    Frame::new()
        .fill(glass(th.p.panel, 226))
        .stroke(Stroke::new(1.0, glass(th.p.border, 205)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("WATCHLIST").font(font(10.5, true)).color(th.p.text_faint));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let add = ui.small_button("+").on_hover_text("Add symbol");
                    if add.clicked() {
                        app.dialog = Dialog::Search;
                        app.search_autofocus = true;
                        app.search_query.clear();
                        app.search_class = "all".to_string();
                    }
                });
            });
            ui.add_space(6.0);

            Frame::new()
                .fill(glass(th.p.panel_alt, 190))
                .stroke(Stroke::new(1.0, glass(th.p.border, 190)))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(9, 6))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.watch_filter)
                            .hint_text("Filter symbols...")
                            .desired_width(f32::INFINITY)
                            .frame(false),
                    );
                });

            ui.add_space(6.0);
            let query = app.watch_filter.trim().to_ascii_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("right_watchlist_compact")
                .max_height(210.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let symbols = app.watchlist.clone();
                    if symbols.is_empty() {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Watchlist is empty").color(th.p.text_muted));
                    }
                    for symbol in symbols {
                        let info = symbol_info(&symbol);
                        if !query.is_empty()
                            && !info.symbol.to_ascii_lowercase().contains(&query)
                            && !info.ticker().to_ascii_lowercase().contains(&query)
                            && !info.display.to_ascii_lowercase().contains(&query)
                        {
                            continue;
                        }
                        let ticker = app.tickers.get(&symbol);
                        let price = ticker.map(|t| t.last).filter(|p| *p > 0.0);
                        let change = ticker.map(|t| t.change_pct).unwrap_or(0.0);
                        let selected = app.symbol.eq_ignore_ascii_case(&symbol);
                        let row = Frame::new()
                            .fill(if selected { glass(th.p.accent, 38) } else { glass(th.p.panel_alt, 105) })
                            .stroke(Stroke::new(1.0, if selected { glass(th.p.accent, 105) } else { glass(th.p.border, 115) }))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                let row_width = ui.available_width();
                                ui.set_min_width(row_width);
                                ui.horizontal(|ui| {
                                    let response = ui.selectable_label(
                                        selected,
                                        egui::RichText::new(info.ticker()).size(11.5).strong(),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if let Some(price) = price {
                                            let color = if change >= 0.0 { th.p.up } else { th.p.down };
                                            ui.label(egui::RichText::new(format!("{:+.2}%", change)).size(9.5).color(color));
                                            ui.add_space(5.0);
                                            ui.label(egui::RichText::new(rchart_core::fmt_price(price, info.price_decimals())).size(10.5).strong().color(th.p.text));
                                        } else {
                                            ui.label(egui::RichText::new("--").size(10.0).color(th.p.text_faint));
                                        }
                                    });
                                    response
                                }).inner
                            });
                        if row.inner.clicked() {
                            let timeframe = app.timeframe;
                            app.apply_symbol(symbol, timeframe);
                        }
                        ui.add_space(3.0);
                    }
                });
        });
}
