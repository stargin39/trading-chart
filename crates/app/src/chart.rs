//! Chart canvas orchestration: layout, view fitting, price range, zoom/pan,
//! legend actions, context menu and delegation of pointer drawing logic.

use crate::chart_geo::{symbol_decimals, Geom, SubPane};
use crate::chart_input;
use crate::dialogs::Dialog;
use crate::panels;
use crate::state::{App, ChartType};
use crate::ChartZone;
use egui::{pos2, vec2, PointerButton, Rect, Response, Sense, Ui};
use rchart_core::{fmt_price, Candle};

pub fn next_chart_type(t: ChartType) -> ChartType {
    match t {
        ChartType::Candles => ChartType::Hollow,
        ChartType::Hollow => ChartType::HeikinAshi,
        ChartType::HeikinAshi => ChartType::Bars,
        ChartType::Bars => ChartType::Line,
        ChartType::Line => ChartType::Area,
        ChartType::Area => ChartType::Candles,
    }
}

/// Compute the visible price range (low, high) for the main pane with padding.
pub fn compute_range(app: &App, data: &[Candle], i0: usize, i1: usize) -> (f64, f64) {
    if data.is_empty() || i0 > i1 || i1 >= data.len() {
        return (0.0, 1.0);
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let closes_only = matches!(app.chart_type, ChartType::Line | ChartType::Area);
    for c in &data[i0..=i1] {
        if closes_only {
            lo = lo.min(c.close);
            hi = hi.max(c.close);
        } else {
            lo = lo.min(c.low);
            hi = hi.max(c.high);
        }
    }
    for inst in &app.indicators {
        if !inst.visible || !inst.def.overlay {
            continue;
        }
        for pl in &inst.plots {
            if pl.data.is_empty() {
                continue;
            }
            let end = i1.min(pl.data.len() - 1);
            if i0 > end {
                continue;
            }
            for v in pl.data[i0..=end].iter().flatten() {
                if v.is_finite() {
                    lo = lo.min(*v);
                    hi = hi.max(*v);
                }
            }
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 1.0);
    }
    let span = hi - lo;
    let pad = if span > 0.0 {
        span * 0.08
    } else {
        (hi.abs() * 0.01).max(1e-9)
    };
    let mut pmin = lo - pad;
    let mut pmax = hi + pad;
    if app.log_scale {
        if pmin <= 0.0 {
            pmin = (lo * 0.9).max(1e-12);
        }
        if pmax <= pmin {
            pmax = pmin * 1.01;
        }
    }
    if !pmin.is_finite() || !pmax.is_finite() || pmax <= pmin {
        return (0.0, 1.0);
    }
    (pmin, pmax)
}


fn effective_divider_height(total_h: f32, count: usize, requested: f32) -> f32 {
    if count <= 1 {
        return requested.max(0.0);
    }
    let available = (total_h - 50.0).max(0.0) / (count - 1) as f32;
    requested.max(0.0).min(available)
}

/// Fit saved/automatic indicator pane heights into the available chart viewport.
/// The main pane keeps at least 50px whenever the viewport can accommodate it;
/// sub-panes keep a 40px minimum whenever the remaining space permits.
fn normalized_sub_pane_heights(
    total_h: f32,
    count: usize,
    stored: &[f32],
    divider: f32,
) -> Vec<f32> {
    if count == 0 {
        return Vec::new();
    }

    let total_h = if total_h.is_finite() { total_h.max(0.0) } else { 0.0 };
    let divider_total = divider.max(0.0) * count.saturating_sub(1) as f32;
    let available = (total_h - 50.0 - divider_total).max(0.0);
    if available <= 0.0 {
        return vec![0.0; count];
    }

    let auto = (total_h * 0.21)
        .clamp(60.0, 168.0)
        .min(available / count as f32);
    let desired = if stored.len() == count
        && stored.iter().all(|h| h.is_finite() && *h > 0.0)
    {
        stored.to_vec()
    } else {
        vec![auto; count]
    };

    let desired_total: f64 = desired.iter().map(|h| *h as f64).sum();
    let min_total = 40.0 * count as f32;
    if desired_total <= available as f64 && desired.iter().all(|h| *h >= 40.0) {
        return desired;
    }
    if available < min_total {
        return vec![available / count as f32; count];
    }

    let extra_available = available - min_total;
    let weights: Vec<f64> = desired.iter().map(|h| (*h as f64 - 40.0).max(0.0)).collect();
    let weight_total: f64 = weights.iter().sum();
    if weight_total <= f64::EPSILON {
        return vec![40.0 + extra_available / count as f32; count];
    }
    weights
        .iter()
        .map(|w| 40.0 + extra_available * (*w / weight_total) as f32)
        .collect()
}

/// Apply fit / span presets and clamp the view, then build the geometry.
pub fn build_geom(app: &mut App, area: Rect, data: &[Candle]) -> Geom {
    let n = data.len();
    let price_axis = Rect::from_min_max(
        pos2(area.right() - 78.0, area.top()),
        pos2(area.right(), area.bottom() - 26.0),
    );
    let time_axis = Rect::from_min_max(pos2(area.left(), area.bottom() - 26.0), area.max);
    let content = Rect::from_min_max(area.min, pos2(area.right() - 78.0, area.bottom() - 26.0));

    let sub_indices: Vec<usize> = app
        .indicators
        .iter()
        .enumerate()
        .filter(|(_, i)| !i.def.overlay && i.visible)
        .map(|(k, _)| k)
        .collect();
    let m = sub_indices.len();
    let total_h = content.height().max(1.0);
    // Keep divider rectangles inside the viewport even with many sub-panes.
    let divider = effective_divider_height(total_h, m, 4.0);
    let dividers_total = divider * (m as f32 - 1.0).max(0.0);
    let sub_h = normalized_sub_pane_heights(
        total_h,
        m,
        &app.sub_pane_heights,
        divider,
    );
    let sub_total: f32 = sub_h.iter().sum::<f32>() + dividers_total;
    let main_h = (total_h - sub_total).clamp(0.0, total_h);
    let plot = Rect::from_min_max(
        pos2(content.left(), content.top()),
        pos2(content.right(), content.top() + main_h),
    );
    let mut subs = Vec::with_capacity(m);
    let mut dividers = Vec::with_capacity(m.saturating_sub(1));
    let mut cursor_y = content.top() + main_h;
    for (k, idx) in sub_indices.iter().enumerate() {
        let h = sub_h.get(k).copied().unwrap_or(0.0);
        let top = cursor_y;
        let bottom = (top + h).min(content.bottom());
        subs.push(SubPane {
            idx: *idx,
            rect: Rect::from_min_max(pos2(content.left(), top), pos2(content.right(), bottom)),
        });
        if k < m - 1 {
            let dy = bottom;
            dividers.push(Rect::from_min_max(
                pos2(content.left(), dy - divider * 0.5),
                pos2(content.right(), dy + divider * 0.5),
            ));
        }
        cursor_y = bottom + divider;
    }
    let plot_w = plot.width().max(10.0);
    app.plot_w = plot_w;

    if app.fit_pending {
        app.fit_pending = false;
        if n > 0 {
            let visible = n.min(150);
            app.bar_width = (plot_w / (visible as f32 + 8.0)).clamp(0.4, 60.0);
            app.right_edge = n as f64 + 6.0;
        }
    }
    if let Some(preset) = app.pending_span.take() {
        if n > 0 {
            match preset.span_ms(data[n - 1].ts) {
                Some(span) => {
                    let start_ts = data[n - 1].ts - span;
                    let count = data.iter().filter(|c| c.ts >= start_ts).count().max(2);
                    app.bar_width = (plot_w / (count as f32 + 8.0)).clamp(0.2, 60.0);
                    app.right_edge = n as f64 + 6.0;
                }
                None => {
                    app.bar_width = (plot_w / ((n as f32) + 10.0)).clamp(0.2, 60.0);
                    app.right_edge = n as f64 + 5.0;
                }
            }
        }
    }

    let min_bw = (plot_w / (n.max(20) as f32 + 12.0)).clamp(0.05, 2.0);
    app.bar_width = app.bar_width.clamp(min_bw, 64.0);
    if n > 0 {
        let visible_bars = plot_w / app.bar_width;
        let max_right = n as f64 + (visible_bars * 0.8).max(10.0) as f64;
        let min_right = (visible_bars as f64 * 0.25).min(n as f64).max(2.0);
        if app.right_edge > max_right {
            app.right_edge = max_right;
        }
        if app.right_edge < min_right {
            app.right_edge = min_right;
        }
    }

    let mut geom = Geom {
        area,
        plot,
        price_axis,
        time_axis,
        subs,
        dividers,
        bar_width: app.bar_width,
        right_edge: app.right_edge,
        n,
        pmin: 0.0,
        pmax: 1.0,
        log: app.log_scale,
        dec: symbol_decimals(&app.symbol),
        pct: app.pct_scale,
        base_price: 0.0,
    };

    if n > 0 {
        let (i0, i1) = geom.visible_indices();
        let (pmin, pmax) = if let Some(f) = app.drag_range {
            f
        } else if let Some(f) = app.frozen_range {
            f
        } else {
            compute_range(app, data, i0, i1)
        };
        geom.pmin = pmin;
        geom.pmax = pmax;
        geom.base_price = if i0 > 0 {
            data[i0 - 1].close
        } else {
            data[0].open
        };
        if geom.base_price <= 0.0 {
            geom.base_price = data[0].close.max(1e-9);
        }
    }
    geom
}

fn handle_scroll(app: &mut App, ctx: &egui::Context, geom: &Geom, ptr: egui::Pos2) {
    if geom.n == 0 {
        return;
    }
    let (scroll, zoom_delta, mods) =
        ctx.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers));
    let over_plot = geom.plot.contains(ptr);
    let over_axis = geom.price_axis.contains(ptr);
    let over_time = geom.time_axis.contains(ptr);

    // pinch-zoom or ctrl+wheel
    let pinch = if (zoom_delta - 1.0).abs() > 1e-4 && (over_plot || over_axis) {
        zoom_delta
    } else {
        1.0
    };
    let wheel_y = if over_plot || over_axis || over_time {
        scroll.y
    } else {
        0.0
    };
    let wheel_x = if over_plot || over_axis || over_time {
        scroll.x
    } else {
        0.0
    };

    if pinch != 1.0 {
        let anchor_x = if over_plot || over_axis {
            ptr.x.clamp(geom.plot.left(), geom.plot.right())
        } else {
            geom.plot.right()
        };
        let anchor_idx = if over_axis {
            geom.right_edge
        } else {
            geom.idx_at(anchor_x)
        };
        zoom_around(app, geom, anchor_idx, pinch, over_axis);
        return;
    }

    if over_axis && wheel_y.abs() > 0.0 {
        // scale the price axis around its centre
        let cur = app.frozen_range.unwrap_or((geom.pmin, geom.pmax));
        let c = (cur.0 + cur.1) * 0.5;
        let half = (cur.1 - cur.0) * 0.5;
        let factor = (-wheel_y * 0.0022).exp();
        let mut new_half = half * factor as f64;
        let min_half = (c.abs() * 1e-6).max(1e-10);
        if new_half < min_half {
            new_half = min_half;
        }
        let mut lo = c - new_half;
        let hi = c + new_half;
        if app.log_scale && lo <= 0.0 {
            lo = c * 0.01;
        }
        app.frozen_range = Some((lo, hi));
        app.auto_scale = false;
        return;
    }

    if over_time && wheel_y.abs() > 0.0 {
        // zoom time axis around the right edge
        zoom_around(app, geom, geom.right_edge, (-wheel_y * 0.0022).exp(), false);
        return;
    }

    if over_plot {
        if wheel_x.abs() > 0.0 {
            app.right_edge -= (wheel_x / geom.bar_width) as f64;
        }
        if wheel_y.abs() > 0.0 {
            let anchor = geom.idx_at(ptr.x.clamp(geom.plot.left(), geom.plot.right()));
            let factor = (wheel_y * 0.0018).exp();
            zoom_around(app, geom, anchor, factor, false);
        }
        let _ = mods;
    }
}

