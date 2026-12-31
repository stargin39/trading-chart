//! Drawing tools data model, Fibonacci helpers and undo/redo snapshot store.

use serde::{Deserialize, Serialize};

/// A point in chart space: timestamp in ms (fractional allowed) and price.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct ChartPoint {
    pub ts: f64,
    pub price: f64,
}

#[derive(Clone, Copy, Debug, Hash, Serialize, Deserialize, PartialEq, Eq)]
pub enum DrawingKind {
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

impl DrawingKind {
    pub fn label(self) -> &'static str {
        match self {
            DrawingKind::TrendLine => "Trend Line",
            DrawingKind::Ray => "Ray",
            DrawingKind::ExtendedLine => "Extended Line",
            DrawingKind::HorizontalLine => "Horizontal Line",
            DrawingKind::HorizontalRay => "Horizontal Ray",
            DrawingKind::VerticalLine => "Vertical Line",
            DrawingKind::ParallelChannel => "Parallel Channel",
            DrawingKind::Pitchfork => "Pitchfork",
            DrawingKind::Rectangle => "Rectangle",
            DrawingKind::Ellipse => "Ellipse",
            DrawingKind::Triangle => "Triangle",
            DrawingKind::FibRetracement => "Fib Retracement",
            DrawingKind::FibExtension => "Fib Extension",
            DrawingKind::FibChannel => "Fib Channel",
            DrawingKind::GannFan => "Gann Fan",
            DrawingKind::TextNote => "Text Note",
            DrawingKind::Arrow => "Arrow",
            DrawingKind::Measure => "Measure",
            DrawingKind::LongPosition => "Long Position",
            DrawingKind::ShortPosition => "Short Position",
            DrawingKind::Brush => "Brush",
            DrawingKind::Polyline => "Polyline",
        }
    }

    /// Fixed number of anchors (minimum anchors for `Brush`).
    pub fn anchor_count(self) -> usize {
        match self {
            DrawingKind::TextNote
            | DrawingKind::HorizontalLine
            | DrawingKind::HorizontalRay
            | DrawingKind::VerticalLine => 1,
            DrawingKind::ParallelChannel
            | DrawingKind::Pitchfork
            | DrawingKind::Triangle
            | DrawingKind::FibExtension => 3,
            DrawingKind::FibChannel | DrawingKind::GannFan => 2,
            DrawingKind::TrendLine
            | DrawingKind::Ray
            | DrawingKind::ExtendedLine
            | DrawingKind::Rectangle
            | DrawingKind::Ellipse
            | DrawingKind::FibRetracement
            | DrawingKind::Arrow
            | DrawingKind::Measure => 2,
            // Long/Short Position is a single press-drag-release gesture: entry to stop.
            // The target is derived from the default 2R reward and can be edited later.
            DrawingKind::LongPosition | DrawingKind::ShortPosition => 2,
            DrawingKind::Brush | DrawingKind::Polyline => 2,
        }
    }

