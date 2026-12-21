//! Retain the original parser's global terminal clock without scanning charts in the panel.
use phistudio_core::{Beat, ChartDocument};
use serde::Deserialize;
use serde_json::Value;
#[derive(Clone, Copy)]
pub(crate) struct NativeClock {
    visual_end: Option<Beat>,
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
        Self::with_notes(document, last)
    }

    fn with_notes(document: &ChartDocument, visual_end: Beat) -> Self {
        let last = document.as_json()["judgeLineList"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|line| line["notes"].as_array())
            .flatten()
            .filter_map(|row| Beat::deserialize(&row["endTime"]).ok())
            .fold(visual_end, Beat::max);
        Self {
            visual_end: Some(visual_end),
            terminal: last,
            horizon: document.tempo().seconds_at(last.as_f64()).max(0.) + 1.,
        }
    }

    // Only a visual edit can invalidate the non-note maximum. Defer that
    // scan until an edit can actually change the final speed segment.
    pub fn after_edit(mut self, doc: &ChartDocument, visual: bool, check_terminal: bool) -> Self {
        if visual {
            self.visual_end = None;
        }
        if !check_terminal {
            return self;
        }
        match self.visual_end {
            Some(end) => Self::with_notes(doc, end),
            None => Self::new(doc),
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
