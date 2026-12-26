//! Top bar, left drawing toolbar, status bar, replay controls and toast notifications.

use crate::chart::next_chart_type;
use crate::dialogs::Dialog;
use crate::icons::{paint_icon, paint_logo, Icon};
use crate::state::{App, ChartType, SpanPreset};
use crate::theme::{font, with_alpha, Theme, ThemeMode};
use crate::tools::Tool;
use crate::widgets::*;
pub use crate::sidebar::drawing_toolbar;
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, CornerRadius, Frame, Layout, Margin, Order, Rect,
    Sense, Stroke, StrokeKind, TopBottomPanel, ViewportCommand,
};
use rchart_core::{fmt_utc_datetime, Timeframe};
use rchart_data::symbol_info;

fn bar_frame(th: &Theme) -> Frame {
    Frame::new()
        .fill(th.p.panel)
        .stroke(Stroke::new(1.0, th.p.border))
        .inner_margin(Margin::symmetric(10, 0))
}

pub fn top_bar(ctx: &Context, app: &mut App) {
    let th = app.th.clone();
    TopBottomPanel::top("rchart_top")
        .exact_height(44.0)
        .frame(bar_frame(&th))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                // brand
                let (lrect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                paint_logo(ui.painter(), lrect, th.p.accent, th.p.up, th.p.down);
                ui.add_space(4.0);
                label(ui, "RustChart", 13.0, true, th.p.text_muted);
                ui.add_space(2.0);
                vsep(ui, &th, 44.0);

                // symbol (big, bold)
                let info = symbol_info(&app.symbol);
                let sym_label = info.pair_label();
                let g = ui.painter().layout_no_wrap(sym_label.clone(), font(13.5, true), th.p.text);
                ui.painter().text(
                    ui.cursor().min + vec2(0.0, 12.0),
                    Align2::LEFT_CENTER,
                    sym_label,
                    font(13.5, true),
                    th.p.text,
                );
                let sy = ui.painter().layout_no_wrap(
                    format!("/{}", info.quote),
                    font(9.0, false),
                    th.p.text_faint,
                );
                ui.painter().text(
                    ui.cursor().min + vec2(g.size().x + 3.0, 12.0),
                    Align2::LEFT_CENTER,
                    format!("/{}", info.quote),
                    font(9.0, false),
                    th.p.text_faint,
                );
                ui.add_space(g.size().x + sy.size().x + 12.0);

                // status pill (LIVE / OFFLINE)
                let (st, col) = if app.live_connected {
                    ("LIVE", th.p.up)
                } else {
                    ("OFFLINE", th.p.text_faint)
                };
                let gs = ui.painter().layout_no_wrap(st.to_string(), font(9.0, true), col);
                let pill_w = gs.size().x + 10.0;
                let pill_x = ui.cursor().min.x;
                let pill_bg = with_alpha(col, 0.10);
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(ui.cursor().min, vec2(pill_w, 20.0)),
                    CornerRadius::same(3),
                    pill_bg,
                );
                ui.painter().rect_stroke(
                    egui::Rect::from_min_size(ui.cursor().min, vec2(pill_w, 20.0)),
                    CornerRadius::same(3),
                    Stroke::new(1.0, col),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    ui.cursor().min + vec2(5.0, 12.0),
                    Align2::LEFT_CENTER,
                    st,
                    font(9.0, true),
                    col,
                );
                ui.add_space(pill_w + 6.0);

                // timeframes
                let tfw = 32.0;
                for tf in Timeframe::ALL {
                    let active = app.timeframe == tf;
                    let (rect, resp) = ui.allocate_exact_size(vec2(tfw, 24.0), Sense::click());
                    let hover_r = resp.hovered();
                    let active_bg = if active {
                        th.p.selected
                    } else if hover_r {
                        th.p.hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    if active_bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, CornerRadius::same(4), active_bg);
                    }
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0, th.p.border),
                        StrokeKind::Inside,
                    );
                    let fg = if active { th.p.text } else { th.p.text_muted };
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, tf.label(), font(11.0, active), fg);
                    if resp.clicked() && !active {
                        let s = app.symbol.clone();
                        app.apply_symbol(s, tf);
                    }
                    ui.add_space(2.0);
                }

                ui.add_space(4.0);
                vsep(ui, &th, 44.0);
                ui.add_space(4.0);

                // chart type
                let ct_w = 104.0;
                let (ct_r, ct_resp) = ui.allocate_exact_size(vec2(ct_w, 24.0), Sense::click());
                let ct_hover = ct_resp.hovered();
                ui.painter().rect_stroke(
                    ct_r,
                    CornerRadius::same(4),
                    Stroke::new(1.0, th.p.border),
                    StrokeKind::Inside,
                );
                if ct_hover {
                    ui.painter().rect_filled(ct_r, CornerRadius::same(4), th.p.hover);
                }
                ui.painter().text(
                    pos2(ct_r.left() + 8.0, ct_r.center().y),
                    Align2::LEFT_CENTER,
                    app.chart_type.label(),
                    font(11.0, false),
                    th.p.text,
                );
                let carrot = ui
                    .painter()
                    .layout_no_wrap(" ▾".to_string(), font(10.0, false), th.p.text_muted);
                ui.painter().text(
                    pos2(ct_r.right() - carrot.size().x - 6.0, ct_r.center().y),
                    Align2::LEFT_CENTER,
                    " ▾",
                    font(10.0, false),
                    th.p.text_muted,
                );
                if ct_resp.clicked() {
                    app.chart_type = next_chart_type(app.chart_type);
                    app.mark_dirty();
                }

                ui.add_space(8.0);

                // indicators
                let ind_w = 104.0;
                let (ind_r, ind_resp) = ui.allocate_exact_size(vec2(ind_w, 24.0), Sense::click());
                let ind_hover = ind_resp.hovered();
                ui.painter().rect_stroke(
                    ind_r,
                    CornerRadius::same(4),
                    Stroke::new(1.0, th.p.border),
                    StrokeKind::Inside,
                );
                if ind_hover {
                    ui.painter().rect_filled(ind_r, CornerRadius::same(4), th.p.hover);
                }
                ui.painter().text(
                    pos2(ind_r.left() + 8.0, ind_r.center().y),
                    Align2::LEFT_CENTER,
                    "Indicators",
                    font(11.0, false),
                    th.p.text,
                );
                let ind_carrot = ui
                    .painter()
                    .layout_no_wrap(" ▾".to_string(), font(10.0, false), th.p.text_muted);
                ui.painter().text(
                    pos2(ind_r.right() - ind_carrot.size().x - 6.0, ind_r.center().y),
                    Align2::LEFT_CENTER,
                    " ▾",
                    font(10.0, false),
                    th.p.text_muted,
                );
                if ind_resp.clicked() {
                    app.dialog = Dialog::Indicators;
                    app.ind_query.clear();
                }

                ui.add_space(4.0);

                // volume
                let vol_w = 72.0;
                let vol_active = app.indicators.iter().any(|i| i.def.id == "volume");
                let (vol_r, vol_resp) = ui.allocate_exact_size(vec2(vol_w, 24.0), Sense::click());
                let vol_hover = vol_resp.hovered();
                let vol_bg = if vol_active {
                    th.p.selected
                } else if vol_hover {
                    th.p.hover
                } else {
                    Color32::TRANSPARENT
                };
                if vol_bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(vol_r, CornerRadius::same(4), vol_bg);
                }
                ui.painter().rect_stroke(
                    vol_r,
                    CornerRadius::same(4),
                    Stroke::new(1.0, th.p.border),
                    StrokeKind::Inside,
                );
                let vol_fg = if vol_active { th.p.text } else { th.p.text_muted };
                ui.painter().text(
                    vol_r.center(),
                    Align2::CENTER_CENTER,
                    "Volume",
                    font(11.0, vol_active),
                    vol_fg,
                );
                if vol_resp.clicked() {
                    app.toggle_volume();
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // fullscreen
                    let fs_w = 28.0;
                    let (fs_r, fs_resp) = ui.allocate_exact_size(vec2(fs_w, 24.0), Sense::click());
                    let fs_hover = fs_resp.hovered();
                    let fs_bg = if fs_hover { th.p.hover } else { Color32::TRANSPARENT };
                    if fs_bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(fs_r, CornerRadius::same(3), fs_bg);
                    }
                    ui.painter().rect_stroke(
                        fs_r,
                        CornerRadius::same(3),
                        Stroke::new(1.0, th.p.border),
                        StrokeKind::Inside,
                    );
                    paint_icon(
                        ui.painter(),
                        Icon::Fullscreen,
                        fs_r.shrink(5.0),
                        if fs_hover { th.p.text } else { th.p.text_muted },
                        th.p.panel,
                        1.3,
                    );
                    if fs_resp.clicked() {
                        app.fullscreen = !app.fullscreen;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.fullscreen));
                    }

                    ui.add_space(6.0);

                    // theme toggle
                    let thm_w = 28.0;
                    let (thm_r, thm_resp) = ui.allocate_exact_size(vec2(thm_w, 24.0), Sense::click());
                    let thm_hover = thm_resp.hovered();
                    let thm_bg = if thm_hover { th.p.hover } else { Color32::TRANSPARENT };
                    if thm_bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(thm_r, CornerRadius::same(3), thm_bg);
                    }
                    ui.painter().rect_stroke(
                        thm_r,
                        CornerRadius::same(3),
                        Stroke::new(1.0, th.p.border),
                        StrokeKind::Inside,
                    );
                    let icon = if app.th.mode == ThemeMode::Dark {
                        Icon::Sun
                    } else {
                        Icon::Moon
                    };
                    paint_icon(
                        ui.painter(),
                        icon,
                        thm_r.shrink(5.0),
                        if thm_hover { th.p.text } else { th.p.text_muted },
                        th.p.panel,
                        1.3,
                    );
                    if thm_resp.clicked() {
                        app.th.toggle();
                        app.th.apply(ctx);
                    }

                    ui.add_space(6.0);

                    // settings
                    let set_w = 28.0;
                    let (set_r, set_resp) = ui.allocate_exact_size(vec2(set_w, 24.0), Sense::click());
                    let set_hover = set_resp.hovered();
                    let set_bg = if set_hover { th.p.hover } else { Color32::TRANSPARENT };
                    if set_bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(set_r, CornerRadius::same(3), set_bg);
                    }
                    ui.painter().rect_stroke(
                        set_r,
                        CornerRadius::same(3),
                        Stroke::new(1.0, th.p.border),
                        StrokeKind::Inside,
                    );
                    paint_icon(
                        ui.painter(),
                        Icon::Settings,
                        set_r.shrink(5.0),
                        if set_hover { th.p.text } else { th.p.text_muted },
                        th.p.panel,
                        1.3,
                    );
                    if set_resp.clicked() {
                        app.dialog = Dialog::Shortcuts;
                    }
                });
            });
        });
}

