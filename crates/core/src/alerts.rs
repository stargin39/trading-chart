//! Price alerts and evaluation logic.

use serde::{Deserialize, Serialize};

use crate::time::Ts;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum AlertCondition {
    Crossing,
    CrossingUp,
    CrossingDown,
    GreaterThan,
    LessThan,
}

impl AlertCondition {
    pub fn label(self) -> &'static str {
        match self {
            AlertCondition::Crossing => "Crossing",
            AlertCondition::CrossingUp => "Crossing Up",
            AlertCondition::CrossingDown => "Crossing Down",
            AlertCondition::GreaterThan => "Greater Than",
            AlertCondition::LessThan => "Less Than",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Alert {
    pub id: u64,
    pub symbol: String,
    pub condition: AlertCondition,
    pub price: f64,
    pub message: String,
    pub created_at: Ts,
    pub triggered: bool,
    pub triggered_at: Option<Ts>,
    pub enabled: bool,
    pub triggered_price: Option<f64>,
}

fn condition_met(cond: AlertCondition, level: f64, prev: Option<f64>, last: f64) -> bool {
    match cond {
        AlertCondition::Crossing => match prev {
            Some(p) => {
                (p < level && last >= level)
                    || (p > level && last <= level)
                    || (p == level && last != level)
            }
            None => false,
        },
        AlertCondition::CrossingUp => matches!(prev, Some(p) if p < level && last >= level),
        AlertCondition::CrossingDown => matches!(prev, Some(p) if p > level && last <= level),
        AlertCondition::GreaterThan => last > level,
        AlertCondition::LessThan => last < level,
    }
}

/// Evaluate alerts for `symbol` against the latest price move `prev -> last`.
/// Only enabled, not-yet-triggered alerts on `symbol` are considered. Triggered
/// alerts are marked and their ids returned in evaluation order.
pub fn evaluate_alerts(
    alerts: &mut [Alert],
    symbol: &str,
    prev: Option<f64>,
    last: f64,
    ts: Ts,
) -> Vec<u64> {
    let mut fired = Vec::new();
    if !last.is_finite() {
        return fired;
    }
    let prev = prev.filter(|p| p.is_finite());
    for a in alerts.iter_mut() {
        if !a.enabled || a.triggered || a.symbol != symbol || !a.price.is_finite() {
            continue;
        }
        if condition_met(a.condition, a.price, prev, last) {
            a.triggered = true;
            a.triggered_at = Some(ts);
            a.triggered_price = Some(last);
            fired.push(a.id);
        }
    }
    fired
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: u64, symbol: &str, condition: AlertCondition, price: f64) -> Alert {
        Alert {
            id,
            symbol: symbol.to_string(),
            condition,
            price,
            message: format!("alert {}", id),
            created_at: 100,
            triggered: false,
            triggered_at: None,
            enabled: true,
            triggered_price: None,
        }
    }

    #[test]
    fn condition_labels() {
        assert_eq!(AlertCondition::Crossing.label(), "Crossing");
        assert_eq!(AlertCondition::CrossingUp.label(), "Crossing Up");
        assert_eq!(AlertCondition::CrossingDown.label(), "Crossing Down");
        assert_eq!(AlertCondition::GreaterThan.label(), "Greater Than");
        assert_eq!(AlertCondition::LessThan.label(), "Less Than");
    }

    #[test]
    fn crossing_up_triggers_once_and_marks_fields() {
        let mut alerts = vec![mk(1, "BTCUSDT", AlertCondition::CrossingUp, 100.0)];
        assert!(evaluate_alerts(&mut alerts, "BTCUSDT", Some(99.0), 99.9, 4000).is_empty());
        assert!(!alerts[0].triggered);
        let ids = evaluate_alerts(&mut alerts, "BTCUSDT", Some(99.5), 100.0, 5000);
        assert_eq!(ids, vec![1]);
        assert!(alerts[0].triggered);
        assert_eq!(alerts[0].triggered_at, Some(5000));
        assert_eq!(alerts[0].triggered_price, Some(100.0));
        // Already triggered: does not fire again even after another cross.
        let ids = evaluate_alerts(&mut alerts, "BTCUSDT", Some(99.0), 101.0, 6000);
        assert!(ids.is_empty());
        assert_eq!(alerts[0].triggered_at, Some(5000));
    }

    #[test]
    fn crossing_down_rules() {
        let mut alerts = vec![mk(2, "ETHUSDT", AlertCondition::CrossingDown, 100.0)];
        assert!(evaluate_alerts(&mut alerts, "ETHUSDT", Some(100.0), 99.0, 1).is_empty());
        assert!(evaluate_alerts(&mut alerts, "ETHUSDT", Some(100.0), 100.0, 1).is_empty());
        assert!(evaluate_alerts(&mut alerts, "ETHUSDT", Some(101.0), 100.5, 1).is_empty());
        let ids = evaluate_alerts(&mut alerts, "ETHUSDT", Some(101.0), 100.0, 42);
        assert_eq!(ids, vec![2]);
        assert_eq!(alerts[0].triggered_price, Some(100.0));
        assert_eq!(alerts[0].triggered_at, Some(42));
    }

    #[test]
    fn crossing_handles_both_directions_and_equal_prev() {
        let mut up = vec![mk(1, "X", AlertCondition::Crossing, 100.0)];
        assert_eq!(evaluate_alerts(&mut up, "X", Some(99.0), 101.0, 1), vec![1]);
        let mut down = vec![mk(1, "X", AlertCondition::Crossing, 100.0)];
        assert_eq!(
            evaluate_alerts(&mut down, "X", Some(101.0), 99.0, 1),
            vec![1]
        );
        let mut touch_up = vec![mk(1, "X", AlertCondition::Crossing, 100.0)];
        assert_eq!(
            evaluate_alerts(&mut touch_up, "X", Some(99.0), 100.0, 1),
            vec![1]
        );
        let mut touch_down = vec![mk(1, "X", AlertCondition::Crossing, 100.0)];
        assert_eq!(
            evaluate_alerts(&mut touch_down, "X", Some(101.0), 100.0, 1),
            vec![1]
        );
        // Equal previous value crossing away from the level counts.
        let mut from_level = vec![mk(1, "X", AlertCondition::Crossing, 100.0)];
        assert_eq!(
            evaluate_alerts(&mut from_level, "X", Some(100.0), 100.5, 1),
            vec![1]
        );
        // Staying on the same side does not.
        let mut same_side = vec![mk(1, "X", AlertCondition::Crossing, 100.0)];
        assert!(evaluate_alerts(&mut same_side, "X", Some(99.0), 99.5, 1).is_empty());
        let mut equal_both = vec![mk(1, "X", AlertCondition::Crossing, 100.0)];
        assert!(evaluate_alerts(&mut equal_both, "X", Some(100.0), 100.0, 1).is_empty());
    }

    #[test]
    fn greater_and_less_are_strict() {
        let mut gt = vec![mk(1, "X", AlertCondition::GreaterThan, 100.0)];
        assert!(evaluate_alerts(&mut gt, "X", None, 100.0, 1).is_empty());
        let ids = evaluate_alerts(&mut gt, "X", None, 100.1, 2);
        assert_eq!(ids, vec![1]);
        assert_eq!(gt[0].triggered_price, Some(100.1));

        let mut lt = vec![mk(2, "X", AlertCondition::LessThan, 100.0)];
        assert!(evaluate_alerts(&mut lt, "X", None, 100.0, 1).is_empty());
        let ids = evaluate_alerts(&mut lt, "X", None, 99.9, 3);
        assert_eq!(ids, vec![2]);
    }

    #[test]
    fn filters_by_symbol_enabled_and_triggered() {
        let mut alerts = vec![
            mk(1, "BTCUSDT", AlertCondition::GreaterThan, 100.0),
            {
                let mut a = mk(2, "BTCUSDT", AlertCondition::GreaterThan, 100.0);
                a.enabled = false;
                a
            },
            {
                let mut a = mk(3, "BTCUSDT", AlertCondition::GreaterThan, 100.0);
                a.triggered = true;
                a
            },
            mk(4, "ETHUSDT", AlertCondition::GreaterThan, 100.0),
            mk(5, "BTCUSDT", AlertCondition::LessThan, 200.0),
        ];
        let ids = evaluate_alerts(&mut alerts, "BTCUSDT", Some(100.0), 150.0, 9);
        assert_eq!(ids, vec![1, 5]);
        assert!(!alerts[1].triggered);
        assert!(alerts[1].triggered_at.is_none());
        assert!(!alerts[3].triggered);
        assert!(alerts[0].triggered && alerts[4].triggered);
        // Next call: nothing left to fire on BTCUSDT.
        assert!(evaluate_alerts(&mut alerts, "BTCUSDT", Some(100.0), 150.0, 10).is_empty());
        // Other symbol still pending.
        assert_eq!(
            evaluate_alerts(&mut alerts, "ETHUSDT", None, 101.0, 11),
            vec![4]
        );
    }

    #[test]
    fn crossing_requires_previous_value() {
        let mut c = vec![mk(1, "X", AlertCondition::Crossing, 100.0)];
        assert!(evaluate_alerts(&mut c, "X", None, 120.0, 1).is_empty());
        assert!(!c[0].triggered);
        let mut cu = vec![mk(2, "X", AlertCondition::CrossingUp, 100.0)];
        assert!(evaluate_alerts(&mut cu, "X", None, 120.0, 1).is_empty());
        let mut cd = vec![mk(3, "X", AlertCondition::CrossingDown, 100.0)];
        assert!(evaluate_alerts(&mut cd, "X", None, 80.0, 1).is_empty());
    }

    #[test]
    fn non_finite_values_do_not_trigger() {
        let mut alerts = vec![
            mk(1, "X", AlertCondition::Crossing, 100.0),
            mk(2, "X", AlertCondition::GreaterThan, 100.0),
            mk(3, "X", AlertCondition::LessThan, 100.0),
        ];
        assert!(evaluate_alerts(&mut alerts, "X", Some(90.0), f64::NAN, 1).is_empty());
        assert!(!alerts.iter().any(|a| a.triggered));
        // A NaN previous value is treated as unavailable: crossings don't fire,
        // plain level comparisons still work.
        let ids = evaluate_alerts(&mut alerts, "X", Some(f64::NAN), 150.0, 2);
        assert_eq!(ids, vec![2]);
        assert!(!alerts[0].triggered && !alerts[2].triggered);
        let mut bad_level = vec![mk(4, "X", AlertCondition::GreaterThan, f64::NAN)];
        assert!(evaluate_alerts(&mut bad_level, "X", None, 50.0, 3).is_empty());
        assert!(!bad_level[0].triggered);
    }
}
