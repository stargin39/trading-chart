//! Modal dialogs: symbol search, indicator picker, indicator settings, alerts,
//! text notes and keyboard shortcuts.

use crate::chart_input;
use crate::icons::{paint_icon, Icon};
use crate::state::App;
use crate::theme::{font, with_alpha, Theme};
use crate::widgets::{btn, btn_primary, btn_small, icon_btn, label, swatch, text_field};
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, Id, Key, Layout, Order, Rect, RichText, Sense, Stroke, Ui};
use rchart_core::{fmt_price, fmt_qty, AlertCondition, IndicatorCategory};
use rchart_data::{search_symbols, symbol_info};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dialog {
    None,
    Search,
    Indicators,
    IndicatorSettings(usize),
    Alert,
    TextNote,
    Shortcuts,
}

fn window_frame(th: &Theme) -> egui::Frame {
    egui::Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(16))
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(110),
        })
}

fn header(ui: &mut Ui, title: &str, th: &Theme, close: &mut bool) {
    ui.horizontal(|ui| {
        label(ui, title, 15.0, true, th.p.text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_btn(ui, Icon::Close, "Close (Esc)", false, true, th, 26.0).clicked() {
                *close = true;
            }
        });
    });
    ui.add_space(6.0);
}

fn dim_backdrop(ctx: &egui::Context) {
    let screen = ctx.screen_rect();
    egui::Area::new(Id::new("rchart-dim"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .interactable(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(0), Color32::from_black_alpha(96));
        });
}

/// Paint all dialogs; call once per frame before regular panels.
pub fn show(ctx: &egui::Context, app: &mut App) {
    if app.dialog == Dialog::None {
        return;
    }
    dim_backdrop(ctx);
    match app.dialog {
        Dialog::None => {}
        Dialog::Search => search_dialog(ctx, app),
        Dialog::Indicators => indicators_dialog(ctx, app),
        Dialog::IndicatorSettings(i) => indicator_settings_dialog(ctx, app, i),
        Dialog::Alert => alert_dialog(ctx, app),
        Dialog::TextNote => text_note_dialog(ctx, app),
        Dialog::Shortcuts => shortcuts_dialog(ctx, app),
    }
}

// ---------------------------------------------------------------------------- search

fn search_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    let mut chosen: Option<String> = None;
    let mut star_toggle: Option<String> = None;
    egui::Window::new("dlg_search")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -20.0])
        .fixed_size([440.0, 520.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, "Symbol Search", &th, &mut close);
            let resp = text_field(ui, &mut app.search_query, "Search symbol, e.g. BTC, ETH, SOL…", 400.0, &th);
            if app.search_autofocus {
                resp.request_focus();
                app.search_autofocus = false;
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.add_space(8.0);

            let q = app.search_query.trim().to_lowercase();
            let results: Vec<rchart_data::SymbolInfo> = if q.is_empty() {
                // favourites first, then the rest of the catalogue
                let mut v: Vec<_> = app.watchlist.iter().filter_map(|s| {
                    let i = symbol_info(s);
                    if rchart_data::catalog().iter().any(|c| c.symbol == i.symbol) { Some(i) } else { None }
                }).collect();
                for c in rchart_data::catalog() {
                    if !v.iter().any(|x| x.symbol == c.symbol) {
                        v.push(c);
                    }
                }
                v
            } else {
                search_symbols(&q)
            };
            if enter {
                if let Some(first) = results.first() {
                    chosen = Some(first.symbol.clone());
                }
            }
            if results.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| label(ui, "No symbols match your search", 13.0, false, th.p.text_muted));
            }
            let row_w = ui.available_width();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(420.0)
                .show(ui, |ui| {
                    let mut last_cat: Option<IndicatorCategory> = None;
                    let _ = &mut last_cat;
                    for info in &results {
                        let (rect, resp) = ui.allocate_exact_size(vec2(row_w, 44.0), Sense::click());
                        let hovered = resp.hovered();
                        if hovered {
                            ui.painter().rect_filled(rect, CornerRadius::same(6), th.p.hover);
                        }
                        let arrow = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(22.0, 22.0));
                        let star_area = Rect::from_min_max(pos2(rect.right() - 46.0, rect.top()), pos2(rect.right() - 32.0, rect.bottom()));
                        let watched = app.in_watchlist(&info.symbol);
                        paint_icon(
                            ui.painter(),
                            if watched { Icon::StarFilled } else { Icon::Star },
                            Rect::from_center_size(pos2(rect.right() - 32.0, rect.center().y), vec2(16.0, 16.0)),
                            if watched { th.p.warning } else { th.p.text_muted },
                            th.p.panel_alt,
                            1.3,
                        );
                        let _ = arrow;
                        let pcol = if info.symbol == app.symbol { th.p.accent } else { th.p.text };
                        ui.painter().text(pos2(rect.left() + 10.0, rect.top() + 13.0), Align2::LEFT_CENTER, info.pair_label(), font(13.0, true), pcol);
                        ui.painter().text(pos2(rect.left() + 10.0, rect.top() + 30.0), Align2::LEFT_CENTER, info.description.as_str(), font(11.0, false), th.p.text_muted);
                        if let Some(price) = app.symbol_price(&info.symbol) {
                            ui.painter().text(pos2(rect.right() - 60.0, rect.center().y), Align2::RIGHT_CENTER, fmt_price(price, info.price_decimals()), font(12.0, false), th.p.text_muted);
                        }
                        if resp.clicked() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                if star_area.contains(pos) {
                                    star_toggle = Some(info.symbol.clone());
                                } else {
                                    chosen = Some(info.symbol.clone());
                                }
                            }
                        }
                    }
                });
            // footer hint
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                label(ui, "Enter to open the first result  ·  ★ toggles watchlist", 10.5, false, th.p.text_faint);
            });
        });
    if let Some(s) = star_toggle {
        app.toggle_watch(&s);
    }
    if let Some(sym) = chosen {
        let tf = app.timeframe;
        app.apply_symbol(sym, tf);
        app.dialog = Dialog::None;
        app.search_query.clear();
    }
    if close {
        app.dialog = Dialog::None;
    }
}

