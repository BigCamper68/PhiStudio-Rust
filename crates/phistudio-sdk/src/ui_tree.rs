//! Stable editor control IDs and deterministic composition for immediate-mode hosts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupLayout {
    List,
    Row,
    Strip,
    Collapse,
    Grid(u8),
    Tabs,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonWidth {
    Content,
    Fill,
    Fixed(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Predicate {
    Playing,
    NoteSelected,
    EventSelected,
    Multiple,
    Mode(crate::GridMode),
    Tool(crate::EditorTool),
    Notes,
    Sidebar,
    Panel(crate::EditorPage),
    Plugin(String),
    MinWidth(u16),
    MinHeight(u16),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub test: Predicate,
    #[serde(default)]
    pub invert: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Conditions {
    pub any: bool,
    pub rules: Vec<Condition>,
}
impl Conditions {
    pub fn matches(&self, test: impl Fn(&Predicate) -> bool) -> bool {
        self.rules.is_empty()
            || self
                .rules
                .iter()
                .any(|r| (test(&r.test) != r.invert) == self.any)
                == self.any
    }
    fn valid(&self) -> bool {
        self.rules.len() <= 16
            && self
                .rules
                .iter()
                .all(|r| !matches!(&r.test,Predicate::Plugin(id) if !valid_id(id)))
    }
}
/// Only user initiated, bounded sequences. Document writes use the normal save flow.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum UiStep {
    Editor(crate::EditorAction),
    Save,
    Sidebar(bool),
    Toolbar(bool),
    Wait(u16),
    Command { plugin: String, id: String },
}
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Gestures {
    pub tap: Vec<UiStep>,
    pub hold: Vec<UiStep>,
    pub double: Vec<UiStep>,
}
impl Gestures {
    pub fn valid(&self) -> bool {
        use crate::EditorAction::*;
        !self.tap.is_empty()
            && [&self.tap, &self.hold, &self.double].iter().all(|list| {
                list.len() <= 16
                    && list.iter().all(|step| match step {
                        UiStep::Editor(a) => {
                            matches!(
                                a,
                                SetMode { .. }
                                    | SetTool { .. }
                                    | SetPlayback { .. }
                                    | SetPlaybackRate { .. }
                                    | Navigate { .. }
                                    | Seek { .. }
                                    | SetZoom { .. }
                                    | SetGrid { .. }
                                    | SelectLine { .. }
                            ) && a.validate().is_ok()
                        }
                        UiStep::Command { plugin, id } => valid_id(plugin) && valid_id(id),
                        UiStep::Wait(ms) => *ms <= 5000,
                        _ => true,
                    })
            })
    }
}
/// Auto follows the destination. Original preserves the source widget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presentation {
    #[default]
    Auto,
    Original,
    Button,
    Sidebar,
    Text,
    Icon,
    IconText,
    Toggle,
    MenuItem,
    Dropdown,
    Round,
}

use crate::{Axis, ButtonTarget, valid_id};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiPatch {
    #[serde(default)]
    pub priority: i16,
    pub edits: Vec<UiEdit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum UiEdit {
    /// Copy the registered handler without transferring ownership.
    Copy {
        id: String,
        source: String,
        at: UiPlacement,
    },
    Insert {
        id: String,
        at: UiPlacement,
        content: UiContent,
    },
    Replace {
        id: String,
        content: UiContent,
    },
    Move {
        id: String,
        at: UiPlacement,
    },
    Style {
        id: String,
        style: UiStyle,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiPlacement {
    Before(String),
    After(String),
    First(String),
    Last(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum UiContent {
    Macro {
        title: String,
        gestures: Box<Gestures>,
    },
    /// A native control preserves its original handler and availability checks.
    Native {
        control: String,
    },
    Button {
        title: String,
        target: ButtonTarget,
    },
    Panel {
        id: String,
    },
    Label {
        text: String,
    },
    /// A movable palette, initially placed at a normalized viewport position.
    Overlay {
        position: [f32; 2],
        width: f32,
    },
    Group {
        axis: Axis,
    },
    Menu {
        title: String,
    },
    Separator,
    Space {
        points: f32,
    },
    /// A host-only section such as the preview or inspector body.
    Section,
}

/// Last completed frame in logical editor points, with the origin at top left.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UiFrame {
    pub viewport: [f32; 2],
    pub pixels_per_point: f32,
    pub nodes: Vec<UiBounds>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiBounds {
    pub id: String,
    pub parent: String,
    /// Left, top, width, height after clipping to the visible viewport.
    pub rect: [f32; 4],
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum UiAnimation {
    Pulse { seconds: f32, minimum: f32 },
    Hover { seconds: f32, idle: f32 },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_when: Option<Box<Conditions>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled_when: Option<Box<Conditions>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_appearance: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressed: Option<[u8; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<CaptionAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<ButtonWidth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<GroupLayout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presentation: Option<Presentation>,
    pub hidden: Option<bool>,
    pub disabled: Option<bool>,
    pub title: Option<String>,
    pub tooltip: Option<String>,
    pub color: Option<[u8; 4]>,
    pub background: Option<[u8; 4]>,
    pub font_size: Option<f32>,
    pub spacing: Option<f32>,
    pub min_size: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounding: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animation: Option<UiAnimation>,
    /// Package paths. The composer qualifies them with the style author's ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Controls with the same non-empty group can be reordered by the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drag_group: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiNode {
    pub id: String,
    pub owner: Option<String>,
    pub content: UiContent,
    pub style: UiStyle,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UiTree {
    /// Ordered children for each root, group and menu.
    pub children: BTreeMap<String, Vec<UiNode>>,
    pub skipped: Vec<String>,
}

pub fn ui_node_id(plugin: &str, local: &str) -> String {
    format!("plugin:{plugin}/{local}")
}

/// Leaf IDs are relative to the parent here. A leading * marks a host section.
const REGIONS: &[(&str, &[&str])] = &[
    (
        "editor.header",
        &[
            "*menus", "*rate", "*divider", "play", "save", "undo", "redo", "*seek",
        ],
    ),
    (
        "editor.toolbar",
        &[
            "select",
            "tap",
            "hold",
            "flick",
            "drag",
            "event",
            "box",
            "erase",
            "*plugins",
            "*divider",
            "grid",
            "edit",
            "*before-tools",
            "tools",
            "*after-tools",
            "add",
        ],
    ),
    (
        "editor.file",
        &[
            "projects",
            "*first-divider",
            "import",
            "export",
            "multiplayer",
            "patterns",
            "resources",
            "versions",
            "properties",
            "playtest",
            "video",
            "*save-divider",
            "save",
            "*plugins",
        ],
    ),
    (
        "editor.windows",
        &[
            "sidebar",
            "participants",
            "preview",
            "properties",
            "multi-line",
            "audio",
            "settings",
            "line",
            "bpm",
            "grid",
            "history",
            "*plugins",
            "*compact",
            "help",
            "devtools",
        ],
    ),
    (
        "editor.sidebar",
        &[
            "*before-preview",
            "*preview",
            "*after-preview",
            "participants",
            "*plugins",
            "*lines",
            "line",
            "monitor",
            "bpm",
            "groups",
            "controls",
            "notes",
            "defaults",
            "properties",
        ],
    ),
    ("editor.menus", &["*file", "*windows"]),
    (
        "editor.navigation",
        &["*sidebar", "*properties", "*line", "*preview"],
    ),
    ("editor.preview", &["*float", "*sounds", "*mode", "*title"]),
    ("editor.overlay", &[]),
    (
        "editor.note",
        &[
            "*start", "*end", "*x", "*size", "*speed", "*visible", "*offset", "*alpha", "*area",
            "*volume", "*hint", "*color", "*below", "*fake",
        ],
    ),
    (
        "editor.note.actions",
        &["*curve", "*sounds", "*defaults", "*delete"],
    ),
    (
        "editor.timeline.notes",
        &["*title", "*camera", "*lock", "*audio", "*multi", "*handles"],
    ),
    ("editor.timeline.events", &["*mode", "*layer"]),
    (
        "editor.timeline.shaders.left",
        &["*previous", "*x", "*next", "*preset"],
    ),
    (
        "editor.timeline.shaders.right",
        &["*mode", "*effect", "*parameter"],
    ),
    (
        "editor.timeline.noise.left",
        &["*previous", "*x", "*next", "*format", "*subtract"],
    ),
    ("editor.timeline.noise.right", &["*mode", "*field"]),
    ("editor.noise.toolbar", &["*generate", "*inversion"]),
    ("editor.shader.inspector", &["*page", "*back"]),
    ("editor.shader.source", &["*apply", "*discard", "*revert"]),
    ("editor.noise.picker", &["*hint", "*cancel"]),
    ("editor.noise.preview", &["*apply", "*cancel"]),
    ("editor.noise.preview.options", &["*grid", "*beat"]),
    (
        "editor.tools.pages",
        &[
            "*selection",
            "*transform",
            "*values",
            "*notes",
            "*events",
            "*motion",
            "*text",
            "*configurations",
            "*clipboard",
            "*story",
        ],
    ),
    ("editor.context.note", &["*actions"]),
    ("editor.context.selection", &["*actions"]),
    ("editor.context.line", &["*actions"]),
    ("editor.context.event", &["*actions"]),
    ("editor.context.event-layer", &["*actions"]),
    ("editor.context.bpm", &["*actions"]),
    ("editor.context.storyboard", &["*actions"]),
    ("editor.context.shader", &["*actions"]),
    ("editor.context.noise-field", &["*actions"]),
    ("editor.context.custom-easing", &["*actions"]),
    ("editor.context.timeline", &["*actions"]),
    ("editor.context.preview", &["*actions"]),
    (
        "editor.settings.grid",
        &["*snap-time", "*snap-x", "*width", "*minor", "*labels"],
    ),
    (
        "editor.settings.storage",
        &["*usage", "*actions", "*resources", "*automatic"],
    ),
    ("editor.inspector", &["*plugins", "*body"]),
    ("editor.inspector.footer", &["*actions"]),
    ("editor.tools", &["*selector", "*plugins", "*body"]),
    ("editor.status", &["*clock", "*message"]),
    ("editor.edit", &["*body"]),
    ("editor.paste", &["*body"]),
    (
        "editor.tools.transform",
        &[
            "*shift", "*mirror", "*time", "*x", "*kind", "*line", "*repeat",
        ],
    ),
    ("editor.tools.values", &["*target", "*profile", "*random"]),
    (
        "editor.tools.events",
        &["*easing", "*split", "*values", "*clone"],
    ),
    ("editor.tools.notes", &["*range", "*pattern"]),
    ("editor.tools.selection", &["*range"]),
    (
        "editor.tools.text",
        &["*source", "*position", "*style", "*help"],
    ),
    ("editor.tools.story", &["*range", "*time", "*clone"]),
    (
        "editor.tools.path",
        &["*source", "*shape", "*position", "*easing", "*simplify"],
    ),
    ("editor.tools.trace", &["*source", "*output", "*precision"]),
    ("editor.tools.clipboard", &["*list"]),
    ("editor.tools.presets", &["*save", "*load"]),
    ("editor.tools.mirror", &["*mode", "*channels", "*centers"]),
    ("editor.paste.mirror", &["*mode", "*channels", "*centers"]),
    (
        "editor.patterns.mirror",
        &["*mode", "*channels", "*centers"],
    ),
    ("editor.selection", &["*body"]),
    ("editor.clipboard", &["*body"]),
    ("editor.line", &["*body"]),
    ("editor.monitor", &["*body"]),
    ("editor.bpm", &["*body"]),
    ("editor.groups", &["*body"]),
    ("editor.controls", &["*body"]),
    ("editor.sounds", &["*body"]),
    ("editor.notes", &["*body"]),
    ("editor.lines", &["*body"]),
];

impl UiTree {
    pub fn editor() -> Self {
        let mut tree = Self::default();
        for &(root, keys) in REGIONS {
            let nodes = keys
                .iter()
                .map(|key| {
                    let id = format!("{root}.{}", key.trim_start_matches('*'));
                    let content = if key.starts_with('*') {
                        UiContent::Section
                    } else {
                        UiContent::Native {
                            control: id.clone(),
                        }
                    };
                    UiNode {
                        id,
                        owner: None,
                        content,
                        style: UiStyle::default(),
                    }
                })
                .collect();
            tree.children.insert(root.into(), nodes);
        }
        tree
    }

    pub fn get(&self, id: &str) -> Option<&UiNode> {
        self.children.values().flatten().find(|node| node.id == id)
    }

    fn find(&self, id: &str) -> Option<(String, usize)> {
        self.children.iter().find_map(|(parent, children)| {
            children
                .iter()
                .position(|node| node.id == id)
                .map(|i| (parent.clone(), i))
        })
    }

    /// Compose in ascending (priority, plugin ID) order. Unknown anchors do not
    /// detach the source. Later edits override only the properties they specify.
    pub fn apply(&mut self, plugin: &str, patch: &UiPatch) {
        for (index, edit) in patch.edits.iter().enumerate() {
            if let Err(reason) = self.edit(plugin, edit) {
                self.skipped.push(format!("{plugin}[{index}] {reason}"));
            }
        }
    }

    fn edit(&mut self, plugin: &str, edit: &UiEdit) -> Result<(), &'static str> {
        let resolve = |id: &str| match id.strip_prefix('@') {
            Some(local) => ui_node_id(plugin, local),
            None => id.to_owned(),
        };
        let (id, at) = match edit {
            UiEdit::Replace { id, content } => {
                let id = resolve(id);
                let node = self
                    .children
                    .values_mut()
                    .flatten()
                    .find(|n| n.id == id)
                    .ok_or("missing node")?;
                if !node.content.leaf() || !content.leaf() {
                    return Err("replace requires a leaf control");
                }
                node.owner = Some(plugin.into());
                node.content = content.clone();
                node.style = UiStyle::default();
                return Ok(());
            }
            UiEdit::Style { id, style } => {
                let id = resolve(id);
                let node = self
                    .children
                    .values_mut()
                    .flatten()
                    .find(|n| n.id == id)
                    .ok_or("missing node")?;
                let dest = &mut node.style;
                if style.reset_appearance == Some(true) {
                    dest.clear_appearance();
                }
                macro_rules! merge {
                    ($($field:ident),*) => { $(if style.$field.is_some() { dest.$field = style.$field.clone(); })* };
                }
                merge!(
                    visible_when,
                    enabled_when,
                    width,
                    align,
                    margin,
                    pressed,
                    symbol,
                    layout,
                    presentation,
                    hidden,
                    disabled,
                    title,
                    tooltip,
                    color,
                    background,
                    font_size,
                    spacing,
                    min_size,
                    padding,
                    rounding,
                    opacity,
                    animation,
                    drag_group
                );
                if let Some(path) = &style.font {
                    dest.font = Some(ui_node_id(plugin, path));
                }
                if let Some(path) = &style.icon {
                    dest.icon = Some(ui_node_id(plugin, path));
                }
                return Ok(());
            }
            UiEdit::Copy { id, at, .. } | UiEdit::Insert { id, at, .. } => {
                (ui_node_id(plugin, id), at)
            }
            UiEdit::Move { id, at } => (resolve(id), at),
        };
        use UiPlacement::*;
        let (parent, mut index) = match at {
            First(p) | Last(p) => {
                let p = resolve(p);
                let list = self.children.get(&p).ok_or("missing container")?;
                (
                    p,
                    if matches!(at, First(_)) {
                        0
                    } else {
                        list.len()
                    },
                )
            }
            Before(key) | After(key) => {
                let key = resolve(key);
                if key == id {
                    return Err("self reference");
                }
                let (p, i) = self.find(&key).ok_or("missing anchor")?;
                (p, i + usize::from(matches!(at, After(_))))
            }
        };
        let overlay = matches!(
            edit,
            UiEdit::Insert {
                content: UiContent::Overlay { .. },
                ..
            }
        ) || matches!(edit, UiEdit::Move { .. })
            && self
                .get(&id)
                .is_some_and(|node| matches!(node.content, UiContent::Overlay { .. }));
        if (parent == "editor.overlay") != overlay {
            return Err("overlay containers belong directly under editor.overlay");
        }
        let mut current = parent.as_str();
        let mut depth = 0;
        while current.starts_with("plugin:") {
            if current == id || depth >= 8 {
                return Err("cycle or nesting limit");
            }
            current = self
                .children
                .iter()
                .find(|(_, nodes)| nodes.iter().any(|n| n.id == current))
                .map(|(p, _)| p.as_str())
                .ok_or("unknown parent")?;
            depth += 1;
        }
        let node = match edit {
            UiEdit::Copy { source, .. } => {
                if self.get(&id).is_some() {
                    return Err("duplicate node");
                }
                let original = self.get(&resolve(source)).ok_or("missing action")?;
                if !matches!(
                    original.content,
                    UiContent::Macro { .. } | UiContent::Button { .. } | UiContent::Native { .. }
                ) {
                    return Err("expected a button");
                }
                UiNode {
                    id,
                    owner: original.owner.clone(),
                    content: original.content.clone(),
                    style: UiStyle::default(),
                }
            }
            UiEdit::Insert { content, .. } => {
                if self.get(&id).is_some() {
                    return Err("duplicate node");
                }
                if !content.leaf() && !matches!(content, UiContent::Section) {
                    if depth >= 8 {
                        return Err("nesting limit");
                    }
                    self.children.insert(id.clone(), Vec::new());
                }
                UiNode {
                    id,
                    owner: Some(plugin.into()),
                    content: content.clone(),
                    style: UiStyle::default(),
                }
            }
            UiEdit::Move { .. } => {
                let (old, i) = self.find(&id).ok_or("missing source")?;
                if matches!(self.children[&old][i].content, UiContent::Section) && old != parent {
                    return Err("section must stay in its native region");
                }
                if depth + self.height(&id) > 8 {
                    return Err("nesting limit");
                }
                if old == parent && i < index {
                    index -= 1;
                }
                self.children
                    .get_mut(&old)
                    .ok_or("missing source")?
                    .remove(i)
            }
            UiEdit::Style { .. } | UiEdit::Replace { .. } => unreachable!(),
        };
        self.children
            .get_mut(&parent)
            .ok_or("missing destination")?
            .insert(index, node);
        Ok(())
    }

    fn height(&self, id: &str) -> usize {
        self.children.get(id).map_or(0, |list| {
            1 + list.iter().map(|n| self.height(&n.id)).max().unwrap_or(0)
        })
    }
}

impl UiContent {
    pub fn leaf(&self) -> bool {
        !matches!(
            self,
            Self::Group { .. } | Self::Menu { .. } | Self::Overlay { .. } | Self::Section
        )
    }
}

impl UiStyle {
    fn clear_appearance(&mut self) {
        self.presentation = None;
        self.width = None;
        self.align = None;
        self.margin = None;
        self.pressed = None;
        self.symbol = None;
        self.color = None;
        self.background = None;
        self.font_size = None;
        self.min_size = None;
        self.spacing = None;
        self.padding = None;
        self.rounding = None;
        self.opacity = None;
        self.animation = None;
        self.font = None;
        self.icon = None;
    }
}
impl UiPatch {
    pub fn validate(&self) -> Result<(), String> {
        let text =
            |s: &str| !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control);
        let mut ids = BTreeSet::new();
        if self.edits.len() > 128 {
            return Err("Too many UI edits".into());
        }
        for edit in &self.edits {
            if let UiEdit::Insert { content, .. } | UiEdit::Replace { content, .. } = edit {
                let allowed = match content {
                    UiContent::Native { control } => REGIONS.iter().any(|(root, list)| {
                        control
                            .strip_prefix(root)
                            .and_then(|s| s.strip_prefix('.'))
                            .is_some_and(|s| !s.starts_with('*') && list.contains(&s))
                    }),
                    UiContent::Macro { title, gestures } => text(title) && gestures.valid(),
                    UiContent::Section => false,
                    UiContent::Overlay { position, width } => {
                        position.iter().all(|v| (0.0..=1.0).contains(v))
                            && (48.0..=800.0).contains(width)
                    }
                    UiContent::Button { title, .. } | UiContent::Menu { title } => text(title),
                    UiContent::Label { text: label } => text(label),
                    UiContent::Space { points } => (0.0..=512.0).contains(points),
                    _ => true,
                };
                if !allowed {
                    return Err("Invalid UI content".into());
                }
            }
            let at = match edit {
                UiEdit::Replace { id, content } => {
                    if !text(id) || !content.leaf() {
                        return Err("Invalid replacement control".into());
                    }
                    continue;
                }
                UiEdit::Copy { source, .. } if !text(source) => {
                    return Err("Invalid action source".into());
                }
                UiEdit::Copy { id, at, .. } | UiEdit::Insert { id, at, .. } => {
                    if !valid_id(id) || !ids.insert(id) {
                        return Err("Invalid UI node or duplicate ID".into());
                    }
                    at
                }
                UiEdit::Move { id, at } if text(id) => at,
                UiEdit::Move { .. } => return Err("Invalid UI source".into()),
                UiEdit::Style { id, style } => {
                    if let Some(path) = &style.icon {
                        crate::validate_package_path(path)?;
                    }
                    if let Some(path) = &style.font {
                        crate::validate_package_path(path)?;
                    }
                    if !text(id)
                        || style.visible_when.as_ref().is_some_and(|r| !r.valid())
                        || style.enabled_when.as_ref().is_some_and(|r| !r.valid())
                        || matches!(style.width,Some(ButtonWidth::Fixed(w)) if !(24.0..=1024.).contains(&w))
                        || style.margin.is_some_and(|m| !(0.0..=48.).contains(&m))
                        || style.symbol.as_deref().is_some_and(|k| !text(k))
                        || matches!(style.layout,Some(GroupLayout::Grid(n)) if !(1..=8).contains(&n))
                        || style
                            .drag_group
                            .as_deref()
                            .is_some_and(|group| !valid_id(group))
                        || style
                            .padding
                            .is_some_and(|v| v.iter().any(|n| !(0.0..=48.).contains(n)))
                        || style.rounding.is_some_and(|v| !(0.0..=64.).contains(&v))
                        || style.opacity.is_some_and(|v| !(0.0..=1.).contains(&v))
                        || style.animation.as_ref().is_some_and(|animation| {
                            let (seconds, minimum) = match animation {
                                UiAnimation::Pulse { seconds, minimum } => (*seconds, *minimum),
                                UiAnimation::Hover { seconds, idle } => (*seconds, *idle),
                            };
                            !(0.05..=30.).contains(&seconds) || !(0.0..=1.0).contains(&minimum)
                        })
                        || style.title.as_deref().is_some_and(|s| !text(s))
                        || style.tooltip.as_deref().is_some_and(|s| !text(s))
                        || style.font_size.is_some_and(|s| !(8.0..=48.0).contains(&s))
                        || style.spacing.is_some_and(|s| !(0.0..=64.0).contains(&s))
                        || style
                            .min_size
                            .is_some_and(|size| size.iter().any(|n| !(0.0..=512.0).contains(n)))
                    {
                        return Err("Invalid UI style".into());
                    }
                    continue;
                }
            };
            use UiPlacement::*;
            let (Before(key) | After(key) | First(key) | Last(key)) = at;
            if !text(key) {
                return Err("Invalid UI anchor".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use UiPlacement::*;

    #[test]
    fn move_native_controls_and_compose_nested_plugin_nodes() {
        let mut tree = UiTree::editor();
        let patch = UiPatch {
            priority: 0,
            edits: vec![
                UiEdit::Insert {
                    id: "group".into(),
                    at: After("editor.sidebar.preview".into()),
                    content: UiContent::Group {
                        axis: Axis::Horizontal,
                    },
                },
                UiEdit::Move {
                    id: "editor.toolbar.tools".into(),
                    at: Last("@group".into()),
                },
                UiEdit::Style {
                    id: "editor.toolbar.tools".into(),
                    style: UiStyle {
                        title: Some("Utilities".into()),
                        ..Default::default()
                    },
                },
            ],
        };
        patch.validate().unwrap();
        tree.apply("one", &patch);
        tree.apply(
            "two",
            &UiPatch {
                priority: 1,
                edits: vec![
                    UiEdit::Insert {
                        id: "label".into(),
                        at: Before("editor.toolbar.tools".into()),
                        content: UiContent::Label { text: "Hi".into() },
                    },
                    UiEdit::Style {
                        id: "editor.toolbar.tools".into(),
                        style: UiStyle {
                            color: Some([10; 4]),
                            ..Default::default()
                        },
                    },
                    UiEdit::Move {
                        id: "plugin:one/group".into(),
                        at: First("plugin:one/group".into()),
                    },
                    UiEdit::Move {
                        id: "editor.toolbar.tools".into(),
                        at: After("missing".into()),
                    },
                ],
            },
        );
        let group = &tree.children["plugin:one/group"];
        assert_eq!(group[0].id, "plugin:two/label");
        assert_eq!(group[1].id, "editor.toolbar.tools");
        assert_eq!(group[1].style.title.as_deref(), Some("Utilities"));
        assert_eq!(group[1].style.color, Some([10; 4]));
        assert_eq!(tree.skipped.len(), 2);
        let wire = serde_json::to_value(&tree).unwrap();
        assert_eq!(serde_json::from_value::<UiTree>(wire).unwrap(), tree);
    }

    #[test]
    fn v2_style_resources_are_qualified_and_bounded() {
        let mut patch:UiPatch=serde_json::from_str(r#"{"edits":[{"op":"style","id":"editor.note.x","style":{"font":"fonts/a.ttf","icon":"logo.png","animation":{"kind":"hover","seconds":0.2,"idle":0.45}}}]}"#).unwrap();
        patch.validate().unwrap();
        let mut tree = UiTree::editor();
        tree.apply("mod", &patch);
        let style = &tree.get("editor.note.x").unwrap().style;
        assert_eq!(style.icon.as_deref(), Some("plugin:mod/logo.png"));
        assert_eq!(style.font.as_deref(), Some("plugin:mod/fonts/a.ttf"));
        if let UiEdit::Style { style, .. } = &mut patch.edits[0] {
            style.font = Some("../secret".into());
        }
        assert!(patch.validate().is_err());
        if let UiEdit::Style { style, .. } = &mut patch.edits[0] {
            style.font = None;
            style.opacity = Some(1.1);
        }
        assert!(patch.validate().is_err());
    }

    #[test]
    fn rejects_invalid_nodes_styles_and_deep_nesting() {
        for content in [
            UiContent::Section,
            UiContent::Native {
                control: "editor.toolbar.fake".into(),
            },
            UiContent::Space { points: f32::NAN },
        ] {
            assert!(
                UiPatch {
                    priority: 0,
                    edits: vec![UiEdit::Insert {
                        id: "invalid".into(),
                        at: First("editor.toolbar".into()),
                        content
                    }]
                }
                .validate()
                .is_err()
            );
        }
        let mut tree = UiTree::editor();
        let edits = (0..10)
            .map(|i| UiEdit::Insert {
                id: format!("group{i}"),
                at: Last(if i == 0 {
                    "editor.sidebar".into()
                } else {
                    format!("@group{}", i - 1)
                }),
                content: UiContent::Group {
                    axis: Axis::Vertical,
                },
            })
            .collect();
        tree.apply("test", &UiPatch { priority: 0, edits });
        assert_eq!(tree.skipped.len(), 2);
        assert!(tree.get("plugin:test/group7").is_some());
    }
}

#[test]
fn copied_controls_retain_handler_and_use_portable_local_ids() {
    let patch:UiPatch=serde_json::from_str(r#"{"edits":[{"op":"copy","id":"tools","source":"editor.toolbar.tools","at":{"first":"editor.sidebar"}},{"op":"style","id":"@tools","style":{"presentation":"sidebar","title":"Open"}}]}"#).unwrap();
    patch.validate().unwrap();
    let mut tree = UiTree::editor();
    tree.apply("example", &patch);
    let copy = &tree.children["editor.sidebar"][0];
    assert_eq!(
        copy.content,
        tree.get("editor.toolbar.tools").unwrap().content
    );
    assert_eq!(copy.style.presentation, Some(Presentation::Sidebar));
    assert_eq!(copy.style.title.as_deref(), Some("Open"));
    assert!(tree.skipped.is_empty());
}

#[test]
fn nested_designer_grids_are_bounded() {
    let mut p:UiPatch=serde_json::from_str(r#"{"edits":[{"op":"insert","id":"grid","at":{"first":"editor.sidebar"},"content":{"kind":"group","axis":"vertical"}},{"op":"style","id":"@grid","style":{"layout":{"grid":2}}},{"op":"move","id":"editor.toolbar.tools","at":{"last":"@grid"}}]}"#).unwrap();
    p.validate().unwrap();
    let mut t = UiTree::editor();
    t.apply("test", &p);
    assert_eq!(t.children["plugin:test/grid"][0].id, "editor.toolbar.tools");
    if let UiEdit::Style { style, .. } = &mut p.edits[1] {
        style.layout = Some(GroupLayout::Grid(0));
    }
    assert!(p.validate().is_err());
}

#[test]
fn macros_bound_gesture_lengths_and_reject_document_mutations() {
    let mut g = Gestures {
        tap: vec![UiStep::Save],
        ..Default::default()
    };
    assert!(g.valid());
    g.double = vec![UiStep::Wait(30); 17];
    assert!(!g.valid());
    g.double = vec![UiStep::Editor(crate::EditorAction::DeleteSelection)];
    assert!(!g.valid());
}
