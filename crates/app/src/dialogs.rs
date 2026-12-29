//! Modal dialogs: symbol search, indicator picker, indicator settings, alerts,
//! text notes and keyboard shortcuts.

use crate::chart_input;
use crate::icons::{paint_icon, Icon};
use crate::state::App;
use crate::theme::{font, with_alpha, Theme, ThemeMode};
use crate::widgets::{
    btn, btn_primary, btn_small, hsep, icon_btn, label, paint_symbol_badge, swatch, text_btn,
    text_field, truncate_to_width,
};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, Frame, Id, Key, Layout, Margin, Order, Rect,
    RichText, Sense, Stroke, Ui,
};
use rchart_core::{fmt_price, fmt_qty, fmt_utc_datetime, AlertCondition, IndicatorCategory};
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
    Workspace,
    Backtest,
    StrategyLab,
    RiskCalculator,
    Alerts,
    ToolSettings,
    OrderTicket,
    BrokerRegister,
}

fn window_frame(th: &Theme) -> egui::Frame {
    egui::Frame::new()
        .fill(th.p.panel_alt)
        .stroke(Stroke::new(1.0, th.p.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(14))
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

fn dim_backdrop(ctx: &egui::Context, app: &App) {
    let screen = ctx.screen_rect();
    // Frosted-glass backdrop. The backdrop lives in the Middle layer (above
    // panels/chart, below Foreground dialog windows) so the dialog itself stays
    // bright. The tint is deliberately light: if GL blur is unavailable we must
    // never fall back to a heavy dark scrim, only a subtle frosted wash.
    let p = &app.th.p;
    let (tint, fallback) = if app.th.mode == ThemeMode::Dark {
        (
            [0.07, 0.08, 0.11, 0.22],
            Color32::from_rgba_unmultiplied(15, 18, 26, 150),
        )
    } else {
        (
            [0.94, 0.95, 0.98, 0.20],
            Color32::from_rgba_unmultiplied(240, 242, 248, 120),
        )
    };
    app.backdrop.paint(ctx, screen, tint, fallback);
}

/// Paint all dialogs; call once per frame before regular panels.
pub fn show(ctx: &egui::Context, app: &mut App) {
    if app.dialog == Dialog::None {
        return;
    }
    dim_backdrop(ctx, app);
    match app.dialog {
        Dialog::None => {}
        Dialog::Search => search_dialog(ctx, app),
        Dialog::Indicators => indicators_dialog(ctx, app),
        Dialog::IndicatorSettings(i) => indicator_settings_dialog(ctx, app, i),
        Dialog::Alert => alert_dialog(ctx, app),
        Dialog::TextNote => text_note_dialog(ctx, app),
        Dialog::Shortcuts => shortcuts_dialog(ctx, app),
        Dialog::Workspace => workspace_dialog(ctx, app),
        Dialog::Backtest => backtest_dialog(ctx, app, false),
        Dialog::StrategyLab => {
            std::mem::swap(&mut app.backtest_ui, &mut app.strategy_lab_ui);
            backtest_dialog(ctx, app, true);
            std::mem::swap(&mut app.backtest_ui, &mut app.strategy_lab_ui);
        }
        Dialog::RiskCalculator => risk_calculator_dialog(ctx, app),
        Dialog::Alerts => alerts_dialog(ctx, app),
        Dialog::ToolSettings => tool_settings_dialog(ctx, app),
        Dialog::OrderTicket => order_ticket_dialog(ctx, app),
        Dialog::BrokerRegister => broker_register_dialog(ctx, app),
    }
}

fn order_ticket_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    egui::Window::new("Order ticket")
        .id(egui::Id::new("order_ticket_window"))
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .default_size([520.0, 760.0])
        .min_size([420.0, 480.0])
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, if app.broker_order_route { "New Order · OANDA Practice" } else { "New Order · Paper Account" }, &th, &mut close);
            ui.label(
                RichText::new(if app.broker_order_route { "Orders are sent to your connected OANDA Practice account. Live execution is disabled." } else { "This ticket sends simulated orders to the selected Paper account." })
                    .size(10.5)
                    .color(th.p.text_muted),
            );
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| crate::sidebar::paper_order_ticket(ui, app, &th));
        });
    if close {
        app.dialog = Dialog::None;
    }
}

fn broker_register_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    let mut connect = false;
    let id = |key: &str| Id::new(("broker_register", key));
    let mut provider = ctx.data(|d| d.get_temp::<String>(id("provider")).unwrap_or_else(|| "MetaTrader 5".into()));
    let mut server = ctx.data(|d| d.get_temp::<String>(id("server")).unwrap_or_default());
    let mut login = ctx.data(|d| d.get_temp::<String>(id("login")).unwrap_or_default());
    let mut password = ctx.data(|d| d.get_temp::<String>(id("password")).unwrap_or_default());
    let mut account_id = ctx.data(|d| d.get_temp::<String>(id("account_id")).unwrap_or_default());
    let mut token = ctx.data(|d| d.get_temp::<String>(id("token")).unwrap_or_default());
    let mut practice = ctx.data(|d| d.get_temp::<bool>(id("practice")).unwrap_or(true));

    egui::Window::new("Register broker")
        .id(Id::new("broker_register_dialog"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size([480.0, 0.0])
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, "Register a trading account", &th, &mut close);
            label(ui, "BROKER / PLATFORM", 9.5, true, th.p.text_faint);
            egui::ComboBox::from_id_salt("register_broker_provider")
                .selected_text(&provider)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for name in ["MetaTrader 5", "cTrader", "OANDA v20", "FIX connection"] {
                        ui.selectable_value(&mut provider, name.to_string(), name);
                    }
                });
            ui.add_space(9.0);
            if provider == "OANDA v20" {
                label(ui, "ENVIRONMENT", 9.5, true, th.p.text_faint);
                ui.horizontal(|ui| {
                    if btn_small(ui, "Practice / Demo", practice, true, &th).clicked() {
                        practice = true;
                    }
                    if btn_small(ui, "Live · data only", !practice, true, &th).clicked() {
                        practice = false;
                    }
                });
                ui.add_space(7.0);
                label(ui, "ACCOUNT ID", 9.5, true, th.p.text_faint);
                ui.add(egui::TextEdit::singleline(&mut account_id).desired_width(f32::INFINITY).hint_text("OANDA account ID"));
                ui.add_space(6.0);
                label(ui, "API ACCESS TOKEN", 9.5, true, th.p.text_faint);
                ui.add(egui::TextEdit::singleline(&mut token).password(true).desired_width(f32::INFINITY).hint_text("Paste API token"));
                label(ui, "OANDA authenticates with an API token, not a username/password.", 9.5, false, th.p.text_muted);
                if !practice {
                    label(ui, "Live connection is read-only in this build. Order execution is disabled.", 9.5, false, th.p.warning);
                }
            } else {
                label(ui, "TRADING SERVER", 9.5, true, th.p.text_faint);
                ui.add(egui::TextEdit::singleline(&mut server).desired_width(f32::INFINITY).hint_text("Broker server name"));
                ui.add_space(6.0);
                label(ui, "LOGIN / ACCOUNT NUMBER", 9.5, true, th.p.text_faint);
                ui.add(egui::TextEdit::singleline(&mut login).desired_width(f32::INFINITY).hint_text("Trading account login"));
                ui.add_space(6.0);
                label(ui, "PASSWORD", 9.5, true, th.p.text_faint);
                ui.add(egui::TextEdit::singleline(&mut password).password(true).desired_width(f32::INFINITY).hint_text("Trading password"));
                ui.add_space(5.0);
                label(ui, "Connection adapter unavailable in this build. Credentials are not sent or saved for this platform.", 9.5, false, th.p.warning);
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                label(ui, "Credentials are masked while typing.", 9.0, false, th.p.text_faint);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_primary(ui, "Connect", th.p.accent, Color32::WHITE, 100.0, 30.0, provider == "OANDA v20").clicked() {
                        connect = true;
                    }
                    if btn(ui, "Cancel", false, true, &th).clicked() { close = true; }
                });
            });
        });

    ctx.data_mut(|d| {
        d.insert_temp(id("provider"), provider.clone());
        d.insert_temp(id("server"), server);
        d.insert_temp(id("login"), login);
        d.insert_temp(id("password"), password);
        d.insert_temp(id("account_id"), account_id.clone());
        d.insert_temp(id("token"), token.clone());
        d.insert_temp(id("practice"), practice);
    });
    if connect {
        app.broker_account_id = account_id;
        app.broker_token_input = token;
        app.broker_practice = practice;
        app.broker_connect();
        app.dialog = Dialog::None;
        ctx.data_mut(|d| {
            d.remove::<String>(id("password"));
            d.remove::<String>(id("token"));
        });
    }
    if close {
        app.dialog = Dialog::None;
        ctx.data_mut(|d| {
            d.remove::<String>(id("password"));
            d.remove::<String>(id("token"));
        });
    }
}

