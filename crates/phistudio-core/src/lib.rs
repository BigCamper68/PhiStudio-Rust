//! Editable chart data and commands, independent of graphics and mobile APIs.
mod advanced;
mod array_edit;
mod formula;
pub mod noise_fields;
pub mod shaders;
pub mod skins;
pub mod vcs;
pub use advanced::{ChartMetadata, StoryEvent, StoryKind};
pub use formula::Formula;
mod authoring;
mod beat;
mod conversion;
mod creation_defaults;
pub mod custom_easing;
pub use creation_defaults::{
    DefaultNoteSound, LineCreationDefaults, NoteCreationDefaults, NoteCreationPolicy,
    NoteCreationSounds,
};
mod document;
mod events;
mod export;
mod groups;
mod history;
pub use history::collaboration;
mod json_io;
mod library;
pub mod line_management;
mod line_properties;
mod note_extras;
pub mod note_tracing;
pub mod objects;
mod package;
mod patch;
pub mod patterns;
pub mod plugin_data;
mod preferences;
mod project_activity;
mod project_assets;
mod project_management;
mod project_options;
mod source_location;
pub use source_location::SourceLocation;
mod recovery;
pub mod resources;
pub mod room_assets;
mod storage;
pub mod storage_cleanup;
pub mod story_tools;
mod timing;
pub mod tools;
pub mod trajectories;
pub mod versions;
pub mod video;
mod xy;

pub use authoring::EditTarget;
pub use beat::Beat;
pub use conversion::{ChartFormat, DecodedChart, decode_chart, pec_height_signature};
pub use document::{ChartDocument, ChartError, LineSummary, Note, NoteKind, normalize_rpe_fields};
pub use events::{EventId, EventType, LineEvent};
pub use export::{
    ProjectExport, prepare_project_export, prepare_project_export_checked,
    prepare_project_export_with_plugin_data, prepare_project_export_with_plugin_data_checked,
};
pub use groups::GroupAction;
pub use history::{Command, Editor, NoteId, SavePoint, TrackChange};
pub use library::{
    ProjectLibrary, ProjectSummary, create_project, list_projects, open_project,
    refresh_project_record, rename_project,
};
pub use line_properties::{AttachedUi, LineProperties, rotation_inheritance};
pub use note_extras::{
    ControlKind, ControlPoint, NoteSoundGain, SOUND_GAIN_KEY, builtin_hitsound, validate_hitsound,
};
pub use package::{
    ChartChoice, ImportedProject, MAX_PROJECT_BYTES, MAX_PROJECT_ENTRIES, MAX_PROJECT_FILE_BYTES,
    ProjectArchive, ProjectMember, import_project, import_project_checked, load_project_options,
    load_project_options_with_assets, project_entry_path, write_project_archive,
};
pub use preferences::handles;
pub use preferences::{
    AudioGuideOptions, ComboLabel, EditorOptions, EditorPreferences, GradientAnimation,
    GradientAnimationMode, GradientFill, GradientStop, HudStyle, Language, MultiLinePreferences,
    NumericDragOptions, PresenceOptions, PreviewAspect, StemSeparation, ThemeColors, ThemeGradient,
    load_editor_preferences, save_editor_preferences,
};
pub use project_activity::{project_edit_time, record_project_edit_time};
pub use project_assets::{
    MAX_HITSOUND_BYTES, hitsound_path, import_hitsound_asset, list_hitsound_assets,
    write_generated_hitsound,
};
pub use project_management::{
    NewProjectMedia, TrashedProject, clean_project_trash, create_project_with_media,
    discard_trashed_project, restore_project, trash_project,
};
pub use project_options::{DEFAULT_BACKGROUND_DIM, ProjectOptions};
pub use recovery::{
    RecoverySnapshot, clear_recovery, load_recovery, save_recovery, save_recovery_view,
};
pub use storage::{
    ProjectLocation, last_project, load_chart, remember_loaded_project, remember_project,
    save_chart,
};
pub use timing::{BpmChange, TempoMap};
pub use xy::linked_selection;

pub mod tool_presets;

pub mod clipboard_history;

pub mod text_composition;

pub mod branches;

mod editor_sounds;
pub use editor_sounds::{
    EditorSoundCategory, EditorSoundEvent, EditorSoundOptions, EditorSoundPack, EditorSoundRule,
    EditorSoundStyle, EditorSoundTone,
};

pub mod speed_curve;

/// Editor playback rates shared by the UI and native music transport.
pub const PLAYBACK_RATES: [f64; 5] = [0.25, 0.5, 0.75, 1., 1.5];
