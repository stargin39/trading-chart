//! TradingView-style chart header: quote, timeframe switcher and chart tools.

use crate::icons::{paint_icon, Icon};
use crate::state::App;
use crate::theme::{font, Theme};
use crate::ChartZone;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Rect, Stroke};
use rchart_core::{fmt_price, Timeframe};
use rchart_data::symbol_info;

pub const HEADER_H: f32 = 46.0;

fn chart_type_short(t: crate::state::ChartType) -> &'static str {
    use crate::state::ChartType::*;
    match t {
        Candles => "Candles",
        Hollow => "Hollow",
        HeikinAshi => "Heikin",
        Bars => "Bars",
        Line => "Line",
        Area => "Area",
    }
}

fn paint_button(
    p: &Painter,
    rect: Rect,
    label: &str,
    active: bool,
    hover: bool,
    th: &Theme,
    size: f32,
    icon: Option<Icon>,
    icon_color: Color32,
) {
    let bg = if active {
        th.p.selected
    } else if hover {
        th.p.hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect, CornerRadius::same(5), bg);
    }
    let fg = if active { th.p.text } else { th.p.text_muted };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(14.0, 14.0));
    if let Some(ic) = icon {
        paint_icon(p, ic, icon_rect, icon_color, th.p.panel, 1.3);
        let tx = rect.left() + 24.0;
        p.text(pos2(tx, rect.center().y), Align2::LEFT_CENTER, label, font(size, active), fg);
    } else {
        p.text(rect.center(), Align2::CENTER_CENTER, label, font(size, active), fg);
    }
}