fn alerts_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    egui::Window::new("Alerts")
        .id(egui::Id::new("alerts_window"))
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .default_size([390.0, 560.0])
        .min_width(330.0)
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, "Alerts & recent triggers", &th, &mut close);
            let (mut sound_enabled, mut sound_volume) = crate::sounds::get_preferences();
            let mut sound_settings_changed = false;
            ui.horizontal(|ui| {
                sound_settings_changed |= ui.checkbox(&mut sound_enabled, "Alert sounds").changed();
                ui.label(RichText::new("Enable / disable").size(10.0).color(th.p.text_muted));
            });
            ui.horizontal(|ui| {
                label(ui, "Volume", 10.5, true, th.p.text_muted);
                sound_settings_changed |= ui.add(egui::Slider::new(&mut sound_volume, 0.0..=1.0)
                    .show_value(true).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)))
                    .changed();
            });
            if sound_settings_changed {
                crate::sounds::set_preferences(sound_enabled, sound_volume);
            }
            ui.horizontal_wrapped(|ui| {
                label(ui, "Sound test", 10.5, true, th.p.text_muted);
                for (title, sound) in [
                    ("Price", crate::sounds::SoundKind::PriceAlert),
                    ("Drawing", crate::sounds::SoundKind::DrawingAlert),
                    ("Fill", crate::sounds::SoundKind::OrderFilled),
                    ("TP", crate::sounds::SoundKind::TakeProfit),
                    ("SL", crate::sounds::SoundKind::StopLoss),
                    ("Close", crate::sounds::SoundKind::PositionClosed),
                ] {
                    if ui.small_button(title).on_hover_text(format!("Preview {title} sound")).clicked() {
                        crate::sounds::preview(sound);
                    }
                }
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| crate::sidebar::alerts_tab(ui, app, &th));
        });
    if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.dialog = Dialog::None;
    }
}

fn risk_calculator_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    egui::Window::new("Risk calculator")
        .id(egui::Id::new("risk_calculator_window"))
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .default_size([480.0, 520.0])
        .min_width(410.0)
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            header(ui, "Risk & position size", &th, &mut close);
            ui.label(format!("Paper account balance: {} USD", rchart_core::fmt_price(app.paper.balance, 2)));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                label(ui, "Direction", 12.0, false, th.p.text_muted);
                if btn_small(ui, "Long", app.paper_side == rchart_core::Side::Buy, true, &th).clicked() {
                    app.paper_side = rchart_core::Side::Buy;
                }
                if btn_small(ui, "Short", app.paper_side == rchart_core::Side::Sell, true, &th).clicked() {
                    app.paper_side = rchart_core::Side::Sell;
                }
            });
            ui.horizontal(|ui| {
                label(ui, "Risk %", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_risk_percent, "1", 110.0, &th);
                });
            });
            ui.horizontal(|ui| {
                label(ui, "Entry", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_calc_entry, "Live price", 150.0, &th);
                });
            });
            ui.horizontal(|ui| {
                label(ui, "Stop loss", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_calc_stop, "Required", 150.0, &th);
                });
            });
            let contract = crate::state::PaperContract::new(&app.symbol);
            if contract.spec.is_none() {
                ui.horizontal(|ui| {
                    label(ui, "Units per lot", 12.0, false, th.p.text_muted);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        text_field(ui, &mut app.paper_calc_contract_size, "Broker contract size", 150.0, &th);
                    });
                });
                label(ui, "Use the contract size specified by your broker (for example, units per standard lot).", 10.0, false, th.p.text_faint);
            }
            ui.horizontal(|ui| {
                label(ui, "Reward / risk", 12.0, false, th.p.text_muted);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    text_field(ui, &mut app.paper_calc_rr, "2", 110.0, &th);
                });
            });
            let entry = crate::state::parse_num(&app.paper_calc_entry)
                .filter(|v| v.is_finite() && *v > 0.0)
                .or(app.current_price());
            let stop = crate::state::parse_num(&app.paper_calc_stop)
                .filter(|v| v.is_finite() && *v > 0.0);
            let pct = crate::state::parse_num(&app.paper_risk_percent)
                .filter(|v| v.is_finite() && *v > 0.0 && *v <= 100.0);
            let rr = crate::state::parse_num(&app.paper_calc_rr)
                .filter(|v| v.is_finite() && *v > 0.0);
            let info = symbol_info(&app.symbol);
            let quote_supported = info.quote == "USD" || info.quote == "USDT";
            let units_per_lot = crate::state::parse_num(&app.paper_calc_contract_size)
                .filter(|v| v.is_finite() && *v > 0.0);
            let valid = entry.zip(stop).zip(pct).zip(rr).and_then(|(((entry, stop), pct), rr)| {
                let correct_side = if app.paper_side == rchart_core::Side::Buy { stop < entry } else { stop > entry };
                if !correct_side || (entry - stop).abs() <= f64::EPSILON || !quote_supported { return None; }
                let risk_cash = app.paper.balance * pct / 100.0;
                let qty_base = risk_cash / (entry - stop).abs();
                let target = if app.paper_side == rchart_core::Side::Buy {
                    entry + (entry - stop).abs() * rr
                } else {
                    entry - (entry - stop).abs() * rr
                };
                let lots = if info.class == "crypto" {
                    None
                } else {
                    units_per_lot.map(|size| qty_base / size)
                };
                Some((risk_cash, qty_base, lots, target, qty_base * entry))
            });
            ui.add_space(8.0);
            ui.separator();
            if let Some((risk_cash, qty_base, lots, target, notional)) = valid {
                label(ui, &format!("Maximum planned loss: {} USD", rchart_core::fmt_price(risk_cash, 2)), 12.0, true, th.p.down);
                if info.class == "crypto" {
                    label(ui, &format!("Estimated quantity: {} {}", rchart_core::fmt_qty(qty_base), info.base), 12.0, true, th.p.text);
                } else if let Some(lots) = lots {
                    label(ui, &format!("Estimated lot size: {}", rchart_core::fmt_qty(lots)), 12.0, true, th.p.text);
                    label(ui, &format!("Calculated exposure: {} {}", rchart_core::fmt_qty(qty_base), info.base), 10.0, false, th.p.text_muted);
                } else {
                    label(ui, &format!("Required exposure: {} {}", rchart_core::fmt_qty(qty_base), info.base), 12.0, true, th.p.text);
                    label(ui, "Lot size unavailable: enter your broker's units per lot above.", 10.0, false, th.p.warning);
                }
                label(ui, &format!("Take profit: {}", rchart_core::fmt_price_auto(target)), 12.0, true, th.p.up);
                label(ui, &format!("Notional value: {} {}", rchart_core::fmt_price(notional, 2), info.quote), 11.0, false, th.p.text_muted);
                if info.quote == "USDT" {
                    label(ui, "USDT is treated as approximately USD for this estimate.", 10.0, false, th.p.text_faint);
                }
            } else if !quote_supported {
                label(ui, "Risk sizing currently requires a USD- or USDT-quoted instrument; conversion to account currency is not available.", 11.0, false, th.p.warning);
            } else {
                label(ui, "Enter a valid entry, stop and risk. Stop must be below entry for Long and above entry for Short.", 11.0, false, th.p.warning);
            }
            ui.add_space(8.0);
            if btn_primary(ui, "Close", th.p.accent, Color32::WHITE, 100.0, 30.0, true).clicked() {
                close = true;
            }
        });
    if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.dialog = Dialog::None;
    }
}

