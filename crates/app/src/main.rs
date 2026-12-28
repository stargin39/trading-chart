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
        watchlist_panel::watchlist(ctx, app);
        sidebar::right_sidebar(ctx, app);
        sidebar::paper_book_panel(ctx, app);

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

fn main() -> eframe::Result<()> {
    let icon_image = image::load_from_memory(include_bytes!("../assets/rustchart-icon.png"))
        .expect("RustChart app icon must be a valid PNG")
        .into_rgba8();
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
