//! Drawing tools available in the left toolbar, grouped TradingView-style:
//! each bar button is a tool section whose extra tools open in a flyout.

use crate::icons::Icon;
use rchart_core::DrawingKind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Cursor,
    TrendLine,
    Ray,
    ExtendedLine,
    HorizontalLine,
    HorizontalRay,
    VerticalLine,
    ParallelChannel,
    Pitchfork,
    Rectangle,
    Ellipse,
    Triangle,
    FibRetracement,
    FibExtension,
    FibChannel,
    GannFan,
    TextNote,
    Arrow,
    Measure,
    LongPosition,
    ShortPosition,
    Brush,
    Polyline,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ToolGroup {
    Cursor,
    TrendLine,
    Channel,
    Fib,
    Pattern,
    Brush,
    Text,
    Arrow,
    Position,
}

impl ToolGroup {
    pub const ALL: [ToolGroup; 9] = [
        ToolGroup::Cursor,
        ToolGroup::TrendLine,
        ToolGroup::Channel,
        ToolGroup::Fib,
        ToolGroup::Pattern,
        ToolGroup::Brush,
        ToolGroup::Text,
        ToolGroup::Arrow,
        ToolGroup::Position,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|g| *g == self).unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            ToolGroup::Cursor => "Cursor",
            ToolGroup::TrendLine => "Trend Line Tools",
            ToolGroup::Channel => "Channels & Pitchforks",
            ToolGroup::Fib => "Fibonacci",
            ToolGroup::Pattern => "Patterns",
            ToolGroup::Brush => "Brush",
            ToolGroup::Text => "Text",
            ToolGroup::Arrow => "Arrows",
            ToolGroup::Position => "Positions & Measure",
        }
    }

    pub fn tools(self) -> &'static [Tool] {
        match self {
            ToolGroup::Cursor => &[Tool::Cursor],
            ToolGroup::TrendLine => &[
                Tool::TrendLine,
                Tool::Polyline,
                Tool::Ray,
                Tool::ExtendedLine,
                Tool::HorizontalLine,
                Tool::HorizontalRay,
                Tool::VerticalLine,
            ],
            ToolGroup::Channel => &[Tool::ParallelChannel, Tool::Pitchfork, Tool::GannFan],
            ToolGroup::Fib => &[Tool::FibRetracement, Tool::FibExtension, Tool::FibChannel],
            ToolGroup::Pattern => &[Tool::Rectangle, Tool::Ellipse, Tool::Triangle],
            ToolGroup::Brush => &[Tool::Brush],
            ToolGroup::Text => &[Tool::TextNote],
            ToolGroup::Arrow => &[Tool::Arrow],
            ToolGroup::Position => &[Tool::LongPosition, Tool::ShortPosition, Tool::Measure],
        }
    }

    pub fn default_tool(self) -> Tool {
        self.tools()[0]
    }

    pub fn of(tool: Tool) -> ToolGroup {
        match tool {
            Tool::Cursor => ToolGroup::Cursor,
            Tool::TrendLine
            | Tool::Ray
            | Tool::ExtendedLine
            | Tool::HorizontalLine
            | Tool::HorizontalRay
            | Tool::VerticalLine
            | Tool::Polyline => ToolGroup::TrendLine,
            Tool::ParallelChannel | Tool::Pitchfork | Tool::GannFan => ToolGroup::Channel,
            Tool::FibRetracement | Tool::FibExtension | Tool::FibChannel => ToolGroup::Fib,
            Tool::Rectangle | Tool::Ellipse | Tool::Triangle => ToolGroup::Pattern,
            Tool::Brush => ToolGroup::Brush,
            Tool::TextNote => ToolGroup::Text,
            Tool::Arrow => ToolGroup::Arrow,
            Tool::LongPosition | Tool::ShortPosition | Tool::Measure => ToolGroup::Position,
        }
    }
}

impl Tool {
    /// All selectable tools in flyout order.
    pub const ALL: [Tool; 23] = [
        Tool::Cursor,
        Tool::TrendLine,
        Tool::Ray,
        Tool::ExtendedLine,
        Tool::HorizontalLine,
        Tool::HorizontalRay,
        Tool::VerticalLine,
        Tool::ParallelChannel,
        Tool::Pitchfork,
        Tool::GannFan,
        Tool::FibRetracement,
        Tool::FibExtension,
        Tool::FibChannel,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Triangle,
        Tool::Brush,
        Tool::Polyline,
        Tool::TextNote,
        Tool::Arrow,
        Tool::LongPosition,
        Tool::ShortPosition,
        Tool::Measure,
    ];