fn tool_settings_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    let mut changed = false;
    egui::Window::new("Tool settings")
        .id(egui::Id::new("tool_settings_dialog"))
        .collapsible(false)
        .resizable(true)
        .default_size([520.0, 620.0])
        .min_width(420.0)
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, "Drawing tool settings", &th, &mut close);
            ui.label("Configure alerts, levels and risk defaults used by chart tools.");
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(510.0)
                .show(ui, |ui| {
                    ui.heading("Trend line");
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.trend_line.alert_on_touch,
                            "Alert when price touches the line",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.trend_line.alert_on_break,
                            "Alert when price breaks the line",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.tool_settings.trend_line.sound, "Play alert sound")
                        .changed();

                    ui.separator();
                    ui.heading("Price channel");
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.channel.alert_on_upper_touch,
                            "Alert on upper boundary touch",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.channel.alert_on_lower_touch,
                            "Alert on lower boundary touch",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.channel.alert_on_breakout,
                            "Alert on channel breakout",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.tool_settings.channel.sound, "Play alert sound")
                        .changed();

                    ui.separator();
                    ui.heading("Horizontal line");
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.horizontal_line.alert_on_touch,
                            "Alert when price touches the level",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.horizontal_line.sound,
                            "Play alert sound",
                        )
                        .changed();

                    ui.separator();
                    ui.heading("Fibonacci");
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.fibonacci.show_prices,
                            "Show price labels",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.fibonacci.extend_right,
                            "Extend levels to the right",
                        )
                        .changed();
                    ui.label("Fibonacci levels (drag to adjust)");
                    for (index, level) in app.tool_settings.fibonacci.levels.iter_mut().enumerate()
                    {
                        changed |= ui
                            .add(
                                egui::Slider::new(level, 0.0..=1.0)
                                    .text(format!("Level {}", index + 1)),
                            )
                            .changed();
                    }

                    ui.separator();
                    ui.heading("Long / Short position");
                    changed |= ui
                        .add(
                            egui::Slider::new(
                                &mut app.tool_settings.position.risk_percent,
                                0.1..=10.0,
                            )
                            .suffix("% risk"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(
                                &mut app.tool_settings.position.reward_risk,
                                0.25..=10.0,
                            )
                            .text("Reward / risk"),
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.position.auto_size,
                            "Calculate position size automatically",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.position.show_amounts,
                            "Show estimated risk and reward amounts",
                        )
                        .changed();

                    ui.separator();
                    ui.heading("Measure");
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.measure.show_percent,
                            "Show percentage change",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.measure.show_price_delta,
                            "Show price difference",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.measure.show_bar_count,
                            "Show candle count",
                        )
                        .changed();

                    ui.separator();
                    ui.heading("Risk calculator");
                    changed |= ui
                        .add(
                            egui::Slider::new(
                                &mut app.tool_settings.calculator.risk_percent,
                                0.1..=10.0,
                            )
                            .suffix("% risk"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(
                                &mut app.tool_settings.calculator.default_reward_risk,
                                0.25..=10.0,
                            )
                            .text("Default reward / risk"),
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.tool_settings.calculator.include_fees,
                            "Include estimated fees in calculations",
                        )
                        .changed();
                });
        });
    if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.dialog = Dialog::None;
    }
    if changed {
        app.mark_dirty();
    }
}

fn equity_curve_plot(ui: &mut Ui, report: &rchart_core::BacktestReport, th: &Theme) {
    ui.label(RichText::new("EQUITY CURVE").strong().color(th.p.text_faint));
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 126.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(6), th.p.panel);
    if report.equity_curve.len() < 2 {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Complete trades to build the equity curve",
            font(10.5, false),
            th.p.text_muted,
        );
        return;
    }

    let min_balance = report
        .equity_curve
        .iter()
        .map(|point| point.balance)
        .fold(report.initial_balance, f64::min);
    let max_balance = report
        .equity_curve
        .iter()
        .map(|point| point.balance)
        .fold(report.initial_balance, f64::max);
    let span = (max_balance - min_balance).max(1e-9);
    let top = max_balance + span * 0.08;
    let bottom = min_balance - span * 0.08;
    let chart = rect.shrink2(vec2(8.0, 8.0));
    let y_at = |value: f64| {
        chart.bottom() - ((value - bottom) / (top - bottom)) as f32 * chart.height()
    };
    let baseline_y = y_at(report.initial_balance);
    ui.painter().line_segment(
        [pos2(chart.left(), baseline_y), pos2(chart.right(), baseline_y)],
        Stroke::new(1.0, th.p.text_faint),
    );

    let count = report.equity_curve.len();
    let mut previous = None;
    for (index, point) in report.equity_curve.iter().enumerate() {
        let x = chart.left() + index as f32 / (count - 1) as f32 * chart.width();
        let current = pos2(x, y_at(point.balance));
        if let Some(from) = previous {
            ui.painter()
                .line_segment([from, current], Stroke::new(2.0, th.p.accent));
        }
        previous = Some(current);
    }
    ui.painter().text(
        pos2(chart.left(), rect.top() + 2.0),
        Align2::LEFT_TOP,
        format!("High {:.2}", max_balance),
        font(9.0, false),
        th.p.text_muted,
    );
    ui.painter().text(
        pos2(chart.right(), rect.bottom() - 2.0),
        Align2::RIGHT_BOTTOM,
        format!("Low {:.2}", min_balance),
        font(9.0, false),
        th.p.text_muted,
    );
}