    /// True for drawings that hold a variable number of points.
    pub fn is_polyline(self) -> bool {
        matches!(self, DrawingKind::Brush | DrawingKind::Polyline)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Drawing {
    pub id: u64,
    pub kind: DrawingKind,
    pub points: Vec<ChartPoint>,
    pub color: String,
    pub fill_color: Option<String>,
    pub width: f32,
    pub text: String,
    pub visible: bool,
    pub locked: bool,
    /// Per-drawing price-touch alert toggle (used by line-like tools).
    #[serde(default)]
    pub alert_enabled: bool,
}

impl Drawing {
    /// New visible, unlocked drawing with width 1.5 and no text. Closed/filled
    /// kinds get a default fill derived from `color` (`#RRGGBB` -> `#RRGGBB33`).
    pub fn new(id: u64, kind: DrawingKind, points: Vec<ChartPoint>, color: &str) -> Drawing {
        let fill_color = match kind {
            DrawingKind::ParallelChannel
            | DrawingKind::FibChannel
            | DrawingKind::Rectangle
            | DrawingKind::Ellipse
            | DrawingKind::Triangle
            | DrawingKind::FibRetracement => {
                if color.starts_with('#') && color.len() == 7 {
                    Some(format!("{}33", color))
                } else if color.starts_with('#') && color.len() == 9 {
                    Some(color.to_string())
                } else {
                    None
                }
            }
            _ => None,
        };
        Drawing {
            id,
            kind,
            points,
            color: color.to_string(),
            fill_color,
            width: 1.5,
            text: String::new(),
            visible: true,
            locked: false,
            alert_enabled: false,
        }
    }
}

pub const FIB_LEVELS: [f64; 7] = [0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0];

/// Extension levels projected from the third anchor.
pub const FIB_EXT_LEVELS: [f64; 6] = [0.0, 0.382, 0.618, 1.0, 1.618, 2.618];

/// Gann fan price ratios relative to the 1x1 line: 1x1, 2x1, 1x2, 3x1, 1x3,
/// 4x1, 1x4, 8x1, 1x8.
pub const GANN_RATIOS: [f64; 9] = [1.0, 2.0, 0.5, 3.0, 1.0 / 3.0, 4.0, 0.25, 8.0, 1.0 / 8.0];

/// Price of a Gann fan ray at `ratio` from an origin `o` through `p1`
/// (the 1x1 ray passes through `p1`).
pub fn gann_price(o: f64, p1: f64, ratio: f64) -> f64 {
    o + (p1 - o) * ratio
}

/// Price of a Fibonacci extension level given trend anchors `p0`→`p1` and
/// retracement anchor `p2` (level 0 sits on `p2`).
pub fn fib_extension_price(p0: f64, p1: f64, p2: f64, level: f64) -> f64 {
    p2 + (p1 - p0) * level
}

/// Price at a Fibonacci level between `p0` (level 0) and `p1` (level 1).
pub fn fib_price(p0: f64, p1: f64, level: f64) -> f64 {
    p0 + (p1 - p0) * level
}

/// Human label for a Fibonacci level: `"0"`, `"0.236"`, ..., `"1"`.
pub fn fib_label(level: f64) -> String {
    if !level.is_finite() {
        return format!("{}", level);
    }
    let rounded = (level * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        return "0".to_string();
    }
    if (rounded - rounded.round()).abs() < 1e-9 {
        return format!("{}", rounded.round() as i64);
    }
    let mut s = format!("{:.3}", rounded);
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s
}

/// `(price_delta, percent_change)` from `p0` to `p1`; percent is relative to
/// `p0.price` and expressed in percent units (10.0 == +10%). Zero anchor price
/// yields 0.0 percent.
pub fn measure_info(p0: ChartPoint, p1: ChartPoint) -> (f64, f64) {
    let delta = p1.price - p0.price;
    let pct = if p0.price == 0.0 {
        0.0
    } else {
        delta / p0.price * 100.0
    };
    (delta, pct)
}

/// `(risk_per_unit, reward_per_unit)` for the position tool: risk is the
/// absolute distance between the two anchors, reward is a 2R display target.
pub fn position_risk_reward(p0: ChartPoint, p1: ChartPoint) -> (f64, f64) {
    let risk = (p0.price - p1.price).abs();
    (risk, risk * 2.0)
}

/// In-memory drawing store supporting id assignment and snapshot/restore.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DrawingStore {
    pub drawings: Vec<Drawing>,
    pub next_id: u64,
}

impl DrawingStore {
    /// Add a drawing. If `d.id == 0` an id is assigned and `next_id` bumped;
    /// explicit ids move `next_id` past them to avoid collisions.
    pub fn add(&mut self, mut d: Drawing) -> u64 {
        if d.id == 0 {
            self.next_id = self.next_id.max(1);
            d.id = self.next_id;
        }
        if d.id >= self.next_id {
            self.next_id = d.id.saturating_add(1);
        }
        let id = d.id;
        self.drawings.push(d);
        id
    }

