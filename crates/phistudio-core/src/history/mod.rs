pub mod collaboration;
mod delta;
mod execute;
pub(crate) mod identity;
mod navigation;
pub use navigation::TrackChange;
mod personal;
use crate::{
    BpmChange, ChartDocument, ChartError, EditTarget, EventId, EventType, LineEvent,
    LineProperties, Note,
};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct NoteId {
    pub line: usize,
    pub index: usize,
}

#[derive(Clone, Debug)]
pub enum Command {
    EditNoise(crate::noise_fields::Action),
    EditShader {
        baseline: Value,
        action: crate::shaders::ShaderAction,
    },
    DeleteShaderSource {
        path: String,
        baseline: Value,
    },
    SetShaderSource {
        path: String,
        source: String,
    },
    EraseStoryboard(Vec<(usize, crate::StoryKind, usize)>),
    EditMetadata(crate::ChartMetadata),
    EditStoryboard {
        line: usize,
        kind: crate::StoryKind,
        index: Option<usize>,
        event: Option<crate::StoryEvent>,
    },
    SetNoteHitsound {
        ids: Vec<NoteId>,
        reference: Option<String>,
    },
    SetNoteVolume {
        id: NoteId,
        gain: Option<crate::NoteSoundGain>,
    },
    EditSpeedCurve(crate::speed_curve::SpeedCurveEdit),
    SetControlCurve {
        line: usize,
        kind: crate::ControlKind,
        points: Option<Vec<crate::ControlPoint>>,
    },
    EditGroups(crate::GroupAction),
    /// Clipboard/tool insertion retains every unknown field of the source.
    InsertNote {
        line: usize,
        value: Value,
    },
    InsertEvent {
        line: usize,
        layer: usize,
        kind: EventType,
        value: Value,
    },
    AddNote {
        line: usize,
        note: Note,
    },
    UpdateNote {
        id: NoteId,
        note: Note,
    },
    DeleteNote(NoteId),
    AddLine {
        name: String,
    },
    AddLines {
        count: usize,
    },
    DuplicateLine(usize),
    MoveLine {
        from: usize,
        to: usize,
    },
    RenameLine {
        line: usize,
        name: String,
    },
    RenameChart(String),
    AddEvent {
        line: usize,
        layer: usize,
        kind: EventType,
        event: LineEvent,
    },
    UpdateEvent {
        id: EventId,
        event: LineEvent,
    },
    DeleteEvent(EventId),
    AddBpm(BpmChange),
    UpdateBpm {
        index: usize,
        change: BpmChange,
    },
    DeleteBpm(usize),
    EditLine {
        index: usize,
        properties: LineProperties,
    },
    DeleteLine(usize),
}

#[derive(Debug)]
enum NotesShape {
    Missing,
    Null,
    Array,
}

#[derive(Debug)]
enum Delta {
    Join(crate::patch::PatchDelta),
    Patch(crate::patch::PatchDelta),
    Noise(crate::noise_fields::Delta),
    Lines(crate::line_management::LineDelta),
    LineField {
        line: usize,
        key: &'static str,
        before: Option<Value>,
        after: Option<Value>,
    },
    Shader(crate::shaders::ShaderDelta),
    Advanced(crate::advanced::AdvancedDelta),
    Extras(crate::note_extras::ExtraDelta),
    SpeedCurve(crate::speed_curve::SpeedCurveDelta),
    Groups(crate::groups::GroupDelta),
    Group(Vec<Delta>),
    Tools(crate::tools::ToolDelta),
    Authoring(crate::authoring::AuthoringDelta),
    Note {
        id: NoteId,
        before: Option<Value>,
        after: Option<Value>,
        notes_shape: NotesShape,
        count_before: Option<Value>,
        count_after: Value,
    },
    Line {
        index: usize,
        value: Value,
    },
    LineName {
        index: usize,
        before: Option<Value>,
        after: Value,
    },
    Title {
        before: Option<Value>,
        after: Value,
    },
}

#[derive(Debug)]
struct Entry {
    id: u64,
    remote: Vec<std::sync::Arc<personal::Remote>>,
    keys: Vec<identity::KeyChange>,
    parked: Option<bool>,
    forwarded: Option<Box<personal::Remote>>,
    delta: Delta,
    label: std::borrow::Cow<'static, str>,
    before: u64,
    after: u64,
}

