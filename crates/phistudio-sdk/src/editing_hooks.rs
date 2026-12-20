//! Native editing interception and coalesced editor notifications.
use crate::DocumentVersion;
use serde::{Deserialize, Serialize};

pub const BEFORE_NOTE_PLACE: &str = "host.note.before_place";
pub const BEFORE_NOTE_MOVE: &str = "host.note.before_move";
pub const BEFORE_DELETE: &str = "host.before_delete";
pub const BEFORE_SAVE: &str = "host.before_save";
pub const ON_SELECTION_CHANGED: &str = "host.selection.changed";
pub const ON_PREVIEW_FRAME: &str = "host.preview.frame";
pub const ON_EDITOR_OPEN: &str = "host.editor.open";
pub const ON_UI_CREATED: &str = "host.ui.created";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteIntercept {
    pub version: DocumentVersion,
    pub line: usize,
    pub index: Option<usize>,
    /// RPE code, 1 tap, 2 hold, 3 flick, 4 drag.
    pub kind: u8,
    pub start: [i32; 3],
    pub end: [i32; 3],
    pub x: f64,
}

impl NoteIntercept {
    pub fn validate_replacement(&self, original: &Self) -> Result<(), String> {
        if self.version != original.version
            || self.line != original.line
            || self.index != original.index
            || self.kind != original.kind
        {
            return Err("A note hook cannot replace the target or kind".into());
        }
        let valid = |[_, n, d]: [i32; 3]| d > 0 && n >= 0 && n < d;
        let [a, b, c] = self.start;
        let [d, e, f] = self.end;
        if !valid(self.start)
            || !valid(self.end)
            || a > d
            || (a == d && i64::from(b) * i64::from(f) > i64::from(e) * i64::from(c))
            || (self.kind != 2 && self.start != self.end)
            || !self.x.is_finite()
            || self.x.abs() > 1_000_000.
        {
            return Err("Invalid replacement note timing or X".into());
        }
        Ok(())
    }
}

/// A group drag changes relative timing and horizontal position as a unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShiftIntercept {
    pub version: DocumentVersion,
    pub selection: crate::EditorSelectionCounts,
    pub beats: [i32; 3],
    pub x: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum NoteProposal {
    Single(NoteIntercept),
    Shift(ShiftIntercept),
}
impl NoteProposal {
    pub fn validate_replacement(&self, original: &Self) -> Result<(), String> {
        match (self, original) {
            (Self::Single(new), Self::Single(old)) => new.validate_replacement(old),
            (Self::Shift(new), Self::Shift(old))
                if new.version == old.version
                    && new.selection == old.selection
                    && new.x.is_finite()
                    && new.x.abs() <= 1_000_000.
                    && new.beats[1] >= 0
                    && new.beats[1] < new.beats[2] =>
            {
                Ok(())
            }
            _ => Err("Invalid group drag replacement".into()),
        }
    }
}
