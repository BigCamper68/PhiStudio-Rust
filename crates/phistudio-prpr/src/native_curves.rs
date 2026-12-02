//! Attach normalized geometry to keyframes constructed by the original parser.
use anyhow::{Context, Result, bail, ensure};
use phistudio_core::{
    Beat, EventType, LineEvent, StoryEvent, StoryKind, TempoMap,
    custom_easing::{Binding, CURVE_KEY, Geometry, projection::TrackOwner},
};
use prpr::core::{Anim, Chart, JudgeLineKind, TweenFunction, Tweenable};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{any::Any, rc::Rc};

#[cfg(test)]
mod tests;

struct NativeEasing {
    geometry: Geometry,
    text: bool,
}
impl TweenFunction for NativeEasing {
    fn y(&self, x: f32) -> f32 {
        let y = self.geometry.sample(f64::from(x.clamp(0., 1.))) as f32;
        if self.text { y.clamp(0., 1.) } else { y }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

pub(crate) fn keep(owner: TrackOwner, row: usize, raw: &Value, pec_alpha: bool) -> bool {
    // Speed still goes through native height integration. GIF playback injects
    // its own looping frames; preserve that parser's ordinary event input.
    if matches!(
        owner,
        TrackOwner::Line(EventType::Speed) | TrackOwner::Story(StoryKind::Gif)
    ) || (pec_alpha && matches!(owner, TrackOwner::Line(EventType::Alpha)))
    {
        return false;
    }
    let Ok(binding) = Binding::deserialize(&raw[CURVE_KEY]) else {
        return false;
    };
    if binding.domain != [0., 1.]
        || binding
            .source
            .as_ref()
            .is_some_and(|[a, b]| a != &raw["start"] || b != &raw["end"])
    {
        return false;
    }
    // These are mandatory for the native parser even when our editor model
    // provides defaults for an older sparse event.
    if ["startTime", "endTime", "start", "end"]
        .iter()
        .any(|key| raw.get(key).is_none())
    {
        return false;
    }
    // On tracks without a default prefix, prpr extrapolates the first numeric
    // interval before its start. Leave that row's original chord in place.
    if row == 0 && !matches!(owner, TrackOwner::Story(StoryKind::Text)) {
        let prefixed = matches!(
            owner,
            TrackOwner::Story(StoryKind::Incline | StoryKind::Paint | StoryKind::Color)
        ) && Beat::deserialize(&raw["startTime"])
            .is_ok_and(|beat| beat != Beat::ZERO);
        if !prefixed {
            return false;
        }
    }
    let valid = match owner {
        TrackOwner::Line(kind) => LineEvent::read(kind, raw)
            .and_then(|event| event.validate(kind))
            .is_ok(),
        TrackOwner::Story(kind) => StoryEvent::deserialize(raw)
            .map_err(phistudio_core::ChartError::from)
            .and_then(|event| event.validate(kind))
            .is_ok(),
    };
    if !valid {
        return false;
    }
    let Ok(geometry) = binding.curve.geometry() else {
        return false;
    };
    // Native tweens receive f32 progress. Keep exact time keys at jumps so
    // rounding in normalized progress cannot move a Hold boundary.
    if geometry.segments.iter().any(|segment| segment.hold) {
        return false;
    }
    let range = geometry
        .segments
        .iter()
        .flat_map(|s| s.points.map(|p| p[1]));
    match owner {
        TrackOwner::Story(StoryKind::Text) => true,
        TrackOwner::Story(StoryKind::Color) => {
            // Use the portable projection when any channel needs saturation.
            raw["start"]
                .as_array()
                .zip(raw["end"].as_array())
                .is_some_and(|(a, b)| {
                    a.iter().zip(b).all(|(a, b)| {
                        a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| {
                            range
                                .clone()
                                .all(|p| (0. ..=255.).contains(&(a + (b - a) * p)))
                        })
                    })
                })
        }
        _ => raw["start"]
            .as_f64()
            .zip(raw["end"].as_f64())
            .is_some_and(|(a, b)| {
                let delta = b as f32 - a as f32;
                delta.is_finite()
                    && range.clone().all(|p| {
                        ((a + (b - a) * p) as f32).is_finite()
                            && (a as f32 + delta * p as f32).is_finite()
                    })
            }),
    }
}

struct CurveKey {
    row: usize,
    time: [f64; 2],
    tween: Rc<NativeEasing>,
}

enum Track {
    Line { kind: EventType, chain: usize },
    Story(StoryKind),
}
struct Plan {
    line: usize,
    track: Track,
    rows: usize,
    keys: Vec<CurveKey>,
}

#[derive(Default)]
pub(crate) struct NativeCurves(Vec<Plan>);
impl NativeCurves {
    pub(crate) fn take(root: &mut Value, tempo: &TempoMap) -> Result<Self> {
        let mut plans = Self::default();
        let Some(lines) = root.get_mut("judgeLineList").and_then(Value::as_array_mut) else {
            return Ok(plans);
        };
        for (line_id, line) in lines.iter_mut().enumerate() {
            if let Some(layers) = line.get_mut("eventLayers").and_then(Value::as_array_mut) {
                for kind in EventType::ALL {
                    let mut chain = 0;
                    for layer in &mut *layers {
                        if let Some(events) =
                            layer.get_mut(kind.key()).and_then(Value::as_array_mut)
                        {
                            plans.capture(events, tempo, line_id, Track::Line { kind, chain })?;
                            chain += 1;
                        }
                    }
                }
            }
            if let Some(extended) = line.get_mut("extended") {
                for kind in StoryKind::ALL {
                    if let Some(events) = extended.get_mut(kind.key()).and_then(Value::as_array_mut)
                    {
                        plans.capture(events, tempo, line_id, Track::Story(kind))?;
                    }
                }
            }
        }
        Ok(plans)
    }

