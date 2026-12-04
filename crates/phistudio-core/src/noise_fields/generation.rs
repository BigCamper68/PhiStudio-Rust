//! Convert silhouettes and sampled native poses into editable Next fields.
use super::*;
use std::collections::BTreeMap;

const RESOLUTION: i32 = 1_000_000;
pub const MAX_FIELDS: usize = 1024;
pub const MAX_TRACE_SAMPLES: usize = 2049;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Activation {
    pub delay: Beat,
    pub duration: Beat,
    pub ready_seconds: f64,
    pub subtract: bool,
}

impl Activation {
    fn apply(self, field: &mut Value, start: Beat, end: Beat) -> Result<(), ChartError> {
        let active = start.checked_add(self.delay)?;
        let stop = active.checked_add(self.duration)?;
        if self.delay < Beat::ZERO
            || self.duration < Beat::ZERO
            || (self.duration > Beat::ZERO && stop > end)
            || !(0. ..=10.).contains(&self.ready_seconds)
        {
            return Err(invalid(
                "Activation must fit within the generated field lifetime",
            ));
        }
        field["activeIntervals"] = if self.duration == Beat::ZERO {
            json!([])
        } else {
            json!([{"startTime":active,"endTime":stop,"readyFlash":self.ready_seconds}])
        };
        Ok(())
    }
}

pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<bool>,
}

