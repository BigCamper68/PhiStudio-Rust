use crate::{DrawColor, DrawLayer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The host renders descriptions with its own theme, localization and touch UI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Widget {
    Label {
        text: String,
    },
    Button {
        id: String,
        text: String,
        #[serde(default = "enabled")]
        enabled: bool,
    },
    Bool {
        id: String,
        text: String,
        value: bool,
    },
    Number {
        id: String,
        text: String,
        value: f64,
        min: f64,
        max: f64,
    },
    Text {
        id: String,
        text: String,
        value: String,
    },
    Password {
        id: String,
        text: String,
        value: SecretText,
    },
    Table {
        id: String,
        columns: Vec<String>,
        rows: Vec<TableRow>,
        #[serde(default)]
        selected: Option<String>,
        #[serde(default = "default_table_height")]
        height: f32,
    },
    Tree {
        id: String,
        nodes: Vec<TreeNode>,
        #[serde(default)]
        selected: Option<String>,
    },
    Tabs {
        id: String,
        selected: String,
        tabs: Vec<UiTab>,
    },
    Choice {
        id: String,
        text: String,
        value: String,
        options: Vec<(String, String)>,
    },
    Group {
        id: String,
        title: String,
        children: Vec<Widget>,
    },
    /// Ordered normalized control points, with (0,0) at bottom left.
    Curve {
        id: String,
        points: Vec<[f32; 2]>,
    },
    Gradient {
        id: String,
        colors: Vec<[u8; 4]>,
    },
    /// One or two Button children with equal widths and single-line captions.
    ActionRow {
        children: Vec<Widget>,
    },
    Row {
        children: Vec<Widget>,
    },
    Column {
        children: Vec<Widget>,
    },
    InteractiveCanvas {
        id: String,
        height: f32,
        /// Zero for event-driven rendering.
        #[serde(default)]
        fps: u8,
        #[serde(default)]
        transform: CanvasTransform,
        layers: Vec<DrawLayer>,
    },
    Canvas {
        height: f32,
        layers: Vec<DrawLayer>,
    },
}
fn default_table_height() -> f32 {
    240.
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableRow {
    pub id: String,
    pub cells: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeNode {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub children: Vec<TreeNode>,
    #[serde(default)]
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiTab {
    pub id: String,
    pub title: String,
    pub children: Vec<Widget>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretText(pub String);
impl std::fmt::Debug for SecretText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[redacted]")
    }
}
impl From<String> for SecretText {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<&str> for SecretText {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}
fn enabled() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiEvent {
    pub panel: String,
    pub widget: String,
    pub value: Value,
}

/// Coordinates use the containing layer's space; dimensions remain in points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DrawPrimitive {
    Polygon {
        points: Vec<[f64; 2]>,
        color: DrawColor,
    },
    Bezier {
        points: [[f64; 2]; 4],
        width: f32,
        color: DrawColor,
    },
    /// An image prepared through host/assets.image by this plugin activation.
    Image {
        file: u64,
        min: [f64; 2],
        max: [f64; 2],
        tint: DrawColor,
    },
    Line {
        from: [f64; 2],
        to: [f64; 2],
        color: DrawColor,
        width: f32,
    },
    Rect {
        min: [f64; 2],
        max: [f64; 2],
        color: DrawColor,
    },
    Circle {
        center: [f64; 2],
        radius: f32,
        color: DrawColor,
    },
    Text {
        position: [f64; 2],
        text: String,
        size: f32,
        color: DrawColor,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanvasTransform {
    pub offset: [f32; 2],
    pub scale: f32,
}
impl Default for CanvasTransform {
    fn default() -> Self {
        Self {
            offset: [0.; 2],
            scale: 1.,
        }
    }
}
impl CanvasTransform {
    pub fn valid(&self) -> bool {
        (0.001..=1000.).contains(&self.scale) && self.offset.iter().all(|v| v.abs() <= 1_000_000.)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanvasFrame {
    pub time: f64,
    pub size: [f32; 2],
    pub focused: bool,
    pub events: Vec<CanvasEvent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CanvasEvent {
    Pointer {
        id: u64,
        phase: crate::InputPhase,
        position: [f32; 2],
        pressure: f32,
    },
    Scroll {
        delta: [f32; 2],
    },
    Key {
        key: String,
        pressed: bool,
        shift: bool,
        command: bool,
        alt: bool,
    },
    Text {
        text: String,
    },
    Cancel,
}

impl UiEvent {
    pub fn canvas_frame(&self) -> Option<CanvasFrame> {
        serde_json::from_value(self.value.get("canvas")?.clone()).ok()
    }
    /// Ambient animation and gesture updates cannot initiate interactive workflows.
    pub fn is_canvas_update(&self) -> bool {
        self.value.get("canvas").is_some()
            && self.value.get("commit").and_then(Value::as_bool) != Some(true)
    }
}