// ---------------------------------------------------------------------------- indicators

fn indicators_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    let mut add: Option<String> = None;
    egui::Window::new("dlg_indicators")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -20.0])
        .fixed_size([450.0, 540.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, "Indicators", &th, &mut close);
            let resp = text_field(ui, &mut app.ind_query, "Search indicators…", 410.0, &th);
            let q = app.ind_query.trim().to_lowercase();
            ui.add_space(8.0);
            let defs = rchart_core::indicator_defs();
            let filtered: Vec<_> = defs
                .into_iter()
                .filter(|d| {
                    q.is_empty()
                        || d.name.to_lowercase().contains(&q)
                        || d.short_name.to_lowercase().contains(&q)
                        || d.id.to_lowercase().contains(&q)
                })
                .collect();
            if filtered.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| label(ui, "No indicators match", 13.0, false, th.p.text_muted));
            }
            let row_w = ui.available_width();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(430.0)
                .show(ui, |ui| {
                    let mut cat: Option<IndicatorCategory> = None;
                    for d in &filtered {
                        if cat != Some(d.category) {
                            cat = Some(d.category);
                            let cname = match d.category {
                                IndicatorCategory::Trend => "TREND",
                                IndicatorCategory::Momentum => "MOMENTUM",
                                IndicatorCategory::Volatility => "VOLATILITY",
                                IndicatorCategory::Volume => "VOLUME",
                            };
                            ui.add_space(6.0);
                            label(ui, cname, 10.0, true, th.p.text_faint);
                            ui.add_space(2.0);
                        }
                        let (rect, r) = ui.allocate_exact_size(vec2(row_w, 38.0), Sense::click());
                        if r.hovered() {
                            ui.painter().rect_filled(rect, CornerRadius::same(6), th.p.hover);
                        }
                        ui.painter().text(pos2(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, d.name.as_str(), font(13.0, true), th.p.text);
                        let tag = if d.overlay { "overlay" } else { "pane" };
                        ui.painter().text(pos2(rect.left() + 200.0, rect.center().y), Align2::LEFT_CENTER, d.short_name.as_str(), font(11.0, false), th.p.text_muted);
                        ui.painter().text(pos2(rect.right() - 40.0, rect.center().y), Align2::RIGHT_CENTER, tag, font(10.0, false), th.p.text_faint);
                        let plus = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(20.0, 20.0));
                        ui.painter().circle_stroke(plus.center(), 9.0, Stroke::new(1.3, if r.hovered() { th.p.accent } else { th.p.text_muted }));
                        paint_icon(ui.painter(), Icon::Plus, plus.shrink(4.0), if r.hovered() { th.p.accent } else { th.p.text_muted }, th.p.panel_alt, 1.4);
                        if r.clicked() {
                            add = Some(d.id.clone());
                        }
                    }
                });
            let _ = resp;
        });
    if let Some(id) = add {
        app.add_indicator(&id);
        app.dialog = Dialog::None;
        app.ind_query.clear();
    }
    if close {
        app.dialog = Dialog::None;
    }
}

// ---------------------------------------------------------------------------- indicator settings

