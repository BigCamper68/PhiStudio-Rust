//! Project authored shader curves using the independent extra.json tempo map.
use super::*;
use crate::{
    TempoMap,
    custom_easing::{
        Binding, CURVE_KEY, Curve,
        projection::{Projection, restore_track},
        typed::{Encoding, TypedInterval, project},
    },
};
use std::borrow::Cow;

pub(super) fn binding(raw: &Value) -> Result<Option<Binding>, ChartError> {
    let Some(raw) = raw.get(CURVE_KEY).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let binding = Binding::deserialize(raw)?;
    binding.validate()?;
    if binding.source.is_some() {
        return Err(invalid("Shader curves use the full keyframe interval"));
    }
    Ok(Some(binding))
}

fn interval(raw: &Value, next: Option<Beat>) -> Result<TypedInterval, ChartError> {
    let beats = [
        Beat::deserialize(&raw["startTime"])?,
        Beat::deserialize(&raw["endTime"])?,
    ];
    let uniform = uniform_type(&raw["start"]).filter(|k| Some(*k) == uniform_type(&raw["end"]));
    if beats[1] <= beats[0] || uniform.is_none() {
        return Err(invalid("Invalid uniform keyframe interval or value"));
    }
    let encoding = match uniform {
        Some(UniformKind::Float) => Encoding::Scalar,
        Some(UniformKind::Vec2) => Encoding::Vector(2),
        Some(UniformKind::Color) => Encoding::Color(4),
        None => return Err(invalid("Invalid uniform keyframe interval or value")),
    };
    Ok(TypedInterval {
        encoding,
        beats,
        next,
    })
}

pub fn with_shader_curve(
    raw: &Value,
    tempo: &TempoMap,
    curve: Curve,
    canceled: impl Fn() -> bool,
) -> Result<Value, ChartError> {
    let interval = interval(raw, None)?;
    let binding = Binding::new(curve);
    binding.validate()?;
    let mut next = raw.clone();
    next["easingType"] = json!(1);
    next["easingLeft"] = json!(0.);
    next["easingRight"] = json!(1.);
    project(&next, &binding, interval, tempo, &canceled)?;
    next[CURVE_KEY] = serde_json::to_value(binding)?;
    Ok(next)
}

pub fn project_shader_extra(
    source: &Value,
    recipes: bool,
    canceled: impl Fn() -> bool,
) -> Result<Cow<'_, Value>, ChartError> {
    let tracks = || {
        source["effects"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|effect| {
                effect["vars"]
                    .as_object()
                    .into_iter()
                    .flat_map(|vars| vars.values())
                    .filter_map(Value::as_array)
            })
    };
    let has_curves = tracks()
        .flatten()
        .any(|row| row.get(CURVE_KEY).is_some_and(|v| !v.is_null()));
    let mut normalize = false;
    for track in tracks() {
        normalize |= track.is_empty();
        if track.first().is_some_and(Value::is_object) {
            let mut last = None;
            for row in track {
                let [start, end] = shader_row_times(row)?;
                normalize |= last.is_some_and(|(previous_start, previous_end)| {
                    previous_start >= start || previous_end > start
                });
                last = Some((start, end));
            }
        }
    }
    if !has_curves && !normalize {
        return Ok(Cow::Borrowed(source));
    }
    let mut next = source.clone();
    if normalize {
        if let Some(effects) = next["effects"].as_array_mut() {
            for effect in effects {
                if let Some(vars) = effect.get_mut("vars").and_then(Value::as_object_mut) {
                    // An empty track uses the shader's default uniform value.
                    vars.retain(|_, value| !value.as_array().is_some_and(Vec::is_empty));
                }
            }
        }
        visit_tracks(&mut next, |_, rows| normalize_shader_track(rows))?;
    }
    if !has_curves {
        return Ok(Cow::Owned(next));
    }
    let tempo = shader_tempo(source)?;
    let mut projection = Projection::new(&source["bpm"], recipes, &canceled);
    visit_tracks(&mut next, |name, track| {
        projection.expand_track(track, ("shader", name), |raw, next| {
            let binding = binding(raw)?.ok_or_else(|| invalid("The event has no custom easing"))?;
            project(raw, &binding, interval(raw, next)?, &tempo, &canceled)
        })
    })?;
    if serde_json::to_vec(&next)?.len() > 4 * 1024 * 1024 {
        return Err(invalid("The shader curve projection exceeds 4 MiB"));
    }
    Ok(Cow::Owned(next))
}

fn shader_row_times(row: &Value) -> Result<[Beat; 2], ChartError> {
    Ok([
        Beat::deserialize(&row["startTime"])?,
        Beat::deserialize(&row["endTime"])?,
    ])
}

fn normalize_shader_track(track: &mut Vec<Value>) -> Result<(), ChartError> {
    let mut ordered = std::mem::take(track)
        .into_iter()
        .map(|row| Ok((shader_row_times(&row)?, row)))
        .collect::<Result<Vec<_>, ChartError>>()?;
    ordered.sort_by_key(|([start, _], _)| *start);
    let mut last: Option<([Beat; 2], Value)> = None;
    for (time, row) in ordered {
        if let Some(([start, end], prior)) = last.take()
            && start != time[0]
        {
            if end > time[0] {
                return Err(invalid("Overlapping shader keyframes on a parameter"));
            }
            track.push(prior);
        }
        last = Some((time, row));
    }
    if let Some((_, row)) = last {
        track.push(row);
    }
    Ok(())
}

pub(super) fn restore(extra: &mut Value) -> Result<(), ChartError> {
    let clock = extra["bpm"].clone();
    visit_tracks(extra, |name, track| {
        restore_track(track, ("shader", name), &clock, |raw| {
            interval(raw, None)?;
            binding(raw)?;
            Ok(())
        });
        Ok(())
    })
}

fn visit_tracks(
    extra: &mut Value,
    mut visit: impl FnMut(&str, &mut Vec<Value>) -> Result<(), ChartError>,
) -> Result<(), ChartError> {
    if let Some(effects) = extra.get_mut("effects").and_then(Value::as_array_mut) {
        for effect in effects {
            if let Some(vars) = effect.get_mut("vars").and_then(Value::as_object_mut) {
                for (name, value) in vars {
                    if let Some(track) = value
                        .as_array_mut()
                        .filter(|a| a.first().is_some_and(Value::is_object))
                    {
                        visit(name, track)?;
                    }
                }
            }
        }
    }
    Ok(())
}
