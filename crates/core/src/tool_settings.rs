//! Shared, serializable configuration and risk calculations for chart tools.
//!
//! UI code should consume these domain settings rather than keeping tool-specific
//! defaults scattered across panels and drawing handlers.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolSettings {
    pub trend_line: LineAlertSettings,
    pub channel: ChannelAlertSettings,
    pub horizontal_line: PriceAlertSettings,
    pub fibonacci: FibonacciSettings,
    pub position: PositionSettings,
    pub measure: MeasureSettings,
    pub calculator: CalculatorSettings,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            trend_line: LineAlertSettings::default(),
            channel: ChannelAlertSettings::default(),
            horizontal_line: PriceAlertSettings::default(),
            fibonacci: FibonacciSettings::default(),
            position: PositionSettings::default(),
            measure: MeasureSettings::default(),
            calculator: CalculatorSettings::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LineAlertSettings {
    pub alert_on_touch: bool,
    pub alert_on_break: bool,
    pub sound: bool,
}

impl Default for LineAlertSettings {
    fn default() -> Self {
        Self {
            alert_on_touch: false,
            alert_on_break: true,
            sound: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelAlertSettings {
    pub alert_on_upper_touch: bool,
    pub alert_on_lower_touch: bool,
    pub alert_on_breakout: bool,
    pub sound: bool,
}

impl Default for ChannelAlertSettings {
    fn default() -> Self {
        Self {
            alert_on_upper_touch: false,
            alert_on_lower_touch: false,
            alert_on_breakout: true,
            sound: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PriceAlertSettings {
    pub alert_on_touch: bool,
    pub sound: bool,
}

impl Default for PriceAlertSettings {
    fn default() -> Self {
        Self {
            alert_on_touch: false,
            sound: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FibonacciSettings {
    pub levels: Vec<f64>,
    pub show_prices: bool,
    pub extend_right: bool,
}

impl Default for FibonacciSettings {
    fn default() -> Self {
        Self {
            levels: vec![0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0],
            show_prices: true,
            extend_right: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PositionSettings {
    /// Risk as a percentage of account equity (1.0 means one percent).
    pub risk_percent: f64,
    pub reward_risk: f64,
    pub auto_size: bool,
    pub show_amounts: bool,
}

impl Default for PositionSettings {
    fn default() -> Self {
        Self {
            risk_percent: 1.0,
            reward_risk: 2.0,
            auto_size: true,
            show_amounts: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeasureSettings {
    pub show_percent: bool,
    pub show_price_delta: bool,
    pub show_bar_count: bool,
}

impl Default for MeasureSettings {
    fn default() -> Self {
        Self {
            show_percent: true,
            show_price_delta: true,
            show_bar_count: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalculatorSettings {
    pub risk_percent: f64,
    pub default_reward_risk: f64,
    pub include_fees: bool,
}

impl Default for CalculatorSettings {
    fn default() -> Self {
        Self {
            risk_percent: 1.0,
            default_reward_risk: 2.0,
            include_fees: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionSizeInput {
    pub equity: f64,
    pub risk_percent: f64,
    pub entry: f64,
    pub stop: f64,
    /// Monetary value of a one-unit price move for one unit of quantity.
    /// The caller derives this from the selected instrument's contract spec.
    pub value_per_price_unit: f64,
    pub min_quantity: f64,
    pub quantity_step: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionSize {
    pub quantity: f64,
    pub risk_amount: f64,
    pub reward_amount: f64,
    pub risk_per_unit: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionSizeError {
    InvalidInput,
    ZeroStopDistance,
    BelowMinimumQuantity,
}

/// Calculates a risk-capped quantity. Quantity is rounded down to the
/// instrument step; it is never rounded up past the user's risk budget.
pub fn calculate_position_size(
    input: PositionSizeInput,
    reward_risk: f64,
) -> Result<PositionSize, PositionSizeError> {
    let values = [
        input.equity,
        input.risk_percent,
        input.entry,
        input.stop,
        input.value_per_price_unit,
        input.min_quantity,
        input.quantity_step,
        reward_risk,
    ];
    if values.iter().any(|v| !v.is_finite())
        || input.equity <= 0.0
        || input.risk_percent <= 0.0
        || input.risk_percent > 100.0
        || input.entry <= 0.0
        || input.stop <= 0.0
        || input.value_per_price_unit <= 0.0
        || input.min_quantity < 0.0
        || input.quantity_step <= 0.0
        || reward_risk <= 0.0
    {
        return Err(PositionSizeError::InvalidInput);
    }

    let stop_distance = (input.entry - input.stop).abs();
    if stop_distance <= f64::EPSILON {
        return Err(PositionSizeError::ZeroStopDistance);
    }

    let risk_budget = input.equity * input.risk_percent / 100.0;
    let risk_per_unit = stop_distance * input.value_per_price_unit;
    if !risk_budget.is_finite() || !risk_per_unit.is_finite() || risk_per_unit <= 0.0 {
        return Err(PositionSizeError::InvalidInput);
    }

    let raw_quantity = risk_budget / risk_per_unit;
    if !raw_quantity.is_finite() {
        return Err(PositionSizeError::InvalidInput);
    }
    let steps = (raw_quantity / input.quantity_step).floor();
    let quantity = steps * input.quantity_step;

    if !quantity.is_finite() || quantity < input.min_quantity {
        return Err(PositionSizeError::BelowMinimumQuantity);
    }

    let risk_amount = quantity * risk_per_unit;
    let reward_amount = risk_amount * reward_risk;
    if !risk_amount.is_finite() || !reward_amount.is_finite() || risk_amount > risk_budget {
        return Err(PositionSizeError::InvalidInput);
    }

    Ok(PositionSize {
        quantity,
        risk_amount,
        reward_amount,
        risk_per_unit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_practical_and_serde_compatible() {
        let settings = ToolSettings::default();
        assert_eq!(settings.position.risk_percent, 1.0);
        assert_eq!(settings.position.reward_risk, 2.0);
        assert!(settings.trend_line.sound);
        let json = serde_json::to_string(&settings).unwrap();
        let decoded: ToolSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, settings);
    }

    #[test]
    fn missing_fields_in_old_settings_use_defaults() {
        let settings: ToolSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings, ToolSettings::default());
    }

    #[test]
    fn position_size_rounds_down_and_respects_risk_budget() {
        let result = calculate_position_size(
            PositionSizeInput {
                equity: 1_000.0,
                risk_percent: 1.0,
                entry: 100.0,
                stop: 95.0,
                value_per_price_unit: 1.0,
                min_quantity: 0.01,
                quantity_step: 0.01,
            },
            2.0,
        )
        .unwrap();

        assert!((result.quantity - 2.0).abs() < 1e-9);
        assert!((result.risk_amount - 10.0).abs() < 1e-9);
        assert!((result.reward_amount - 20.0).abs() < 1e-9);
        assert!(result.risk_amount <= 10.0 + 1e-9);
    }

    #[test]
    fn rejects_zero_stop_and_minimum_that_would_break_risk_cap() {
        let base = PositionSizeInput {
            equity: 1_000.0,
            risk_percent: 1.0,
            entry: 100.0,
            stop: 100.0,
            value_per_price_unit: 1.0,
            min_quantity: 0.01,
            quantity_step: 0.01,
        };
        assert_eq!(
            calculate_position_size(base, 2.0),
            Err(PositionSizeError::ZeroStopDistance)
        );

        let too_large = PositionSizeInput {
            stop: 50.0,
            min_quantity: 0.21,
            ..base
        };
        assert_eq!(
            calculate_position_size(too_large, 2.0),
            Err(PositionSizeError::BelowMinimumQuantity)
        );
    }
}