fn indicator_settings_dialog(ctx: &egui::Context, app: &mut App, idx: usize) {
    if idx >= app.indicators.len() {
        app.dialog = Dialog::None;
        return;
    }
    let th = app.th.clone();
    let mut close = false;
    let mut remove = false;
    let def = app.indicators[idx].def.clone();
    let mut params = app.indicators[idx].params.clone();
    let mut colors = app.indicators[idx].colors.clone();
    if colors.len() < def.outputs.len() {
        colors.resize(def.outputs.len(), 0);
    }
    let mut visible = app.indicators[idx].visible;
    let mut changed = false;

    egui::Window::new("dlg_ind_settings")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -20.0])
        .fixed_size([360.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, &def.name, &th, &mut close);
            let mut shown = false;
            for ps in &def.params {
                shown = true;
                let v = params.entry(ps.key.clone()).or_insert(ps.default);
                ui.horizontal(|ui| {
                    label(ui, &format!("{} ({})", ps.label, ps.key), 12.0, false, th.p.text_muted);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let before = *v;
                        ui.add(
                            egui::DragValue::new(v)
                                .range(ps.min..=ps.max)
                                .speed(ps.step)
                                .max_decimals(if ps.integer { 0 } else { 4 }),
                        );
                        if ps.integer {
                            *v = v.round();
                        }
                        if (*v - before).abs() > 1e-12 {
                            changed = true;
                        }
                    });
                });
            }
            if !shown {
                label(ui, "This indicator has no adjustable parameters.", 12.0, false, th.p.text_muted);
            }
            ui.add_space(8.0);
            label(ui, "PLOT COLOURS", 10.0, true, th.p.text_faint);
            ui.add_space(4.0);
            for (oi, out) in def.outputs.iter().enumerate() {
                ui.horizontal(|ui| {
                    label(ui, out.label.as_str(), 12.0, false, th.p.text_muted);
                    ui.add_space(6.0);
                    for c in 0..8 {
                        let selected = colors[oi] == c;
                        if swatch(ui, th.indicator_color(c), selected, &th, 20.0).clicked() {
                            colors[oi] = c;
                            changed = true;
                        }
                    }
                });
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if btn_small(ui, if visible { "Hide on chart" } else { "Show on chart" }, false, true, &th).clicked() {
                    visible = !visible;
                    changed = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_small(ui, "Done", true, true, &th).clicked() {
                        close = true;
                    }
                    if btn_small(ui, "Remove", false, true, &th).clicked() {
                        remove = true;
                    }
                });
            });
        });

    if remove {
        app.remove_indicator(idx);
        app.dialog = Dialog::None;
        return;
    }
    if changed {
        let data = app.effective_candles_slice().to_vec();
        if let Some(inst) = app.indicators.get_mut(idx) {
            inst.params = params;
            inst.colors = colors;
            inst.visible = visible;
            inst.recompute(&data);
        }
        app.mark_dirty();
    }
    if close {
        app.dialog = Dialog::None;
    }
}

// ---------------------------------------------------------------------------- alert

fn alert_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    let mut create = false;
    let sym = app.symbol.clone();
    let dec = symbol_info(&sym).price_decimals();
    if app.alert_price_input.is_empty() {
        if let Some(p) = app.current_price() {
            app.alert_price_input = format!("{}", fmt_price(p, dec).replace(',', ""));
        }
    }
    egui::Window::new("dlg_alert")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -20.0])
        .fixed_size([380.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, "Create Alert", &th, &mut close);
            label(ui, &format!("{} — Bitcoin / USDT pair on Binance Spot", symbol_info(&sym).pair_label()), 12.0, false, th.p.text_muted);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                label(ui, "Condition", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("alert_cond")
                        .selected_text(app.alert_condition.label())
                        .width(170.0)
                        .show_ui(ui, |ui| {
                            for c in [
                                AlertCondition::Crossing,
                                AlertCondition::CrossingUp,
                                AlertCondition::CrossingDown,
                                AlertCondition::GreaterThan,
                                AlertCondition::LessThan,
                            ] {
                                ui.selectable_value(&mut app.alert_condition, c, c.label());
                            }
                        });
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                label(ui, "Price (USDT)", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.alert_price_input, "0.00", 160.0, &th);
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                label(ui, "Message", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.alert_message_input, "optional note", 180.0, &th);
                });
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                label(ui, "Alerts fire on live price ticks while RustChart is open.", 10.5, false, th.p.text_faint);
            });
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_primary(ui, "Create alert", th.p.accent, Color32::WHITE, 130.0, 30.0, true).clicked() {
                    create = true;
                }
                if btn(ui, "Cancel", false, true, &th).clicked() {
                    close = true;
                }
            });
        });
    if create {
        let price = crate::state::parse_num(&app.alert_price_input);
        match price {
            Some(p) if p > 0.0 => {
                let msg = app.alert_message_input.trim().to_string();
                if app.create_alert(sym.clone(), app.alert_condition, p, msg).is_some() {
                    app.toast(format!("Alert created for {} at {}", symbol_info(&sym).pair_label(), fmt_price(p, dec)));
                    app.alert_price_input.clear();
                    app.alert_message_input.clear();
                    app.dialog = Dialog::None;
                    app.right_tab = crate::state::RightTab::Alerts;
                }
            }
            _ => {
                app.toast_colored("Enter a valid alert price", th.p.down);
            }
        }
    }
    if close {
        app.dialog = Dialog::None;
    }
}

