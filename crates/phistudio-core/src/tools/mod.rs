//! Selection tools retain raw RPE extensions and prepare one reversible transaction.
pub(crate) mod selection;
pub use selection::Selection;
mod transaction;
pub use transaction::delete;
use transaction::{plan, replacement};
mod clipboard;
pub use clipboard::ChartClipboard;
mod transform;
pub(crate) use transform::transform_bounds;
pub use transform::{
    Mirror, Transform, relocate, remove_duplicates, repeat, reversed_easing, transform,
};
mod controls;
pub use controls::{AxisKey, BatchChange, apply_batch};
mod batch;
pub use batch::{ValueField, ValueMode, batch_values};
mod events;
pub use events::{
    connect_events, create_event, join_events, subdivide_events, synchronize_xy, update_event,
    update_event_auto,
};
mod audio_notes;
mod generate;
use crate::{
    Beat, ChartDocument, ChartError, Editor, EventId, EventType, LineEvent, Note, NoteId, NoteKind,
};
pub use audio_notes::{
    AudioCollision, AudioGeneratedNote, AudioMarker, AudioNoteOptions, AudioNotePreview,
    AudioNoteSpec, AudioNoteStats, AudioPosition, AudioSide, insert_audio_notes,
    preview_audio_notes,
};
pub(crate) use generate::generated_event_edit;
pub use generate::{NotePattern, Pattern, Random, create_note, generate_motion, generate_notes};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_OBJECTS: usize = 20_000;
fn invalid(message: &str) -> ChartError {
    ChartError::Invalid(message.into())
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Object {
    line: usize,
    event: Option<(usize, EventType)>,
    value: Value,
}
#[derive(Clone, Copy)]
struct Timing {
    start: Beat,
    end: Beat,
    sustained: bool,
}
impl Timing {
    fn extent_end(self) -> Beat {
        if self.sustained { self.end } else { self.start }
    }
}

impl Object {
    fn timing(&self) -> Result<Timing, ChartError> {
        if let Some((_, kind)) = self.event {
            let event = LineEvent::read(kind, &self.value)?;
            Ok(Timing {
                start: event.start_time,
                end: event.end_time,
                sustained: true,
            })
        } else {
            let note = Note::deserialize(&self.value)?;
            Ok(Timing {
                start: note.start_time,
                end: note.end_time,
                sustained: note.kind == NoteKind::Hold,
            })
        }
    }

    fn shift(&mut self, delta: Beat) -> Result<(), ChartError> {
        let old = self.timing()?;
        self.set_times(
            old,
            old.start.checked_add(delta)?,
            old.end.checked_add(delta)?,
        )
    }

    fn set_times(&mut self, old: Timing, start: Beat, end: Beat) -> Result<(), ChartError> {
        if start < Beat::ZERO {
            return Err(invalid(
                "The operation would move an object before beat zero",
            ));
        }
        if old.start != start {
            self.value["startTime"] = serde_json::to_value(start)?;
        }
        if old.end != end {
            self.value["endTime"] = serde_json::to_value(end)?;
        }
        Ok(())
    }
}
fn objects(doc: &ChartDocument, selection: &Selection) -> Result<Vec<Object>, ChartError> {
    let selection = selection.checked(doc)?;
    let mut items = Vec::with_capacity(selection.len());
    for id in selection.notes {
        items.push(Object {
            line: id.line,
            event: None,
            value: doc.as_json()["judgeLineList"][id.line]["notes"][id.index].clone(),
        });
    }
    for id in selection.events {
        items.push(Object {
            line: id.line,
            event: Some((id.layer, id.kind)),
            value: doc.event_values(id.line, id.layer, id.kind)?[id.index].clone(),
        });
    }
    Ok(items)
}
// Decode once per row. The source index breaks ties across simultaneous objects.
fn chronological(items: &[Object], events: bool) -> Result<Vec<(Beat, usize)>, ChartError> {
    let mut order = items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.event.is_some() == events)
        .map(|(i, item)| Ok((item.timing()?.start, i)))
        .collect::<Result<Vec<_>, ChartError>>()?;
    order.sort_unstable();
    Ok(order)
}

fn bounds(items: &[Object]) -> Result<(Beat, Beat), ChartError> {
    let mut first = None;
    let mut last = Beat::ZERO;
    for item in items {
        let timing = item.timing()?;
        let start = timing.start;
        first = Some(first.map_or(start, |b: Beat| b.min(start)));
        last = last.max(timing.extent_end());
    }
    Ok((
        first.ok_or_else(|| invalid("Select notes or events first"))?,
        last,
    ))
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Track {
    Notes(usize),
    Events(usize, usize, EventType),
}
impl Track {
    fn path(self) -> Vec<crate::array_edit::Segment> {
        use crate::array_edit::Segment::*;
        match self {
            Self::Notes(line) => vec![Field("judgeLineList"), Index(line), Field("notes")],
            Self::Events(line, layer, kind) => kind.path(line, layer),
        }
    }
}
struct TrackEdit {
    remove: Vec<usize>,
    add: Vec<Value>,
}
pub struct ToolEdit {
    preserve_ids: bool,
    label: &'static str,
    tracks: BTreeMap<Track, TrackEdit>,
}
#[derive(Debug)]
pub(crate) struct ToolDelta {
    pub(crate) preserve_ids: bool,
    pub(crate) arrays: Vec<crate::array_edit::ArrayBatch>,
    counts: Vec<(usize, Option<Value>, Value)>,
}

#[path = "../clone_events.rs"]
mod clone_operation;
pub(crate) use clone_operation::java_easing;
pub use clone_operation::{CloneSpec, ValueProfile, clone_events};