    pub fn drawing_kind(self) -> Option<DrawingKind> {
        match self {
            Tool::Cursor => None,
            Tool::TrendLine => Some(DrawingKind::TrendLine),
            Tool::Ray => Some(DrawingKind::Ray),
            Tool::ExtendedLine => Some(DrawingKind::ExtendedLine),
            Tool::HorizontalLine => Some(DrawingKind::HorizontalLine),
            Tool::HorizontalRay => Some(DrawingKind::HorizontalRay),
            Tool::VerticalLine => Some(DrawingKind::VerticalLine),
            Tool::ParallelChannel => Some(DrawingKind::ParallelChannel),
            Tool::Pitchfork => Some(DrawingKind::Pitchfork),
            Tool::Rectangle => Some(DrawingKind::Rectangle),
            Tool::Ellipse => Some(DrawingKind::Ellipse),
            Tool::Triangle => Some(DrawingKind::Triangle),
            Tool::FibRetracement => Some(DrawingKind::FibRetracement),
            Tool::FibExtension => Some(DrawingKind::FibExtension),
            Tool::FibChannel => Some(DrawingKind::FibChannel),
            Tool::GannFan => Some(DrawingKind::GannFan),
            Tool::TextNote => Some(DrawingKind::TextNote),
            Tool::Arrow => Some(DrawingKind::Arrow),
            Tool::Measure => Some(DrawingKind::Measure),
            Tool::LongPosition => Some(DrawingKind::LongPosition),
            Tool::ShortPosition => Some(DrawingKind::ShortPosition),
            Tool::Brush => Some(DrawingKind::Brush),
            Tool::Polyline => Some(DrawingKind::Polyline),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Tool::Cursor => Icon::Crosshair,
            Tool::TrendLine => Icon::TrendLine,
            Tool::Ray => Icon::Ray,
            Tool::ExtendedLine => Icon::ExtendedLine,
            Tool::HorizontalLine => Icon::HorizontalLine,
            Tool::HorizontalRay => Icon::HorizontalRay,
            Tool::VerticalLine => Icon::VerticalLine,
            Tool::ParallelChannel => Icon::Channel,
            Tool::Pitchfork => Icon::Pitchfork,
            Tool::Rectangle => Icon::Rectangle,
            Tool::Ellipse => Icon::Ellipse,
            Tool::Triangle => Icon::Triangle,
            Tool::FibRetracement => Icon::Fib,
            Tool::FibExtension => Icon::FibExtension,
            Tool::FibChannel => Icon::FibChannel,
            Tool::GannFan => Icon::GannFan,
            Tool::TextNote => Icon::Text,
            Tool::Arrow => Icon::Arrow,
            Tool::Measure => Icon::Measure,
            Tool::LongPosition => Icon::Long,
            Tool::ShortPosition => Icon::Short,
            Tool::Brush => Icon::Brush,
            Tool::Polyline => Icon::Polyline,
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            Tool::Cursor => "Crosshair / cursor (Esc)",
            Tool::TrendLine => "Trend Line",
            Tool::Ray => "Ray",
            Tool::ExtendedLine => "Extended Line",
            Tool::HorizontalLine => "Horizontal Line",
            Tool::HorizontalRay => "Horizontal Ray",
            Tool::VerticalLine => "Vertical Line",
            Tool::ParallelChannel => "Parallel Channel (3 points)",
            Tool::Pitchfork => "Andrews Pitchfork (3 points)",
            Tool::Rectangle => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Triangle => "Triangle pattern (3 points)",
            Tool::FibRetracement => "Fib Retracement",
            Tool::FibExtension => "Fib Extension (3 points)",
            Tool::FibChannel => "Fib Channel (2 points)",
            Tool::GannFan => "Gann Fan (origin + length)",
            Tool::TextNote => "Text Note",
            Tool::Arrow => "Arrow",
            Tool::Measure => "Measure (price & percent change)",
            Tool::LongPosition => "Long Position (entry, stop)",
            Tool::ShortPosition => "Short Position (entry, stop)",
            Tool::Brush => "Brush (freehand)",
            Tool::Polyline => "Polyline (click points, double-click or Enter to finish)",
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polyline_is_registered_in_the_trend_line_tool_group() {
        assert_eq!(Tool::ALL.len(), 23);
        assert!(Tool::ALL.contains(&Tool::Polyline));
        assert_eq!(Tool::Polyline.drawing_kind(), Some(DrawingKind::Polyline));
        assert_eq!(ToolGroup::of(Tool::Polyline), ToolGroup::TrendLine);
        assert!(ToolGroup::TrendLine.tools().contains(&Tool::Polyline));
    }
}
