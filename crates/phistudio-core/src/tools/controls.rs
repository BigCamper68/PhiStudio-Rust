//! Drag previews and commits share the same transformation of the original row.
use super::*;
use std::collections::BTreeMap;

pub type AxisKey = (usize, usize, EventType);

#[derive(Clone, Debug)]
pub enum BatchChange {
    Move {
        lines: isize,
        beats: Beat,
    },
    Resize {
        start: bool,
        delta: Beat,
        tick: Beat,
    },
    Values {
        factor: f64,
        axes: BTreeMap<AxisKey, f64>,
    },
}

impl BatchChange {
    pub fn preview(&self, key: AxisKey, event: &mut LineEvent) -> Result<(), ChartError> {
        match self {
            Self::Move { beats, .. } => {
                event.start_time = event.start_time.checked_add(*beats)?;
                event.end_time = event.end_time.checked_add(*beats)?;
            }
            Self::Resize { start, delta, tick } => {
                if *tick <= Beat::ZERO {
                    return Err(invalid("Invalid grid interval"));
                }
                let duration = event.end_time.checked_sub(event.start_time)?;
                if duration <= Beat::ZERO || event.start_time < Beat::ZERO {
                    return Err(invalid("Invalid event interval"));
                }
                let minimum = duration.min(*tick);
                if *start {
                    event.start_time = event
                        .start_time
                        .checked_add(*delta)?
                        .clamp(Beat::ZERO, event.end_time.checked_sub(minimum)?);
                } else {
                    event.end_time = event
                        .end_time
                        .checked_add(*delta)?
                        .max(event.start_time.checked_add(minimum)?);
                }
            }
            Self::Values { factor, axes } => {
                if *factor == 1. {
                    return Ok(());
                }
                let pivot = axes.get(&key).copied().unwrap_or_default();
                let before = [event.start, event.end];
                let after = before.map(|v| pivot + (v - pivot) * factor);
                if !after.iter().all(|v| v.is_finite()) {
                    return Err(invalid("Invalid event scale"));
                }
                if let Some(binding) = &event.custom_easing {
                    event.custom_easing = Some(Box::new(binding.rebase(before, after)?));
                }
                [event.start, event.end] = after;
            }
        }
        Ok(())
    }
}

pub fn apply_batch(
    doc: &ChartDocument,
    selection: &Selection,
    change: &BatchChange,
) -> Result<ToolEdit, ChartError> {
    let mut items = objects(doc, selection)?;
    for item in &mut items {
        if let Some((layer, kind)) = item.event {
            let mut event = LineEvent::read(kind, &item.value)?;
            change.preview((item.line, layer, kind), &mut event)?;
            item.value = event.merge(kind, Some(&item.value))?;
        } else if let BatchChange::Move { beats, .. } = change {
            item.shift(*beats)?;
        }
        if let BatchChange::Move { lines, .. } = change {
            item.line = item
                .line
                .checked_add_signed(*lines)
                .filter(|i| *i < doc.line_count())
                .ok_or_else(|| invalid("Line outside chart"))?;
        }
    }
    replacement(doc, selection, items, "Transform selection")
}