pub fn left_toolbar(ctx: &Context, app: &mut App) {
    let th = app.th.clone();
    let frame = Frame::new()
        .fill(th.p.panel)
        .stroke(Stroke::new(1.0, th.p.border))
        .inner_margin(Margin::symmetric(6, 6));
    egui::SidePanel::left("rchart_tools")
        .exact_width(48.0)
        .resizable(false)
        .frame(frame)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.vertical_centered(|ui| {
                        for tool in Tool::BAR {
                            let active = app.tool == tool;
                            let enabled = tool == Tool::Cursor || !app.lock_drawings;
                            let r = icon_btn(ui, tool.icon(), tool.tooltip(), active, enabled, &th, 32.0);
                            if r.clicked() {
                                app.tool = tool;
                                app.draft = None;
                                if tool == Tool::Cursor {
                                    // keep selection
                                } else {
                                    app.selected = None;
                                }
                            }
                            if tool == Tool::Cursor {
                                ui.add_space(4.0);
                                let (rect, _) = ui.allocate_exact_size(vec2(28.0, 1.0), Sense::hover());
                                ui.painter().rect_filled(rect, CornerRadius::same(0), th.p.border);
                                ui.add_space(4.0);
                            }
                        }
                        ui.add_space(4.0);
                        let (rect, _) = ui.allocate_exact_size(vec2(28.0, 1.0), Sense::hover());
                        ui.painter().rect_filled(rect, CornerRadius::same(0), th.p.border);
                        ui.add_space(4.0);

                        // utilities
                        if icon_btn(
                            ui,
                            if app.magnet { Icon::Magnet } else { Icon::MagnetOff },
                            if app.magnet { "Magnet ON — snap to OHLC" } else { "Magnet OFF" },
                            app.magnet,
                            true,
                            &th,
                            32.0,
                        )
                        .clicked()
                        {
                            app.magnet = !app.magnet;
                            app.mark_dirty();
                        }
                        if icon_btn(
                            ui,
                            if app.lock_drawings { Icon::Lock } else { Icon::Unlock },
                            if app.lock_drawings { "Drawings locked" } else { "Lock drawings" },
                            app.lock_drawings,
                            true,
                            &th,
                            32.0,
                        )
                        .clicked()
                        {
                            app.lock_drawings = !app.lock_drawings;
                            if app.lock_drawings {
                                app.draft = None;
                                if app.tool != Tool::Cursor {
                                    app.tool = Tool::Cursor;
                                }
                            }
                        }
                        if icon_btn(
                            ui,
                            if app.hide_drawings { Icon::EyeOff } else { Icon::Eye },
                            if app.hide_drawings { "Show drawings" } else { "Hide drawings" },
                            app.hide_drawings,
                            true,
                            &th,
                            32.0,
                        )
                        .clicked()
                        {
                            app.hide_drawings = !app.hide_drawings;
                        }
                        ui.add_space(4.0);
                        let has_sel = app.selected.is_some();
                        if icon_btn(ui, Icon::Trash, "Delete selected drawing (Del)", false, has_sel, &th, 32.0).clicked() {
                            app.delete_selected();
                        }
                        let has_any = !app.drawings.drawings.is_empty();
                        if icon_btn(ui, Icon::TrashAll, "Remove all drawings", false, has_any, &th, 32.0).clicked() {
                            app.clear_drawings();
                        }
                    });
                });
        });
}

