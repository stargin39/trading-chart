//! Pointer & keyboard interaction for the chart canvas: drawing tools, drawing
//! selection / dragging, panning, axis scaling and shortcuts.

use crate::chart_drawings::{clamp_position_target, hit_drawing};
use crate::chart_geo::{anchor_from_screen, index_to_ts, ts_to_index, Geom};
use crate::dialogs::Dialog;
use crate::state::{App, DraftState, DragState};
use crate::tools::Tool;
use egui::{pos2, Key, PointerButton, Pos2, Response, Ui};
use rchart_core::{Candle, ChartPoint, Drawing, DrawingKind, Timeframe};

pub const DRAW_DEFAULT_COLOR: &str = "#4c8dff";

/// Commit a new drawing to the store (with undo snapshot), select it and return to cursor.
pub fn finalize(
    app: &mut App,
    kind: DrawingKind,
    points: Vec<ChartPoint>,
    color: &str,
    text: String,
) {
    if points.is_empty() {
        app.draft = None;
        return;
    }
    // A Brush stroke may be a deliberate dot (rendered as a small circle).
    // Polyline still needs two anchors to define a segment.
    if kind == DrawingKind::Polyline && points.len() < 2 {
        app.draft = None;
        return;
    }
    if kind == DrawingKind::Brush && points.is_empty() {
        app.draft = None;
        return;
    }
    if points
        .iter()
        .any(|p| !p.ts.is_finite() || !p.price.is_finite() || p.price <= 0.0)
    {
        app.draft = None;
        return;
    }
    let mut points = points;
    // A position with identical entry and stop prices has zero risk and no
    // meaningful target or risk/reward ratio. Do not persist a degenerate box.
    if matches!(kind, DrawingKind::LongPosition | DrawingKind::ShortPosition)
        && points.len() >= 2
        && (points[0].price - points[1].price).abs() <= f64::EPSILON
    {
        app.draft = None;
        return;
    }
    // Position tools keep four anchors: entry/left edge, stop/right edge,
    // target/right edge, and a dedicated right-edge width handle.
    if matches!(kind, DrawingKind::LongPosition | DrawingKind::ShortPosition) && points.len() == 2 {
        let entry = points[0];
        let risk = (entry.price - points[1].price).abs();
        let stop_price = if kind == DrawingKind::LongPosition {
            entry.price - risk
        } else {
            entry.price + risk
        };
        // Respect the configured reward/risk ratio when creating the position.
        // Fall back to the documented 2R default if persisted settings are invalid.
        let reward_risk = app.tool_settings.position.reward_risk;
        let reward_risk = if reward_risk.is_finite() && reward_risk > 0.0 {
            reward_risk
        } else {
            2.0
        };
        let target_price = if kind == DrawingKind::LongPosition {
            entry.price + risk * reward_risk
        } else {
            entry.price - risk * reward_risk
        };
        // If the derived stop or target overflows or crosses zero, reject it
        // rather than persisting invalid price coordinates (notably for low-priced instruments).
        if !risk.is_finite()
            || risk <= 0.0
            || !stop_price.is_finite()
            || stop_price <= 0.0
            || !target_price.is_finite()
            || target_price <= 0.0
        {
            app.draft = None;
            return;
        }
        let left_ts = points[0].ts.min(points[1].ts);
        let right_ts = points[0].ts.max(points[1].ts);
        points[0].ts = left_ts;
        points[1].ts = right_ts;
        points[1].price = stop_price;
        points.push(ChartPoint { ts: right_ts, price: target_price });
        points.push(ChartPoint { ts: right_ts, price: entry.price });
    }
    app.push_undo();
    let mut d = Drawing::new(0, kind, points, color);
    d.text = text;
    let id = app.drawings.add(d);
    app.selected = Some(id);
    app.draft = None;
    app.tool = Tool::Cursor;
    app.text_edit_id = None;
    app.mark_dirty();
}

