//! Top bar, left drawing toolbar, status bar, replay controls and toast notifications.

//! The single top bar follows the TradingView layout: symbol selector, add button,

//! timeframe strip, chart type / indicators / alert / replay, undo-redo and the

//! right-aligned save / snapshot / fullscreen / theme / settings controls.

use crate::chart::next_chart_type;

use crate::dialogs::Dialog;

use crate::icons::{paint_icon, paint_logo, Icon};

pub use crate::sidebar::drawing_toolbar;

use crate::state::{App, SpanPreset};

use crate::theme::{font, with_alpha, Theme, ThemeMode};

use crate::tools::{Tool, ToolGroup};

use crate::widgets::*;

use egui::{
    pos2, vec2, Align, Align2, Color32, Context, CornerRadius, CursorIcon, Frame, Layout, Margin,
    Order, Painter, Rect, Response, Sense, Stroke, TopBottomPanel, ViewportCommand,
};

use rchart_core::{fmt_price, fmt_utc_datetime, AlertCondition, Timeframe};

use rchart_data::symbol_info;

pub const TOP_BAR_H: f32 = 46.0;

fn bar_frame(th: &Theme) -> Frame {
    Frame::new()
        .fill(th.p.panel)
        .inner_margin(Margin::symmetric(8, 0))
}

/// Flat icon-only button that never gets a border (top bar / toolbar style).

fn flat_icon_btn(
    ui: &mut egui::Ui,

    th: &Theme,

    icon: Icon,

    tip: &str,

    active: bool,

    enabled: bool,

    size: f32,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };

    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), sense);

    let hovered = enabled && resp.hovered();

    let (bg, fg) = if !enabled {
        (Color32::TRANSPARENT, th.p.text_faint)
    } else if active {
        (th.p.accent, Color32::WHITE)
    } else if hovered {
        (th.p.hover, th.p.text)
    } else {
        (Color32::TRANSPARENT, th.p.text_muted)
    };

    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
    }

    let knock = if bg == Color32::TRANSPARENT {
        th.p.panel
    } else {
        bg
    };

    paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), vec2(size * 0.52, size * 0.52)),
        fg,
        knock,
        1.45,
    );

    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };

    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

/// Borderless button with a custom-painted 15px glyph, optional text label, optional caret.

fn glyph_button(
    ui: &mut egui::Ui,

    th: &Theme,

    label: &str,

    active: bool,

    caret: bool,

    show_label: bool,

    glyph: impl FnOnce(&Painter, Rect, Color32, Color32),
) -> Response {
    let lf = font(12.5, active);

    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), lf.clone(), th.p.text);

    let label_w = if show_label { galley.size().x } else { 0.0 };

    let full_w =
        18.0 + 17.0 + if show_label { 5.0 + label_w } else { 0.0 } + if caret { 13.0 } else { 0.0 };

    let w = full_w.max(32.0);

    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());

    let hovered = resp.hovered();

    let bg = if active {
        th.p.selected
    } else if hovered {
        th.p.hover
    } else {
        Color32::TRANSPARENT
    };

    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    }

    let fg = if active {
        th.p.sel_text
    } else if hovered {
        th.p.text
    } else {
        th.p.text_muted
    };

    let knock = if bg == Color32::TRANSPARENT {
        th.p.panel
    } else {
        bg
    };

    let mut x = rect.left() + 9.0;

    glyph(
        ui.painter(),
        Rect::from_center_size(pos2(x + 7.5, rect.center().y), vec2(15.0, 15.0)),
        fg,
        knock,
    );

    x += 17.0 + if show_label { 5.0 } else { 0.0 };

    if show_label {
        ui.painter()
            .text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, lf, fg);

        x += label_w + 4.0;
    }

    if caret {
        paint_chevron_down(
            ui.painter(),
            pos2(x + 5.0, rect.center().y + 0.5),
            3.6,
            if hovered || active {
                fg
            } else {
                th.p.text_faint
            },
            1.3,
        );
    }

    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}

fn paint_candles_glyph(p: &Painter, rect: Rect, color: Color32, _bg: Color32) {
    let w = rect.width();

    let h = rect.height();

    for (i, (cx, wl, wh, bl, bh)) in [
        (0.20f32, 0.22f32, 0.84f32, 0.40f32, 0.66f32),
        (0.50f32, 0.08f32, 0.66f32, 0.22f32, 0.48f32),
        (0.80f32, 0.36f32, 0.96f32, 0.52f32, 0.80f32),
    ]
    .iter()
    .enumerate()
    {
        let x = rect.left() + cx * w;

        p.line_segment(
            [pos2(x, rect.top() + wl * h), pos2(x, rect.top() + wh * h)],
            Stroke::new(1.25, color),
        );

        let body = Rect::from_min_max(
            pos2(x - 2.3, rect.top() + bl * h),
            pos2(x + 2.3, rect.top() + bh * h),
        );

        if i == 0 {
            p.rect_filled(body, CornerRadius::same(1), color);
        } else {
            p.rect_stroke(
                body,
                CornerRadius::same(1),
                Stroke::new(1.2, color),
                egui::StrokeKind::Inside,
            );
        }
    }
}

