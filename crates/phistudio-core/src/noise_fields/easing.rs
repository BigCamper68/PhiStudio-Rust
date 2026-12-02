//! Noise Field easing transforms interval progress, independently of value type.
use super::*;
use crate::{
    LineEvent,
    custom_easing::{Binding, CURVE_KEY, Curve, Geometry, Mode, Node},
};
use serde::Deserialize;

#[derive(Clone, Debug)]
pub struct KeyEasing {
    standard: i32,
    window: [f64; 2],
    bezier: Option<[f64; 4]>,
    custom: Option<Geometry>,
}

pub(super) fn custom_binding(raw: &Value) -> Result<Option<Binding>, ChartError> {
    let Some(binding) = raw.get(CURVE_KEY).filter(|binding| !binding.is_null()) else {
        return Ok(None);
    };
    let binding = Binding::deserialize(binding)?;
    binding.validate()?;
    if binding.source.is_some() {
        return Err(invalid("Noise Field curves use the full keyframe interval"));
    }
    Ok(Some(binding))
}

impl KeyEasing {
    pub fn read(raw: &Value) -> Result<Self, ChartError> {
        Ok(Self {
            standard: raw["easingType"].as_i64().unwrap_or(1) as i32,
            window: [
                raw["easingLeft"].as_f64().unwrap_or(0.),
                raw["easingRight"].as_f64().unwrap_or(1.),
            ],
            bezier: if flag(&raw["bezier"]) {
                Some(<[f64; 4]>::deserialize(&raw["bezierPoints"])?)
            } else {
                None
            },
            custom: custom_binding(raw)?
                .map(|binding| binding.curve.geometry())
                .transpose()?,
        })
    }

    pub fn sample(&self, fraction: f64) -> f64 {
        if let Some(curve) = &self.custom {
            return curve.sample(fraction.clamp(0., 1.));
        }
        legacy(self.standard, self.window, self.bezier, fraction)
    }
}

pub fn curve(event: &LineEvent, fraction: f64) -> f64 {
    legacy(
        event.easing_type,
        [event.easing_left, event.easing_right],
        (event.bezier != 0).then_some(event.bezier_points),
        fraction,
    )
}

// rpe-next Elastic InOut differs from RPE/prpr. Retain the Noise Field
// evaluator for legacy keys and for seeding their editable graph.
fn legacy(standard: i32, [a, b]: [f64; 2], bezier: Option<[f64; 4]>, f: f64) -> f64 {
    let t = f.clamp(0., 1.);
    if let Some([a, b, c, d]) = bezier {
        let component = |t: f64, p: f64, q: f64| {
            3. * t * (1. - t).powi(2) * p + 3. * t * t * (1. - t) * q + t * t * t
        };
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..48 {
            let m = (lo + hi) * 0.5;
            if component(m, a, c) < t {
                lo = m;
            } else {
                hi = m;
            }
        }
        component((lo + hi) * 0.5, b, d)
    } else {
        let base = scalar_curve(standard, a);
        let span = scalar_curve(standard, b) - base;
        if span.abs() < 1e-12 {
            f
        } else {
            (scalar_curve(standard, a + (b - a) * t) - base) / span
        }
    }
}

fn scalar_curve(kind: i32, t: f64) -> f64 {
    if kind != 29 {
        return crate::tools::java_easing(kind, t);
    }
    if t == 0. || t == 1. {
        return t;
    }
    let wave = ((20. * t - 11.125) * 2. * std::f64::consts::PI / 4.5).sin() / 2.;
    if t < 0.5 {
        -2_f64.powf(20. * t - 10.) * wave
    } else {
        2_f64.powf(10. - 20. * t) * wave + 1.
    }
}

pub fn editable_curve(raw: &Value) -> Result<Curve, ChartError> {
    if let Some(binding) = custom_binding(raw)? {
        return Ok(binding.curve);
    }
    let easing = KeyEasing::read(raw)?;
    if let Some([x1, y1, x2, y2]) = easing.bezier {
        let mut curve = Curve::default();
        curve.nodes[0].mode = Mode::Corner;
        curve.nodes[1].mode = Mode::Corner;
        curve.nodes[0].outgoing = Some([x1, y1]);
        curve.nodes[1].incoming = Some([x2, y2]);
        if curve.validate().is_ok() {
            return Ok(curve);
        }
    } else if easing.standard == 1 {
        return Ok(Curve::default());
    }
    let curve = Curve {
        nodes: (0..=64)
            .map(|i| {
                let x = f64::from(i) / 64.;
                let y = if i == 0 || i == 64 {
                    x
                } else {
                    easing.sample(x)
                };
                Node::new(x, y, Mode::Linear)
            })
            .collect(),
        ..Curve::default()
    };
    curve.validate()?;
    Ok(curve)
}

/// Prepare the replacement for an interpolated key without changing its values.
pub fn with_key_curve(
    raw: &Value,
    format: Format,
    track: Track,
    curve: Curve,
) -> Result<Value, ChartError> {
    if track.native(format) || track == Track::Active || flag(&raw["inst"]) {
        return Err(invalid("Choose an interpolated Noise Field keyframe"));
    }
    if !raw.is_object() {
        return Err(invalid("Noise Field keyframe must be an object"));
    }
    let mut next = raw.clone();
    next[CURVE_KEY] = serde_json::to_value(Binding::new(curve))?;
    next["easingType"] = json!(1);
    next["easingLeft"] = json!(0.);
    next["easingRight"] = json!(1.);
    next["bezier"] = json!(0);
    validate_key(&next, track, format)?;
    if Beat::deserialize(&next["startTime"])? == Beat::deserialize(&next["endTime"])? {
        return Err(invalid("Choose an interpolated Noise Field keyframe"));
    }
    Ok(next)
}