/// Confirm the text note dialog: create a new note from the draft or update an existing one.
pub fn confirm_text_note(app: &mut App) {
    let text = app.text_dialog_value.trim().to_string();
    if let Some(id) = app.text_edit_id.take() {
        if app.drawings.get(id).is_some() {
            app.push_undo();
            if let Some(d) = app.drawings.get_mut(id) {
                d.text = text;
            }
            app.mark_dirty();
        }
        app.draft = None;
        return;
    }
    if let Some(dr) = app.draft.clone() {
        if dr.kind == DrawingKind::TextNote && !dr.points.is_empty() {
            let shown = if text.is_empty() {
                "Note".to_string()
            } else {
                text
            };
            finalize(
                app,
                DrawingKind::TextNote,
                vec![dr.points[0]],
                DRAW_DEFAULT_COLOR,
                shown,
            );
        }
    }
}

fn handle_tool_click(
    app: &mut App,
    geom: &Geom,
    data: &[Candle],
    tf: Timeframe,
    kind: DrawingKind,
    hp: Pos2,
    double_click: bool,
) {
    let a = anchor_from_screen(geom, data, tf, app.magnet, hp);
    match kind {
        DrawingKind::HorizontalLine | DrawingKind::HorizontalRay | DrawingKind::VerticalLine => {
            finalize(app, kind, vec![a], DRAW_DEFAULT_COLOR, String::new());
        }
        DrawingKind::TextNote => {
            app.draft = Some(DraftState {
                kind,
                points: vec![a],
                start_px: None,
            });
            app.text_dialog_value.clear();
            app.text_edit_id = None;
            app.dialog = Dialog::TextNote;
        }
        DrawingKind::Brush => {
            // A click without a drag is an intentional brush dot. Dragged
            // strokes are committed by the release handler above.
            finalize(app, kind, vec![a], DRAW_DEFAULT_COLOR, String::new());
        }
        DrawingKind::Polyline => {
            let mut dr = match app.draft.take() {
                Some(dr) if dr.kind == kind => dr,
                _ => DraftState {
                    kind,
                    points: Vec::new(),
                    start_px: None,
                },
            };
            if double_click && dr.points.len() >= 2 {
                finalize(app, kind, dr.points, DRAW_DEFAULT_COLOR, String::new());
                return;
            }
            dr.points.push(a);
            app.draft = Some(dr);
        }
        _ => {
            let mut dr = match app.draft.take() {
                Some(dr) if dr.kind == kind => dr,
                _ => DraftState {
                    kind,
                    points: Vec::new(),
                    start_px: None,
                },
            };
            dr.points.push(a);
            if dr.points.len() >= kind.anchor_count() {
                finalize(app, kind, dr.points, DRAW_DEFAULT_COLOR, String::new());
            } else {
                app.draft = Some(dr);
            }
        }
    }
}