fn paint_sliders_glyph(p: &Painter, rect: Rect, color: Color32, _bg: Color32) {
    let w = rect.width();

    let h = rect.height();

    for (y, kx) in [(0.20f32, 0.70f32), (0.50f32, 0.32f32), (0.80f32, 0.60f32)] {
        let yy = rect.top() + y * h;

        p.line_segment(
            [pos2(rect.left(), yy), pos2(rect.right(), yy)],
            Stroke::new(1.25, color),
        );

        let c = pos2(rect.left() + kx * w, yy);

        p.circle_filled(c, 2.3, color);
    }
}

fn render_workspace_tabs(ui: &mut egui::Ui, ctx: &Context, app: &mut App, th: &Theme) {
    egui::ScrollArea::horizontal()
        .id_salt("workspace_tabs_scroll")
        .max_width(f32::INFINITY)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let tabs: Vec<(usize, u64, String, crate::state::WorkspaceKind)> = app
                    .workspaces
                    .iter()
                    .enumerate()
                    .map(|(i, ws)| (i, ws.id, ws.name.clone(), ws.kind))
                    .collect();
                for (i, id, name, kind) in tabs {
                    let width = (ui
                        .painter()
                        .layout_no_wrap(
                            name.clone(),
                            font(11.5, app.active_workspace == Some(i)),
                            th.p.text,
                        )
                        .size()
                        .x
                        + 38.0)
                        .clamp(82.0, 142.0);
                    let (r, _) = ui.allocate_exact_size(vec2(width, 29.0), Sense::hover());
                    let resp = ui.interact(r, ui.id().with(("workspace_tab", id)), Sense::click());
                    let active = app.active_workspace == Some(i);
                    if active {
                        ui.painter().rect_filled(
                            r.shrink2(vec2(1.0, 1.0)),
                            CornerRadius::same(6),
                            th.p.selected,
                        );
                    } else if resp.hovered() {
                        ui.painter().rect_filled(
                            r.shrink2(vec2(1.0, 1.0)),
                            CornerRadius::same(6),
                            th.p.hover,
                        );
                    }
                    ui.painter().text(
                        pos2(r.left() + 9.0, r.center().y),
                        Align2::LEFT_CENTER,
                        &name,
                        font(11.5, active),
                        if active {
                            th.p.sel_text
                        } else {
                            th.p.text_muted
                        },
                    );
                    ui.painter().text(
                        pos2(r.right() - 13.0, r.center().y),
                        Align2::CENTER_CENTER,
                        "×",
                        font(13.0, false),
                        th.p.text_faint,
                    );
                    if resp.clicked() {
                        let close_hit = ctx
                            .input(|inp| inp.pointer.interact_pos())
                            .is_some_and(|p| p.x >= r.right() - 23.0);
                        if close_hit {
                            app.delete_workspace(i);
                        } else if !active {
                            app.switch_workspace(i);
                        }
                    }
                    resp.on_hover_text(format!("{} · {}", name, kind.label()));
                }
                if ui.button("+").clicked() {
                    app.new_workspace_open = true;
                    app.new_workspace_name = app.symbol.clone();
                    app.dialog = Dialog::Workspace;
                }
            });
        });
}

fn window_titlebar(ctx: &Context, app: &mut App, th: &Theme) {
    TopBottomPanel::top("rchart_native_titlebar")
        .exact_height(30.0)
        .frame(bar_frame(th))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("×").on_hover_text("Close window").clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }

                    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

                    if ui
                        .small_button(if maximized { "❐" } else { "□" })
                        .on_hover_text("Maximize / restore")
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                    }

                    if ui.small_button("—").on_hover_text("Minimize").clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }

                    render_workspace_tabs(ui, ctx, app, th);

                    let (r, drag) =
                        ui.allocate_exact_size(vec2(118.0, 30.0), Sense::click_and_drag());

                    ui.painter().text(
                        r.left_center() + vec2(5.0, 0.0),
                        Align2::LEFT_CENTER,
                        "RustChart",
                        font(12.0, true),
                        th.p.text_muted,
                    );

                    if drag.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                });
            });
        });
}