fn zoom_around(app: &mut App, geom: &Geom, anchor_idx: f64, factor: f32, price_axis: bool) {
    if !factor.is_finite() || factor <= 0.0 {
        return;
    }
    if price_axis {
        // vertical zoom of price axis around the pointer's price
        let cur = app.frozen_range.unwrap_or((geom.pmin, geom.pmax));
        let c = (cur.0 + cur.1) * 0.5;
        let half = (cur.1 - cur.0) * 0.5;
        let new_half = (half * factor as f64).max(c.abs() * 1e-6).max(1e-10);
        let mut lo = c - new_half;
        let hi = c + new_half;
        if app.log_scale && lo <= 0.0 {
            lo = c * 0.01;
        }
        app.frozen_range = Some((lo, hi));
        app.auto_scale = false;
        return;
    }
    let plot_w = geom.plot.width().max(10.0);
    let min_bw = (plot_w / (geom.n.max(20) as f32 * 1.0 + 12.0)).clamp(0.05, 2.0);
    let new_bw = (geom.bar_width * factor).clamp(min_bw, 64.0);
    if (new_bw - geom.bar_width).abs() < 1e-6 {
        return;
    }
    let visible_bars = plot_w / new_bw;
    app.bar_width = new_bw;
    app.right_edge = anchor_idx + (geom.right_edge - anchor_idx) * (geom.bar_width / new_bw) as f64;
    let n = geom.n as f64;
    let max_right = n + (visible_bars * 0.8).max(10.0) as f64;
    let min_right = (visible_bars as f64 * 0.25).min(n).max(2.0);
    app.right_edge = app.right_edge.clamp(min_right, max_right);
    // if the user zoomed all the way out, clear manual price scale as well? keep it.
}

