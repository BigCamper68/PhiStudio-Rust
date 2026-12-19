//! Adapter to the actual Phira prpr parser and renderer. No alternate chart
//! evaluator lives here: line/note animations go through upstream prpr.
//! Noise Fields extend Preview with the supplied Phigros BlockRender passes.
#[cfg(test)]
mod authoring_tests;
mod cover;
mod incremental;
pub use incremental::PreviewEdit;
mod inspection;
pub use inspection::NoteHighlights;
mod lifecycle;
mod line_audio;
mod line_guides;
mod media;
mod noise_fields;
mod note_inspection;
mod note_placement;
pub use note_inspection::{NoteTraceBoundaries, NoteTraceDestination, NoteTraceSample};
pub use note_placement::{PlacementFlow, PlacementLine};
mod sound_gain;
mod speed_curve;
pub use sound_gain::render_hitsound_gain;
pub use speed_curve::{SpeedCurveProfile, fit_speed_curve, speed_curve_profile};
mod playback;
mod render;
pub use cover::{
    CoverImage, audio_file_length, load_movie_avatar, load_project_cover, load_texture_thumbnail,
};
pub use media::{
    MediaInspection, ResourceAudioClip, ResourceAudioFrame, inspect_media, inspect_resource,
};
mod anchors;
mod assets;
mod autoplay;
mod background;
mod compatibility;
mod curve;
mod custom_easing;
mod native_curves;
pub use custom_easing::{editable_easing, editable_native_easing};
mod editor_audio;
mod interface_audio;
mod note_audition;
pub use interface_audio::{InterfaceAudio, interface_tone, load_interface_sound};
pub use note_audition::{PreparedNoteAudition, prepare_note_audition};
mod editor_options;
mod effects;
mod extension_effects;
pub use extension_effects::{PreviewFilter, PreviewFilterFailure, PreviewFilterKey};
pub use picking::LineState;
pub use skin::inspect_skin;
mod hud;
mod phigros_hud;
mod picking;
mod playtest;
pub use playtest::PlaytestReport;
mod resolution;
mod resources;
mod scene_font;
mod skin;
mod transport;
pub use curve::{ControlCurve, EventCurve, LegacyEasing, slice_event};
pub use skin::{ARCHIVE_SHA256 as SKIN_ARCHIVE_SHA256, EditorSkin, SkinStyle, SkinTexture};
mod grid_atlas;
mod video;
pub use grid_atlas::GridAtlas;
pub use video::{MovieAudio, MovieCredits, MoviePresentation, default_movie_avatar};

use anyhow::Result;
use glyph_brush::ab_glyph::FontArc;
use macroquad::prelude::*;
use phistudio_core::{ChartDocument, ProjectOptions};
use prpr::fs::FileSystem;
use prpr::judge::{Judge, JudgeStatus};
use prpr::{
    core::{BOLD_FONT, Chart, PGR_FONT, Resource},
    ui::{TextPainter, Ui},
};
use std::path::{Path, PathBuf};

pub const PHIRA_REVISION: &str = "0afd16621dd66557841a8cffe6813afff63335ec";
/// Original Phira text face, also used as the editor's Unicode fallback.
pub static TEXT_FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/phira.ttf");
static EMOJI_FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/NotoEmoji-Regular.ttf");

/// Called directly by Android's lifecycle callback, even with rendering stopped.
pub fn suspend_audio() {
    transport::suspend_audio();
    media::suspend();
    interface_audio::suspend();
}

pub struct Preview {
    movie_disposed: bool,
    movie_hud: Option<video::hud_motion::HudMotion>,
    hud_pose: video::hud_motion::HudPose,
    phigros_hud: Option<phigros_hud::PhigrosHud>,
    audition_music: Option<usize>,
    note_audition: Option<note_audition::NoteAudition>,
    note_ends: Vec<Option<f64>>,
    clock: speed_curve::clock::NativeClock,
    visual_beziers: Option<incremental::VisualBeziers>,
    extension_effects: extension_effects::ExtensionEffects,
    noise_fields: noise_fields::NoiseFields,
    anchors: anchors::Anchors,
    offline_step: Option<f32>,
    resource_music: Option<std::sync::Arc<std::sync::Mutex<sasa::Music>>>,
    maximum_target_edge: u32,
    input_pump: Option<prpr::scene::Main>,
    playtest: Option<playtest::PlaySession>,
    playtest_viewport: Option<(i32, i32, i32, i32)>,
    shader_warning: Option<String>,
    shader_key: Option<effects::ShaderKey>,
    sound_schedule: editor_audio::SoundSchedule,
    hitsound_audition: line_audio::HitsoundMask,
    picking: picking::PickingState,
    editor_options: phistudio_core::EditorOptions,
    active_line: usize,
    pause_bounds: [f32; 4],
    chart: Chart,
    judge: Judge,
    resource: Resource,
    transport: transport::Transport,
    text: TextPainter,
    chart_text: TextPainter,
    last_time: f64,
    target: RenderTarget,
    background_key: Option<(Option<PathBuf>, Option<String>)>,
    music_key: Option<(Option<PathBuf>, Option<String>)>,
    music_offset: f64,
    music_length: Option<f64>,
    audio_available: bool,
    audio_warning: Option<String>,
    music_warning: Option<String>,
    illustration_warning: Option<String>,
    needs_seek: bool,
    clear_particles: bool,
    last_render_wall: f64,
    has_background: bool,
    resource_warning: Option<String>,
}

pub use effects::shader_preset;

impl Preview {
    /// Stage field geometry without rebuilding the chart or touching editor history.
    pub fn set_noise_field_override(
        &mut self,
        field: Option<(usize, phistudio_core::noise_fields::Field)>,
    ) {
        self.noise_fields.set_override(field);
    }
}