pub fn top_bar(ctx: &Context, app: &mut App) {
    let th = app.th.clone();

    window_titlebar(ctx, app, &th);

    TopBottomPanel::top("rchart_top")
        .exact_height(TOP_BAR_H)
        .frame(bar_frame(&th))
        .show(ctx, |ui| {
            // bottom hairline

            let full = ui.max_rect();

            ui.painter().line_segment(
                [
                    pos2(full.left(), full.bottom() - 0.5),
                    pos2(full.right(), full.bottom() - 0.5),
                ],
                Stroke::new(1.0, th.p.border),
            );

            let compact = ctx.screen_rect().width() < 1120.0;

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;

                // ---- brand mark (click opens shortcuts / about)

                let (lr, lresp) = ui.allocate_exact_size(vec2(32.0, 30.0), Sense::click());

                if lresp.hovered() {
                    ui.painter()
                        .rect_filled(lr, CornerRadius::same(6), th.p.hover);
                }

                ui.put(
                    Rect::from_center_size(lr.center(), vec2(25.0, 25.0)),
                    egui::Image::from_bytes(
                        "bytes://rustchart-app-icon",
                        include_bytes!("../assets/rustchart-icon.png"),
                    )
                    .fit_to_exact_size(vec2(25.0, 25.0)),
                );

                if lresp
                    .on_hover_text("RustChart — keyboard shortcuts (?)")
                    .clicked()
                {
                    app.dialog = Dialog::Shortcuts;
                }

                ui.add_space(4.0);

                // ---- symbol selector (ticker + description + caret)

                let info = symbol_info(&app.symbol);

                let ticker = info.ticker().to_string();

                let desc_full = info.description.clone();

                let tg = ui
                    .painter()
                    .layout_no_wrap(ticker.clone(), font(13.5, true), th.p.text);

                let desc_max = if compact { 0.0 } else { 122.0 };

                let desc_txt = if desc_max > 0.0 {
                    truncate_to_width(ui.painter(), &desc_full, font(11.0, false), desc_max)
                } else {
                    String::new()
                };

                let dg = ui.painter().layout_no_wrap(
                    desc_txt.clone(),
                    font(11.0, false),
                    th.p.text_muted,
                );

                let sw = 11.0
                    + tg.size().x
                    + if desc_max > 0.0 {
                        8.0 + dg.size().x
                    } else {
                        0.0
                    }
                    + 20.0;

                let (srect, sresp) = ui.allocate_exact_size(vec2(sw, 32.0), Sense::click());

                let shov = sresp.hovered();

                let sactive = app.dialog == Dialog::Search;

                let sbg = if sactive {
                    th.p.selected
                } else if shov {
                    th.p.hover
                } else {
                    Color32::TRANSPARENT
                };

                if sbg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(srect, CornerRadius::same(6), sbg);
                }

                let sfg = if sactive { th.p.sel_text } else { th.p.text };

                ui.painter().text(
                    pos2(srect.left() + 11.0, srect.center().y),
                    Align2::LEFT_CENTER,
                    ticker.clone(),
                    font(13.5, true),
                    sfg,
                );

                let dx = srect.left() + 11.0 + tg.size().x + 8.0;

                if desc_max > 0.0 {
                    ui.painter().text(
                        pos2(dx, srect.center().y),
                        Align2::LEFT_CENTER,
                        desc_txt,
                        font(11.0, false),
                        th.p.text_muted,
                    );
                }

                paint_chevron_down(
                    ui.painter(),
                    pos2(srect.right() - 13.0, srect.center().y + 0.5),
                    3.8,
                    if shov || sactive {
                        sfg
                    } else {
                        th.p.text_muted
                    },
                    1.3,
                );

                if sresp.on_hover_text("Open symbol search (Ctrl+K)").clicked() {
                    app.dialog = Dialog::Search;

                    app.search_autofocus = true;

                    app.search_query.clear();

                    app.search_class = "all".to_string();
                }

                // ---- add / remove current symbol from watchlist

                let watched = app.in_watchlist(&app.symbol);

                let (prect, presp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());

                let phov = presp.hovered();

                ui.painter().circle_stroke(
                    prect.center(),
                    13.0,
                    Stroke::new(
                        1.2,
                        if watched {
                            th.p.accent
                        } else if phov {
                            th.p.text
                        } else {
                            th.p.text_muted
                        },
                    ),
                );

                paint_icon(
                    ui.painter(),
                    Icon::Plus,
                    Rect::from_center_size(prect.center(), vec2(13.0, 13.0)),
                    if watched {
                        th.p.accent
                    } else if phov {
                        th.p.text
                    } else {
                        th.p.text_muted
                    },
                    th.p.panel,
                    1.5,
                );

                if presp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(if watched {
                        "Remove from watchlist"
                    } else {
                        "Add symbol to watchlist"
                    })
                    .clicked()
                {
                    let sym = app.symbol.clone();

                    app.toggle_watch(&sym);

                    app.toast(if watched {
                        format!("{ticker} removed from watchlist")
                    } else {
                        format!("{ticker} added to watchlist")
                    });
                }

                ui.add_space(3.0);

                divider(ui, &th, 30.0, 9.0);

                ui.add_space(2.0);

                // ---- timeframes

                for tf in Timeframe::ALL {
                    let active = app.timeframe == tf;

                    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());

                    let hov = resp.hovered();

                    let bg = if active {
                        th.p.selected
                    } else if hov {
                        th.p.hover
                    } else {
                        Color32::TRANSPARENT
                    };

                    if bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(r, CornerRadius::same(4), bg);
                    }

                    let fg = if active {
                        th.p.sel_text
                    } else if hov {
                        th.p.text
                    } else {
                        th.p.text_muted
                    };

                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        tf.label(),
                        font(12.0, active),
                        fg,
                    );

                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !active {
                        let s = app.symbol.clone();

                        app.apply_symbol(s, tf);
                    }
                }

                ui.add_space(3.0);

                divider(ui, &th, 30.0, 9.0);

                ui.add_space(3.0);

                // ---- chart type

                if glyph_button(
                    ui,
                    &th,
                    app.chart_type.label(),
                    false,
                    true,
                    !compact,
                    paint_candles_glyph,
                )
                .on_hover_text("Chart type — click to cycle")
                .clicked()
                {
                    app.chart_type = next_chart_type(app.chart_type);

                    app.mark_dirty();
                }

                // ---- indicators

                if glyph_button(
                    ui,
                    &th,
                    "Indicators",
                    false,
                    true,
                    !compact,
                    paint_sliders_glyph,
                )
                .on_hover_text("Add indicators")
                .clicked()
                {
                    app.dialog = Dialog::Indicators;

                    app.ind_query.clear();
                }

                // ---- alert

                let alert_resp =
                    glyph_button(ui, &th, "Alert", false, false, !compact, |p, r, fg, bg| {
                        paint_icon(p, Icon::Bell, r, fg, bg, 1.4);
                    });

                if alert_resp.clicked() {
                    if let Some(p) = app.current_price() {
                        let dec = symbol_info(&app.symbol).price_decimals();

                        app.alert_price_input = fmt_price(p, dec).replace(',', "");
                    } else {
                        app.alert_price_input.clear();
                    }

                    app.alert_message_input.clear();

                    app.alert_condition = AlertCondition::Crossing;

                    app.dialog = Dialog::Alert;
                }

                // ---- replay

                let replay_active = app.replay.active;

                if glyph_button(
                    ui,
                    &th,
                    "Replay",
                    replay_active,
                    false,
                    !compact,
                    |p, r, fg, bg| {
                        paint_icon(p, Icon::Replay, r, fg, bg, 1.4);
                    },
                )
                .on_hover_text("Bar replay — step through historical candles")
                .clicked()
                {
                    if replay_active {
                        app.exit_replay();
                    } else {
                        app.enter_replay();
                    }
                }

                ui.add_space(2.0);

                // ---- undo / redo

                let can_undo = !app.undo.is_empty();

                let can_redo = !app.redo.is_empty();

                if flat_icon_btn(ui, &th, Icon::Undo, "Undo (Ctrl+Z)", false, can_undo, 30.0)
                    .clicked()
                {
                    app.undo();
                }

                if flat_icon_btn(
                    ui,
                    &th,
                    Icon::Redo,
                    "Redo (Ctrl+Shift+Z)",
                    false,
                    can_redo,
                    30.0,
                )
                .clicked()
                {
                    app.redo();
                }

                // ---- right-aligned cluster

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;

                    if flat_icon_btn(
                        ui,
                        &th,
                        Icon::Paper,
                        "Trading panel (Paper · Broker · Alerts · History)",
                        app.right_open,
                        true,
                        32.0,
                    )
                    .clicked()
                    {
                        app.right_open = !app.right_open;

                        app.mark_dirty();
                    }

                    if flat_icon_btn(
                        ui,
                        &th,
                        Icon::Calculator,
                        "Risk & capital calculator",
                        app.dialog == Dialog::RiskCalculator,
                        true,
                        32.0,
                    )
                    .clicked()
                    {
                        app.right_tab = crate::state::RightTab::Paper;
                        app.dialog = Dialog::None;
                    }

                    if flat_icon_btn(
                        ui,
                        &th,
                        Icon::Settings,
                        "Shortcuts & help (?)",
                        false,
                        true,
                        32.0,
                    )
                    .clicked()
                    {
                        app.dialog = Dialog::Shortcuts;
                    }

                    let theme_icon = if app.th.mode == ThemeMode::Dark {
                        Icon::Sun
                    } else {
                        Icon::Moon
                    };

                    if flat_icon_btn(
                        ui,
                        &th,
                        theme_icon,
                        "Toggle light / dark theme",
                        false,
                        true,
                        32.0,
                    )
                    .clicked()
                    {
                        app.th.toggle();

                        app.th.apply(ctx);

                        app.mark_dirty();
                    }

                    if flat_icon_btn(
                        ui,
                        &th,
                        Icon::Fullscreen,
                        "Fullscreen (F11)",
                        app.fullscreen,
                        true,
                        32.0,
                    )
                    .clicked()
                    {
                        app.fullscreen = !app.fullscreen;

                        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(app.fullscreen));
                    }

                    if flat_icon_btn(
                        ui,
                        &th,
                        Icon::Camera,
                        "Take a snapshot (PNG)",
                        false,
                        true,
                        32.0,
                    )
                    .clicked()
                    {
                        app.pending_shot = true;
                    }

                    if !compact {
                        if text_btn(ui, "Save", false, true, &th)
                            .on_hover_text("Save layout (Ctrl+S)")
                            .clicked()
                        {
                            app.persist();

                            app.toast("Layout saved");
                        }
                    }

                    if flat_icon_btn(
                        ui,
                        &th,
                        Icon::Bell,
                        "Alerts",
                        app.dialog == Dialog::Alerts,
                        true,
                        30.0,
                    )
                    .clicked()
                    {
                        app.right_tab = crate::state::RightTab::Alerts;
                        app.dialog = Dialog::None;
                    }
                });
            });
        });
}

