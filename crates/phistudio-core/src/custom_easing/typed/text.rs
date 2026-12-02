//! Compile text reveals and counters into holds at their transition times.
use super::*;
use std::borrow::Cow;

enum Text<'a> {
    Fixed(Cow<'a, str>),
    Prefix {
        full: Cow<'a, str>,
        offsets: Vec<usize>,
        reversed: bool,
        rounded: bool,
    },
    Counter {
        limits: [String; 2],
        start: f32,
        change: f32,
        digits: usize,
    },
}

impl<'a> Text<'a> {
    fn new(start: &'a str, end: &'a str) -> Result<Self, ChartError> {
        if start.contains("%P%") && end.contains("%P%") {
            let limits = [start, end].map(|s| s.replace("%P%", ""));
            let [a, b] = limits.each_ref().map(|s| s.parse::<f32>().unwrap_or(0.));
            let change = b - a;
            if !change.is_finite() {
                return Err(invalid(
                    "Text counter values exceed native playback precision",
                ));
            }
            let digits = if a.fract() == 0. && b.fract() == 0. {
                0
            } else {
                3
            };
            return Ok(Self::Counter {
                limits,
                start: a,
                change,
                digits,
            });
        }
        let strip = |s: &'a str| -> Cow<'a, str> {
            if s.contains("%P%") {
                Cow::Owned(s.replace("%P%", ""))
            } else {
                Cow::Borrowed(s)
            }
        };
        let (prefix, full, reversed, rounded) = if end.is_empty() {
            ("", strip(start), true, true)
        } else if start.is_empty() {
            ("", Cow::Borrowed(end), false, true)
        } else if end.starts_with(start) {
            (start, Cow::Borrowed(end), false, false)
        } else if start.starts_with(end) {
            (end, Cow::Borrowed(start), true, true)
        } else {
            return Ok(Self::Fixed(strip(start)));
        };
        let offsets = full[prefix.len()..]
            .char_indices()
            .map(|(i, _)| i + prefix.len())
            .chain(std::iter::once(full.len()))
            .collect();
        Ok(Self::Prefix {
            full,
            offsets,
            reversed,
            rounded,
        })
    }

    fn switches(&self) -> Result<Vec<f64>, ChartError> {
        let mut points = match self {
            Self::Fixed(_) => Vec::new(),
            Self::Prefix {
                offsets,
                reversed,
                rounded,
                ..
            } => {
                let count = offsets.len() - 1;
                let offset = if *rounded { 0.5 } else { 0. };
                (1..=count)
                    .map(|i| {
                        let f = (i as f64 - offset) / count as f64;
                        if *reversed { 1. - f } else { f }
                    })
                    .collect()
            }
            Self::Counter {
                start,
                change,
                digits,
                ..
            } => {
                if *change == 0. {
                    return Ok(vec![0., 1.]);
                }
                let a = f64::from(*start);
                let d = f64::from(*change);
                let scale = if *digits == 0 { 1. } else { 1000. };
                let lo = a.min(a + d) * scale;
                let hi = a.max(a + d) * scale;
                let first = (lo - 0.5).ceil();
                let last = (hi - 0.5).floor();
                let count = (last - first + 1.).max(0.);
                if count > LIMIT as f64 {
                    return Err(invalid(
                        "The text counter has too many transitions for native export",
                    ));
                }
                let mut transitions = (0..count as usize)
                    .map(|i| (((first + i as f64 + 0.5) / scale) - a) / d)
                    .collect::<Vec<_>>();
                transitions.push(-a / d);
                transitions
            }
        };
        points.retain(|p| *p >= 0. && *p <= 1.);
        points.extend([0., 1.]);
        points.sort_by(f64::total_cmp);
        points.dedup();
        Ok(points)
    }

    fn sample(&self, progress: f64) -> String {
        let p = progress.clamp(0., 1.) as f32;
        match self {
            Self::Fixed(text) => text.to_string(),
            Self::Prefix {
                full,
                offsets,
                reversed,
                rounded,
            } => {
                let fraction = if *reversed { 1. - p } else { p };
                let i = fraction * (offsets.len() - 1) as f32;
                let i = if *rounded { i.round() } else { i.floor() };
                full[..offsets[i as usize]].to_owned()
            }
            Self::Counter {
                limits,
                start,
                change,
                digits,
            } => {
                if p == 0. || p == 1. {
                    limits[p as usize].clone()
                } else {
                    let value = start + change * p;
                    format!("{value:.digits$}")
                }
            }
        }
    }
}

pub(super) fn project(
    source: [&Value; 2],
    binding: &Binding,
    out: &mut Output,
    canceled: &impl Fn() -> bool,
) -> Result<(), ChartError> {
    let [a, b] = source.map(Value::as_str);
    let (a, b) = a
        .zip(b)
        .ok_or_else(|| invalid("Invalid Storyboard text endpoints"))?;
    let program = Text::new(a, b)?;
    let switches = program.switches()?;
    let mut pending = None;
    for segment in bake::normalized_segments(binding)? {
        if canceled() {
            return Err(invalid("Custom easing preparation canceled"));
        }
        let mut cuts = vec![0.];
        if !segment.hold {
            cuts.extend(segment.extrema());
        }
        cuts.push(1.);
        for pair in cuts.windows(2) {
            let [lo, hi] = [pair[0], pair[1]];
            let mut cursor = lo;
            let ya = segment.point(lo)[1];
            let yb = segment.point(hi)[1];
            let first = switches.partition_point(|p| *p <= ya.min(yb));
            let last = switches.partition_point(|p| *p < ya.max(yb));
            let hits = &switches[first.min(last)..last];
            for i in 0..=hits.len() {
                if canceled() {
                    return Err(invalid("Custom easing preparation canceled"));
                }
                let t = if i == hits.len() {
                    hi
                } else if ya < yb {
                    crossing(segment, [lo, hi], hits[i], true)
                } else {
                    crossing(segment, [lo, hi], hits[hits.len() - 1 - i], false)
                };
                if t > cursor {
                    let value = program.sample(segment.point(cursor.midpoint(t))[1]);
                    let time = [segment.point(cursor)[0], segment.point(t)[0]];
                    if let Some((_, end, previous)) = &mut pending
                        && *previous == value
                    {
                        *end = time[1];
                    } else {
                        flush(out, pending.take())?;
                        pending = Some((time[0], time[1], value));
                    }
                }
                cursor = t;
            }
        }
    }
    flush(out, pending)
}

fn flush(out: &mut Output, pending: Option<(f64, f64, String)>) -> Result<(), ChartError> {
    if let Some((start, end, value)) = pending {
        let value = Value::String(value);
        out.push([start, end], value.clone(), value)?;
    }
    Ok(())
}

fn crossing(segment: Segment, [mut a, mut b]: [f64; 2], y: f64, rising: bool) -> f64 {
    for _ in 0..48 {
        let t = a.midpoint(b);
        if (segment.point(t)[1] < y) == rising {
            a = t;
        } else {
            b = t;
        }
    }
    a.midpoint(b)
}
