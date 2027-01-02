mod clipboard;
mod edit;
mod generators;
mod mirror;
mod section;
mod selection;
mod shortcuts;
mod transactions;
use crate::{
    theme::*,
    workbench::{Tool, Workbench},
};
use egui::{self, RichText};
use phistudio_core::{
    Beat, ChartError, EventId, EventType, LineEvent, NoteId, NoteKind,
    tools::{self, ChartClipboard, Selection, ToolEdit, Transform, ValueField, ValueMode},
};
use std::sync::Arc;

mod ui;
pub(crate) use section::primary;
pub(crate) use ui::choice;

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub(crate) enum Page {
    #[default]
    Selection,
    Transform,
    Values,
    Notes,
    Events,
    Motion,
    Text,
    Configurations,
    Clipboard,
    Story,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub(crate) enum Scope {
    #[default]
    Notes,
    Events,
    Both,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Default)]
enum Profile {
    #[default]
    Ramp,
    Constant,
    Sequence,
    Sine,
    Random,
}

struct NotePreview {
    defaults: phistudio_core::NoteCreationDefaults,
    pattern: tools::NotePattern,
    easing: i32,
    result: Result<Arc<Vec<phistudio_core::Note>>, String>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct ToolsState {
    #[serde(skip)]
    pub selection: Selection,
    #[serde(skip)]
    pub clipboard: Option<Arc<phistudio_core::objects::ObjectClipboard>>,
    #[serde(skip)]
    pub show: bool,
    #[serde(skip)]
    pub additive: bool,
    #[serde(skip)]
    pub(crate) scroll_to_repeat: bool,
    pub note_selection_step: usize,
    pub event_selection_step: usize,
    pub scope: Scope,
    #[serde(skip)]
    pub axes: crate::selection_controls::Axes,
    pub(crate) page: Page,
    pub(crate) last_page: Page,
    #[serde(skip)]
    pub(crate) nav_context: Option<bool>,
    selection_range: [String; 2],
    arrange_x: [f64; 2],
    convert_kind: NoteKind,
    convert_length: String,
    event_easing: i32,
    generator_easing: i32,
    generator_cycles: f64,
    generator_seed: u64,
    start: String,
    end: String,
    filter_kind: Option<NoteKind>,
    filter_side: Option<u8>,
    filter_fake: Option<bool>,
    filter_track: Option<EventType>,
    x_range: [f64; 2],
    shift: String,
    shift_x: f64,
    factor: String,
    mirror: f64,
    mirror_y: f64,
    mirror_mode: mirror::Mode,
    mirror_custom: mirror::Channels,
    target_line: usize,
    target_layer: usize,
    repeat_count: usize,
    repeat_spacing: String,
    note_kind: NoteKind,
    hold_length: String,
    field: ValueField,
    mode: ValueMode,
    profile: Profile,
    values: [f64; 2],
    sequence: String,
    cycles: f64,
    seed: u64,
    disturbance: f64,
    easing: i32,
    parts: usize,
    curve_window: [f64; 2],
    curve_points: [f64; 4],
    curve_bezier: bool,
    pattern: tools::Pattern,
    step: String,
    pattern_x: [f64; 2],
    controls: [f64; 2],
    include_ends: bool,
    #[serde(skip)]
    note_preview: Option<NotePreview>,
    multiply_sequence: bool,
    chain_multiply_sequence: bool,
}
impl Default for ToolsState {
    fn default() -> Self {
        Self {
            selection: Selection::default(),
            clipboard: None,
            show: false,
            additive: false,
            scroll_to_repeat: false,
            note_selection_step: 1,
            event_selection_step: 1,
            scope: Scope::Notes,
            axes: Default::default(),
            page: Page::Selection,
            last_page: Page::Selection,
            nav_context: None,
            selection_range: ["0".into(), "4".into()],
            arrange_x: [-450., 450.],
            convert_kind: NoteKind::Drag,
            convert_length: "1".into(),
            event_easing: 1,
            generator_easing: 1,
            generator_cycles: 1.,
            generator_seed: 1,
            start: "0".into(),
            end: "4".into(),
            filter_kind: None,
            filter_side: None,
            filter_fake: None,
            filter_track: None,
            x_range: [-675., 675.],
            shift: "0".into(),
            shift_x: 0.,
            factor: "2".into(),
            mirror: 0.,
            mirror_y: 0.,
            mirror_mode: Default::default(),
            mirror_custom: Default::default(),
            target_line: 0,
            target_layer: 0,
            repeat_count: 1,
            repeat_spacing: "4".into(),
            note_kind: NoteKind::Drag,
            hold_length: "1".into(),
            field: ValueField::X,
            mode: ValueMode::Set,
            profile: Profile::Ramp,
            values: [-450., 450.],
            sequence: "1, -1".into(),
            cycles: 1.,
            seed: 1,
            disturbance: 0.,
            easing: 1,
            parts: 2,
            curve_window: [0., 1.],
            curve_points: [0.25, 0.25, 0.75, 0.75],
            curve_bezier: false,
            pattern: tools::Pattern::Line,
            step: "0:1/4".into(),
            pattern_x: [-450., 450.],
            controls: [-200., 200.],
            include_ends: true,
            note_preview: None,
            multiply_sequence: false,
            chain_multiply_sequence: true,
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pair_tests;

impl ToolsState {
    fn uses_multipliers(&self) -> bool {
        self.profile == Profile::Ramp
            && if self.field == ValueField::ChainEventValues {
                self.chain_multiply_sequence
            } else {
                self.multiply_sequence
            }
    }

    fn uses_sequence(&self) -> bool {
        self.profile == Profile::Sequence || self.uses_multipliers()
    }

    fn hold_duration(kind: NoteKind, text: &str) -> Result<Beat, ChartError> {
        if kind != NoteKind::Hold {
            return Ok(Beat::ZERO);
        }
        let length = text.parse::<Beat>()?;
        if length <= Beat::ZERO {
            return Err(ChartError::Invalid("Hold length must be positive".into()));
        }
        Ok(length)
    }

    pub(crate) fn legacy_batch_curve(&self) -> Option<LineEvent> {
        // Tool configurations from earlier versions can seed the graph once.
        self.curve_bezier.then_some(LineEvent {
            bezier: 1,
            bezier_points: self.curve_points,
            ..Default::default()
        })
    }

    pub(crate) fn finish_legacy_batch_curve(&mut self) {
        self.curve_bezier = false;
    }

    pub(crate) fn migrate_shared_fields(&mut self) {
        self.selection_range = [self.start.clone(), self.end.clone()];
        self.convert_kind = self.note_kind;
        self.convert_length = self.hold_length.clone();
        self.arrange_x = self.pattern_x;
        self.event_easing = self.easing;
        self.generator_easing = self.easing;
        self.generator_cycles = self.cycles;
        self.generator_seed = self.seed;
        // The old multiplier option overrode the selected profile.
        if self.multiply_sequence && self.field != ValueField::ChainEventValues {
            self.profile = Profile::Ramp;
        }
    }

    pub(crate) fn sanitize(&mut self) {
        self.easing = self.easing.clamp(1, 29);
        self.event_easing = self.event_easing.clamp(1, 29);
        self.generator_easing = self.generator_easing.clamp(1, 29);
        self.parts = self.parts.clamp(1, 20000);
        self.target_layer = self.target_layer.min(3);
    }
}

impl ToolsState {
    pub(crate) fn restore_context(&mut self, story: bool) {
        self.nav_context = Some(story);
    }
    pub(crate) fn page(&self) -> Page {
        self.page
    }
}