pub fn status_bar(ctx: &Context, app: &mut App) {
    let th = app.th.clone();
    let frame = Frame::new()
        .fill(th.p.panel)
        .stroke(Stroke::new(1.0, th.p.border))
        .inner_margin(Margin::symmetric(8, 0));
    TopBottomPanel::bottom("rchart_status")
        .exact_height(28.0)
        .frame(frame)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // range presets
                for p in SpanPreset::ALL {
                    let r = btn_ex(ui, p.label(), 0.0, 20.0, 11.0, false, true, &th);
                    if r.on_hover_text("Zoom chart to this range").clicked() {
                        app.pending_span = Some(p);
                        if p == SpanPreset::All {
                            app.fit_pending = false;
                        }
                        app.frozen_range = None;
                    }
                }
                vsep(ui, &th, 28.0);
                if btn_ex(ui, "%", 0.0, 20.0, 11.0, app.pct_scale, true, &th)
                    .on_hover_text("Percent scale (relative to first visible candle)")
                    .clicked()
                {
                    app.pct_scale = !app.pct_scale;
                    app.mark_dirty();
                }
                if btn_ex(ui, "log", 0.0, 20.0, 11.0, app.log_scale, true, &th)
                    .on_hover_text("Logarithmic price scale")
                    .clicked()
                {
                    app.log_scale = !app.log_scale;
                    app.frozen_range = None;
                    app.mark_dirty();
                }
                let auto_on = app.frozen_range.is_none();
                if btn_ex(ui, "auto", 0.0, 20.0, 11.0, auto_on, true, &th)
                    .on_hover_text("Auto-scale price axis and reset view")
                    .clicked()
                {
                    app.fit_pending = true;
                    app.frozen_range = None;
                    app.auto_scale = true;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let now = crate::state::now_ms();
                    label(ui, &format!("{} UTC", fmt_utc_datetime(now)), 11.0, false, th.p.text_muted);
                    vsep(ui, &th, 28.0);
                    let (txt, col) = if app.replay.active {
                        ("Replay mode".to_string(), th.p.accent)
                    } else if app.live_connected {
                        ("Live · Binance Spot".to_string(), th.p.up)
                    } else if app.loading {
                        ("Connecting…".to_string(), th.p.warning)
                    } else {
                        ("Offline".to_string(), th.p.down)
                    };
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.5, col);
                    label(ui, &txt, 11.0, true, col);
                    vsep(ui, &th, 28.0);
                    label(ui, &format!("{} bars", app.effective_candles_slice().len()), 11.0, false, th.p.text_muted);
                    vsep(ui, &th, 28.0);
                    let desc = if app.replay.active { "REPLAY".to_string() } else { format!("{}", app.chart_type.label()) };
                    label(ui, &desc, 11.0, false, th.p.text_faint);
                });
            });
        });
}

