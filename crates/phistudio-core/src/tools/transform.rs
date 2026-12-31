use super::*;

#[derive(Clone, Debug)]
pub enum Transform {
    Shift {
        beats: Beat,
        x: f64,
    },
    MirrorX(f64),
    Mirror(Mirror),
    ScaleX {
        anchor: f64,
        factor: f64,
    },
    ReverseTime,
    ScaleTime(Beat),
    Quantize(i32),
    FlipSide,
    AlignTime,
    ArrangeX {
        from: f64,
        to: f64,
    },
    NoteType {
        kind: NoteKind,
        hold_length: Beat,
    },
    Side(u8),
    Fake(bool),
    Easing(i32),
    Curve {
        easing: i32,
        window: [f64; 2],
        bezier: Option<[f64; 4]>,
    },
    ReverseValues,
}

/// Enabled axes carry their reflection centers. Rotation is independent so
/// authors can mirror individual tracks or combine them in a single edit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mirror {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub rotation: bool,
    pub flip_side: bool,
}

impl Mirror {
    pub fn x(center: f64) -> Self {
        Self {
            x: Some(center),
            ..Self::default()
        }
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    pub(super) fn apply(self, item: &mut Object) -> Result<(), ChartError> {
        if self.x.into_iter().chain(self.y).any(|c| !c.is_finite()) {
            return Err(invalid("Mirror center must be finite"));
        }
        if let Some((_, kind)) = item.event {
            let center = match kind {
                EventType::MoveX => self.x,
                EventType::MoveY => self.y,
                EventType::Rotate if self.rotation => Some(0.),
                _ => None,
            };
            let Some(center) = center else { return Ok(()) };
            let reflect = |value: f64| center + (center - value);
            let mut event = LineEvent::read(kind, &item.value)?;
            // A cropped curve can return to its starting value. Reflect its
            // source directly so equal endpoints retain the mirrored excursion.
            if let Some(binding) = &mut event.custom_easing
                && binding.source.is_some()
            {
                let source = binding.scalar_source([event.start, event.end])?;
                binding.source = Some(source.map(|v| serde_json::json!(reflect(v))));
            }
            event.start = reflect(event.start);
            event.end = reflect(event.end);
            item.value = event.merge(kind, Some(&item.value))?;
        } else if self.x.is_some() || self.flip_side {
            let mut note = Note::deserialize(&item.value)?;
            if let Some(center) = self.x {
                let x = center + (center - note.x);
                if note.x != x {
                    note.x = x;
                    note.validate()?;
                    item.value["positionX"] = serde_json::to_value(x)?;
                }
            }
            if self.flip_side {
                item.value["above"] = serde_json::json!(if note.above == 1 { 2 } else { 1 });
            }
        }
        Ok(())
    }
}

// Existing clipboard callers use a boolean for the original X-only mirror.
impl From<bool> for Mirror {
    fn from(mirrored: bool) -> Self {
        Self {
            x: mirrored.then_some(0.),
            ..Self::default()
        }
    }
}

pub fn reversed_easing(event: &mut LineEvent) {
    if let Some(binding) = &mut event.custom_easing {
        binding.reverse([event.start, event.end]);
        if let (Ok(start), Ok(end)) = (
            binding.scalar_value([event.start, event.end], 0.),
            binding.scalar_value([event.start, event.end], 1.),
        ) {
            event.start = start;
            event.end = end;
            binding.canonicalize_scalar([start, end]);
        }
        return;
    }
    event.easing_type = match event.easing_type {
        2 => 3,
        3 => 2,
        4 => 5,
        5 => 4,
        8 => 9,
        9 => 8,
        10 => 11,
        11 => 10,
        14 => 15,
        15 => 14,
        16 => 17,
        17 => 16,
        18 => 19,
        19 => 18,
        20 => 21,
        21 => 20,
        24 => 25,
        25 => 24,
        26 => 27,
        27 => 26,
        other => other,
    };
    let left = event.easing_left;
    event.easing_left = 1. - event.easing_right;
    event.easing_right = 1. - left;
    let [x1, y1, x2, y2] = event.bezier_points;
    event.bezier_points = [1. - x2, 1. - y2, 1. - x1, 1. - y1];
}

pub fn transform(
    doc: &ChartDocument,
    selection: &Selection,
    operation: Transform,
) -> Result<ToolEdit, ChartError> {
    transform_bounds(doc, selection, operation, None)
}

pub(crate) fn transform_bounds(
    doc: &ChartDocument,
    selection: &Selection,
    operation: Transform,
    range: Option<(Beat, Beat)>,
) -> Result<ToolEdit, ChartError> {
    let mut items = objects(doc, selection)?;
    let (first, last) = match operation {
        Transform::ReverseTime | Transform::ScaleTime(_) | Transform::AlignTime => {
            range.map_or_else(|| bounds(&items), Ok)?
        }
        _ if items.is_empty() => return Err(invalid("Select notes or events first")),
        _ => (Beat::ZERO, Beat::ZERO),
    };
    let mut positions = Vec::new();
    if matches!(operation, Transform::ArrangeX { .. }) {
        let order = chronological(&items, false)?;
        let steps = order.len().saturating_sub(1).max(1) as f64;
        positions.resize(items.len(), 0.);
        for (rank, (_, index)) in order.into_iter().enumerate() {
            positions[index] = rank as f64 / steps;
        }
    }
    for (i, item) in items.iter_mut().enumerate() {
        let timing = item.timing()?;
        let (start, end) = (timing.start, timing.end);
        match operation {
            Transform::Shift { beats, x } => {
                if !x.is_finite() {
                    return Err(invalid("Horizontal shift must be finite"));
                }
                item.set_times(timing, start.checked_add(beats)?, end.checked_add(beats)?)?;
                if item.event.is_none() && x != 0. {
                    let position = Note::deserialize(&item.value)?.x + x;
                    if !position.is_finite() {
                        return Err(invalid("Note values must be finite"));
                    }
                    item.value["positionX"] = serde_json::to_value(position)?;
                }
            }
            Transform::MirrorX(center) => Mirror::x(center).apply(item)?,
            Transform::Mirror(options) => options.apply(item)?,
            Transform::ScaleX { anchor, factor } => {
                if !anchor.is_finite() || !factor.is_finite() {
                    return Err(invalid("Horizontal scale and anchor must be finite"));
                }
                if item.event.is_none() {
                    let mut note = Note::deserialize(&item.value)?;
                    let x = anchor + (note.x - anchor) * factor;
                    if x != note.x {
                        note.x = x;
                        note.validate()?;
                        item.value["positionX"] = serde_json::to_value(x)?;
                    }
                }
            }
            Transform::ReverseTime => {
                let end = timing.extent_end();
                item.set_times(
                    timing,
                    first.checked_add(last.checked_sub(end)?)?,
                    first.checked_add(last.checked_sub(start)?)?,
                )?;
                if let Some((_, kind)) = item.event {
                    let mut event = LineEvent::read(kind, &item.value)?;
                    if kind == EventType::Speed
                        && event.easing_type == 0
                        && event.custom_easing.is_none()
                    {
                        event.end = event.start;
                    } else {
                        std::mem::swap(&mut event.start, &mut event.end);
                        reversed_easing(&mut event);
                    }
                    item.value = event.merge(kind, Some(&item.value))?;
                }
            }
            Transform::ScaleTime(factor) => {
                if factor <= Beat::ZERO {
                    return Err(invalid("Time scale must be positive"));
                }
                item.set_times(
                    timing,
                    first.checked_add(start.checked_sub(first)?.checked_mul(factor)?)?,
                    first.checked_add(end.checked_sub(first)?.checked_mul(factor)?)?,
                )?;
            }
            Transform::Quantize(division) => {
                let start = Beat::from_grid(start.as_f64(), division)?;
                let mut end = Beat::from_grid(end.as_f64(), division)?;
                if timing.sustained && end <= start {
                    end = start.checked_add(Beat::new(0, 1, division)?)?;
                }
                item.set_times(timing, start, end)?;
            }
            Transform::AlignTime => {
                item.set_times(timing, first, first.checked_add(end.checked_sub(start)?)?)?
            }
            Transform::ArrangeX { from, to } if item.event.is_none() => {
                let t = positions[i];
                let mut note = Note::deserialize(&item.value)?;
                note.x = from + (to - from) * t;
                item.value = note.merge_into(Some(&item.value))?;
            }
            Transform::FlipSide
            | Transform::Side(_)
            | Transform::Fake(_)
            | Transform::NoteType { .. }
                if item.event.is_none() =>
            {
                let mut note = Note::deserialize(&item.value)?;
                match operation {
                    Transform::FlipSide => note.above = if note.above == 1 { 2 } else { 1 },
                    Transform::Side(side) => note.above = side,
                    Transform::Fake(fake) => note.is_fake = u8::from(fake),
                    Transform::NoteType { kind, hold_length } => {
                        if kind == NoteKind::Hold && hold_length <= Beat::ZERO {
                            return Err(invalid("Hold length must be positive"));
                        }
                        note.kind = kind;
                        note.end_time = if kind == NoteKind::Hold {
                            note.start_time.checked_add(hold_length)?
                        } else {
                            note.start_time
                        };
                    }
                    _ => unreachable!(),
                }
                item.value = note.merge_into(Some(&item.value))?;
            }
            Transform::Easing(easing) if item.event.is_some() => {
                let kind = item.event.unwrap().1;
                let mut event = LineEvent::read(kind, &item.value)?;
                event.easing_type = easing;
                event.custom_easing = None;
                event.bezier = 0;
                event.easing_left = 0.;
                event.easing_right = 1.;
                item.value = event.merge(kind, Some(&item.value))?;
            }
            Transform::Curve {
                easing,
                window,
                bezier,
            } if item.event.is_some() => {
                let kind = item.event.unwrap().1;
                let mut event = LineEvent::read(kind, &item.value)?;
                event.custom_easing = None;
                event.easing_type = easing;
                event.easing_left = window[0];
                event.easing_right = window[1];
                event.bezier = u8::from(bezier.is_some());
                if let Some(points) = bezier {
                    event.bezier_points = points;
                }
                item.value = event.merge(kind, Some(&item.value))?;
            }
            Transform::ReverseValues if item.event.is_some() => {
                let kind = item.event.unwrap().1;
                let mut event = LineEvent::read(kind, &item.value)?;
                std::mem::swap(&mut event.start, &mut event.end);
                item.value = event.merge(kind, Some(&item.value))?;
            }
            _ => {}
        }
    }
    replacement(doc, selection, items, "Transform selection")
}

pub fn relocate(
    doc: &ChartDocument,
    selection: &Selection,
    line: usize,
    layer: usize,
    copy: bool,
) -> Result<ToolEdit, ChartError> {
    let mut items = objects(doc, selection)?;
    bounds(&items)?;
    for item in &mut items {
        item.line = line;
        if let Some((_, kind)) = item.event {
            item.event = Some((layer, kind));
        }
    }
    if copy {
        plan(doc, &Selection::default(), items, "Copy to line")
    } else {
        replacement(doc, selection, items, "Move to line")
    }
}

pub fn repeat(
    doc: &ChartDocument,
    selection: &Selection,
    count: usize,
    spacing: Beat,
) -> Result<ToolEdit, ChartError> {
    let source = objects(doc, selection)?;
    bounds(&source)?;
    if count == 0
        || spacing <= Beat::ZERO
        || source
            .len()
            .checked_mul(count)
            .is_none_or(|n| n > MAX_OBJECTS)
    {
        return Err(invalid(
            "Repeat requires positive spacing and at most 20,000 resulting objects",
        ));
    }
    let mut items = Vec::with_capacity(source.len() * count);
    for i in 1..=count {
        let delta = spacing.checked_mul(Beat::new(i as i32, 0, 1)?)?;
        for original in &source {
            let mut item = original.clone();
            item.shift(delta)?;
            items.push(item);
        }
    }
    plan(doc, &Selection::default(), items, "Repeat selection")
}

pub fn remove_duplicates(
    doc: &ChartDocument,
    selection: &Selection,
) -> Result<ToolEdit, ChartError> {
    let selection = selection.checked(doc)?;
    let mut seen = BTreeSet::new();
    let mut remove = Selection::default();
    for id in selection.notes {
        let value = &doc.as_json()["judgeLineList"][id.line]["notes"][id.index];
        let mut value = value.clone();
        canonical_order(&mut value);
        if !seen.insert((id.line, serde_json::to_string(&value)?)) {
            remove.notes.push(id);
        }
    }
    plan(doc, &remove, vec![], "Remove exact duplicates")
}

pub(super) fn canonical_order(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.sort_keys();
            for value in object.values_mut() {
                canonical_order(value);
            }
        }
        Value::Array(values) => {
            for value in values {
                canonical_order(value);
            }
        }
        _ => {}
    }
}
