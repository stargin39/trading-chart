//! Drawing tools available in the left toolbar.

use crate::icons::Icon;
use rchart_core::DrawingKind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Cursor,
    TrendLine,
    Ray,
    ExtendedLine,
    HorizontalLine,
    VerticalLine,
    ParallelChannel,
    Pitchfork,
    Rectangle,
    Ellipse,
    FibRetracement,
    TextNote,
    Arrow,
    Measure,
    LongPosition,
    ShortPosition,
    Brush,
}

impl Tool {
    /// Tools shown in the left toolbar, in order.
    pub const BAR: [Tool; 17] = [
        Tool::Cursor,
        Tool::TrendLine,
        Tool::Ray,
        Tool::ExtendedLine,
        Tool::HorizontalLine,
        Tool::VerticalLine,
        Tool::ParallelChannel,
        Tool::Pitchfork,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::FibRetracement,
        Tool::TextNote,
        Tool::Arrow,
        Tool::Measure,
        Tool::LongPosition,
        Tool::ShortPosition,
        Tool::Brush,
    ];

    pub fn drawing_kind(self) -> Option<DrawingKind> {
        match self {
            Tool::Cursor => None,
            Tool::TrendLine => Some(DrawingKind::TrendLine),
            Tool::Ray => Some(DrawingKind::Ray),
            Tool::ExtendedLine => Some(DrawingKind::ExtendedLine),
            Tool::HorizontalLine => Some(DrawingKind::HorizontalLine),
            Tool::VerticalLine => Some(DrawingKind::VerticalLine),
            Tool::ParallelChannel => Some(DrawingKind::ParallelChannel),
            Tool::Pitchfork => Some(DrawingKind::Pitchfork),
            Tool::Rectangle => Some(DrawingKind::Rectangle),
            Tool::Ellipse => Some(DrawingKind::Ellipse),
            Tool::FibRetracement => Some(DrawingKind::FibRetracement),
            Tool::TextNote => Some(DrawingKind::TextNote),
            Tool::Arrow => Some(DrawingKind::Arrow),
            Tool::Measure => Some(DrawingKind::Measure),
            Tool::LongPosition => Some(DrawingKind::LongPosition),
            Tool::ShortPosition => Some(DrawingKind::ShortPosition),
            Tool::Brush => Some(DrawingKind::Brush),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Tool::Cursor => Icon::Crosshair,
            Tool::TrendLine => Icon::TrendLine,
            Tool::Ray => Icon::Ray,
            Tool::ExtendedLine => Icon::ExtendedLine,
            Tool::HorizontalLine => Icon::HorizontalLine,
            Tool::VerticalLine => Icon::VerticalLine,
            Tool::ParallelChannel => Icon::Channel,
            Tool::Pitchfork => Icon::Pitchfork,
            Tool::Rectangle => Icon::Rectangle,
            Tool::Ellipse => Icon::Ellipse,
            Tool::FibRetracement => Icon::Fib,
            Tool::TextNote => Icon::Text,
            Tool::Arrow => Icon::Arrow,
            Tool::Measure => Icon::Measure,
            Tool::LongPosition => Icon::Long,
            Tool::ShortPosition => Icon::Short,
            Tool::Brush => Icon::Brush,
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            Tool::Cursor => "Crosshair / cursor (Esc)",
            Tool::TrendLine => "Trend line",
            Tool::Ray => "Ray",
            Tool::ExtendedLine => "Extended line",
            Tool::HorizontalLine => "Horizontal line",
            Tool::VerticalLine => "Vertical line",
            Tool::ParallelChannel => "Parallel channel (3 points)",
            Tool::Pitchfork => "Andrews Pitchfork (3 points)",
            Tool::Rectangle => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::FibRetracement => "Fib retracement",
            Tool::TextNote => "Text note",
            Tool::Arrow => "Arrow",
            Tool::Measure => "Measure (price & percent change)",
            Tool::LongPosition => "Long position (entry, stop)",
            Tool::ShortPosition => "Short position (entry, stop)",
            Tool::Brush => "Brush (freehand)",
        }
    }
}
