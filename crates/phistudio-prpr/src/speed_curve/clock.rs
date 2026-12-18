//! Retain the original parser's global terminal clock without scanning charts in the panel.
use phistudio_core::{Beat, ChartDocument};
use serde::Deserialize;
use serde_json::Value;
pub(crate) struct NativeClock {
    pub terminal: Beat,
    horizon: f64,
}

impl NativeClock {
    pub fn new(document: &ChartDocument) -> Self {
        let mut last = Beat::ZERO;
        let mut visit = |values: &Value| {
            if let Some(values) = values.as_array() {
                for value in values {
                    if let Some(end) = value.get("endTime").and_then(|v| Beat::deserialize(v).ok())
                    {
                        last = last.max(end);
                    }
                }
            }
        };
        if let Some(lines) = document.as_json()["judgeLineList"].as_array() {
            for line in lines {
                visit(&line["notes"]);
                if let Some(layers) = line["eventLayers"].as_array() {
                    for layer in layers {
                        for key in ["alphaEvents", "moveXEvents", "moveYEvents", "rotateEvents"] {
                            visit(&layer[key]);
                        }
                    }
                }
                for key in ["scaleXEvents", "scaleYEvents", "textEvents"] {
                    visit(&line["extended"][key]);
                }
            }
        }
        Self {
            terminal: last,
            horizon: document.tempo().seconds_at(last.as_f64()).max(0.) + 1.,
        }
    }
}
#[cfg(test)]
pub(crate) fn native_horizon(document: &ChartDocument) -> f64 {
    NativeClock::new(document).horizon
}
impl crate::Preview {
    pub fn speed_curve_horizon(&self) -> f64 {
        self.clock.horizon
    }
}