/// Floating replay control bar at the bottom of the main plot.
pub fn replay_bar(ctx: &Context, app: &mut App, geom: &crate::chart_geo::Geom) {
    let th = app.th.clone();
    let n = app.effective_candles_slice().len();
    let pos = pos2(
        (geom.plot.center().x - 170.0).max(geom.plot.left() + 8.0),
        (geom.plot.bottom() - 48.0).max(geom.plot.top() + 8.0),
    );
    egui::Area::new(egui::Id::new("rchart_replay_bar"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            Frame::new()
                .fill(th.p.elevated)
                .stroke(Stroke::new(1.0, th.p.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(80) })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let playing = app.replay.playing;
                        if icon_btn(ui, if playing { Icon::Pause } else { Icon::Play }, if playing { "Pause replay" } else { "Play replay" }, playing, true, &th, 28.0).clicked() {
                            app.replay.playing = !playing;
                            app.replay.last_step = app.now();
                        }
                        if icon_btn(ui, Icon::StepForward, "Step forward one candle (→)", false, app.replay.pos + 1 < n, &th, 28.0).clicked() {
                            app.replay.playing = false;
                            app.replay_step(true);
                        }
                        if btn_small(ui, "−1", false, app.replay.pos > 0, &th).on_hover_text("Step back one candle (←)").clicked() {
                            app.replay.playing = false;
                            app.replay_step(false);
                        }
                        vsep(ui, &th, 28.0);
                        label(ui, &format!("Replay  {}/{}", app.replay.pos + 1, n), 12.0, true, th.p.text);
                        vsep(ui, &th, 28.0);
                        let sp = app.replay.speed;
                        if btn_small(ui, &format!("{sp:.0}x"), false, true, &th).on_hover_text("Replay speed").clicked() {
                            app.replay.speed = match sp.round() as i32 {
                                1 => 2.0,
                                2 => 4.0,
                                4 => 8.0,
                                _ => 1.0,
                            };
                        }
                        if btn_small(ui, "Exit", false, true, &th).clicked() {
                            app.exit_replay();
                        }
                    });
                });
        });
}