fn tool_button(
    ui: &mut egui::Ui,

    th: &Theme,

    icon: Icon,

    active: bool,

    enabled: bool,

    has_more: bool,

    size: f32,
) -> (Response, bool) {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };

    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), sense);

    let hovered = enabled && resp.hovered();

    let (bg, fg) = if !enabled {
        (Color32::TRANSPARENT, th.p.text_faint)
    } else if active {
        (th.p.selected, th.p.accent)
    } else if hovered {
        (th.p.hover, th.p.text)
    } else {
        (Color32::TRANSPARENT, th.p.text_muted)
    };

    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    }

    let icon_rect = Rect::from_center_size(rect.center(), vec2(size * 0.70, size * 0.70));

    let knock = if bg == Color32::TRANSPARENT {
        th.p.chart_bg
    } else {
        bg
    };

    paint_icon(ui.painter(), icon, icon_rect, fg, knock, 1.9);

    let mut corner = false;

    if has_more {
        let c = pos2(rect.right() - 5.0, rect.bottom() - 4.5);

        let col = if active || hovered {
            fg
        } else {
            th.p.text_faint
        };

        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                pos2(c.x - 4.0, c.y + 2.5),
                pos2(c.x + 2.5, c.y + 2.5),
                pos2(c.x + 2.5, c.y - 4.0),
            ],
            col,
            Stroke::NONE,
        ));

        if let Some(p) = resp.interact_pointer_pos() {
            if resp.clicked() && p.x > rect.right() - 16.0 && p.y > rect.bottom() - 16.0 {
                corner = true;
            }
        }
    }

    (resp, corner)
}