pub fn handle(
    ui: &Ui,
    app: &mut App,
    resp: &Response,
    geom: &Geom,
    data: &[Candle],
    zone_clicked: bool,
) {
    let ctx = ui.ctx();
    let typing = ctx.wants_keyboard_input();
    let tf = app.timeframe;
    let plot = geom.plot;

    // ------------------------------------------------------------------ keyboard shortcuts
    if !typing {
        let (del, esc, enter, undo, redo, left, right, fit) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter),
                cmd && !i.modifiers.shift && i.key_pressed(Key::Z),
                (cmd && i.modifiers.shift && i.key_pressed(Key::Z))
                    || (cmd && i.key_pressed(Key::Y)),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::Home),
            )
        });
        if del {
            app.delete_selected();
        }
        if esc {
            if app.dialog != Dialog::None {
                app.dialog = Dialog::None;
                if app.draft.as_ref().is_some_and(|d| {
                    d.kind == DrawingKind::TextNote
                        && d.start_px.is_none()
                        && d.points.len() == 1
                        && app.selected.is_none()
                }) {
                    app.draft = None;
                }
            } else if app.draft.is_some() {
                app.draft = None;
            } else if app.selected.is_some() {
                app.selected = None;
            } else if app.tool != Tool::Cursor {
                app.tool = Tool::Cursor;
            }
        }
        if undo {
            app.undo();
        }
        if redo {
            app.redo();
        }
        if enter {
            if let Some(dr) = app.draft.take() {
                if dr.kind.is_polyline() && dr.points.len() >= 2 {
                    finalize(
                        app,
                        dr.kind,
                        dr.points,
                        DRAW_DEFAULT_COLOR,
                        String::new(),
                    );
                } else {
                    app.draft = Some(dr);
                }
            }
        }
        if fit {
            app.fit_pending = true;
            app.pending_span = None;
            app.frozen_range = None;
        }
        if app.replay.active {
            if left {
                app.replay.playing = false;
                app.replay_step(false);
            }
            if right {
                app.replay.playing = false;
                app.replay_step(true);
            }
        }
    }

    let Some(ptr) = ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()))
    else {
        return;
    };

    // ------------------------------------------------------------------ active drawing tool
    if app.tool != Tool::Cursor {
        if app.lock_drawings {
            return;
        }
        let Some(kind) = app.tool.drawing_kind() else {
            return;
        };
        let press_draggable = !matches!(
            kind,
            DrawingKind::HorizontalLine
                | DrawingKind::HorizontalRay
                | DrawingKind::VerticalLine
                | DrawingKind::Polyline
        );

        if resp.drag_started_by(PointerButton::Primary) {
            let press = ptr - resp.drag_delta();
            if press_draggable && plot.contains(press) && app.draft.is_none() {
                let magnet = app.magnet && kind != DrawingKind::Brush;
                app.draft = Some(DraftState {
                    kind,
                    points: vec![anchor_from_screen(geom, data, tf, magnet, press)],
                    start_px: Some(press),
                });
            }
        }

        // freehand: collect points while dragging
        if kind == DrawingKind::Brush && resp.dragged_by(PointerButton::Primary) {
            let hp = pos2(
                ptr.x.clamp(plot.left(), plot.right()),
                ptr.y.clamp(plot.top(), plot.bottom()),
            );
            let cp = anchor_from_screen(geom, data, tf, false, hp);
            if let Some(dr) = app.draft.as_mut() {
                if dr.kind == DrawingKind::Brush {
                    let far = match dr.points.last() {
                        Some(last) => {
                            let lx = geom.x(ts_to_index(data, last.ts, tf));
                            let ly = geom.y(last.price);
                            ((lx - hp.x).powi(2) + (ly - hp.y).powi(2)).sqrt() > 4.0
                        }
                        None => true,
                    };
                    if far {
                        dr.points.push(cp);
                    }
                }
            }
        }

        if resp.drag_stopped_by(PointerButton::Primary) {
            if let Some(mut dr) = app.draft.take() {
                let hp = pos2(
                    ptr.x.clamp(plot.left(), plot.right()),
                    ptr.y.clamp(plot.top(), plot.bottom()),
                );
                match kind {
                    DrawingKind::Brush => {
                        if dr.kind == DrawingKind::Brush {
                            // Pointer movement events are sampled, so the final
                            // release position may be beyond the last stored point.
                            // Preserve that endpoint to avoid visibly truncated strokes.
                            let cp = anchor_from_screen(geom, data, tf, false, hp);
                            let far = dr.points.last().map_or(true, |last| {
                                let lx = geom.x(ts_to_index(data, last.ts, tf));
                                let ly = geom.y(last.price);
                                ((lx - hp.x).powi(2) + (ly - hp.y).powi(2)).sqrt() > 1.0
                            });
                            if far {
                                dr.points.push(cp);
                            }
                            if !dr.points.is_empty() {
                                finalize(
                                    app,
                                    DrawingKind::Brush,
                                    dr.points,
                                    DRAW_DEFAULT_COLOR,
                                    String::new(),
                                );
                            } else {
                                app.draft = Some(dr);
                            }
                        } else {
                            app.draft = Some(dr);
                        }
                    }
                    DrawingKind::Polyline => {
                        // Polyline is click-driven; dragging does not add anchors.
                        app.draft = Some(dr);
                    }
                    DrawingKind::TextNote => {
                        app.draft = Some(dr);
                    }
                    DrawingKind::HorizontalLine
                    | DrawingKind::HorizontalRay
                    | DrawingKind::VerticalLine => {
                        app.draft = Some(dr);
                    }
                    _ => {
                        let cur = anchor_from_screen(geom, data, tf, app.magnet, hp);
                        if dr.points.len() + 1 >= kind.anchor_count() {
                            dr.points.push(cur);
                            finalize(app, kind, dr.points, DRAW_DEFAULT_COLOR, String::new());
                        } else {
                            dr.points.push(cur);
                            app.draft = Some(dr);
                        }
                    }
                }
            }
        }

        if resp.clicked_by(PointerButton::Primary) && !zone_clicked {
            if let Some(hp) = resp.interact_pointer_pos() {
                if plot.contains(hp) {
                    let dbl = resp.double_clicked_by(PointerButton::Primary);
                    handle_tool_click(app, geom, data, tf, kind, hp, dbl);
                }
            }
        }
        return;
    }

    // ------------------------------------------------------------------ cursor tool
    if resp.drag_started_by(PointerButton::Primary) {
        let press = ptr - resp.drag_delta();
        if plot.contains(press) {
            let hit = hit_drawing(
                geom,
                data,
                tf,
                &app.drawings.drawings,
                app.selected,
                app.hide_drawings,
                &app.tool_settings.fibonacci,
                press,
            );
            if let Some((id, handle)) = hit {
                app.selected = Some(id);
                let (locked, mut pts) = app
                    .drawings
                    .get(id)
                    .map(|d| (d.locked, d.points.clone()))
                    .unwrap_or((true, Vec::new()));
                if !locked && !pts.is_empty() {
                    let mut undo_pushed = false;
                    if handle == Some(3)
                        && matches!(
                            app.drawings.get(id).map(|d| d.kind),
                            Some(DrawingKind::LongPosition | DrawingKind::ShortPosition)
                        )
                        && pts.len() < 4
                        && pts.len() >= 2
                    {
                        app.push_undo();
                        undo_pushed = true;
                        let right_ts = pts[0].ts.max(pts[1].ts);
                        if pts.len() == 2 {
                            // Legacy position drawings derive a 2R target at render
                            // time. Materialize it before adding the width handle so
                            // the handle remains at the stable anchor index 3.
                            let risk = (pts[0].price - pts[1].price).abs();
                            // Legacy drawings may not have a stored target yet.
                            // Materialize it using the same configured reward/risk
                            // ratio as newly-created position drawings.
                            let reward_risk = app.tool_settings.position.reward_risk;
                            let reward_risk = if reward_risk.is_finite() && reward_risk > 0.0 {
                                reward_risk
                            } else {
                                2.0
                            };
                            let reward = risk * reward_risk;
                            let target_price = if app.drawings.get(id).is_some_and(|d| d.kind == DrawingKind::LongPosition) {
                                pts[0].price + reward
                            } else {
                                pts[0].price - reward
                            };
                            if target_price.is_finite() && target_price > 0.0 {
                                pts.push(ChartPoint { ts: right_ts, price: target_price });
                            }
                        }
                        let width_anchor = ChartPoint {
                            ts: right_ts,
                            price: pts[0].price,
                        };
                        if let Some(d) = app.drawings.get_mut(id) {
                            d.points = pts.clone();
                            d.points.push(width_anchor);
                            pts = d.points.clone();
                        }
                    }
                    app.drag = Some(DragState {
                        id,
                        handle,
                        start: ptr,
                        orig: pts,
                        moved: undo_pushed,
                    });
                    app.drag_range = Some((geom.pmin, geom.pmax));
                }
            } else {
                app.selected = None;
                app.panning = true;
                app.pan_last = Some(ptr);
            }
        } else if geom.price_axis.contains(press) {
            app.axis_drag = Some((ptr, geom.pmin, geom.pmax));
        } else if geom.time_axis.contains(press) {
            app.panning = true;
            app.pan_last = Some(ptr);
        } else if let Some((di, _)) = geom
            .dividers
            .iter()
            .enumerate()
            .find(|(_, d)| d.contains(press))
        {
            let heights: Vec<f32> = app.sub_pane_heights.clone();
            app.sub_pane_drag = Some((di, press.y, heights));
        }
    }

    if resp.dragged_by(PointerButton::Primary) {
        if let Some(mut drag) = app.drag.take() {
            let dx = ptr.x - drag.start.x;
            let dy = ptr.y - drag.start.y;
            if dx.abs() > 0.01 || dy.abs() > 0.01 {
                if !drag.moved {
                    // Capture the pre-drag drawing exactly once so one Undo
                    // restores the entire handle/body move.
                    app.push_undo();
                    drag.moved = true;
                }
                let h = drag.handle;
                let orig = drag.orig.clone();
                let mut moved = false;
                let hh = h;
                if let Some(d) = app.drawings.get_mut(drag.id) {
                    for (i, o) in orig.iter().enumerate() {
                        if let Some(handle_idx) = hh {
                            if handle_idx != i {
                                continue;
                            }
                        }
                        if i >= d.points.len() {
                            continue;
                        }
                        let ox = geom.x(ts_to_index(data, o.ts, tf));
                        let is_position = matches!(
                            d.kind,
                            DrawingKind::LongPosition | DrawingKind::ShortPosition
                        );
                        let is_position_handle = is_position && hh.is_some();
                        let is_position_target = is_position_handle && hh == Some(2);
                        let is_position_width = is_position_handle && hh == Some(3);
                        // Hit-testing/rendering normalize legacy target anchors to
                        // the profit side. Drag from that same visible coordinate,
                        // otherwise the first movement jumps by the stored-anchor offset.
                        let oy = if is_position_target && d.points.len() >= 3 {
                            let reward = (d.points[2].price - d.points[0].price).abs();
                            let target = if d.kind == DrawingKind::LongPosition {
                                d.points[0].price + reward
                            } else {
                                d.points[0].price - reward
                            };
                            geom.y(target)
                        } else {
                            geom.y(o.price)
                        };
                        let nx = if is_position_width {
                            ptr.x.clamp(plot.left(), plot.right())
                        } else if is_position_handle {
                            ox
                        } else {
                            (ox + dx).clamp(plot.left(), plot.right())
                        };
                        let ny = if is_position_width {
                            oy
                        } else {
                            (oy + dy).clamp(plot.top(), plot.bottom())
                        };
                        let mut np = if is_position_width { o.price } else { geom.price_at(ny).max(1e-12) };
                        if is_position_target {
                            np = clamp_position_target(d.kind, d.points[0].price, np);
                        }
                        let nts = if is_position_width {
                            index_to_ts(data, geom.idx_at(nx), tf)
                        } else if is_position_handle {
                            o.ts
                        } else {
                            index_to_ts(data, geom.idx_at(nx), tf)
                        };
                        if nts.is_finite() && np.is_finite() {
                            d.points[i] = ChartPoint { ts: nts, price: np };
                            if is_position && d.points.len() >= 3 {
                                if is_position_width {
                                    let right_ts = nts.max(d.points[0].ts);
                                    d.points[1].ts = right_ts;
                                    d.points[2].ts = right_ts;
                                    if d.points.len() >= 4 {
                                        d.points[3].ts = right_ts;
                                    }
                                } else if i == 0 || i == 1 {
                                    let right_ts = d.points[0].ts.max(d.points[1].ts);
                                    d.points[2].ts = right_ts;
                                    if d.points.len() >= 4 {
                                        d.points[3].ts = right_ts;
                                    }
                                }
                            }
                            moved = true;
                        }
                    }
                }
                if moved {
                    drag.moved = true;
                    app.mark_dirty();
                }
            }
            app.drag = Some(drag);
        } else if app.panning {
            if let Some(last) = app.pan_last {
                let dx = ptr.x - last.x;
                if dx.abs() > 0.0 {
                    app.right_edge -= dx as f64 / geom.bar_width.max(0.01) as f64;
                    app.pan_last = Some(ptr);
                }
            }
        } else if let Some((start, p0, p1)) = app.axis_drag {
            let dy = ptr.y - start.y;
            let c = (p0 + p1) * 0.5;
            let half = (p1 - p0) * 0.5;
            let factor = (dy as f64 * 0.004).exp();
            let mut lo = c - half * factor;
            let hi = c + half * factor;
            if app.log_scale && lo <= 0.0 {
                lo = c * 0.01;
            }
            if lo.is_finite() && hi.is_finite() && hi > lo {
                app.frozen_range = Some((lo, hi));
                app.auto_scale = false;
            }
        } else if let Some((di, start_y, ref heights)) = app.sub_pane_drag {
            let dy = ptr.y - start_y;
            let m = heights.len();
            if m > 0 && di < m {
                let total_available: f32 = heights.iter().sum();
                let mut new_heights = heights.clone();
                // Take from the pane below the divider, give to the pane above (or vice versa)
                let pane_above = di;
                let pane_below = (di + 1).min(m - 1);
                let change = dy.clamp(-total_available * 0.5, total_available * 0.5);
                let move_amount = change.clamp(-new_heights[pane_below], new_heights[pane_above]);
                new_heights[pane_above] = (new_heights[pane_above] + move_amount).max(40.0);
                new_heights[pane_below] = (new_heights[pane_below] - move_amount).max(40.0);
                app.sub_pane_heights = new_heights;
                app.mark_dirty();
            }
        }
    }

    if resp.drag_stopped_by(PointerButton::Primary) {
        let had_drag = app.drag.take().is_some();
        if had_drag {
            app.mark_dirty();
        }
        app.panning = false;
        app.pan_last = None;
        app.axis_drag = None;
        app.sub_pane_drag = None;
        app.drag_range = None;
    }

    if resp.clicked_by(PointerButton::Primary) && !zone_clicked {
        if let Some(cp) = resp.interact_pointer_pos() {
            if plot.contains(cp) || geom.subs.iter().any(|s| s.rect.contains(cp)) {
                let hit = hit_drawing(
                    geom,
                    data,
                    tf,
                    &app.drawings.drawings,
                    app.selected,
                    app.hide_drawings,
                    &app.tool_settings.fibonacci,
                    cp,
                );
                app.selected = hit.map(|(id, _)| id);
            }
        }
    }

    if resp.double_clicked_by(PointerButton::Primary) && !zone_clicked {
        if let Some(cp) = resp.interact_pointer_pos() {
            let hit = hit_drawing(
                geom,
                data,
                tf,
                &app.drawings.drawings,
                app.selected,
                app.hide_drawings,
                &app.tool_settings.fibonacci,
                cp,
            );
            if let Some((id, _)) = hit {
                let is_text = app
                    .drawings
                    .get(id)
                    .map(|d| d.kind == DrawingKind::TextNote && !d.locked)
                    .unwrap_or(false);
                if is_text {
                    if let Some(d) = app.drawings.get(id) {
                        app.selected = Some(id);
                        app.text_dialog_value = d.text.clone();
                        app.text_edit_id = Some(id);
                        app.draft = None;
                        app.dialog = Dialog::TextNote;
                    }
                }
            }
        }
    }
}