fn backtest_dialog(ctx: &egui::Context, app: &mut App, strategy_lab: bool) {
    let th = app.th.clone();
    let mut close = false;
    let mut run_clicked = false;
    let mut fetch_range_clicked = false;
    let range_loaded = !app.backtest_ui.range_candles.is_empty()
        && app.backtest_ui.range_symbol == app.symbol
        && app.backtest_ui.range_timeframe == app.timeframe;
    let candle_count = if range_loaded {
        app.backtest_ui.range_candles.len()
    } else {
        app.candles.len()
    };
    if candle_count == 0 {
        app.backtest_ui.start_index = 0;
        app.backtest_ui.end_index = 0;
    } else {
        let last = candle_count - 1;
        app.backtest_ui.start_index = app.backtest_ui.start_index.min(last);
        if app.backtest_ui.end_index == 0 && last > 0 {
            app.backtest_ui.end_index = last;
        }
        app.backtest_ui.end_index = app
            .backtest_ui
            .end_index
            .clamp(app.backtest_ui.start_index, last);
    }

    egui::Window::new("dlg_backtest")
        .title_bar(false)
        .order(Order::Foreground)
        .collapsible(false)
        .resizable(true)
        .default_size([620.0, 680.0])
        .anchor(Align2::CENTER_CENTER, [0.0, -10.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, if strategy_lab { "Strategy Lab" } else { "Historical Backtest" }, &th, &mut close);
            ui.label(RichText::new(format!(
                "{} · {} · {} loaded candles",
                app.symbol,
                app.timeframe.label(),
                candle_count
            )).color(th.p.text_muted));
            ui.add_space(8.0);

            ui.label(RichText::new(if strategy_lab { "STRATEGY CONFIGURATION" } else { "BACKTEST STRATEGY" }).strong().color(th.p.text_faint));
            egui::ComboBox::from_id_source("backtest_strategy_mode")
                .selected_text(format!("{} strategy", app.backtest_ui.strategy_mode))
                .show_ui(ui, |ui| {
                    for mode in ["SMA", "EMA", "RSI"] {
                        ui.selectable_value(&mut app.backtest_ui.strategy_mode, mode.to_string(), format!("{mode} strategy"));
                    }
                });
            egui::Grid::new("backtest_strategy_grid").num_columns(4).spacing([8.0, 6.0]).show(ui, |ui| {
                if app.backtest_ui.strategy_mode == "RSI" {
                    ui.label("RSI period");
                    ui.text_edit_singleline(&mut app.backtest_ui.rsi_period);
                    ui.label("Oversold");
                    ui.text_edit_singleline(&mut app.backtest_ui.rsi_oversold);
                    ui.end_row();
                    ui.label("Overbought");
                    ui.text_edit_singleline(&mut app.backtest_ui.rsi_overbought);
                    ui.end_row();
                } else {
                    ui.label(if app.backtest_ui.strategy_mode == "EMA" { "Fast EMA" } else { "Fast SMA" });
                    ui.text_edit_singleline(&mut app.backtest_ui.fast_period);
                    ui.label(if app.backtest_ui.strategy_mode == "EMA" { "Slow EMA" } else { "Slow SMA" });
                    ui.text_edit_singleline(&mut app.backtest_ui.slow_period);
                    ui.end_row();
                }
                ui.label("Quantity");
                ui.text_edit_singleline(&mut app.backtest_ui.qty);
                ui.label("Stop loss %");
                ui.text_edit_singleline(&mut app.backtest_ui.stop_loss_pct);
                ui.end_row();
                ui.label("Take profit %");
                ui.text_edit_singleline(&mut app.backtest_ui.take_profit_pct);
                ui.label("Initial balance");
                ui.text_edit_singleline(&mut app.backtest_ui.initial_balance);
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.label(RichText::new("EXECUTION COSTS · BASIS POINTS").strong().color(th.p.text_faint));
            egui::Grid::new("backtest_cost_grid").num_columns(6).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Spread");
                ui.text_edit_singleline(&mut app.backtest_ui.spread_bps);
                ui.label("Slippage");
                ui.text_edit_singleline(&mut app.backtest_ui.slippage_bps);
                ui.label("Commission");
                ui.text_edit_singleline(&mut app.backtest_ui.commission_bps);
            });
            ui.add_space(10.0);
            ui.label(RichText::new("TRADING DAY · UTC").strong().color(th.p.text_faint));
            ui.horizontal(|ui| {
                let today_ms = crate::state::now_ms();
                let today = fmt_utc_datetime(today_ms).chars().take(10).collect::<String>();
                let yesterday = fmt_utc_datetime(today_ms - 86_400_000).chars().take(10).collect::<String>();
                let two_days_ago = fmt_utc_datetime(today_ms - 2 * 86_400_000).chars().take(10).collect::<String>();
                if btn_small(ui, "Today", app.backtest_ui.range_start_date == today && app.backtest_ui.range_end_date == today, true, &th).clicked() {
                    app.backtest_ui.range_start_date = today.clone();
                    app.backtest_ui.range_end_date = today;
                }
                if btn_small(ui, "Yesterday", app.backtest_ui.range_start_date == yesterday && app.backtest_ui.range_end_date == yesterday, true, &th).clicked() {
                    app.backtest_ui.range_start_date = yesterday.clone();
                    app.backtest_ui.range_end_date = yesterday;
                }
                if btn_small(ui, "2 days ago", app.backtest_ui.range_start_date == two_days_ago && app.backtest_ui.range_end_date == two_days_ago, true, &th).clicked() {
                    app.backtest_ui.range_start_date = two_days_ago.clone();
                    app.backtest_ui.range_end_date = two_days_ago;
                }
            });
            ui.label(RichText::new("HISTORICAL DATE RANGE (UTC)").strong().color(th.p.text_faint));
            ui.horizontal(|ui| {
                ui.label("From");
                ui.add(egui::TextEdit::singleline(&mut app.backtest_ui.range_start_date).desired_width(92.0).hint_text("YYYY-MM-DD"));
                ui.label("To");
                ui.add(egui::TextEdit::singleline(&mut app.backtest_ui.range_end_date).desired_width(92.0).hint_text("YYYY-MM-DD"));
                if btn_small(ui, if app.backtest_ui.range_loading { "Loading…" } else { "Fetch range" }, false, !app.backtest_ui.range_loading, &th).clicked() {
                    fetch_range_clicked = true;
                }
            });
            if range_loaded {
                ui.label(RichText::new(format!("Using {} · {} · {} historical candles", app.backtest_ui.range_symbol, app.backtest_ui.range_timeframe.label(), candle_count)).color(th.p.text_muted));
            } else {
                ui.label(RichText::new("No fetched date range active; using candles currently loaded on the chart.").color(th.p.text_muted));
            }
            if let Some(error) = &app.backtest_ui.range_error {
                ui.colored_label(th.p.down, error);
            }
            if candle_count >= 2 {
                let max = candle_count - 1;
                ui.add(egui::Slider::new(&mut app.backtest_ui.start_index, 0..=max).text("From bar"));
                app.backtest_ui.end_index = app.backtest_ui.end_index.max(app.backtest_ui.start_index);
                ui.add(egui::Slider::new(&mut app.backtest_ui.end_index, app.backtest_ui.start_index..=max).text("To bar"));
                let first_ts = if range_loaded { app.backtest_ui.range_candles[app.backtest_ui.start_index].ts } else { app.candles[app.backtest_ui.start_index].ts };
                let last_ts = if range_loaded { app.backtest_ui.range_candles[app.backtest_ui.end_index].ts } else { app.candles[app.backtest_ui.end_index].ts };
                ui.label(RichText::new(format!("{} → {}", fmt_utc_datetime(first_ts), fmt_utc_datetime(last_ts))).color(th.p.text_muted));
            } else {
                ui.label(RichText::new("At least two candles are required.").color(th.p.down));
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if btn_primary(ui, "Run backtest", th.p.accent, Color32::WHITE, 130.0, 32.0, candle_count >= 2).clicked() {
                    run_clicked = true;
                }
                if btn_small(ui, "Clear results", false, true, &th).clicked() {
                    app.backtest_ui.report = None;
                    app.backtest_ui.error = None;
                }
            });
            if let Some(error) = &app.backtest_ui.error {
                ui.colored_label(th.p.down, error);
            }
            if let Some(report) = &app.backtest_ui.report {
                ui.separator();
                ui.label(RichText::new("RESULTS").strong().color(th.p.text_faint));
                egui::Grid::new("backtest_metrics_grid").num_columns(4).spacing([12.0, 7.0]).show(ui, |ui| {
                    ui.label("Net P&L"); ui.label(format!("{:.2}", report.net_profit));
                    ui.label("Return"); ui.label(format!("{:.2}%", report.return_pct)); ui.end_row();
                    ui.label("Trades"); ui.label(report.total_trades.to_string());
                    ui.label("Win rate"); ui.label(format!("{:.1}%", report.win_rate_pct)); ui.end_row();
                    ui.label("Max drawdown"); ui.label(format!("{:.2} ({:.2}%)", report.max_drawdown, report.max_drawdown_pct));
                    ui.label("Profit factor"); ui.label(report.profit_factor.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".into())); ui.end_row();
                    ui.label("Final balance"); ui.label(format!("{:.2}", report.final_balance));
                    ui.label("Wins / losses"); ui.label(format!("{} / {}", report.winning_trades, report.losing_trades)); ui.end_row();
                });
                ui.add_space(8.0);
                equity_curve_plot(ui, report, &th);
                ui.add_space(8.0);
                ui.label(RichText::new("TRADE LOG").strong().color(th.p.text_faint));
                egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
                    egui::Grid::new("backtest_trade_log").striped(true).num_columns(6).show(ui, |ui| {
                        for heading in ["Entry", "Exit", "Side", "Entry price", "Exit price", "Net P&L"] {
                            ui.label(RichText::new(heading).strong());
                        }
                        ui.end_row();
                        for trade in report.trades.iter().rev().take(100) {
                            ui.label(fmt_utc_datetime(trade.entry_ts));
                            ui.label(fmt_utc_datetime(trade.exit_ts));
                            ui.label(format!("{:?}", trade.side));
                            ui.label(format!("{:.5}", trade.entry_price));
                            ui.label(format!("{:.5}", trade.exit_price));
                            ui.label(format!("{:.2}", trade.net_pnl));
                            ui.end_row();
                        }
                    });
                });
            }
        });
    if close {
        app.dialog = Dialog::None;
    }
    if fetch_range_clicked {
        // The Strategy Lab state is still swapped into backtest_ui here,
        // so fetch_backtest_range reads the visible dialog state and tags the
        // async response for routing after the swap is restored.
        app.fetch_backtest_range();
    }
    if run_clicked {
        let parse_f64 = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        let parse_usize = |s: &str| s.trim().parse::<usize>().ok();
        let mode = app.backtest_ui.strategy_mode.clone();
        let rsi_period_text = app.backtest_ui.rsi_period.clone();
        let rsi_oversold_text = app.backtest_ui.rsi_oversold.clone();
        let rsi_overbought_text = app.backtest_ui.rsi_overbought.clone();
        let fast_text = app.backtest_ui.fast_period.clone();
        let slow_text = app.backtest_ui.slow_period.clone();
        let qty_text = app.backtest_ui.qty.clone();
        let sl_text = app.backtest_ui.stop_loss_pct.clone();
        let tp_text = app.backtest_ui.take_profit_pct.clone();
        let balance_text = app.backtest_ui.initial_balance.clone();
        let spread_text = app.backtest_ui.spread_bps.clone();
        let slip_text = app.backtest_ui.slippage_bps.clone();
        let commission_text = app.backtest_ui.commission_bps.clone();
        let start_index = app.backtest_ui.start_index;
        let end_index = app.backtest_ui.end_index;
        let parsed = (
            parse_usize(&fast_text),
            parse_usize(&slow_text),
            parse_usize(&rsi_period_text),
            parse_f64(&rsi_oversold_text),
            parse_f64(&rsi_overbought_text),
            parse_f64(&qty_text),
            parse_f64(&sl_text),
            parse_f64(&tp_text),
            parse_f64(&balance_text),
            parse_f64(&spread_text),
            parse_f64(&slip_text),
            parse_f64(&commission_text),
        );
        let (
            Some(fast),
            Some(slow),
            Some(rsi_period),
            Some(oversold),
            Some(overbought),
            Some(qty),
            Some(sl),
            Some(tp),
            Some(balance),
            Some(spread),
            Some(slip),
            Some(commission),
        ) = parsed
        else {
            app.backtest_ui.error =
                Some("Check all numeric inputs; values must be finite numbers.".into());
            app.backtest_ui.report = None;
            return;
        };
        if candle_count < 2
            || start_index >= candle_count
            || end_index >= candle_count
            || start_index >= end_index
        {
            app.backtest_ui.error =
                Some("Select a valid historical range containing at least two candles.".into());
            app.backtest_ui.report = None;
            return;
        }
        let candles = if range_loaded {
            &app.backtest_ui.range_candles[start_index..=end_index]
        } else {
            &app.candles[start_index..=end_index]
        };
        let risk = rchart_core::StrategyRiskConfig {
            qty,
            stop_loss_pct: if sl > 0.0 { Some(sl / 100.0) } else { None },
            take_profit_pct: if tp > 0.0 { Some(tp / 100.0) } else { None },
        };
        let config = rchart_core::BacktestConfig {
            initial_balance: balance,
            spread_bps: spread,
            slippage_bps: slip,
            commission_bps: commission,
        };
        let signals = match mode.as_str() {
            "EMA" => rchart_core::ema_crossover_signals(candles, fast, slow, risk),
            "RSI" => {
                rchart_core::rsi_reversal_signals(candles, rsi_period, oversold, overbought, risk)
            }
            _ => rchart_core::sma_crossover_signals(
                candles,
                rchart_core::SmaCrossConfig {
                    fast_period: fast,
                    slow_period: slow,
                    qty,
                    stop_loss_pct: risk.stop_loss_pct,
                    take_profit_pct: risk.take_profit_pct,
                },
            ),
        };
        match signals.and_then(|signals| rchart_core::run_backtest(candles, &signals, config)) {
            Ok(report) => {
                app.backtest_ui.report = Some(report);
                app.backtest_ui.error = None;
            }
            Err(error) => {
                app.backtest_ui.report = None;
                let reason = match error {
                    rchart_core::BacktestError::InvalidConfig => {
                        "initial balance must be greater than 0 and spread, slippage and commission cannot be negative"
                    }
                    rchart_core::BacktestError::InvalidCandles => {
                        "the candles in the selected range are not valid"
                    }
                    rchart_core::BacktestError::InvalidSignal => {
                        "check the strategy settings: fast period must be below slow period, RSI period must be at least 2, oversold must be below overbought (both between 0 and 100), quantity must be positive, and stop loss / take profit must be greater than 0% and less than 100%"
                    }
                };
                app.backtest_ui.error = Some(format!("Backtest could not run: {reason}."));
            }
        }
    }
}