pub fn text_mask(text: &str, font: &[u8], resolution: usize) -> Result<Mask, ChartError> {
    if !(16..=512).contains(&resolution) {
        return Err(invalid("Noise Field pattern resolution must be 16–512"));
    }
    let paths = crate::text_composition::outline_text(text, font, 100., 0.15, 1.25, 0.)?;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for point in paths.iter().flatten() {
        for axis in 0..2 {
            lo[axis] = lo[axis].min(point[axis]);
            hi[axis] = hi[axis].max(point[axis]);
        }
    }
    let [dx, dy] = [hi[0] - lo[0], hi[1] - lo[1]];
    if dx <= 0. || dy <= 0. {
        return Err(invalid("Text has no filled outline"));
    }
    let scale = resolution as f64 / dx.max(dy);
    let [width, height] = [dx, dy].map(|span| (span * scale).ceil() as usize);
    let mut pixels = vec![false; width * height];
    let mut crossings = Vec::new();
    for (row, cells) in pixels.chunks_exact_mut(width).enumerate() {
        let y = hi[1] - (row as f64 + 0.5) * dy / height as f64;
        crossings.clear();
        for path in &paths {
            for edge in path.windows(2) {
                let [a, b] = [edge[0], edge[1]];
                if (a[1] <= y && y < b[1]) || (b[1] <= y && y < a[1]) {
                    let x = a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]);
                    crossings.push((x, if b[1] > a[1] { 1 } else { -1 }));
                }
            }
        }
        crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        let mut edges = crossings.iter().peekable();
        for (i, cell) in cells.iter_mut().enumerate() {
            let x = lo[0] + (i as f64 + 0.5) * dx / width as f64;
            while edges.peek().is_some_and(|edge| edge.0 <= x) {
                winding += edges.next().unwrap().1;
            }
            *cell = winding != 0;
        }
    }
    Ok(Mask {
        width,
        height,
        pixels,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    Left,
    Right,
    Top,
    Bottom,
    Center,
    Random(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pattern {
    pub first: Beat,
    pub last: Beat,
    pub lifetime: Beat,
    pub width: f64,
    pub center: [f64; 2],
    pub rotation: f64,
    pub reveal: Reveal,
    pub easing: i32,
    pub merge: bool,
    pub activation: Activation,
}

type Rect = [usize; 4];

fn rectangles(mask: &Mask, merge: bool) -> Result<Vec<Rect>, ChartError> {
    if !(1..=512).contains(&mask.width)
        || !(1..=512).contains(&mask.height)
        || mask.pixels.len() != mask.width * mask.height
    {
        return Err(invalid("Invalid Noise Field pattern mask"));
    }
    let mut rects: Vec<Rect> = Vec::new();
    let mut previous = BTreeMap::new();
    for (y, row) in mask.pixels.chunks_exact(mask.width).enumerate() {
        let mut current = BTreeMap::new();
        let mut x = 0;
        while x < row.len() {
            if !row[x] {
                x += 1;
                continue;
            }
            let start = x;
            x += 1;
            if merge {
                while x < row.len() && row[x] {
                    x += 1;
                }
            }
            let key = (start, x);
            let index = if let Some(&index) = previous.get(&key) {
                let rect: &mut Rect = &mut rects[index];
                rect[3] = y + 1;
                index
            } else {
                if rects.len() == MAX_FIELDS {
                    return Err(invalid("Pattern exceeds 1024 fields; lower its resolution"));
                }
                rects.push([start, y, x, y + 1]);
                rects.len() - 1
            };
            if merge {
                current.insert(key, index);
            }
        }
        previous = current;
    }
    if rects.is_empty() {
        return Err(invalid("Noise Field pattern has no foreground pixels"));
    }
    Ok(rects)
}

pub fn pattern(mask: &Mask, spec: Pattern, tempo: &TempoMap) -> Result<Vec<Value>, ChartError> {
    if spec.first < Beat::ZERO
        || spec.last < spec.first
        || spec.lifetime <= Beat::ZERO
        || !(1. ..=2700.).contains(&spec.width)
        || ![spec.center[0], spec.center[1], spec.rotation]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 100_000.)
        || !(1..=29).contains(&spec.easing)
    {
        return Err(invalid(
            "Use valid pattern dimensions and ordered appearance beats",
        ));
    }
    let mut rects = rectangles(mask, spec.merge)?;
    let key = |[a, b, c, d]: Rect| {
        let x = (a + c) as i64;
        let y = (b + d) as i64;
        match spec.reveal {
            Reveal::Left => x,
            Reveal::Right => -x,
            Reveal::Top => y,
            Reveal::Bottom => -y,
            Reveal::Center => (x - mask.width as i64).pow(2) + (y - mask.height as i64).pow(2),
            Reveal::Random(seed) => {
                let mut value = seed ^ (a as u32 + (b as u32) * 512).wrapping_mul(0x9e3779b9);
                value ^= value >> 16;
                value = value.wrapping_mul(0x85ebca6b);
                i64::from(value ^ (value >> 13))
            }
        }
    };
    rects.sort_by_cached_key(|&rect| key(rect));
    let ease = KeyEasing::read(&json!({"easingType":spec.easing}))?;
    let mut max = 0_f64;
    let progression: Vec<_> = (0..=1024)
        .map(|index| {
            max = max.max(ease.sample(index as f64 / 1024.));
            max
        })
        .collect();
    let count = rects.len();
    let unit = spec.width / mask.width as f64;
    let (sin, cos) = (-spec.rotation.to_radians()).sin_cos();
    rects
        .into_iter()
        .enumerate()
        .map(|(index, [a, b, c, d])| {
            let start = match index {
                0 => spec.first,
                i if i + 1 == count => spec.last,
                i => {
                    let goal = i as f64 / (count - 1) as f64;
                    let p = progression.partition_point(|value| *value < goal).min(1024);
                    let from = progression[p.saturating_sub(1)];
                    let to = progression[p];
                    let progress = (p.saturating_sub(1) as f64
                        + if to > from {
                            (goal - from) / (to - from)
                        } else {
                            0.
                        })
                        / 1024.;
                    Beat::from_grid(
                        spec.first.as_f64() + (spec.last.as_f64() - spec.first.as_f64()) * progress,
                        RESOLUTION,
                    )?
                    .clamp(spec.first, spec.last)
                }
            };
            let end = start.checked_add(spec.lifetime)?;
            let x = ((a + c) as f64 - mask.width as f64) * unit / 2.;
            let y = (mask.height as f64 - (b + d) as f64) * unit / 2.;
            let center = [
                spec.center[0] + x * cos - y * sin,
                spec.center[1] + x * sin + y * cos,
            ];
            let size = [(c - a) as f64 * unit, (d - b) as f64 * unit];
            let mut field = rectangle(center, size, start, end, spec.activation, tempo)?;
            field["Name"] = json!(format!("Pattern {}", index + 1));
            if spec.rotation != 0. {
                field["rotateEvents"] = json!([event(start, end, spec.rotation, spec.rotation)]);
            }
            Ok(field)
        })
        .collect()
}

fn rectangle(
    center: [f64; 2],
    size: [f64; 2],
    start: Beat,
    end: Beat,
    activation: Activation,
    tempo: &TempoMap,
) -> Result<Value, ChartError> {
    let [x, y] = center;
    let [w, h] = size.map(|v| v / 2.);
    let mut field = create(start, end, Format::Next, activation.subtract, tempo);
    field["bottomLeft"] = json!({"x":x-w,"y":y-h});
    field["topRight"] = json!({"x":x+w,"y":y+h});
    activation.apply(&mut field, start, end)?;
    Ok(field)
}

fn event(start: Beat, end: Beat, a: f64, b: f64) -> Value {
    json!({"startTime":start,"endTime":end,"start":a,"end":b,"easingType":1})
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub beat: Beat,
    pub values: [f64; 3],
}

pub fn trace(
    poses: &[Pose],
    size: [f64; 2],
    rotate: bool,
    activation: Activation,
    tempo: &TempoMap,
) -> Result<Value, ChartError> {
    if !(2..=MAX_TRACE_SAMPLES).contains(&poses.len())
        || poses[0].beat < Beat::ZERO
        || poses.windows(2).any(|p| p[0].beat >= p[1].beat)
        || size.iter().any(|v| !(1. ..=2700.).contains(v))
        || poses
            .iter()
            .flat_map(|p| p.values)
            .any(|v| !v.is_finite() || v.abs() > 1e9)
    {
        return Err(invalid(
            "Use valid field dimensions and ordered trace samples",
        ));
    }
    let first = poses[0];
    let last = poses[poses.len() - 1];
    let mut field = rectangle(
        [first.values[0], first.values[1]],
        size,
        first.beat,
        last.beat,
        activation,
        tempo,
    )?;
    field["Name"] = json!("Tracked field");
    for (axis, key) in ["moveXEvents", "moveYEvents", "rotateEvents"]
        .into_iter()
        .enumerate()
    {
        if axis == 2 && !rotate {
            break;
        }
        let mut points = Vec::<Pose>::new();
        for &pose in poses {
            while let [.., a, b] = points.as_slice() {
                let [ta, tb, tc] =
                    [a.beat, b.beat, pose.beat].map(|beat| tempo.seconds_at(beat.as_f64()));
                let p = (tb - ta) / (tc - ta);
                let estimate = a.values[axis] + (pose.values[axis] - a.values[axis]) * p;
                if (estimate - b.values[axis]).abs() > 1e-6 {
                    break;
                }
                points.pop();
            }
            points.push(pose);
        }
        field[key] = Value::Array(
            points
                .windows(2)
                .map(|p| event(p[0].beat, p[1].beat, p[0].values[axis], p[1].values[axis]))
                .collect(),
        );
    }
    validate(&field)?;
    Ok(field)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Editor};

    fn activation() -> Activation {
        Activation {
            delay: Beat::ZERO,
            duration: Beat::ONE,
            ready_seconds: 0.25,
            subtract: true,
        }
    }

    #[test]
    fn merged_pattern_preserves_a_hole_and_is_inserted_with_one_undo() {
        let doc = ChartDocument::empty("Pattern", 120.).unwrap();
        let mask = Mask {
            width: 3,
            height: 3,
            pixels: vec![true, true, true, true, false, true, true, true, true],
        };
        let values = pattern(
            &mask,
            Pattern {
                first: Beat::ZERO,
                last: Beat::ONE,
                lifetime: Beat::ONE,
                width: 300.,
                center: [0.; 2],
                rotation: 0.,
                reveal: Reveal::Left,
                easing: 1,
                merge: true,
                activation: activation(),
            },
            doc.tempo(),
        )
        .unwrap();
        assert_eq!(values.len(), 4);
        assert_eq!(values[0]["appearTime"], json!(Beat::ZERO));
        assert_eq!(values[3]["appearTime"], json!(Beat::ONE));
        for field in &values {
            let [lo, hi] = bounds(field).unwrap();
            assert!(!(lo[0] < 0. && hi[0] > 0. && lo[1] < 0. && hi[1] > 0.));
        }
        let mut editor = Editor::new(doc.clone());
        let commands = values
            .into_iter()
            .enumerate()
            .map(|(index, value)| Command::EditNoise(Action::Insert { index, value }))
            .collect();
        assert!(
            editor
                .execute_batch("Generate Noise Fields", commands)
                .unwrap()
        );
        assert_eq!(fields(editor.document()).unwrap().len(), 4);
        assert!(editor.undo());
        assert_eq!(editor.document().as_json(), doc.as_json());
        assert!(editor.redo());
        assert_eq!(fields(editor.document()).unwrap().len(), 4);
    }

    #[test]
    fn traced_field_uses_absolute_positions_and_rotates_about_its_center() {
        let doc = ChartDocument::empty("Trace", 120.).unwrap();
        let poses = [
            Pose {
                beat: Beat::ZERO,
                values: [100., 20., 0.],
            },
            Pose {
                beat: Beat::ONE,
                values: [200., 40., 90.],
            },
            Pose {
                beat: Beat::new(2, 0, 1).unwrap(),
                values: [300., 60., 180.],
            },
        ];
        let field = trace(&poses, [60., 40.], true, activation(), doc.tempo()).unwrap();
        assert_eq!(keys(&field, Track::MoveX).unwrap().len(), 1);
        let sample = Field::new(&field, doc.tempo())
            .unwrap()
            .sample(0.5, 1.5)
            .unwrap();
        assert!((sample.pose.center.x - 200. / 90.).abs() < 1e-5);
        assert!((sample.pose.center.y - 40. / 90.).abs() < 1e-5);
        assert!((sample.pose.angle + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn font_rasterizer_keeps_an_enclosed_counter_clear() {
        let font = include_bytes!("../../../../assets/fonts/phira.ttf");
        let mask = text_mask("O", font, 64).unwrap();
        assert!(mask.pixels.iter().any(|&v| v));
        assert!(!mask.pixels[mask.height / 2 * mask.width + mask.width / 2]);
    }
}
