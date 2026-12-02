//! Portable intervals for typed animation tracks. prpr still plays their keys.
use super::{bake::Clock, *};
use crate::{Beat, StoryEvent, StoryKind, TempoMap};
use serde_json::{Value, json};

mod text;

const LIMIT: usize = crate::tools::MAX_OBJECTS;
const MAX_INTERVAL_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(crate) enum Encoding {
    Scalar,
    Vector(usize),
    Color(usize),
    Text,
}

pub(crate) fn story(
    raw: &Value,
    kind: StoryKind,
    tempo: &TempoMap,
    next: Option<Beat>,
    canceled: &impl Fn() -> bool,
) -> Result<Vec<Value>, ChartError> {
    let event = StoryEvent::deserialize(raw)?;
    event.validate(kind)?;
    let binding = event
        .custom_easing
        .as_deref()
        .ok_or_else(|| invalid("The event has no custom easing"))?;
    let encoding = match kind {
        StoryKind::Text => Encoding::Text,
        StoryKind::Color => Encoding::Color(3),
        _ => Encoding::Scalar,
    };
    project(
        raw,
        binding,
        TypedInterval {
            encoding,
            beats: [event.start_time, event.end_time],
            next,
        },
        tempo,
        canceled,
    )
}

pub(crate) struct TypedInterval {
    pub encoding: Encoding,
    pub beats: [Beat; 2],
    pub next: Option<Beat>,
}

pub(crate) fn project(
    raw: &Value,
    binding: &Binding,
    interval: TypedInterval,
    tempo: &TempoMap,
    canceled: &impl Fn() -> bool,
) -> Result<Vec<Value>, ChartError> {
    let clock = Clock::new(interval.beats, tempo);
    let Some(template) = raw.as_object() else {
        return Err(invalid("Event must be an object"));
    };
    let mut template = template.clone();
    for key in [CURVE_KEY, RECIPE_KEY, "customEasing"] {
        template.shift_remove(key);
    }
    let template = Value::Object(template);
    let template_size = serde_json::to_vec(&template)?.len();
    let mut out = Output {
        template,
        template_size,
        bytes: 0,
        events: Vec::new(),
        clock,
    };
    // Typed owners use entire intervals. Endpoints remain independently editable
    // after a reversal, so the current original values are the interpolation basis.
    let mut source = [&raw["start"], &raw["end"]];
    if binding.domain == [1., 0.] {
        source.swap(0, 1);
    }
    match interval.encoding {
        Encoding::Text => text::project(source, binding, &mut out, canceled)?,
        encoding => numeric(source, encoding, binding, &mut out, canceled)?,
    }
    let end = interval.beats[1];
    if out.events.is_empty() {
        return Err(invalid("The custom easing source domain is empty"));
    }
    if out
        .events
        .last()
        .is_some_and(|last| !same_endpoint(&last["end"], &raw["end"]))
        && interval.next.is_none_or(|next| next > end)
    {
        out.push([1., 1.], raw["end"].clone(), raw["end"].clone())?;
    }
    Ok(out.events)
}

fn same_endpoint(a: &Value, b: &Value) -> bool {
    if let Some((a, b)) = a.as_f64().zip(b.as_f64()) {
        a == b
    } else if let Some((a, b)) = a.as_array().zip(b.as_array()) {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_endpoint(a, b))
    } else {
        a == b
    }
}

struct Output<'a> {
    template: Value,
    template_size: usize,
    bytes: usize,
    events: Vec<Value>,
    clock: Clock<'a>,
}
impl Output<'_> {
    fn push(&mut self, time: [f64; 2], start: Value, end: Value) -> Result<(), ChartError> {
        let a = self.clock.beat(time[0])?;
        let b = self.clock.beat(time[1])?;
        if time[0] != time[1] && a >= b {
            return Err(invalid(
                "Easing nodes are too close for native chart timing",
            ));
        }
        let mut raw = self.template.clone();
        raw["startTime"] = json!(a);
        raw["endTime"] = json!(b);
        raw["start"] = start;
        raw["end"] = end;
        raw["easingType"] = json!(1);
        raw["easingLeft"] = json!(0.);
        raw["easingRight"] = json!(1.);
        if raw.get("bezier").is_some() {
            raw["bezier"] = json!(0);
        }
        // Include escaped text, which can be larger than its UTF-8 byte count.
        self.bytes += self.template_size
            + 256
            + serde_json::to_vec(&raw["start"])?.len()
            + serde_json::to_vec(&raw["end"])?.len();
        if self.events.len() >= LIMIT || self.bytes > MAX_INTERVAL_BYTES {
            return Err(invalid(
                "The typed easing exceeds its native projection budget",
            ));
        }
        self.events.push(raw);
        Ok(())
    }
}

fn numeric(
    source: [&Value; 2],
    encoding: Encoding,
    binding: &Binding,
    out: &mut Output,
    canceled: &impl Fn() -> bool,
) -> Result<(), ChartError> {
    let decode = |value: &Value| -> Option<Vec<f64>> {
        match encoding {
            Encoding::Scalar => Some(vec![value.as_f64()?]),
            Encoding::Vector(n) | Encoding::Color(n) => {
                let values = value.as_array().filter(|v| v.len() == n)?;
                values.iter().map(Value::as_f64).collect()
            }
            Encoding::Text => None,
        }
    };
    let endpoint = || invalid("Invalid typed animation endpoints");
    let a = decode(source[0]).ok_or_else(endpoint)?;
    let b = decode(source[1]).ok_or_else(endpoint)?;
    let delta = a.iter().zip(b).map(|(a, b)| b - a).collect::<Vec<_>>();
    let scale = delta.iter().map(|d| d.abs()).fold(0., f64::max);
    let color = matches!(encoding, Encoding::Color(_));
    let sample = |f: f64| -> Result<Value, ChartError> {
        let values = a.iter().zip(&delta).map(|(a, d)| a + d * f);
        if color {
            Ok(json!(
                values
                    .map(|v| v.round().clamp(0., 255.) as u8)
                    .collect::<Vec<_>>()
            ))
        } else {
            let values = values.collect::<Vec<_>>();
            if values.iter().any(|v| !(*v as f32).is_finite()) {
                return Err(invalid("Easing values exceed native playback precision"));
            }
            Ok(if matches!(encoding, Encoding::Scalar) {
                json!(values[0])
            } else {
                json!(values)
            })
        }
    };
    let clamps = if color {
        a.iter()
            .zip(delta.iter())
            .filter(|(_, d)| **d != 0.)
            .flat_map(|(a, d)| [-a / d, (255. - a) / d])
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    for segment in bake::linearized(binding, scale, canceled)? {
        let [a, _, _, b] = segment.points;
        let mut cuts = vec![0., 1.];
        if a[1] != b[1] {
            // Preserve a channel's flat portion when the normalized curve overshoots.
            cuts.extend(
                clamps
                    .iter()
                    .map(|p| (p - a[1]) / (b[1] - a[1]))
                    .filter(|f| *f > 1e-12 && *f < 1. - 1e-12),
            );
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        for pair in cuts.windows(2) {
            let [from, to] = [pair[0], pair[1]];
            out.push(
                [a[0] + (b[0] - a[0]) * from, a[0] + (b[0] - a[0]) * to],
                sample(a[1] + (b[1] - a[1]) * from)?,
                sample(a[1] + (b[1] - a[1]) * to)?,
            )?;
        }
    }
    Ok(())
}