pub fn left_toolbar(ctx: &Context, app: &mut App) {
    let th = app.th.clone();

    let flyout_before = app.tool_flyout;

    let frame = Frame::new()
        .fill(th.p.chart_bg)
        .inner_margin(Margin::symmetric(5, 6));

    egui::SidePanel::left("rchart_tools")



        .exact_width(48.0)



        .resizable(false)



        .frame(frame)



        .show(ctx, |ui| {



            // hairline divider on the right edge



            let r = ui.max_rect();



            ui.painter().line_segment(



                [pos2(r.right() - 0.5, r.top()), pos2(r.right() - 0.5, r.bottom())],



                Stroke::new(1.0, th.p.border),



            );



            let bar_sep = |ui: &mut egui::Ui| {



                ui.add_space(3.0);



                let (rect, _) = ui.allocate_exact_size(vec2(26.0, 1.0), Sense::hover());



                ui.painter().rect_filled(rect, CornerRadius::same(0), th.p.border);



                ui.add_space(3.0);



            };



            egui::ScrollArea::vertical()



                .auto_shrink([false, false])



                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)



                .show(ui, |ui| {



                    ui.spacing_mut().item_spacing.y = 1.0;



                    ui.vertical_centered(|ui| {



                        for g in ToolGroup::ALL {



                            let tools = g.tools();



                            let has_more = tools.len() > 1;



                            let shown = app.group_tool(g);



                            let active = if g == ToolGroup::Cursor {



                                app.tool == Tool::Cursor



                            } else {



                                ToolGroup::of(app.tool) == g



                            };



                            let is_open = app.tool_flyout.is_some_and(|(fg, _)| fg == g);



                            let (resp, corner) = tool_button(ui, &th, shown.icon(), active || is_open, !app.lock_drawings || g == ToolGroup::Cursor, has_more, 38.0);



                            let tip = if has_more {



                                format!("{}\nMore {} tools: click again, the corner arrow, or right-click", shown.tooltip(), g.label())



                            } else {



                                shown.tooltip().to_string()



                            };



                            let resp = resp.on_hover_text(tip);



                            if !app.lock_drawings || g == ToolGroup::Cursor {



                                if has_more && (corner || resp.secondary_clicked()) {



                                    app.tool_flyout = if is_open {



                                        None



                                    } else {



                                        Some((g, pos2(50.0, resp.rect.top())))



                                    };



                                } else if resp.clicked() {



                                    if is_open {



                                        app.tool_flyout = None;



                                    } else if active {



                                        app.tool_flyout = Some((g, pos2(50.0, resp.rect.top())));



                                    } else {



                                        app.set_tool(app.group_tool(g));



                                    }



                                }



                            }



                            if g == ToolGroup::Cursor || g == ToolGroup::Arrow {



                                bar_sep(ui);



                            }



                        }



                        ui.add_space(2.0);



                        let (rect, _) = ui.allocate_exact_size(vec2(26.0, 1.0), Sense::hover());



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



                            36.0,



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



                            36.0,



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



                            36.0,



                        )



                        .clicked()



                        {



                            app.hide_drawings = !app.hide_drawings;



                        }



                        ui.add_space(4.0);



                        let has_sel = app.selected.is_some();



                        if icon_btn(ui, Icon::Trash, "Delete selected drawing (Del)", false, has_sel, &th, 36.0).clicked() {



                            app.delete_selected();



                        }



                        let has_any = !app.drawings.drawings.is_empty();



                        if icon_btn(ui, Icon::TrashAll, "Remove all drawings on this symbol", false, has_any, &th, 36.0).clicked() {



                            app.clear_drawings();



                        }

                        ui.add_space(6.0);

                        let (rect, _) = ui.allocate_exact_size(vec2(26.0, 1.0), Sense::hover());

                        ui.painter().rect_filled(rect, CornerRadius::same(0), th.p.border);

                        ui.add_space(4.0);

                        if icon_btn(ui, Icon::Plus, "New workspace", false, true, &th, 34.0).clicked(){

                            app.new_workspace_open = true;

                            app.new_workspace_name = app.symbol.clone();

                            app.dialog = Dialog::Workspace;

                        }

                        let ws_infos: Vec<(String, String, bool)> = (0..app.workspaces.len())

                            .map(|i| {

                                let ws = &app.workspaces[i];

                                let active = app.active_workspace == Some(i);

                                let name = if ws.name.len() > 10 { &ws.name[..10] } else { &ws.name };

                                (format!("{} ({})", name, ws.kind.label()), format!("{} ({})", ws.name, ws.kind.label()), active)

                            })

                            .collect();

                        for (i, (label, tip, active)) in ws_infos.into_iter().enumerate(){

                            let resp = icon_btn(ui, if active { Icon::Target } else { Icon::Dot }, &label, active, true, &th, 34.0);

                            if resp.clicked(){

                                app.switch_workspace(i);

                            }

                            if resp.hovered(){

                                resp.on_hover_text(&tip);

                            }

                        }





    });

                });



        });

    // ---- tool-section flyout (TV-style list of tools inside the section)

    let Some((group, anchor)) = app.tool_flyout else {
        return;
    };

    if group.tools().len() <= 1 {
        app.tool_flyout = None;

        return;
    }

    let row_h = 30.0;

    let width = 214.0;

    let header_h = 26.0;

    let height = header_h + group.tools().len() as f32 * row_h + 10.0;

    let screen = ctx.screen_rect();

    let y = anchor
        .y
        .min((screen.bottom() - height - 8.0).max(screen.top() + 8.0));

    let mut chosen: Option<Tool> = None;

    let area = egui::Area::new(egui::Id::new("rchart-tool-flyout"))
        .order(Order::Foreground)
        .fixed_pos(pos2(anchor.x, y))
        .show(ctx, |ui| {
            Frame::new()
                .fill(th.p.elevated)
                .stroke(Stroke::new(1.0, th.p.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(6, 6))
                .shadow(egui::epaint::Shadow {
                    offset: [2, 8],

                    blur: 20,

                    spread: 0,

                    color: Color32::from_black_alpha(110),
                })
                .show(ui, |ui| {
                    ui.set_width(width - 12.0);

                    ui.horizontal(|ui| {
                        label(
                            ui,
                            group.label().to_uppercase().as_str(),
                            9.5,
                            true,
                            th.p.text_faint,
                        );
                    });

                    ui.add_space(3.0);

                    for &t in group.tools() {
                        let active = app.tool == t;

                        let bg_col = if active { th.p.selected } else { th.p.hover };

                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(width - 12.0, row_h - 2.0), Sense::click());

                        let hov = resp.hovered();

                        if active || hov {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(5),
                                if active {
                                    th.p.selected
                                } else {
                                    with_alpha(bg_col, 0.9)
                                },
                            );
                        }

                        let fg = if active {
                            th.p.sel_text
                        } else if hov {
                            th.p.text
                        } else {
                            th.p.text_muted
                        };

                        let knock = if active {
                            th.p.selected
                        } else if hov {
                            th.p.hover
                        } else {
                            th.p.elevated
                        };

                        paint_icon(
                            ui.painter(),
                            t.icon(),
                            Rect::from_center_size(
                                pos2(rect.left() + 20.0, rect.center().y),
                                vec2(20.0, 20.0),
                            ),
                            fg,
                            knock,
                            1.7,
                        );

                        ui.painter().text(
                            pos2(rect.left() + 38.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            t.tooltip(),
                            font(12.0, active),
                            if active { th.p.sel_text } else { fg },
                        );

                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            chosen = Some(t);
                        }
                    }
                });
        });

    if let Some(t) = chosen {
        app.set_tool(t);
    } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.tool_flyout = None;
    } else if app.tool_flyout == flyout_before {
        let clicked_out = ctx.input(|i| {
            i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area.response.rect.contains(p) && p.x > 50.0)
        });

        if clicked_out {
            app.tool_flyout = None;
        }
    }
}