/// Draw the chart area and process all interactions.
pub fn show(ui: &mut Ui, app: &mut App) {
    let area = ui.available_rect_before_wrap();
    if area.width() < 220.0 || area.height() < 180.0 {
        ui.allocate_rect(area, Sense::hover());
        return;
    }
    let resp: Response = ui.allocate_rect(area, Sense::click_and_drag());
    let ctx = ui.ctx().clone();

    let data: Vec<Candle> = app.effective_candles_slice().to_vec();
    let geom: Geom = build_geom(app, area, &data);
    let geom = Geom {
        subs: geom.subs.clone(),
        ..geom
    };

    let hover = resp.hover_pos().filter(|p| area.contains(*p));
    if let Some(hp) = hover {
        if geom.plot.contains(hp) && data.len() > 0 {
            app.ctx_price = Some(geom.price_at(hp.y));
        } else {
            app.ctx_price = None;
        }
    } else {
        app.ctx_price = None;
    }

    // chart legend zones (indicator settings / remove buttons)
    let mut zones: Vec<(Rect, ChartZone)> = Vec::new();
    {
        let painter = ui.painter_at(area);
        crate::chart_paint::paint(app, &app.th, &painter, &geom, &data, hover, &mut zones);
    }

    let click_pos = resp.interact_pointer_pos();
    let primary_click = resp.clicked_by(PointerButton::Primary);
    let mut zone_clicked = false;
    if primary_click {
        if let Some(cp) = click_pos {
            for (r, z) in &zones {
                if r.contains(cp) {
                    zone_clicked = true;
                    match *z {
                        ChartZone::IndRemove(i) => app.remove_indicator(i),
                        ChartZone::IndSettings(i) => {
                            if i < app.indicators.len() {
                                app.dialog = Dialog::IndicatorSettings(i);
                            }
                        }
                    }
                    break;
                }
            }
        }
    }

    // zoom / scroll
    if resp.hovered() {
        if let Some(p) = hover {
            handle_scroll(app, &ctx, &geom, p);
        }
    }

    // reset view when fit changed the geometry this frame (view flags applied before paint)
    // pointer / keyboard drawing logic
    chart_input::handle(ui, app, &resp, &geom, &data, zone_clicked);

    // cursor feedback
    if resp.hovered() {
        if let Some(p) = hover {
            if app.drag.is_some() || app.panning {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if app.tool != crate::tools::Tool::Cursor {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            } else if let Some((_, h)) = crate::chart_drawings::hit_drawing(
                &geom,
                &data,
                app.timeframe,
                &app.drawings.drawings,
                app.selected,
                app.hide_drawings,
                p,
            ) {
                ctx.set_cursor_icon(if h.is_some() {
                    egui::CursorIcon::ResizeNwSe
                } else {
                    egui::CursorIcon::Grab
                });
            }
        }
    }

    // context menu
    resp.context_menu(|ui| {
        ui.set_min_width(210.0);
        if ui.button("Reset chart view").clicked() {
            app.fit_pending = true;
            app.frozen_range = None;
            app.auto_scale = true;
            ui.close_menu();
        }
        if ui.button("Zoom in").clicked() {
            app.bar_width = (app.bar_width * 1.25).min(64.0);
            ui.close_menu();
        }
        if ui.button("Zoom out").clicked() {
            app.bar_width = (app.bar_width * 0.8).max(0.05);
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Add alert at this price…").clicked() {
            if let Some(price) = app.ctx_price.or_else(|| app.current_price()) {
                app.alert_price_input = fmt_price(price, geom.dec).replace(',', "");
                app.alert_message_input.clear();
                app.dialog = Dialog::Alert;
            }
            ui.close_menu();
        }
        if ui.button("Set alert price to last price").clicked() {
            if let Some(price) = app.current_price() {
                app.alert_price_input = fmt_price(price, geom.dec).replace(',', "");
                app.dialog = Dialog::Alert;
            }
            ui.close_menu();
        }
        ui.separator();
        let grid_label = if app.show_grid {
            "Hide grid"
        } else {
            "Show grid"
        };
        if ui.button(grid_label).clicked() {
            app.show_grid = !app.show_grid;
            app.mark_dirty();
            ui.close_menu();
        }
        let log_label = if app.log_scale {
            "Disable log scale"
        } else {
            "Enable log scale"
        };
        if ui.button(log_label).clicked() {
            app.log_scale = !app.log_scale;
            app.frozen_range = None;
            app.mark_dirty();
            ui.close_menu();
        }
        let pct_label = if app.pct_scale {
            "Show price"
        } else {
            "Show percent change"
        };
        if ui.button(pct_label).clicked() {
            app.pct_scale = !app.pct_scale;
            app.mark_dirty();
            ui.close_menu();
        }
        if app.frozen_range.is_some() && ui.button("Auto-scale price axis").clicked() {
            app.frozen_range = None;
            app.auto_scale = true;
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(
                app.selected.is_some(),
                egui::Button::new("Delete selected drawing"),
            )
            .clicked()
        {
            app.delete_selected();
            ui.close_menu();
        }
        if ui
            .add_enabled(
                !app.drawings.drawings.is_empty(),
                egui::Button::new("Clear all drawings"),
            )
            .clicked()
        {
            app.clear_drawings();
            ui.close_menu();
        }
    });

    // floating toolbars (egui Areas above the chart)
    panels::drawing_toolbar(&ctx, app, &geom, &data, area);
    if app.replay.active {
        panels::replay_bar(&ctx, app, &geom);
    }
    // keep the anchor point used by the toolbar from being flagged unused
    let _ = vec2(0.0, 0.0);
}

#[cfg(test)]
mod sub_pane_layout_tests {
    use super::*;

    #[test]
    fn huge_saved_heights_are_normalized_without_nan_or_infinity() {
        let heights = normalized_sub_pane_heights(500.0, 2, &[f32::MAX, f32::MAX], 4.0);
        assert!(heights.iter().all(|h| h.is_finite() && *h >= 40.0));
        assert!((heights.iter().sum::<f32>() - 446.0).abs() < 1e-2);
    }

    #[test]
    fn many_dividers_are_clamped_to_the_available_viewport() {
        let divider = effective_divider_height(154.0, 30, 4.0);
        assert!(divider >= 0.0);
        assert!(divider * 29.0 <= 104.0 + 1e-4);
    }

    #[test]
    fn auto_heights_are_available_to_resize_before_first_manual_drag() {
        let heights = normalized_sub_pane_heights(500.0, 2, &[], 4.0);
        assert_eq!(heights.len(), 2);
        assert!(heights.iter().all(|h| *h >= 40.0));
        assert!(heights.iter().sum::<f32>() + 4.0 + 50.0 <= 500.0 + 1e-4);
    }

    #[test]
    fn saved_heights_are_scaled_to_fit_without_clipping_the_last_pane() {
        let heights = normalized_sub_pane_heights(300.0, 2, &[220.0, 180.0], 4.0);
        assert!((heights.iter().sum::<f32>() - 246.0).abs() < 1e-3);
        assert!(heights.iter().all(|h| *h >= 40.0));
    }

    #[test]
    fn small_viewports_share_space_without_negative_or_overflowing_panes() {
        let heights = normalized_sub_pane_heights(130.0, 2, &[90.0, 90.0], 4.0);
        assert!(heights.iter().all(|h| h.is_finite() && *h >= 0.0));
        assert!((heights.iter().sum::<f32>() + 4.0 + 50.0 - 130.0).abs() < 1e-3);
    }

    #[test]
    fn changing_indicator_count_discards_incompatible_saved_height_shape() {
        let heights = normalized_sub_pane_heights(500.0, 3, &[120.0, 80.0], 4.0);
        assert_eq!(heights.len(), 3);
        assert!(heights.iter().all(|h| *h >= 40.0));
    }
}