/// The history position captured alongside an immutable document for a file worker.
#[derive(Debug)]
pub struct SavePoint {
    editor: std::sync::Arc<()>,
    state: u64,
}

/// History stores changed notes and fields for each action.
/// Saved-state identity survives undo, redo and branching correctly.
#[derive(Debug)]
pub struct Editor {
    identity: std::sync::Arc<()>,
    document: std::sync::Arc<ChartDocument>,
    keys: identity::Keys,
    history: Vec<Entry>,
    room: std::sync::Weak<()>,
    read_only: bool,
    floor: usize,
    history_conflict: bool,
    cursor: usize,
    state: u64,
    saved_state: u64,
    next_state: u64,
    revision: u64,
    last_record_revision: u64,
    last_step: Option<(u64, usize, bool)>,
}

impl Editor {
    /// A recovered snapshot has no undo history, but still needs an explicit save.
    pub fn recovered(document: ChartDocument) -> Self {
        let mut editor = Self::new(document);
        editor.state = 1;
        editor.next_state = 2;
        editor
    }

    pub fn new(document: ChartDocument) -> Self {
        Self {
            keys: identity::Keys::new(document.as_json()),
            document: document.into(),
            identity: Default::default(),
            history: Vec::new(),
            room: Default::default(),
            read_only: false,
            floor: 0,
            history_conflict: false,
            cursor: 0,
            state: 0,
            saved_state: 0,
            next_state: 1,
            revision: 0,
            last_record_revision: 0,
            last_step: None,
        }
    }
    pub fn document(&self) -> &ChartDocument {
        &self.document
    }
    /// Share a revision with a file worker without duplicating its JSON tree
    /// on the UI thread. A concurrent edit detaches before mutating it.
    pub fn document_snapshot(&self) -> std::sync::Arc<ChartDocument> {
        self.document.clone()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn is_dirty(&self) -> bool {
        self.state != self.saved_state
    }
    pub fn mark_saved(&mut self) {
        self.saved_state = self.state;
    }

    pub fn save_point(&self) -> SavePoint {
        SavePoint {
            editor: self.identity.clone(),
            state: self.state,
        }
    }

    /// A successful write moves the saved position even if Undo, Redo or a
    /// new edit moved the cursor during I/O. Ignore a replaced document.
    pub fn mark_saved_at(&mut self, point: SavePoint) -> bool {
        if !std::sync::Arc::ptr_eq(&self.identity, &point.editor) {
            return false;
        }
        self.saved_state = point.state;
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.read_only() && self.action_index(false).is_some()
    }
    pub fn can_redo(&self) -> bool {
        !self.read_only()
            && self.action_index(true).is_some_and(|i| {
                !(self.room.strong_count() > 0 && matches!(self.history[i].delta, Delta::Join(_)))
            })
    }
    pub fn current_state_id(&self) -> u64 {
        self.state
    }
    fn action_index(&self, redo: bool) -> Option<usize> {
        if redo {
            (self.cursor..self.history.len()).find(|&i| self.history[i].parked != Some(false))
        } else {
            (self.history_floor()..self.cursor)
                .rev()
                .find(|&i| self.history[i].parked != Some(true))
        }
    }
    pub fn action_id(&self, redo: bool) -> Option<u64> {
        self.action_index(redo).map(|i| self.history[i].id)
    }
    pub fn history_waiting(&self, row: usize) -> bool {
        self.history
            .get(self.history_floor().saturating_add(row))
            .is_some_and(|entry| entry.parked.is_some())
    }
    pub fn history_rows(&self) -> Vec<(&str, bool)> {
        self.history
            .iter()
            .enumerate()
            .skip(self.history_floor())
            .map(|(i, e)| (e.label.as_ref(), i < self.cursor))
            .collect()
    }
    pub fn history_cursor(&self) -> usize {
        self.cursor - self.history_floor()
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.can_undo().then(|| {
            self.history[self.action_index(false).unwrap()]
                .label
                .as_ref()
        })
    }
    pub fn last_target(&self) -> Option<EditTarget> {
        self.cursor
            .checked_sub(1)
            .and_then(|i| match &self.history[i].delta {
                Delta::Authoring(d) => d.target(),
                _ => None,
            })
    }
}
