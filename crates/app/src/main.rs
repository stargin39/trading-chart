//! RustChart — a free, native trading chart desktop app (clean-room implementation).

mod backdrop;
mod chart;
mod chart_drawings;
mod chart_geo;
mod chart_input;
mod chart_paint;
mod chart_series;
mod dialogs;
mod icons;
mod panels;
mod sidebar;
mod sounds;
mod state;
mod theme;
mod tools;
mod watchlist_panel;
mod widgets;

use eframe::egui;
use egui::{Color32, Event, Frame, Key, UserData, ViewportCommand};
use rchart_core::fmt_utc_datetime;
use std::path::PathBuf;
use std::time::Duration;

/// Clickable zones painted inside the chart (legend buttons).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartZone {
    IndSettings(usize),
    IndRemove(usize),
}

struct RustChartApp {
    app: state::App,
}

impl RustChartApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut app = state::App::new(cc);
        app.refetch_tickers();
        Self { app }
    }

    fn shot_dir() -> PathBuf {
        match std::env::var("HOME") {
            Ok(h) if !h.is_empty() => PathBuf::from(h).join("Pictures").join("rustchart"),
            _ => rchart_data::data_dir().join("screenshots"),
        }
    }
}

fn handle_screenshots(app: &mut state::App, ctx: &egui::Context) {
    let mut saved: Vec<(String, Result<(), String>)> = Vec::new();
    ctx.input(|i| {
        for ev in &i.events {
            if let Event::Screenshot { image, .. } = ev {
                let dir = RustChartApp::shot_dir();
                let stamp: String = fmt_utc_datetime(state::now_ms())
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                let name = format!(
                    "rustchart_{}_{}_{}.png",
                    app.symbol,
                    app.timeframe.label(),
                    stamp
                );
                let path = dir.join(name);
                let res = (|| -> Result<(), String> {
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    let (w, h) = (image.size[0] as u32, image.size[1] as u32);
                    let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                    let buf = image::RgbaImage::from_raw(w, h, bytes)
                        .ok_or_else(|| "invalid image buffer".to_string())?;
                    buf.save(&path).map_err(|e| e.to_string())
                })();
                saved.push((path.display().to_string(), res));
            }
        }
    });
    for (path, res) in saved {
        match res {
            Ok(()) => {
                app.last_shot_path = Some(path.clone());
                app.toast(format!("Snapshot saved: {path}"));
            }
            Err(e) => {
                app.toast_colored(format!("Snapshot failed: {e}"), app.th.p.down);
            }
        }
    }
}

impl eframe::App for RustChartApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let app = &mut self.app;
        let now = app.now();

        // 1. pull background network results
        app.pump_messages();
        app.poll_backtest();

        app.refresh_market_session();

        // 2. replay auto-play
        if app.replay.active && app.replay.playing {
            let interval = 1.0 / app.replay.speed.max(0.25) as f64;
            if now - app.replay.last_step >= interval {
                app.replay.last_step = now;
                app.replay_step(true);
            }
        }

        // 3. global keyboard shortcuts
        if !ctx.wants_keyboard_input() {
            let (save, f11, help, search) = ctx.input(|i| {
                (
                    i.modifiers.command && i.key_pressed(Key::S),
                    i.key_pressed(Key::F11),
                    i.key_pressed(Key::Questionmark),
                    i.modifiers.command && i.key_pressed(Key::K),
                )
            });
            if save {
                app.persist();
                app.toast("Layout saved");
            }
            if f11 {
                app.fullscreen = !app.fullscreen;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(app.fullscreen));
            }
            if help && app.dialog == dialogs::Dialog::None {
                app.dialog = dialogs::Dialog::Shortcuts;
            }
            if search && app.dialog == dialogs::Dialog::None {
                app.dialog = dialogs::Dialog::Search;
                app.search_autofocus = true;
                app.search_query.clear();
                app.search_class = "all".to_string();
            }
        }

        // 4. chrome panels (order matters: top/bottom first, then sides, chart last)
        panels::top_bar(ctx, app);
        panels::status_bar(ctx, app);
        panels::left_toolbar(ctx, app);
        // Watchlist is embedded above the Trade panel in the right dock.
        sidebar::right_sidebar(ctx, app);

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(app.th.p.chart_bg)
                    .inner_margin(egui::Margin::same(0)),
            )
            .show(ctx, |ui| {
                chart::show(ui, app);
            });

        // 5. dialogs and overlays
        dialogs::show(ctx, app);
        app.backtest_wizard_ui(ctx);
        panels::toasts(ctx, app);

        // 6. housekeeping
        app.toasts.retain(|t| now - t.born < 3.7);
        app.maybe_persist();

        // 7. screenshots
        if app.pending_shot {
            app.pending_shot = false;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
        }
        handle_screenshots(app, ctx);
        let _ = Color32::WHITE;

        // 8. wake up regularly for live ticks, replay playback and toast fade-out
        let ms = if app.replay.active && app.replay.playing {
            33
        } else if app.live_connected {
            60
        } else if !app.toasts.is_empty() {
            80
        } else {
            180
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.persist();
    }
}


