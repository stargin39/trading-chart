//! Left watchlist panel (TradingView-style) with sparklines and filtering.

use crate::dialogs::Dialog;
use crate::icons::{paint_icon, Icon};
use crate::state::App;
use crate::theme::{font, with_alpha, Theme};
use crate::widgets::icon_btn;
use egui::{
    pos2, vec2, Align2, Color32, Context, CornerRadius, Frame, Margin, Rect, Sense, Shape, Stroke,
};
use rchart_core::{fmt_price, Candle};
use rchart_data::symbol_info;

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

fn sparkline(p: &egui::Painter, rect: Rect, candles: &[Candle], color: Color32) {
    if candles.len() < 2 {
        let mid = rect.center();
        p.line_segment(
            [pos2(rect.left(), mid.y), pos2(rect.right(), mid.y)],
            Stroke::new(1.0, color),
        );
        return;
    }
    let slice = if candles.len() > 100 {
        &candles[candles.len() - 100..]
    } else {
        candles
    };
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for c in slice {
        lo = lo.min(c.low);
        hi = hi.max(c.high);
    }
    if !lo.is_finite() || !hi.is_finite() || hi <= lo {
        let mid = rect.center();
        p.line_segment(
            [pos2(rect.left(), mid.y), pos2(rect.right(), mid.y)],
            Stroke::new(1.0, color),
        );
        return;
    }
    let n = slice.len();
    let pts: Vec<egui::Pos2> = slice
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let x = rect.left() + (i as f32 / (n - 1) as f32) * rect.width();
            let t = ((c.high - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
            pos2(x, rect.bottom() - t * rect.height())
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(1.1, color)));
}

pub fn watchlist(ctx: &Context, app: &mut App) {
    let th = app.th.clone();
    let frame = Frame::new()
        .fill(th.p.panel)
        .stroke(Stroke::new(1.0, th.p.border))
        .inner_margin(Margin::same(0));
    egui::SidePanel::left("rchart_watchlist")
        .exact_width(272.0)
        .resizable(false)
        .frame(frame)
        .show(ctx, |ui| {
            let w = ui.available_width();
            let (hr, _) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
            ui.painter().text(
                pos2(hr.left() + 10.0, hr.center().y),
                Align2::LEFT_CENTER,
                "Watchlist",
                font(13.0, true),
                th.p.text,
            );
            let plus = Rect::from_center_size(pos2(hr.right() - 17.0, hr.center().y), vec2(24.0, 24.0));
            let pres = ui.interact(plus, ui.id().with("wl_add"), Sense::click());
            let bg = if pres.hovered() { th.p.hover } else { th.p.panel };
            ui.painter().rect_filled(plus, CornerRadius::same(5), bg);
            paint_icon(
                ui.painter(),
                Icon::Plus,
                plus.shrink(6.0),
                th.p.text_muted,
                th.p.panel,
                1.4,
            );
            if pres.clicked() {
                app.dialog = Dialog::Search;
                app.search_autofocus = true;
                app.search_query.clear();
            }

            ui.add_space(2.0);
            let search = ui.add(
                egui::TextEdit::singleline(&mut app.watch_filter)
                    .hint_text("Search symbols")
                    .font(font(12.0, false))
                    .desired_width(w - 16.0),
            );
            let _ = search;
            ui.add_space(4.0);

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
                        || info.base.to_lowercase().contains(&q)
                        || info.display.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();

            if items.is_empty() {
                empty_note(ui, &th, "No symbols match your search.");
                return;
            }

            let mut open: Option<String> = None;
            let mut remove: Option<String> = None;
            let mut alert: Option<(String, f64)> = None;

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let w = ui.available_width();
                    for sym in &items {
                        let info = symbol_info(sym);
                        let t = app.tickers.get(sym);
                        let last = t.map(|t| t.last).filter(|v| *v > 0.0);
                        let change = t.map(|t| t.change_pct);
                        let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
                        let active = *sym == app.symbol;
                        if active {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(4), with_alpha(th.p.accent, 0.14));
                            ui.painter().rect_filled(
                                Rect::from_min_size(rect.min, vec2(2.5, rect.height())),
                                CornerRadius::same(1),
                                th.p.accent,
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, CornerRadius::same(4), th.p.hover);
                        }

                        let col = match change {
                            Some(c) if c >= 0.0 => th.p.up,
                            Some(_) => th.p.down,
                            None => th.p.text_muted,
                        };
                        let candles = app.watch_candles.get(sym).cloned().unwrap_or_default();
                        sparkline(
                            ui.painter(),
                            Rect::from_min_max(
                                pos2(rect.left() + 96.0, rect.top() + 7.0),
                                pos2(rect.left() + 154.0, rect.bottom() - 7.0),
                            ),
                            &candles,
                            col,
                        );

                        let base_g = ui
                            .painter()
                            .layout_no_wrap(info.base.clone(), font(12.5, active), th.p.text);
                        ui.painter().text(
                            pos2(rect.left() + 8.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            info.base.clone(),
                            font(12.5, active),
                            th.p.text,
                        );
                        ui.painter().text(
                            pos2(rect.left() + 8.0 + base_g.size().x + 2.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            format!("/{}", info.quote),
                            font(9.0, false),
                            th.p.text_faint,
                        );

                        let price_txt = last
                            .map(|v| fmt_price(v, info.price_decimals()))
                            .unwrap_or_else(|| "—".to_string());
                        ui.painter().text(
                            pos2(rect.right() - 46.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            price_txt,
                            font(11.5, false),
                            th.p.text,
                        );

                        let (change_txt, change_col) = match change {
                            Some(c) if t.is_some() => (
                                format!("{}{:.2}%", if c >= 0.0 { "+" } else { "" }, c),
                                if c >= 0.0 { th.p.up } else { th.p.down },
                            ),
                            _ => ("—".to_string(), th.p.text_faint),
                        };
                        ui.painter().text(
                            pos2(rect.right() - 2.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            change_txt,
                            font(11.0, false),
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
                let _ = s;
            }

            ui.add_space(2.0);
            let (fr, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
            ui.painter().text(
                pos2(fr.left() + 8.0, fr.center().y),
                Align2::LEFT_CENTER,
                "Binance Spot · 24h",
                font(10.0, false),
                th.p.text_faint,
            );
        });
}