    fn capture(
        &mut self,
        events: &mut [Value],
        tempo: &TempoMap,
        line: usize,
        track: Track,
    ) -> Result<()> {
        let mut keys = Vec::new();
        for (row, raw) in events.iter_mut().enumerate() {
            let Some(binding) = raw.get(CURVE_KEY).filter(|v| !v.is_null()) else {
                continue;
            };
            let binding = Binding::deserialize(binding)?;
            let time = ["startTime", "endTime"]
                .map(|field| Beat::deserialize(&raw[field]).map(|b| tempo.seconds_at(b.as_f64())));
            let [start, end] = time;
            let time = [start?, end?];
            ensure!(
                time[0].is_finite() && time[1].is_finite() && time[0] < time[1],
                "Native easing requires a finite, positive duration"
            );
            let tween = Rc::new(NativeEasing {
                geometry: binding.curve.geometry()?,
                text: matches!(track, Track::Story(StoryKind::Text)),
            });
            keys.push(CurveKey { row, time, tween });
            raw.as_object_mut()
                .context("Native easing event must be an object")?
                .shift_remove(CURVE_KEY);
            raw["easingType"] = json!(1);
            raw["easingLeft"] = json!(0.);
            raw["easingRight"] = json!(1.);
            raw["bezier"] = json!(0);
        }
        if !keys.is_empty() {
            self.0.push(Plan {
                line,
                track,
                rows: events.len(),
                keys,
            });
        }
        Ok(())
    }

    pub(crate) fn install(self, chart: &mut Chart) -> Result<()> {
        for plan in self.0 {
            let line = chart
                .lines
                .get_mut(plan.line)
                .context("Missing native easing line")?;
            match plan.track {
                Track::Line { kind, chain } => {
                    let mut anim = match kind {
                        EventType::MoveX => &mut line.object.translation.0,
                        EventType::MoveY => &mut line.object.translation.1,
                        EventType::Rotate => &mut line.object.rotation,
                        EventType::Alpha => &mut line.object.alpha,
                        EventType::Speed => bail!("Speed uses native height integration"),
                    };
                    for _ in 0..chain {
                        anim = anim
                            .next
                            .as_deref_mut()
                            .context("Missing native easing layer")?;
                    }
                    install_track(anim, plan.rows, plan.keys)?;
                }
                Track::Story(StoryKind::Text) => {
                    if let JudgeLineKind::Text(anim) = &mut line.kind {
                        install_track(anim, plan.rows, plan.keys)?;
                    }
                }
                Track::Story(StoryKind::Paint) => {
                    if let JudgeLineKind::Paint(anim, _) = &mut line.kind {
                        install_track(anim, plan.rows, plan.keys)?;
                    }
                }
                Track::Story(StoryKind::Color) => {
                    install_track(&mut line.color, plan.rows, plan.keys)?
                }
                Track::Story(kind) => {
                    let anim = match kind {
                        StoryKind::ScaleX => &mut line.object.scale.0,
                        StoryKind::ScaleY => &mut line.object.scale.1,
                        StoryKind::Incline => &mut line.incline,
                        _ => bail!("Unsupported native Storyboard easing"),
                    };
                    install_track(anim, plan.rows, plan.keys)?;
                }
            }
        }
        Ok(())
    }
}

fn install_track<T: Tweenable>(
    anim: &mut Anim<T>,
    count: usize,
    keys: Vec<CurveKey>,
) -> Result<()> {
    let prefix = anim
        .keyframes
        .len()
        .checked_sub(count * 2)
        .filter(|n| *n <= 1)
        .context("Unexpected native easing keyframe count")?;
    for key in keys {
        let frame = prefix + key.row * 2;
        let actual = [anim.keyframes[frame].time, anim.keyframes[frame + 1].time];
        ensure!(
            actual
                .into_iter()
                .zip(key.time)
                .all(|(a, b)| (a - b).abs() <= 1e-8 * a.abs().max(1.)),
            "Native easing keyframe time changed during parsing"
        );
        anim.keyframes[frame].tween = key.tween;
    }
    Ok(())
}
