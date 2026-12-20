use crate::{
    Capability, ContextTarget, DocumentVersion, DrawLayer, FormatBridge, FormatOperation,
    InputBatch, InputButton, InputSurfaceKind, Manifest, ProviderFiles, RenderFrame, ResourceKind,
    ServiceCall, ServiceReply, ToolGesture, Transaction, UiEvent, Widget,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EditorContext {
    pub version: DocumentVersion,
    /// Present only when DocumentRead was granted and the caller requested it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<Value>,
    #[serde(default)]
    pub selection: Value,
    pub line: usize,
    pub beat: f64,
    pub playing: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Activate {
        manifest: Manifest,
        settings: BTreeMap<String, Value>,
        #[serde(default)]
        storage: Value,
    },
    Deactivate,
    Command {
        id: String,
        arguments: Value,
        context: EditorContext,
    },
    Event {
        topic: String,
        payload: Value,
        context: EditorContext,
    },
    Hook {
        point: String,
        payload: Value,
        context: EditorContext,
    },
    Ui {
        event: UiEvent,
        context: EditorContext,
    },
    Service {
        id: String,
        method: String,
        arguments: Value,
        context: EditorContext,
    },
    ServiceResult {
        reply: ServiceReply,
        context: EditorContext,
    },
    Render {
        frame: RenderFrame,
        context: EditorContext,
    },
    Input {
        tool: String,
        input: InputBatch,
        context: EditorContext,
    },
    Format {
        id: String,
        operation: FormatOperation,
        #[serde(default, skip_serializing_if = "FormatBridge::is_chart")]
        bridge: FormatBridge,
        files: ProviderFiles,
        context: EditorContext,
    },
    Resource {
        id: String,
        resource: ResourceKind,
        files: ProviderFiles,
        context: EditorContext,
    },
    SettingsChanged {
        key: String,
        value: Value,
    },
}

impl Request {
    pub fn context(&self) -> Option<&EditorContext> {
        match self {
            Self::Command { context, .. }
            | Self::Event { context, .. }
            | Self::Hook { context, .. }
            | Self::Ui { context, .. }
            | Self::Service { context, .. }
            | Self::ServiceResult { context, .. }
            | Self::Render { context, .. }
            | Self::Input { context, .. }
            | Self::Format { context, .. }
            | Self::Resource { context, .. } => Some(context),
            _ => None,
        }
    }
    pub fn context_mut(&mut self) -> Option<&mut EditorContext> {
        match self {
            Self::Command { context, .. }
            | Self::Event { context, .. }
            | Self::Hook { context, .. }
            | Self::Ui { context, .. }
            | Self::Service { context, .. }
            | Self::ServiceResult { context, .. } => Some(context),
            Self::Render { context, .. }
            | Self::Input { context, .. }
            | Self::Format { context, .. }
            | Self::Resource { context, .. } => Some(context),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Contribution {
    /// Plugin-local UI strings indexed by editor language code and English caption.
    Translations {
        locales: BTreeMap<String, BTreeMap<String, String>>,
    },
    /// Author-defined placement replaces automatic menu, toolbar and Tools entries.
    /// Register once during activation. An empty list opts out of all automatic entries.
    Buttons {
        buttons: Vec<EditorButton>,
    },
    /// An explicit editor menu entry that opens this plugin's window panel.
    Menu {
        id: String,
        title: String,
        location: EditorMenu,
        panel: String,
    },
    Command {
        id: String,
        title: String,
        #[serde(default)]
        shortcut: Option<String>,
        /// Opt into the legacy whole-chart context; queries are preferable.
        #[serde(default)]
        snapshot: bool,
    },
    Panel {
        id: String,
        title: String,
        location: PanelLocation,
        #[serde(default)]
        snapshot: bool,
    },
    /// A named workspace launched only through an explicitly placed editor button.
    Editor {
        id: String,
        title: String,
        layout: Box<crate::EditorLayout>,
    },
    Tool {
        id: String,
        title: String,
        #[serde(default = "crate::default_input_surfaces")]
        surfaces: Vec<InputSurfaceKind>,
        #[serde(default = "crate::default_input_buttons")]
        buttons: Vec<InputButton>,
        #[serde(default)]
        gesture: ToolGesture,
    },
    Track {
        id: String,
        title: String,
    },
    /// A column inside the editor timeline, opened from Windows.
    TimelineTrack {
        id: String,
        title: String,
        width: f32,
    },
    /// A contextual entry invoking an owned command with ContextArguments.
    ContextMenu {
        id: String,
        title: String,
        target: ContextTarget,
        command: String,
    },
    Preview {
        id: String,
    },
    PreviewEffect {
        id: String,
        #[serde(default)]
        priority: i32,
    },
    Format {
        id: String,
        title: String,
        extensions: Vec<String>,
        #[serde(default, skip_serializing_if = "FormatBridge::is_chart")]
        bridge: FormatBridge,
        #[serde(default = "default_true")]
        decode: bool,
        #[serde(default)]
        encode: bool,
    },
    Resource {
        id: String,
        extensions: Vec<String>,
        #[serde(default)]
        title: String,
        #[serde(default)]
        resource: ResourceKind,
    },
    Hook {
        point: String,
        #[serde(default)]
        priority: i32,
    },
    Event {
        topic: String,
    },
    Service {
        id: String,
        version: crate::Version,
    },
}

/// A button placed relative to a stable part of the editor, without taking over its layout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorButton {
    pub id: String,
    pub title: String,
    pub location: ButtonLocation,
    /// Lower values appear first within a location. Ties preserve registration order.
    #[serde(default)]
    pub order: i16,
    pub target: ButtonTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonLocation {
    SidebarBeforePreview,
    SidebarAfterPreview,
    ToolbarBeforeTools,
    ToolbarAfterTools,
    Inspector,
    Tools,
    File,
    Windows,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ButtonTarget {
    Editor { id: String },
    Command { id: String },
    Panel { id: String },
    Track { id: String },
    Tool { id: String },
    Navigate { page: crate::EditorPage },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelLocation {
    Window,
    Sidebar,
    Inspector,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorMenu {
    File,
    Windows,
}

impl Contribution {
    pub fn id(&self) -> &str {
        match self {
            Self::Translations { .. } => "translations",
            Self::Buttons { .. } => "buttons",
            Self::Editor { id, .. }
            | Self::Menu { id, .. }
            | Self::Command { id, .. }
            | Self::Panel { id, .. }
            | Self::Tool { id, .. }
            | Self::Track { id, .. }
            | Self::TimelineTrack { id, .. }
            | Self::ContextMenu { id, .. }
            | Self::Preview { id }
            | Self::PreviewEffect { id, .. }
            | Self::Format { id, .. }
            | Self::Resource { id, .. }
            | Self::Service { id, .. } => id,
            Self::Hook { point, .. } => point,
            Self::Event { topic } => topic,
        }
    }
    pub fn capability(&self) -> Option<Capability> {
        Some(match self {
            Self::Command { .. } | Self::Event { .. } => return None,
            Self::Buttons { buttons } if buttons.is_empty() => return None,
            Self::Translations { .. }
            | Self::Buttons { .. }
            | Self::Panel { .. }
            | Self::Menu { .. }
            | Self::ContextMenu { .. } => Capability::Ui,
            Self::Editor { .. } => Capability::Layout,
            Self::Tool { .. } => Capability::Input,
            Self::Track { .. } | Self::TimelineTrack { .. } => Capability::Timeline,
            Self::Preview { .. } | Self::PreviewEffect { .. } => Capability::Preview,
            Self::Format { .. } => Capability::Formats,
            Self::Resource { .. } => Capability::Resources,
            Self::Hook { .. } => Capability::Hooks,
            Self::Service { .. } => Capability::Services,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    /// Replace this plugin’s editor edits. Activation omits version.
    UiPatch {
        #[serde(default)]
        version: Option<DocumentVersion>,
        patch: crate::UiPatch,
    },
    /// Replace the editor shell until reset or revocation.
    Layout {
        version: DocumentVersion,
        layout: Option<Box<crate::EditorLayout>>,
    },
    Complete {
        operation: u64,
        file: u64,
        name: String,
    },
    Fail {
        operation: u64,
        message: String,
    },
    PreviewEdit {
        transaction: Transaction,
    },
    Edit {
        transaction: Transaction,
    },
    Notify {
        message: String,
    },
    Panel {
        id: String,
        widgets: Vec<Widget>,
    },
    /// Display an owned window panel as a modal dialog after an explicit action.
    Dialog {
        panel: String,
        open: bool,
        version: DocumentVersion,
    },
    Draw {
        frame: u64,
        layers: Vec<DrawLayer>,
    },
    PreviewEffects {
        frame: u64,
        passes: Vec<crate::PreviewPass>,
    },
    Emit {
        topic: String,
        payload: Value,
    },
    Store {
        value: Value,
    },
    /// Answered by a targeted ServiceResult callback, without a subscription.
    Call {
        call: ServiceCall,
    },
    SelectTool {
        id: Option<String>,
    },
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HookDecision {
    Continue,
    Cancel { reason: String },
    Replace { payload: Value },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    #[serde(default)]
    pub contributions: Vec<Contribution>,
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub hook: Option<HookDecision>,
    #[serde(default)]
    pub result: Value,
}