    pub fn remove(&mut self, id: u64) -> bool {
        if let Some(pos) = self.drawings.iter().position(|d| d.id == id) {
            self.drawings.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn get(&self, id: u64) -> Option<&Drawing> {
        self.drawings.iter().find(|d| d.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Drawing> {
        self.drawings.iter_mut().find(|d| d.id == id)
    }

    pub fn snapshot(&self) -> Vec<Drawing> {
        self.drawings.clone()
    }

    pub fn restore(&mut self, snap: Vec<Drawing>) {
        self.drawings = snap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(ts: f64, price: f64) -> ChartPoint {
        ChartPoint { ts, price }
    }

    #[test]
    fn kind_labels_anchors_and_polyline() {
        use DrawingKind::*;
        assert_eq!(TrendLine.label(), "Trend Line");
        assert_eq!(Ray.label(), "Ray");
        assert_eq!(ExtendedLine.label(), "Extended Line");
        assert_eq!(HorizontalLine.label(), "Horizontal Line");
        assert_eq!(VerticalLine.label(), "Vertical Line");
        assert_eq!(ParallelChannel.label(), "Parallel Channel");
        assert_eq!(Rectangle.label(), "Rectangle");
        assert_eq!(Ellipse.label(), "Ellipse");
        assert_eq!(FibRetracement.label(), "Fib Retracement");
        assert_eq!(FibChannel.label(), "Fib Channel");
        assert_eq!(GannFan.label(), "Gann Fan");
        assert_eq!(TextNote.label(), "Text Note");
        assert_eq!(Arrow.label(), "Arrow");
        assert_eq!(Measure.label(), "Measure");
        assert_eq!(LongPosition.label(), "Long Position");
        assert_eq!(ShortPosition.label(), "Short Position");
        assert_eq!(Brush.label(), "Brush");
        assert_eq!(Polyline.label(), "Polyline");

        for k in [
            TrendLine,
            Ray,
            ExtendedLine,
            Arrow,
            Measure,
            Rectangle,
            Ellipse,
            FibRetracement,
            FibChannel,
            GannFan,
        ] {
            assert_eq!(k.anchor_count(), 2, "{:?}", k);
            assert!(!k.is_polyline());
        }
        assert_eq!(LongPosition.anchor_count(), 2);
        assert_eq!(ShortPosition.anchor_count(), 2);
        assert_eq!(ParallelChannel.anchor_count(), 3);
        assert!(!ParallelChannel.is_polyline());
        assert_eq!(HorizontalLine.anchor_count(), 1);
        assert_eq!(HorizontalRay.anchor_count(), 1);
        assert_eq!(VerticalLine.anchor_count(), 1);
        assert_eq!(TextNote.anchor_count(), 1);
        assert!(!TextNote.is_polyline());
        assert_eq!(Brush.anchor_count(), 2);
        assert!(Brush.is_polyline());
        assert_eq!(Polyline.anchor_count(), 2);
        assert!(Polyline.is_polyline());
    }

    #[test]
    fn drawing_new_defaults_and_fill() {
        let pts = vec![pt(1.0, 10.0), pt(2.0, 20.0)];
        let line = Drawing::new(0, DrawingKind::TrendLine, pts.clone(), "#112233");
        assert_eq!(line.fill_color, None);
        assert_eq!(line.width, 1.5);
        assert!(line.visible);
        assert!(!line.locked);
        assert!(line.text.is_empty());
        assert_eq!(line.color, "#112233");

        for k in [
            DrawingKind::ParallelChannel,
            DrawingKind::FibChannel,
            DrawingKind::Rectangle,
            DrawingKind::Ellipse,
            DrawingKind::FibRetracement,
        ] {
            let d = Drawing::new(7, k, pts.clone(), "#AABBCC");
            assert_eq!(d.fill_color.as_deref(), Some("#AABBCC33"), "{:?}", k);
            assert_eq!(d.id, 7);
            assert_eq!(d.kind, k);
            assert_eq!(d.points, pts);
        }
        let seeded = Drawing::new(1, DrawingKind::Ellipse, pts.clone(), "#AABBCC80");
        assert_eq!(seeded.fill_color.as_deref(), Some("#AABBCC80"));
        let bad = Drawing::new(1, DrawingKind::Rectangle, pts.clone(), "red");
        assert_eq!(bad.fill_color, None);
        let measure = Drawing::new(1, DrawingKind::Measure, pts, "#fff");
        assert_eq!(measure.fill_color, None);
    }

    #[test]
    fn fib_levels_and_price() {
        assert_eq!(FIB_LEVELS.len(), 7);
        assert_eq!(FIB_LEVELS[0], 0.0);
        assert_eq!(FIB_LEVELS[6], 1.0);
        assert_eq!(fib_price(100.0, 200.0, 0.0), 100.0);
        assert_eq!(fib_price(100.0, 200.0, 1.0), 200.0);
        assert!((fib_price(100.0, 200.0, 0.618) - 161.8).abs() < 1e-9);
        assert!((fib_price(200.0, 100.0, 0.5) - 150.0).abs() < 1e-9);
        assert!((fib_price(100.0, 100.0, 0.382) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn fib_labels() {
        let labels: Vec<String> = FIB_LEVELS.iter().map(|l| fib_label(*l)).collect();
        assert_eq!(
            labels,
            vec!["0", "0.236", "0.382", "0.5", "0.618", "0.786", "1"]
        );
        assert_eq!(fib_label(0.0), "0");
        assert_eq!(fib_label(1.0), "1");
        assert_eq!(fib_label(0.236), "0.236");
        assert_eq!(fib_label(1.5), "1.5");
    }

    #[test]
    fn gann_fan_prices_and_ratios() {
        assert_eq!(GANN_RATIOS.len(), 9);
        assert_eq!(GANN_RATIOS[0], 1.0);
        assert!((GANN_RATIOS[1] - 2.0).abs() < 1e-12);
        assert!((GANN_RATIOS[2] - 0.5).abs() < 1e-12);
        assert_eq!(gann_price(100.0, 200.0, 1.0), 200.0);
        assert_eq!(gann_price(100.0, 200.0, 0.0), 100.0);
        assert!((gann_price(100.0, 200.0, 2.0) - 300.0).abs() < 1e-9);
        assert!((gann_price(100.0, 200.0, 0.5) - 150.0).abs() < 1e-9);
    }

    #[test]
    fn measure_info_up_down_and_zero() {
        let (d, p) = measure_info(pt(0.0, 100.0), pt(1000.0, 110.0));
        assert!((d - 10.0).abs() < 1e-12);
        assert!((p - 10.0).abs() < 1e-12);
        let (d2, p2) = measure_info(pt(0.0, 100.0), pt(1000.0, 90.0));
        assert!((d2 + 10.0).abs() < 1e-12);
        assert!((p2 + 10.0).abs() < 1e-12);
        let (d3, p3) = measure_info(pt(0.0, 0.0), pt(1000.0, 5.0));
        assert_eq!(d3, 5.0);
        assert_eq!(p3, 0.0);
    }

    #[test]
    fn position_risk_reward_two_r() {
        let (risk, reward) = position_risk_reward(pt(0.0, 100.0), pt(1.0, 90.0));
        assert!((risk - 10.0).abs() < 1e-12);
        assert!((reward - 20.0).abs() < 1e-12);
        let (risk2, reward2) = position_risk_reward(pt(0.0, 90.0), pt(1.0, 100.0));
        assert!((risk2 - 10.0).abs() < 1e-12);
        assert!((reward2 - 20.0).abs() < 1e-12);
    }

    #[test]
    fn store_add_remove_get() {
        let mut store = DrawingStore::default();
        let pts = vec![pt(0.0, 1.0), pt(1.0, 2.0)];
        let id1 = store.add(Drawing::new(0, DrawingKind::TrendLine, pts.clone(), "#fff"));
        assert_eq!(id1, 1);
        assert_eq!(store.next_id, 2);
        let id2 = store.add(Drawing::new(10, DrawingKind::Arrow, pts.clone(), "#fff"));
        assert_eq!(id2, 10);
        assert_eq!(store.next_id, 11);
        let id3 = store.add(Drawing::new(
            0,
            DrawingKind::Rectangle,
            pts.clone(),
            "#abcdef",
        ));
        assert_eq!(id3, 11);
        assert_eq!(store.next_id, 12);
        assert_eq!(store.drawings.len(), 3);

        assert!(store.get(10).is_some());
        assert_eq!(store.get(10).map(|d| d.kind), Some(DrawingKind::Arrow));
        assert!(store.get(999).is_none());
        if let Some(d) = store.get_mut(10) {
            d.locked = true;
            d.text = "hi".into();
        }
        assert!(store.get(10).map(|d| d.locked).unwrap_or(false));
        assert_eq!(store.get(10).map(|d| d.text.as_str()), Some("hi"));
        assert!(store.get_mut(999).is_none());

        assert!(store.remove(10));
        assert!(!store.remove(10));
        assert!(store.get(10).is_none());
        assert_eq!(store.drawings.len(), 2);
    }

    #[test]
    fn store_snapshot_restore() {
        let mut store = DrawingStore::default();
        let pts = vec![pt(0.0, 1.0), pt(1.0, 2.0)];
        let id = store.add(Drawing::new(
            0,
            DrawingKind::VerticalLine,
            pts.clone(),
            "#fff",
        ));
        let snap = store.snapshot();
        assert!(store.remove(id));
        store.add(Drawing::new(
            0,
            DrawingKind::TextNote,
            vec![pt(5.0, 5.0)],
            "#000",
        ));
        assert_eq!(store.drawings.len(), 1);
        store.restore(snap.clone());
        assert_eq!(store.drawings, snap);
        assert_eq!(store.snapshot(), snap);
    }

    #[test]
    fn drawing_serde_roundtrip() {
        let d = Drawing::new(
            5,
            DrawingKind::FibRetracement,
            vec![pt(0.0, 10.0), pt(1000.0, 20.0), pt(500.0, 15.0)],
            "#ff0000",
        );
        let json = serde_json::to_string(&d).expect("serialize");
        let back: Drawing = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, d);
        let mut store = DrawingStore::default();
        store.add(d);
        let json = serde_json::to_string(&store).expect("serialize store");
        let back: DrawingStore = serde_json::from_str(&json).expect("deserialize store");
        assert_eq!(back.drawings, store.drawings);
        assert_eq!(back.next_id, store.next_id);
    }
}
