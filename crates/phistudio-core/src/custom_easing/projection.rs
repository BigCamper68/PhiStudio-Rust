//! Only playback/export copies expand logical events into portable RPE intervals.
use super::{
    authoring::{Recipe, StartIndex, signature},
    *,
};
use crate::{Beat, EventType, LineEvent, StoryEvent, StoryKind, TempoMap};
use serde_json::Value;

/// Renderer adapters may keep a binding if they can install its native tween.
#[derive(Clone, Copy)]
pub enum TrackOwner {
    Line(EventType),
    Story(StoryKind),
}

pub fn has_bindings(root: &Value) -> bool {
    needs_projection(root, false)
}

pub(crate) fn needs_projection(root: &Value, bake_speed_bezier: bool) -> bool {
    root["judgeLineList"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|line| {
            StoryKind::ALL
                .into_iter()
                .any(|kind| bound_track(&line["extended"][kind.key()]))
                || line["eventLayers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|layer| {
                        EventType::ALL.into_iter().any(|kind| {
                            let track = &layer[kind.key()];
                            bound_track(track)
                                || (bake_speed_bezier
                                    && kind == EventType::Speed
                                    && track
                                        .as_array()
                                        .is_some_and(|rows| rows.iter().any(speed_bezier)))
                        })
                    })
        })
}

fn speed_bezier(raw: &Value) -> bool {
    !bound(raw)
        && raw["easingType"].as_i64().is_some_and(|id| id > 1)
        && raw["bezier"].as_u64().is_some_and(|flag| flag != 0)
        && raw["startTime"] != raw["endTime"]
}

fn bound(event: &Value) -> bool {
    event.get(CURVE_KEY).is_some_and(|v| !v.is_null())
}
fn bound_track(track: &Value) -> bool {
    track
        .as_array()
        .is_some_and(|track| track.iter().any(bound))
}

pub fn expand(
    root: &mut Value,
    tempo: &TempoMap,
    recipes: bool,
    canceled: impl Fn() -> bool,
) -> Result<(), ChartError> {
    expand_except(root, tempo, recipes, canceled, |_, _, _| false)
}

pub(crate) fn expand_portable(
    root: &mut Value,
    tempo: &TempoMap,
    bake_speed_bezier: bool,
    canceled: impl Fn() -> bool,
) -> Result<(), ChartError> {
    expand_project(root, tempo, true, bake_speed_bezier, canceled, |_, _, _| {
        false
    })
}

pub(crate) fn expand_except(
    root: &mut Value,
    tempo: &TempoMap,
    recipes: bool,
    canceled: impl Fn() -> bool,
    keep: impl FnMut(TrackOwner, usize, &Value) -> bool,
) -> Result<(), ChartError> {
    expand_project(root, tempo, recipes, false, canceled, keep)
}

fn expand_project(
    root: &mut Value,
    tempo: &TempoMap,
    recipes: bool,
    bake_speed_bezier: bool,
    canceled: impl Fn() -> bool,
    mut keep: impl FnMut(TrackOwner, usize, &Value) -> bool,
) -> Result<(), ChartError> {
    let bpm = root["BPMList"].clone();
    let Some(lines) = root.get_mut("judgeLineList").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    let mut projection = Projection::new(&bpm, recipes, &canceled);
    for line in lines {
        if let Some(layers) = line.get_mut("eventLayers").and_then(Value::as_array_mut) {
            for layer in layers {
                for kind in EventType::ALL {
                    if let Some(track) = layer.get_mut(kind.key()).and_then(Value::as_array_mut) {
                        projection.expand_filtered_track(
                            track,
                            kind,
                            bake_speed_bezier && kind == EventType::Speed,
                            |index, raw| keep(TrackOwner::Line(kind), index, raw),
                            |raw, next| super::bake::bake_bound(raw, kind, tempo, next, &canceled),
                        )?;
                    }
                }
            }
        }
        if let Some(extended) = line.get_mut("extended") {
            for kind in StoryKind::ALL {
                if let Some(track) = extended.get_mut(kind.key()).and_then(Value::as_array_mut) {
                    projection.expand_filtered_track(
                        track,
                        ("story", kind),
                        false,
                        |index, raw| keep(TrackOwner::Story(kind), index, raw),
                        |raw, next| super::typed::story(raw, kind, tempo, next, &canceled),
                    )?;
                }
            }
        }
    }
    Ok(())
}

pub(crate) struct Projection<'a, F> {
    clock: &'a Value,
    recipes: bool,
    canceled: &'a F,
    total: usize,
}
impl<'a, F: Fn() -> bool> Projection<'a, F> {
    pub(crate) fn new(clock: &'a Value, recipes: bool, canceled: &'a F) -> Self {
        Self {
            clock,
            recipes,
            canceled,
            total: 0,
        }
    }

    pub(crate) fn expand_track(
        &mut self,
        track: &mut Vec<Value>,
        owner: impl Serialize + Copy,
        compile: impl Fn(&Value, Option<Beat>) -> Result<Vec<Value>, ChartError>,
    ) -> Result<(), ChartError> {
        self.expand_filtered_track(track, owner, false, |_, _| false, compile)
    }