/// Compact borderless text button for the bottom status bar.

fn status_btn(ui: &mut egui::Ui, label: &str, active: bool, th: &Theme) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(11.0, active), th.p.text_muted);

    let w = galley.size().x + 12.0;

    let (rect, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click());

    let hov = resp.hovered();

    let bg = if active {
        th.p.selected
    } else if hov {
        th.p.hover
    } else {
        Color32::TRANSPARENT
    };

    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(3), bg);
    }

    let fg = if active {
        th.p.sel_text
    } else if hov {
        th.p.text
    } else {
        th.p.text_muted
    };

    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font(11.0, active),
        fg,
    );

    resp.on_hover_cursor(CursorIcon::PointingHand)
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
                    let r = status_btn(ui, p.label(), false, &th);

                    if r.on_hover_text("Zoom chart to this range").clicked() {
                        app.pending_span = Some(p);

                        if p == SpanPreset::All {
                            app.fit_pending = false;
                        }

                        app.frozen_range = None;
                    }
                }

                divider(ui, &th, 24.0, 9.0);

                if status_btn(ui, "%", app.pct_scale, &th)
                    .on_hover_text("Percent scale (relative to first visible candle)")
                    .clicked()
                {
                    app.pct_scale = !app.pct_scale;

                    app.mark_dirty();
                }

                if status_btn(ui, "log", app.log_scale, &th)
                    .on_hover_text("Logarithmic price scale")
                    .clicked()
                {
                    app.log_scale = !app.log_scale;

                    app.frozen_range = None;

                    app.mark_dirty();
                }

                let auto_on = app.frozen_range.is_none();

                if status_btn(ui, "auto", auto_on, &th)
                    .on_hover_text("Auto-scale price axis and reset view")
                    .clicked()
                {
                    app.fit_pending = true;

                    app.frozen_range = None;

                    app.auto_scale = true;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    let now = crate::state::now_ms();

                    label(
                        ui,
                        &format!("{} UTC", fmt_utc_datetime(now)),
                        11.0,
                        false,
                        th.p.text_muted,
                    );

                    divider(ui, &th, 24.0, 9.0);

                    let (txt, col) = if app.replay.active {
                        ("Replay mode".to_string(), th.p.accent)
                    } else if app.live_connected {
                        (app.live_source_label(), th.p.up)
                    } else if app.loading {
                        ("Connecting…".to_string(), th.p.warning)
                    } else {
                        ("Offline".to_string(), th.p.down)
                    };

                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());

                    ui.painter().circle_filled(dot.center(), 3.2, col);

                    label(ui, &txt, 11.0, true, col);

                    divider(ui, &th, 24.0, 9.0);

                    label(
                        ui,
                        &format!("{} bars", app.effective_candles_slice().len()),
                        11.0,
                        false,
                        th.p.text_muted,
                    );

                    divider(ui, &th, 24.0, 9.0);

                    let desc = if app.replay.active {
                        "REPLAY".to_string()
                    } else {
                        app.chart_type.label().to_string()
                    };

                    label(ui, &desc, 11.0, false, th.p.text_faint);
                });
            });
        });
}