// ---------------------------------------------------------------------------- search

fn search_dialog(ctx: &egui::Context, app: &mut App) {
    let th = app.th.clone();
    let mut close = false;
    let mut chosen: Option<String> = None;
    let mut star_toggle: Option<String> = None;
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        close = true;
    }
    egui::Window::new("dlg_search")
        .title_bar(false)
        .order(Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -24.0])
        .fixed_size([560.0, 560.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            // ---- search field row
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let resp = text_field(ui, &mut app.search_query, "Search symbols — AAPL, EURUSD, Gold, BTC…", 488.0, &th);
                if app.search_autofocus {
                    resp.request_focus();
                    app.search_autofocus = false;
                }
                if icon_btn(ui, Icon::Close, "Close (Esc)", false, true, &th, 28.0).clicked() {
                    close = true;
                }
            });
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            ui.add_space(8.0);

            // ---- asset-class chips
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (key, title) in [("all", "All"), ("stocks", "Stocks"), ("indices", "Indices"), ("commodities", "Futures"), ("forex", "Forex"), ("crypto", "Crypto")] {
                    let active = app.search_class == key;
                    if text_btn(ui, title, active, true, &th).clicked() {
                        app.search_class = key.to_string();
                    }
                }
            });
            ui.add_space(2.0);
            hsep(ui, &th);
            ui.add_space(2.0);

            // ---- build sectioned rows
            #[derive(Clone)]
            enum Row {
                Head(&'static str),
                Item(rchart_data::SymbolInfo),
            }
            let q = app.search_query.trim().to_lowercase();
            let class_filter = app.search_class.clone();
            let class_ok = |c: &str| class_filter == "all" || class_filter == c;
            let mut rows: Vec<Row> = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            let classes = [
                ("stocks", "STOCKS"),
                ("indices", "INDICES"),
                ("commodities", "FUTURES"),
                ("forex", "FOREX"),
                ("crypto", "CRYPTO"),
            ];
            if q.is_empty() {
                if class_filter == "all" && !app.watchlist.is_empty() {
                    rows.push(Row::Head("WATCHLIST"));
                    for w in &app.watchlist {
                        let info = symbol_info(w);
                        if !seen.contains(&info.symbol) {
                            seen.push(info.symbol.clone());
                            rows.push(Row::Item(info));
                        }
                    }
                }
                for (key, head) in classes {
                    if !class_ok(key) {
                        continue;
                    }
                    let per_class = if class_filter == "all" { 10 } else { 60 };
                    let mut count = 0;
                    let mut head_pushed = false;
                    for info in rchart_data::catalog() {
                        if info.class != key || seen.contains(&info.symbol) {
                            continue;
                        }
                        if !head_pushed {
                            rows.push(Row::Head(head));
                            head_pushed = true;
                        }
                        seen.push(info.symbol.clone());
                        rows.push(Row::Item(info.clone()));
                        count += 1;
                        if count >= per_class {
                            break;
                        }
                    }
                }
            } else {
                let results: Vec<rchart_data::SymbolInfo> = search_symbols(&q)
                    .into_iter()
                    .filter(|i| class_ok(&i.class))
                    .take(140)
                    .collect();
                for (key, head) in classes {
                    let members: Vec<&rchart_data::SymbolInfo> = results.iter().filter(|i| i.class == key).collect();
                    if members.is_empty() {
                        continue;
                    }
                    rows.push(Row::Head(head));
                    for i in members {
                        rows.push(Row::Item(i.clone()));
                    }
                }
            }

            // Enter opens the first instrument result
            if enter {
                if let Some(Row::Item(first)) = rows.iter().find(|r| matches!(r, Row::Item(_))) {
                    chosen = Some(first.symbol.clone());
                }
            }
            if rows.iter().all(|r| matches!(r, Row::Head(_))) {
                ui.add_space(36.0);
                ui.vertical_centered(|ui| {
                    label(ui, "No symbols match your search", 13.0, false, th.p.text_muted);
                    ui.add_space(4.0);
                    label(ui, "Try a ticker (AAPL, EURUSD, USTEC), a company or a currency.", 11.0, false, th.p.text_faint);
                });
            }

            let row_w = ui.available_width();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(448.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for row in &rows {
                        match row {
                            Row::Head(title) => {
                                let (hr, _) = ui.allocate_exact_size(vec2(row_w, 26.0), Sense::hover());
                                ui.painter().text(
                                    pos2(hr.left() + 6.0, hr.bottom() - 9.0),
                                    Align2::LEFT_CENTER,
                                    *title,
                                    font(10.5, true),
                                    th.p.text_muted,
                                );
                            }
                            Row::Item(info) => {
                                let (rect, resp) = ui.allocate_exact_size(vec2(row_w, 46.0), Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(rect, CornerRadius::same(4), th.p.hover);
                                }
                                let star_area = Rect::from_center_size(pos2(rect.right() - 20.0, rect.center().y), vec2(26.0, 26.0));
                                let watched = app.in_watchlist(&info.symbol);
                                paint_symbol_badge(ui.painter(), pos2(rect.left() + 22.0, rect.center().y), 12.0, info);
                                let pcol = if info.symbol == app.symbol { th.p.accent } else { th.p.text };
                                ui.painter().text(
                                    pos2(rect.left() + 44.0, rect.top() + 15.0),
                                    Align2::LEFT_CENTER,
                                    info.ticker(),
                                    font(13.0, true),
                                    pcol,
                                );
                                let desc_max = (rect.width() - 44.0 - 210.0).max(80.0);
                                let desc = truncate_to_width(ui.painter(), &info.description, font(11.0, false), desc_max);
                                ui.painter().text(
                                    pos2(rect.left() + 44.0, rect.top() + 32.0),
                                    Align2::LEFT_CENTER,
                                    desc,
                                    font(11.0, false),
                                    th.p.text_muted,
                                );
                                ui.painter().text(
                                    pos2(rect.right() - 150.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    info.exchange_tag(),
                                    font(10.0, false),
                                    th.p.text_faint,
                                );
                                if let Some(price) = app.symbol_price(&info.symbol) {
                                    ui.painter().text(
                                        pos2(rect.right() - 42.0, rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        fmt_price(price, info.price_decimals()),
                                        font(12.0, false),
                                        th.p.text_muted,
                                    );
                                }
                                paint_icon(
                                    ui.painter(),
                                    if watched { Icon::StarFilled } else { Icon::Star },
                                    Rect::from_center_size(star_area.center(), vec2(16.0, 16.0)),
                                    if watched { th.p.warning } else if star_area.contains(resp.hover_pos().unwrap_or(pos2(-1.0, -1.0))) { th.p.text } else { th.p.text_faint },
                                    th.p.panel_alt,
                                    1.3,
                                );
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
                        }
                    }
                });
            // footer hint
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                label(ui, "Enter opens the first result  ·  the star toggles the watchlist  ·  Esc closes", 10.5, false, th.p.text_faint);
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
        .order(Order::Foreground)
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
            let mut filtered: Vec<_> = defs
                .into_iter()
                .filter(|d| {
                    q.is_empty()
                        || d.name.to_lowercase().contains(&q)
                        || d.short_name.to_lowercase().contains(&q)
                        || d.id.to_lowercase().contains(&q)
                })
                .collect();
            // Keep each category contiguous so its heading is rendered exactly once.
            filtered.sort_by_key(|d| match d.category {
                IndicatorCategory::Trend => 0,
                IndicatorCategory::Momentum => 1,
                IndicatorCategory::Volatility => 2,
                IndicatorCategory::Volume => 3,
            });
            if filtered.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    label(ui, "No indicators match", 13.0, false, th.p.text_muted)
                });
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
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(6), th.p.hover);
                        }
                        ui.painter().text(
                            pos2(rect.left() + 10.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            d.name.as_str(),
                            font(13.0, true),
                            th.p.text,
                        );
                        let tag = if d.overlay { "overlay" } else { "pane" };
                        let short_clip = Rect::from_min_max(
                            pos2(rect.left() + 190.0, rect.top()),
                            pos2(
                                (rect.right() - 70.0).max(rect.left() + 190.0),
                                rect.bottom(),
                            ),
                        );
                        ui.painter().with_clip_rect(short_clip).text(
                            pos2(rect.left() + 200.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            d.short_name.as_str(),
                            font(11.0, false),
                            th.p.text_muted,
                        );
                        ui.painter().text(
                            pos2(rect.right() - 40.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            tag,
                            font(10.0, false),
                            th.p.text_faint,
                        );
                        let plus = Rect::from_center_size(
                            pos2(rect.right() - 18.0, rect.center().y),
                            vec2(20.0, 20.0),
                        );
                        ui.painter().circle_stroke(
                            plus.center(),
                            9.0,
                            Stroke::new(
                                1.3,
                                if r.hovered() {
                                    th.p.accent
                                } else {
                                    th.p.text_muted
                                },
                            ),
                        );
                        paint_icon(
                            ui.painter(),
                            Icon::Plus,
                            plus.shrink(4.0),
                            if r.hovered() {
                                th.p.accent
                            } else {
                                th.p.text_muted
                            },
                            th.p.panel_alt,
                            1.4,
                        );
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
        .order(Order::Foreground)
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
                    label(
                        ui,
                        &format!("{} ({})", ps.label, ps.key),
                        12.0,
                        false,
                        th.p.text_muted,
                    );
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
                label(
                    ui,
                    "This indicator has no adjustable parameters.",
                    12.0,
                    false,
                    th.p.text_muted,
                );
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
                if btn_small(
                    ui,
                    if visible {
                        "Hide on chart"
                    } else {
                        "Show on chart"
                    },
                    false,
                    true,
                    &th,
                )
                .clicked()
                {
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
        .order(Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -20.0])
        .fixed_size([380.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, "Create Alert", &th, &mut close);
            let ainfo = symbol_info(&sym);
            label(
                ui,
                &format!(
                    "{} — {} on {}",
                    ainfo.ticker(),
                    ainfo.description,
                    ainfo.venue_label()
                ),
                12.0,
                false,
                th.p.text_muted,
            );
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
                    text_field(
                        ui,
                        &mut app.alert_message_input,
                        "optional note",
                        180.0,
                        &th,
                    );
                });
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                label(
                    ui,
                    "Alerts fire on live price ticks while RustChart is open.",
                    10.5,
                    false,
                    th.p.text_faint,
                );
            });
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_primary(
                    ui,
                    "Create alert",
                    th.p.accent,
                    Color32::WHITE,
                    130.0,
                    30.0,
                    true,
                )
                .clicked()
                {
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
                if app
                    .create_alert(sym.clone(), app.alert_condition, p, msg)
                    .is_some()
                {
                    app.toast(format!(
                        "Alert created for {} at {}",
                        symbol_info(&sym).pair_label(),
                        fmt_price(p, dec)
                    ));
                    app.alert_price_input.clear();
                    app.alert_message_input.clear();
                    app.dialog = Dialog::None;
                    app.dialog = Dialog::Alerts;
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
    let title = if app.text_edit_id.is_some() {
        "Edit Note"
    } else {
        "Add Text Note"
    };
    egui::Window::new("dlg_text_note")
        .title_bar(false)
        .order(Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, -20.0])
        .fixed_size([360.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            header(ui, title, &th, &mut close);
            let resp = text_field(
                ui,
                &mut app.text_dialog_value,
                "Type your note…",
                320.0,
                &th,
            );
            if app.text_edit_id.is_none()
                && !resp.has_focus()
                && ui.memory(|m| m.focused().is_none())
            {
                resp.request_focus();
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                save = true;
            }
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_primary(
                    ui,
                    "Save note",
                    th.p.accent,
                    Color32::WHITE,
                    110.0,
                    30.0,
                    true,
                )
                .clicked()
                {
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
        if app
            .draft
            .as_ref()
            .is_some_and(|d| d.kind == rchart_core::DrawingKind::TextNote)
        {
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
        .order(Order::Foreground)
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
                if btn_small(ui, "Grid", app.show_grid, true, &th).clicked() {
                    app.show_grid = !app.show_grid;
                    app.mark_dirty();
                }
                if btn_small(ui, "Log scale", app.log_scale, true, &th).clicked() {
                    app.log_scale = !app.log_scale;
                    app.frozen_range = None;
                    app.mark_dirty();
                }
                if btn_small(ui, "Percent", app.pct_scale, true, &th).clicked() {
                    app.pct_scale = !app.pct_scale;
                    app.mark_dirty();
                }
                if btn_small(ui, "Last price line", app.show_last_price, true, &th).clicked() {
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
                (
                    "Shift + wheel / drag",
                    "Pan the chart · drag price axis to scale, time axis to zoom",
                ),
                ("Esc", "Cancel drawing / deselect / back to cursor"),
                (
                    "Delete / Backspace",
                    "Delete selected drawing (if unlocked)",
                ),
                (
                    "Ctrl + Z  /  Ctrl + Shift + Z",
                    "Undo / redo drawing changes",
                ),
                ("Enter", "Finish a freehand brush drawing"),
                ("Home", "Reset view to the latest bars"),
                ("Left / Right", "Step one bar back / forward in replay mode"),
                ("Double-click a text note", "Edit its text"),
                (
                    "Click … click",
                    "Place 2-anchor drawings; 3 clicks for parallel channel",
                ),
                (
                    "Press … drag … release",
                    "Place 2-anchor drawings and freehand brush",
                ),
                (
                    "Right-click chart",
                    "Context menu (alerts, grid, log scale, clear drawings)",
                ),
                ("Drag handle / body", "Resize or move the selected drawing"),
                ("Ctrl + S", "Save layout now (also auto-saved)"),
                ("F11", "Toggle fullscreen"),
                ("?", "Open this help"),
            ];
            egui::Grid::new("shortcut_grid")
                .num_columns(2)
                .spacing([18.0, 6.0])
                .show(ui, |ui| {
                    for (k, v) in rows {
                        ui.label(RichText::new(k).font(font(12.0, true)).color(th.p.text));
                        ui.label(
                            RichText::new(v)
                                .font(font(12.0, false))
                                .color(th.p.text_muted),
                        );
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_primary(ui, "Got it", th.p.accent, Color32::WHITE, 90.0, 30.0, true)
                    .clicked()
                {
                    close = true;
                }
            });
        });
    let _ = (with_alpha, Icon::Help);
    if close {
        app.dialog = Dialog::None;
    }
}

fn workspace_dialog(ctx: &egui::Context, app: &mut crate::state::App) {
    let th = app.th.clone();
    let mut close = false;
    egui::Window::new("Create workspace")
        .id(egui::Id::new("workspace_manager_dialog"))
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .default_size([600.0, 540.0])
        .min_width(540.0)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(window_frame(&th))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    label(ui, "Create a workspace", 18.0, true, th.p.text);
                    label(
                        ui,
                        "Choose a workspace type and give this tab a name.",
                        11.5,
                        false,
                        th.p.text_muted,
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_btn(ui, Icon::Close, "Close", false, true, &th, 28.0).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(12.0);
            label(ui, "WORKSPACE NAME", 10.0, true, th.p.text_faint);
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::singleline(&mut app.new_workspace_name)
                    .desired_width(f32::INFINITY)
                    .hint_text("e.g. Gold analysis"),
            );
            ui.add_space(14.0);
            label(ui, "CHOOSE WORKSPACE TYPE", 10.0, true, th.p.text_faint);
            ui.add_space(7.0);
            let kinds = [
                (
                    crate::state::WorkspaceKind::Chart,
                    "Chart",
                    "Technical analysis · symbols · indicators",
                ),
                (
                    crate::state::WorkspaceKind::TradingAccount,
                    "Trading",
                    "Paper account · orders · positions",
                ),
                (
                    crate::state::WorkspaceKind::Backtesting,
                    "Backtesting",
                    "Historical strategy testing",
                ),
                (
                    crate::state::WorkspaceKind::StrategyLab,
                    "Strategy Lab",
                    "Build and evaluate strategies",
                ),
            ];
            egui::Grid::new("workspace_type_cards")
                .num_columns(2)
                .spacing([12.0, 12.0])
                .show(ui, |ui| {
                    for (idx, (kind, title, subtitle)) in kinds.iter().enumerate() {
                        let selected = app.new_workspace_kind == *kind;
                        Frame::new()
                            .fill(if selected { th.p.selected } else { th.p.panel })
                            .stroke(Stroke::new(
                                if selected { 1.5 } else { 1.0 },
                                if selected { th.p.accent } else { th.p.border },
                            ))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_min_width(220.0);
                                let resp = ui.allocate_response(
                                    vec2(ui.available_width(), 58.0),
                                    Sense::click(),
                                );
                                ui.painter().text(
                                    pos2(resp.rect.left(), resp.rect.top() + 12.0),
                                    Align2::LEFT_CENTER,
                                    *title,
                                    font(13.0, true),
                                    if selected { th.p.sel_text } else { th.p.text },
                                );
                                ui.painter().text(
                                    pos2(resp.rect.left(), resp.rect.top() + 35.0),
                                    Align2::LEFT_CENTER,
                                    *subtitle,
                                    font(10.0, false),
                                    th.p.text_muted,
                                );
                                if resp.clicked() {
                                    app.new_workspace_kind = *kind;
                                }
                                if selected {
                                    ui.painter().circle_filled(
                                        pos2(resp.rect.right() - 8.0, resp.rect.top() + 12.0),
                                        4.0,
                                        th.p.accent,
                                    );
                                }
                            });
                        if idx % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                label(
                    ui,
                    &format!("{} saved workspace(s)", app.workspaces.len()),
                    10.5,
                    false,
                    th.p.text_muted,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_primary(
                        ui,
                        "Create workspace",
                        th.p.accent,
                        Color32::WHITE,
                        150.0,
                        32.0,
                        !app.new_workspace_name.trim().is_empty(),
                    )
                    .clicked()
                    {
                        // create_workspace opens the dialog matching the new
                        // workspace kind (Backtest, Strategy Lab, ...) — do
                        // not override it here.
                        let name = app.new_workspace_name.trim().to_string();
                        if app.new_workspace_kind == crate::state::WorkspaceKind::Backtesting {
                            app.open_bt_wizard(name);
                        } else {
                            app.create_workspace(name, app.new_workspace_kind);
                        }
                    }
                    if btn_small(ui, "Cancel", false, true, &th).clicked() {
                        close = true;
                    }
                });
            });
            if !app.workspaces.is_empty() {
                ui.add_space(12.0);
                hsep(ui, &th);
                ui.add_space(7.0);
                label(ui, "EXISTING WORKSPACES", 10.0, true, th.p.text_faint);
                let mut activate = None;
                let mut delete = None;
                egui::ScrollArea::vertical()
                    .max_height(120.0)
                    .show(ui, |ui| {
                        for (i, ws) in app.workspaces.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(app.active_workspace == Some(i), &ws.name)
                                    .clicked()
                                {
                                    activate = Some(i);
                                }
                                label(ui, ws.kind.label(), 10.0, false, th.p.text_muted);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if btn_small(ui, "×", false, true, &th).clicked() {
                                        delete = Some(i);
                                    }
                                });
                            });
                        }
                    });
                if let Some(i) = activate {
                    // switch_workspace opens the dialog matching the target
                    // workspace kind, which also closes this manager.
                    app.switch_workspace(i);
                }
                if let Some(i) = delete {
                    app.delete_workspace(i);
                }
            }
        });
    if close {
        app.new_workspace_open = false;
        app.dialog = Dialog::None;
    }
}