// ---------------------------------------------------------------------------- text note

fn text_note_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    let mut save = false;
    let title = if app.text_edit_id.is_some() { "Edit Note" } else { "Add Text Note" };
    egui::Window::new("dlg_text_note")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -20.0])
        .fixed_size([360.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, title, &th, &mut close);
            let resp = text_field(ui, &mut app.text_dialog_value, "Type your note…", 320.0, &th);
            if app.text_edit_id.is_none() && !resp.has_focus() && ui.memory(|m| m.focused().is_none()) {
                resp.request_focus();
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                save = true;
            }
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_primary(ui, "Save note", th.p.accent, Color32::WHITE, 110.0, 30.0, true).clicked() {
                    save = true;
                }
                if btn(ui, "Cancel", false, true, &th).clicked() {
                    close = true;
                }
            });
        });
    if save {
        chart_input::confirm_text_note(app);
        app.dialog = Dialog::None;
    }
    if close {
        app.dialog = Dialog::None;
        app.text_edit_id = None;
        if app.draft.as_ref().is_some_and(|d| d.kind == rchart_core::DrawingKind::TextNote) {
            app.draft = None;
        }
    }
}

// ---------------------------------------------------------------------------- shortcuts

fn shortcuts_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    egui::Window::new("dlg_shortcuts")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -20.0])
        .fixed_size([470.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, "Chart Settings & Shortcuts", &th, &mut close);
            label(ui, "CHART", 10.0, true, th.p.text_faint);
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if btn_small(ui, if app.show_grid { "✓ Grid" } else { "Grid" }, app.show_grid, true, &th).clicked() {
                    app.show_grid = !app.show_grid;
                    app.mark_dirty();
                }
                if btn_small(ui, if app.log_scale { "✓ Log scale" } else { "Log scale" }, app.log_scale, true, &th).clicked() {
                    app.log_scale = !app.log_scale;
                    app.frozen_range = None;
                    app.mark_dirty();
                }
                if btn_small(ui, if app.pct_scale { "✓ Percent" } else { "Percent" }, app.pct_scale, true, &th).clicked() {
                    app.pct_scale = !app.pct_scale;
                    app.mark_dirty();
                }
                if btn_small(ui, if app.show_last_price { "✓ Last price line" } else { "Last price line" }, app.show_last_price, true, &th).clicked() {
                    app.show_last_price = !app.show_last_price;
                    app.mark_dirty();
                }
                if btn_small(ui, "Auto-scale price", false, true, &th).clicked() {
                    app.frozen_range = None;
                    app.auto_scale = true;
                }
            });
            ui.add_space(12.0);
            label(ui, "KEYBOARD & MOUSE", 10.0, true, th.p.text_faint);
            ui.add_space(4.0);
            let rows: [(&str, &str); 16] = [
                ("Mouse wheel", "Zoom time axis around cursor"),
                ("Shift + wheel / drag", "Pan the chart · drag price axis to scale, time axis to zoom"),
                ("Esc", "Cancel drawing / deselect / back to cursor"),
                ("Delete / Backspace", "Delete selected drawing (if unlocked)"),
                ("Ctrl + Z  /  Ctrl + Shift + Z", "Undo / redo drawing changes"),
                ("Enter", "Finish a freehand brush drawing"),
                ("Home", "Reset view to the latest bars"),
                ("← / →", "Step one bar back / forward in replay mode"),
                ("Double-click a text note", "Edit its text"),
                ("Click … click", "Place 2-anchor drawings; 3 clicks for parallel channel"),
                ("Press … drag … release", "Place 2-anchor drawings and freehand brush"),
                ("Right-click chart", "Context menu (alerts, grid, log scale, clear drawings)"),
                ("Drag handle / body", "Resize or move the selected drawing"),
                ("Ctrl + S", "Save layout now (also auto-saved)"),
                ("F11", "Toggle fullscreen"),
                ("?", "Open this help"),
            ];
            egui::Grid::new("shortcut_grid").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
                for (k, v) in rows {
                    ui.label(RichText::new(k).font(font(12.0, true)).color(th.p.text));
                    ui.label(RichText::new(v).font(font(12.0, false)).color(th.p.text_muted));
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_primary(ui, "Got it", th.p.accent, Color32::WHITE, 90.0, 30.0, true).clicked() {
                    close = true;
                }
            });
        });
    let _ = (with_alpha, Icon::Help);
    if close {
        app.dialog = Dialog::None;
    }
}
