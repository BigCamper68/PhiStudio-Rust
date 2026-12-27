//! Shader workspace: native Phira effects, shared project history and transport.
mod uniforms;
use uniforms::{is_animated, rgba_value, uniform_widget};
mod animation_values;
use animation_values::animation_draft;
mod highlight;
use highlight::glsl_layout;
mod animation;
mod commands;
mod model;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) mod probe;
mod properties;
mod shortcuts;
mod source;
mod toolbar;
use crate::{
    advanced_ui::RightMode,
    media::{MediaFile, MediaKind},
    scroll::{TouchCombo as _, TouchScroll as _},
    theme::*,
    workbench::Workbench,
};
use egui::{FontId, Rect, Sense, vec2};
pub(crate) mod grid;
pub(crate) mod layout;
mod navigation;
pub(crate) mod timeline;
use phistudio_core::{Beat, Command, TempoMap, shaders::*};
use serde_json::{Value, json};

const TEMPLATE: &str = "#version 100\nprecision mediump float;\nvarying vec2 uv;\nuniform sampler2D screenTexture;\nuniform float time;\nuniform vec2 screenSize;\nuniform float amount; // %0.5%\n\nvoid main() {\n    vec4 color = texture2D(screenTexture, uv);\n    gl_FragColor = vec4(mix(color.rgb, color.bgr, amount), color.a);\n}\n";
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum ShaderPage {
    #[default]
    Effect,
    Parameters,
    Animation,
    Tempo,
}
#[derive(Default)]
pub(crate) struct ShaderState {
    key: Option<(u64, u64)>,
    source: Value,
    effects: Vec<ShaderEffect>,
    tempo: Option<TempoMap>,
    error: Option<String>,
    pub selected: Option<usize>,
    draft: Option<EffectDraft>,
    parameters: Vec<ShaderParameter>,
    preset: usize,
    custom_placement: Option<String>,
    // Canonical project references, including sources used only by the sidecar.
    library: std::collections::BTreeMap<String, usize>,
    code: Option<source::SourceDraft>,
    new_uniform: String,
    uniform_kind: usize,
    animation: Option<AnimationDraft>,
    track: Option<String>,
    page: ShaderPage,
    tempo_rows: Option<Vec<BpmDraft>>,
    clipboard: Option<Value>,
    keyframe_clipboard: Option<Value>,
    offsets: [f64; 2],
    selection: std::collections::BTreeSet<grid::Item>,
    selection_clipboard: Vec<(Option<String>, Value)>,
}
impl ShaderState {
    pub(crate) fn page_key(&self) -> u8 {
        self.page as u8
    }


    pub(crate) fn selection_len(&self) -> usize {
        self.selection.len()
    }
    fn animation_track(&self) -> Option<&str> {
        (self.page == ShaderPage::Animation)
            .then_some(self.track.as_deref())
            .flatten()
    }
}
struct BpmDraft {
    raw: Value,
    beat: String,
    bpm: f64,
}
struct EffectDraft {
    index: usize,
    raw: Value,
    start: String,
    end: String,
}
struct AnimationDraft {
    name: String,
    index: usize,
    raw: Value,
    start: String,
    end: String,
}

#[cfg(test)]
mod tests;

impl ShaderState {
    pub(crate) fn plugin_selection(&self) -> Vec<Value> {
        self.selection
            .iter()
            .map(|item| serde_json::json!({"index":item.index,"parameter":item.parameter}))
            .collect()
    }
}
