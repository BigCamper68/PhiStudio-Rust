//! Keep untouched note fields and exact Beat fractions across single-property edits.
use super::{check_x, snapped};
use anyhow::{Context, Result, ensure};
use phistudio_core::{Beat, Command, Editor, Note, NoteId, NoteKind};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct Change {
    line: usize,
    index: usize,
    grid: Option<i32>,
    beat: Option<f64>,
    length: Option<f64>,
    begin: Option<String>,
    finish: Option<String>,
    anchor_end: Option<bool>,
    kind: Option<NoteKind>,
    x: Option<f64>,
    above: Option<u8>,
    fake: Option<bool>,
    alpha: Option<u16>,
    size: Option<f64>,
    speed: Option<f64>,
    visible: Option<f64>,
    offset: Option<f64>,
    area: Option<f64>,
    tint: Option<[u8; 3]>,
    reset_tint: Option<bool>,
    reset_area: Option<bool>,
}

pub(super) fn exact(raw: &str) -> Result<Beat> {
    let value: Beat = raw.parse()?;
    ensure!((0. ..=1_000_000.).contains(&value.as_f64()), "Invalid beat");
    Ok(value)
}

impl Change {
    pub fn apply(self, editor: &mut Editor) -> Result<usize> {
        let id = NoteId {
            line: self.line,
            index: self.index,
        };
        let mut note = editor.document().note(id.line, id.index)?;
        if let Some(x) = self.x {
            note.x = check_x(x)?
        }
        if let Some(side) = self.above {
            ensure!(side <= 1, "Invalid side");
            note.above = side;
        }
        if let Some(fake) = self.fake {
            note.is_fake = u8::from(fake);
        }
        if let Some(alpha) = self.alpha {
            note.alpha = alpha
        }
        if let Some(size) = self.size {
            note.size = size
        }
        if let Some(speed) = self.speed {
            note.speed = speed
        }
        if let Some(visible) = self.visible {
            note.visible_time = visible
        }
        if let Some(offset) = self.offset {
            note.y_offset = offset
        }
        if let Some(area) = self.area {
            note.judge_area = Some(area)
        }
        if self.reset_area == Some(true) {
            note.judge_area = None
        }
        if let Some(rgb) = self.tint {
            note.tint_hit_effects = Some(rgb)
        }
        if self.reset_tint == Some(true) {
            note.tint_hit_effects = None
        }
        let grid = self.grid.unwrap_or(192);
        if self.anchor_end == Some(true) {
            ensure!(
                note.kind == NoteKind::Hold && self.length.is_none() && self.kind.is_none(),
                "Expected a hold"
            );
            note.start_time = snapped(self.beat.context("Missing start beat")?, grid)?;
        } else if self.beat.is_some()
            || self.kind.is_some()
            || self.length.is_some()
            || self.begin.is_some()
        {
            let duration = if let Some(len) = self.length {
                snapped(len, grid)?
            } else if note.kind == NoteKind::Hold {
                note.end_time.checked_sub(note.start_time)?
            } else {
                Beat::ONE
            };
            if let Some(beat) = self.beat {
                note.start_time = snapped(beat, grid)?
            }
            if let Some(raw) = self.begin {
                note.start_time = exact(&raw)?
            }
            if let Some(kind) = self.kind {
                note.kind = kind
            }
            note.end_time = if note.kind == NoteKind::Hold {
                note.start_time.checked_add(duration)?
            } else {
                note.start_time
            };
        }
        if let Some(raw) = self.finish {
            ensure!(note.kind == NoteKind::Hold, "End time requires a hold");
            note.end_time = exact(&raw)?;
        }
        ensure!(
            note.kind != NoteKind::Hold || note.end_time > note.start_time,
            "Hold must have a positive length"
        );
        editor.execute(Command::UpdateNote { id, note })?;
        Ok(id.index)
    }
}

pub(super) fn project(index: usize, n: &Note) -> Value {
    json!({
        "id":index,"kind":n.kind,"x":n.x,"above":n.above,
        "beat":n.start_time.as_f64(),"end":n.end_time.as_f64(),
        "begin":n.start_time.to_string(),"finish":n.end_time.to_string(),
        "fake":n.is_fake!=0,"alpha":n.alpha,"size":n.size,"speed":n.speed,
        "visible":n.visible_time,"offset":n.y_offset,"area":n.judge_area,"tint":n.tint_hit_effects
    })
}