    fn expand_filtered_track(
        &mut self,
        track: &mut Vec<Value>,
        owner: impl Serialize + Copy,
        bake_speed_bezier: bool,
        mut keep: impl FnMut(usize, &Value) -> bool,
        compile: impl Fn(&Value, Option<Beat>) -> Result<Vec<Value>, ChartError>,
    ) -> Result<(), ChartError> {
        let native_bezier = |raw: &Value| bake_speed_bezier && speed_bezier(raw);
        if !track.iter().any(|raw| bound(raw) || native_bezier(raw)) {
            return Ok(());
        }
        let starts = StartIndex::new(track, None)?;
        let original = std::mem::take(track);
        for (index, raw) in original.into_iter().enumerate() {
            if (self.canceled)() {
                return Err(invalid("Custom easing preparation canceled"));
            }
            let portable_bezier = native_bezier(&raw);
            if (!bound(&raw) && !portable_bezier) || keep(index, &raw) {
                track.push(raw);
                continue;
            }
            let end = raw
                .get("endTime")
                .map(Beat::deserialize)
                .transpose()?
                .unwrap_or(Beat::ONE);
            let next = starts.at_or_after(end, index..index + 1);
            let curve;
            let mut pieces = if portable_bezier {
                curve = Curve::from_bezier(<[f64; 4]>::deserialize(&raw["bezierPoints"])?)?;
                let mut source = raw.clone();
                source[CURVE_KEY] = serde_json::to_value(Binding::new(curve.clone()))?;
                compile(&source, next)?
            } else {
                curve = Binding::deserialize(&raw[CURVE_KEY])?.curve;
                compile(&raw, next)?
            };
            self.total += pieces.len();
            if self.total > 200_000 {
                return Err(invalid(
                    "The project's custom easing projection exceeds 200,000 intervals",
                ));
            }
            if self.recipes {
                let signature = signature(owner, &curve, &raw, self.clock, &pieces)?;
                let recipe = Recipe {
                    version: if portable_bezier { 2 } else { 1 },
                    curve,
                    source: raw,
                    count: pieces.len(),
                    signature,
                };
                let head = pieces
                    .first_mut()
                    .ok_or_else(|| invalid("The custom easing source domain is empty"))?;
                head[RECIPE_KEY] = serde_json::to_value(recipe)?;
            }
            track.extend(pieces);
        }
        Ok(())
    }
}

/// Reconstruct only complete, unchanged compiler-owned groups during import.
pub(crate) fn restore(root: &mut Value) -> Result<(), ChartError> {
    let bpm = root["BPMList"].clone();
    let Some(lines) = root.get_mut("judgeLineList").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for line in lines {
        if let Some(layers) = line.get_mut("eventLayers").and_then(Value::as_array_mut) {
            for layer in layers {
                for kind in EventType::ALL {
                    if let Some(track) = layer.get_mut(kind.key()).and_then(Value::as_array_mut) {
                        restore_track(track, kind, &bpm, |source| {
                            LineEvent::read(kind, source)?.validate(kind)
                        });
                    }
                }
            }
        }
        if let Some(extended) = line.get_mut("extended") {
            for kind in StoryKind::ALL {
                if let Some(track) = extended.get_mut(kind.key()).and_then(Value::as_array_mut) {
                    restore_track(track, ("story", kind), &bpm, |source| {
                        StoryEvent::deserialize(source)?.validate(kind)
                    });
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn restore_track(
    track: &mut Vec<Value>,
    owner: impl Serialize + Copy,
    clock: &Value,
    validate_source: impl Fn(&Value) -> Result<(), ChartError>,
) {
    if !track.iter().any(|raw| raw.get(RECIPE_KEY).is_some()) {
        return;
    }
    let original = std::mem::take(track);
    let mut first = 0;
    while first < original.len() {
        let restored = (|| -> Option<(usize, Value)> {
            let raw = original[first].get(RECIPE_KEY)?;
            let count = raw.get("count")?.as_u64()?;
            if count == 0 || count > crate::tools::MAX_OBJECTS as u64 {
                return None;
            }
            let end = first
                .checked_add(count as usize)
                .filter(|n| *n <= original.len())?;
            let recipe = Recipe::deserialize(raw).ok()?;
            if !matches!(recipe.version, 1 | 2) || recipe.curve.validate().is_err() {
                return None;
            }
            if signature(
                owner,
                &recipe.curve,
                &recipe.source,
                clock,
                &original[first..end],
            )
            .ok()?
                != recipe.signature
            {
                return None;
            }
            let mut source = recipe.source;
            if recipe.version == 1 && source.get(CURVE_KEY).is_none() {
                source[CURVE_KEY] = serde_json::to_value(Binding::new(recipe.curve)).ok()?;
            }
            validate_source(&source).ok()?;
            source.as_object_mut()?.shift_remove(RECIPE_KEY);
            Some((end, source))
        })();
        if let Some((end, source)) = restored {
            track.push(source);
            first = end;
        } else {
            track.push(original[first].clone());
            first += 1;
        }
    }
}