/// Toast notifications, stacked above the status bar.
pub fn toasts(ctx: &Context, app: &App) {
    if app.toasts.is_empty() {
        return;
    }
    let th = &app.th;
    egui::Area::new(egui::Id::new("rchart_toasts"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, [0.0, -42.0])
        .interactable(false)
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for t in &app.toasts {
                    let age = app.now() - t.born;
                    let fade: f32 = if age > 3.0 { ((1.0 - (age - 3.0) / 0.6).clamp(0.0, 1.0)) as f32 } else { 1.0 };
                    Frame::new()
                        .fill(with_alpha(th.p.elevated, fade))
                        .stroke(Stroke::new(1.0, with_alpha(t.color, 0.65 * fade)))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::symmetric(14, 8))
                        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha((80.0 * fade) as u8) })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 3.5, with_alpha(t.color, fade));
                                ui.label(
                                    egui::RichText::new(&t.text)
                                        .font(font(12.5, false))
                                        .color(with_alpha(th.p.text, fade)),
                                );
                            });
                        });
                }
            });
        });
}

/// Draw a small "×" close glyph (shared helper for painted components).
pub fn paint_x(p: &egui::Painter, center: egui::Pos2, r: f32, color: Color32) {
    let s = Stroke::new(1.4, color);
    p.line_segment([pos2(center.x - r, center.y - r), pos2(center.x + r, center.y + r)], s);
    p.line_segment([pos2(center.x + r, center.y - r), pos2(center.x - r, center.y + r)], s);
}