pub fn paint(
    app: &App,
    th: &Theme,
    p: &Painter,
    rect: Rect,
    zones: &mut Vec<(Rect, ChartZone)>,
    hover: Option<egui::Pos2>,
) {
    p.rect_filled(rect, CornerRadius::same(0), th.p.panel);
    p.line_segment(
        [pos2(rect.left(), rect.bottom() - 1.0), pos2(rect.right(), rect.bottom() - 1.0)],
        Stroke::new(1.0, th.p.border),
    );

    let compact = rect.width() < 1180.0;
    let pad = 10.0;
    let info = symbol_info(&app.symbol);
    let last = app.current_price();
    let change = app.tickers.get(&app.symbol).map(|t| t.change_pct);
    let price_txt = last
        .map(|v| fmt_price(v, info.price_decimals()))
        .unwrap_or_else(|| "—".to_string());
    let (chg_txt, chg_col) = match change {
        Some(c) => (
            format!("{}{:.2}%", if c >= 0.0 { "+" } else { "" }, c),
            if c >= 0.0 { th.p.up } else { th.p.down },
        ),
        None => ("—".to_string(), th.p.text_faint),
    };

    // ---- left: symbol and quote
    let y1 = rect.top() + 12.0;
    let base = info.base.clone();
    let quote = format!("/{}", info.quote);
    let g_base = p.layout_no_wrap(base.clone(), font(13.0, true), th.p.text);
    p.text(pos2(rect.left() + pad, y1), Align2::LEFT_CENTER, base, font(13.0, true), th.p.text);
    let mut x = rect.left() + pad + g_base.size().x + 3.0;
    let g_quote = p.layout_no_wrap(quote.clone(), font(9.5, false), th.p.text_faint);
    p.text(pos2(x, y1), Align2::LEFT_CENTER, quote, font(9.5, false), th.p.text_faint);
    x += g_quote.size().x + 7.0;
    if !compact {
        let desc = info.description.as_str();
        let g_desc = p.layout_no_wrap(desc.to_string(), font(10.5, false), th.p.text_muted);
        p.text(pos2(x, y1), Align2::LEFT_CENTER, desc, font(10.5, false), th.p.text_muted);
        x += g_desc.size().x + 8.0;
        let exch = "Binance Spot";
        let g_ex = p.layout_no_wrap(exch.to_string(), font(10.0, false), th.p.text_faint);
        p.text(pos2(x, y1), Align2::LEFT_CENTER, exch, font(10.0, false), th.p.text_faint);
        x += g_ex.size().x + 8.0;
    }

    let y2 = rect.top() + 29.0;
    let g_price = p.layout_no_wrap(price_txt.clone(), font(16.0, true), th.p.text);
    p.text(pos2(rect.left() + pad, y2), Align2::LEFT_CENTER, price_txt, font(16.0, true), th.p.text);
    x = rect.left() + pad + g_price.size().x + 8.0;
    let g_chg = p.layout_no_wrap(chg_txt.clone(), font(12.0, true), chg_col);
    p.text(pos2(x, y2), Align2::LEFT_CENTER, chg_txt, font(12.0, true), chg_col);
    x += g_chg.size().x + 8.0;

    let (st, fg, bg) = if app.replay.active {
        ("REPLAY", Color32::WHITE, th.p.accent)
    } else if app.live_connected {
        ("LIVE", Color32::WHITE, th.p.up)
    } else if app.loading {
        ("LOADING", th.p.text, th.p.elevated)
    } else {
        ("OFFLINE", Color32::WHITE, th.p.warning)
    };
    let g_st = p.layout_no_wrap(st.to_string(), font(8.5, true), fg);
    let pill = Rect::from_min_size(pos2(x, y2 - 7.0), g_st.size() + vec2(7.0, 3.0));
    p.rect_filled(pill, CornerRadius::same(3), bg);
    p.galley(pill.min + vec2(4.0, 1.0), g_st, fg);

    // ---- right: timeframes and chart tools (laid out right-to-left)
    let h = 24.0;
    let top = rect.center().y - h * 0.5;
    let mut rx = rect.right() - pad;
    let mut push = |r: Rect, z: ChartZone| {
        zones.push((r, z));
    };

    let full = Rect::from_min_max(pos2(rx - 24.0, top), pos2(rx, top + h));
    push(full, ChartZone::HeaderFullscreen);
    rx -= 28.0;

    let vol = Rect::from_min_max(pos2(rx - 62.0, top), pos2(rx, top + h));
    push(vol, ChartZone::HeaderVolume);
    rx -= 66.0;

    let ind = Rect::from_min_max(pos2(rx - 92.0, top), pos2(rx, top + h));
    push(ind, ChartZone::HeaderIndicators);
    rx -= 96.0;

    let cw = if compact { 78.0 } else { 122.0 };
    let chart_rect = Rect::from_min_max(pos2(rx - cw, top), pos2(rx, top + h));
    push(chart_rect, ChartZone::HeaderChartType);
    rx -= cw + 4.0;

    let tfs = Timeframe::ALL;
    let tfw = if compact { 29.0 } else { 35.0 };
    let gap = 3.0;
    let total = tfs.len() as f32 * tfw + (tfs.len() as f32 - 1.0) * gap;
    rx -= total;
    let mut tx = rx;
    for tf in tfs {
        let r = Rect::from_min_max(pos2(tx, top), pos2(tx + tfw, top + h));
        let active = app.timeframe == tf;
        let hover_r = hover.map(|hp| r.contains(hp)).unwrap_or(false);
        paint_button(
            p,
            r,
            tf.label(),
            active,
            hover_r,
            th,
            if compact { 10.0 } else { 11.0 },
            None,
            th.p.text_muted,
        );
        if active {
            p.line_segment(
                [pos2(r.left() + 5.0, r.bottom() - 2.0), pos2(r.right() - 5.0, r.bottom() - 2.0)],
                Stroke::new(2.0, th.p.accent),
            );
        }
        zones.push((r, ChartZone::HeaderTf(tf)));
        tx += tfw + gap;
    }

    // Paint the remaining buttons in reverse order of layout.
    paint_button(
        p,
        chart_rect,
        &format!("{}  ▾", chart_type_short(app.chart_type)),
        false,
        hover.map(|hp| chart_rect.contains(hp)).unwrap_or(false),
        th,
        if compact { 11.0 } else { 12.0 },
        None,
        th.p.text_muted,
    );
    let vol_active = app.indicators.iter().any(|i| i.def.id == "volume");
    paint_button(
        p,
        vol,
        "Volume",
        vol_active,
        hover.map(|hp| vol.contains(hp)).unwrap_or(false),
        th,
        11.5,
        None,
        th.p.text_muted,
    );
    paint_button(
        p,
        ind,
        "Indicators",
        !app.indicators.is_empty(),
        hover.map(|hp| ind.contains(hp)).unwrap_or(false),
        th,
        11.5,
        None,
        th.p.text_muted,
    );
    let fs_hover = hover.map(|hp| full.contains(hp)).unwrap_or(false);
    paint_icon(
        p,
        Icon::Fullscreen,
        full.shrink(5.0),
        if fs_hover { th.p.text } else { th.p.text_muted },
        th.p.panel,
        1.4,
    );
    let _ = Color32::TRANSPARENT;
}