/// Floating replay control bar at the bottom of the main plot.

pub fn replay_bar(ctx: &Context, app: &mut App, geom: &crate::chart_geo::Geom) {
    let th = app.th.clone();

    // Replay navigation must use the full history length, not the visible

    // replay slice (which is intentionally truncated at the current cursor).

    let n = app.candles.len();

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
                .shadow(egui::epaint::Shadow {
                    offset: [0, 4],

                    blur: 14,

                    spread: 0,

                    color: Color32::from_black_alpha(80),
                })
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            let playing = app.replay.playing;

                            if icon_btn(
                                ui,
                                if playing { Icon::Pause } else { Icon::Play },
                                if playing {
                                    "Pause replay"
                                } else {
                                    "Play replay"
                                },
                                playing,
                                true,
                                &th,
                                28.0,
                            )
                            .clicked()
                            {
                                app.replay.playing = !playing;

                                app.replay.last_step = app.now();
                            }

                            if icon_btn(
                                ui,
                                Icon::StepForward,
                                "Step forward one candle (Right arrow)",
                                false,
                                app.replay.pos + 1 < n,
                                &th,
                                28.0,
                            )
                            .clicked()
                            {
                                app.replay.playing = false;

                                app.replay_step(true);
                            }

                            if btn_small(ui, "−1", false, app.replay.pos > 0, &th)
                                .on_hover_text("Step back one candle (Left arrow)")
                                .clicked()
                            {
                                app.replay.playing = false;

                                app.replay_step(false);
                            }

                            vsep(ui, &th, 28.0);

                            label(
                                ui,
                                &format!("Replay  {}/{}", app.replay.pos + 1, n),
                                12.0,
                                true,
                                th.p.text,
                            );

                            vsep(ui, &th, 28.0);

                            let sp = app.replay.speed;

                            if btn_small(ui, &format!("{sp:.0}x"), false, true, &th)
                                .on_hover_text("Replay speed")
                                .clicked()
                            {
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

                        if n > 1 {
                            let mut seek = app.replay.pos.min(n - 1);

                            let response = ui.add_sized(
                                vec2(300.0, 16.0),
                                egui::Slider::new(&mut seek, 0..=n - 1).show_value(false),
                            );

                            if response.changed() {
                                app.replay.playing = false;

                                app.replay.pos = seek;

                                app.recompute_indicators();
                            }

                            response.on_hover_text("Seek to any historical candle");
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

                    let fade: f32 = if age > 3.0 {
                        ((1.0 - (age - 3.0) / 0.6).clamp(0.0, 1.0)) as f32
                    } else {
                        1.0
                    };

                    Frame::new()
                        .fill(with_alpha(th.p.elevated, fade))
                        .stroke(Stroke::new(1.0, with_alpha(t.color, 0.65 * fade)))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::symmetric(14, 8))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 4],

                            blur: 14,

                            spread: 0,

                            color: Color32::from_black_alpha((80.0 * fade) as u8),
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (dot, _) =
                                    ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());

                                ui.painter().circle_filled(
                                    dot.center(),
                                    3.5,
                                    with_alpha(t.color, fade),
                                );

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

    p.line_segment(
        [
            pos2(center.x - r, center.y - r),
            pos2(center.x + r, center.y + r),
        ],
        s,
    );

    p.line_segment(
        [
            pos2(center.x + r, center.y - r),
            pos2(center.x - r, center.y + r),
        ],
        s,
    );
}