fn build_app_icon() -> image::RgbaImage {
    fn rounded_inside(x: f32, y: f32) -> bool {
        let cx = x.clamp(13.0, 51.0);
        let cy = y.clamp(13.0, 51.0);
        (x - cx).powi(2) + (y - cy).powi(2) <= 11.0_f32.powi(2)
    }
    fn line_distance(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
        let dx = bx - ax;
        let dy = by - ay;
        let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy).max(0.001)).clamp(0.0, 1.0);
        ((px - (ax + t * dx)).powi(2) + (py - (ay + t * dy)).powi(2)).sqrt()
    }
    image::RgbaImage::from_fn(64, 64, |x, y| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        if !rounded_inside(x, y) {
            return image::Rgba([0, 0, 0, 0]);
        }
        let edge = x.min(y).min(64.0 - x).min(64.0 - y);
        let mix = (x / 64.0 * 0.72 + y / 64.0 * 0.28).clamp(0.0, 1.0);
        let mut c = [5.0, 16.0, 29.0];
        if edge < 2.7 {
            c = [0.0, 225.0 * (1.0 - mix) + 255.0 * mix, 205.0 * (1.0 - mix) + 28.0 * mix];
        }
        if ((x - 16.0).abs() < 0.45 || (x - 32.0).abs() < 0.45 || (y - 24.0).abs() < 0.45 || (y - 40.0).abs() < 0.45)
            && edge > 3.0
        {
            c = [11.0, 36.0, 50.0];
        }
        for (cx, top, bottom, body_top, body_bottom, gold) in [
            (15.0, 36.0, 53.0, 40.0, 49.0, false),
            (23.0, 30.0, 49.0, 34.0, 44.0, true),
            (31.0, 32.0, 52.0, 37.0, 46.0, false),
            (39.0, 24.0, 45.0, 28.0, 39.0, false),
            (47.0, 18.0, 39.0, 22.0, 33.0, false),
        ] {
            if (x - cx).abs() < 0.8 && y >= top && y <= bottom {
                c = if gold { [255.0, 166.0, 35.0] } else { [0.0, 225.0, 178.0] };
            }
            if x >= cx - 2.0 && x <= cx + 2.0 && y >= body_top && y <= body_bottom {
                c = if gold { [255.0, 174.0, 47.0] } else { [0.0, 204.0, 158.0] };
            }
        }
        let d1 = line_distance(x, y, 15.0, 17.0, 39.0, 17.0);
        let d2 = line_distance(x, y, 39.0, 17.0, 45.0, 23.0);
        let d3 = line_distance(x, y, 45.0, 23.0, 45.0, 30.0);
        let d4 = line_distance(x, y, 45.0, 30.0, 20.0, 53.0);
        let d5 = line_distance(x, y, 31.0, 38.0, 49.0, 54.0);
        if [d1, d2, d3, d4, d5].iter().any(|d| *d < 3.2) {
            let t = (x / 64.0).clamp(0.0, 1.0);
            c = [20.0 * (1.0 - t), 245.0 * (1.0 - t) + 126.0 * t, 196.0 * (1.0 - t) + 220.0 * t];
        }
        image::Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255])
    })
}

fn main() -> eframe::Result<()> {
    // Build the native icon from the same custom trading mark used by the SVG favicon.
    let icon_image = build_app_icon();
    let (icon_width, icon_height) = icon_image.dimensions();
    let app_icon = egui::IconData {
        rgba: icon_image.into_raw(),
        width: icon_width,
        height: icon_height,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RustChart")
            .with_app_id("rustchart")
            .with_decorations(false)
            .with_icon(app_icon)
            .with_inner_size([1400.0, 840.0])
            .with_min_inner_size([960.0, 580.0]),
        vsync: true,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "RustChart",
        options,
        Box::new(|cc| Ok(Box::new(RustChartApp::new(cc)))),
    )
}
