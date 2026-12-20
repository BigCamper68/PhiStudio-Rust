//! Portable descriptions of the editing surface. The host owns view state.
use crate::{Contribution, EditorAction, PanelLocation};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorLayout {
    pub root: LayoutNode,
    /// Host key spelling to an owned command, active only inside this layout.
    #[serde(default)]
    pub shortcuts: BTreeMap<String, String>,
    #[serde(default)]
    pub portrait: Option<LayoutNode>,
    /// Base, panel, raised, border, muted, text, accent, tap, hold, flick, drag.
    #[serde(default)]
    pub palette: Option<[[u8; 4]; 11]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeView {
    Header,
    Menus,
    Toolbar,
    Timeline,
    Preview,
    Sidebar,
    Inspector,
    Transport,
    Status,
    LineSelector,
    Tools,
    Clipboard,
    Selection,
    Bpm,
    Line,
    Monitor,
    Edit,
}
impl NativeView {
    /// Components available to the first layout protocol.
    pub const ALL: &'static [Self] = &[
        Self::Header,
        Self::Menus,
        Self::Toolbar,
        Self::Timeline,
        Self::Preview,
        Self::Sidebar,
        Self::Inspector,
        Self::Transport,
        Self::Status,
        Self::LineSelector,
        Self::Tools,
        Self::Clipboard,
        Self::Selection,
        Self::Bpm,
        Self::Line,
        Self::Monitor,
        Self::Edit,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Header => "editor.header",
            Self::Menus => "editor.menus",
            Self::Toolbar => "editor.toolbar",
            Self::Timeline => "editor.timeline",
            Self::Preview => "editor.preview",
            Self::Sidebar => "editor.sidebar",
            Self::Inspector => "editor.inspector",
            Self::Transport => "editor.transport",
            Self::Status => "editor.status",
            Self::LineSelector => "editor.line_selector",
            Self::Tools => "editor.tools",
            Self::Clipboard => "editor.clipboard",
            Self::Selection => "editor.selection",
            Self::Bpm => "editor.bpm",
            Self::Line => "editor.line",
            Self::Monitor => "editor.monitor",
            Self::Edit => "editor.edit",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockSide {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutSlot {
    /// Fixed logical points, or an equal share of the remaining space.
    #[serde(default)]
    pub size: Option<f32>,
    pub child: LayoutNode,
}
impl LayoutSlot {
    pub fn fixed(size: f32, child: LayoutNode) -> Self {
        Self {
            size: Some(size),
            child,
        }
    }
    pub fn fill(child: LayoutNode) -> Self {
        Self { size: None, child }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutTab {
    pub title: String,
    pub child: LayoutNode,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LayoutNode {
    /// Fit an owned single-canvas window panel to the whole slot.
    Surface {
        id: String,
    },
    Native {
        view: NativeView,
    },
    Panel {
        id: String,
    },
    Row {
        children: Vec<LayoutSlot>,
    },
    Column {
        children: Vec<LayoutSlot>,
    },
    Split {
        axis: Axis,
        fraction: f32,
        first: Box<Self>,
        second: Box<Self>,
    },
    Grid {
        columns: usize,
        children: Vec<Self>,
    },
    Tabs {
        pages: Vec<LayoutTab>,
    },
    /// Back to front. Only the top layer receives input.
    Stack {
        children: Vec<Self>,
    },
    Scroll {
        height: f32,
        child: Box<Self>,
    },
    Floating {
        title: String,
        size: [f32; 2],
        child: Box<Self>,
    },
    Menu {
        title: String,
        buttons: Vec<LayoutButton>,
    },
    /// A touch-scrollable strip of native buttons and owned commands.
    Bar {
        buttons: Vec<LayoutButton>,
    },
    Space,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutButton {
    pub title: String,
    pub target: LayoutTarget,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LayoutTarget {
    Tool { id: String },
    Command { id: String },
    Action { action: EditorAction },
    Navigate { page: EditorPage },
    Save,
    TogglePlayback,
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorPage {
    Inspector,
    Line,
    Clipboard,
    Selection,
    Bpm,
    Tools,
    Edit,
    Monitor,
    Settings,
    Grid,
    Help,
    History,
    AudioGuide,
    MultiLine,
    Preview,
    FullscreenPreview,
    Timeline,
    Sidebar,
    ChartProperties,
    Resources,
    Patterns,
    Versions,
    Video,
    Playtest,
}

impl From<NativeView> for LayoutNode {
    fn from(view: NativeView) -> Self {
        Self::Native { view }
    }
}

impl Default for EditorLayout {
    fn default() -> Self {
        use NativeView::*;
        Self {
            root: LayoutNode::Column {
                children: vec![
                    LayoutSlot::fixed(40., Header.into()),
                    LayoutSlot::fill(LayoutNode::Split {
                        axis: Axis::Horizontal,
                        fraction: 0.7,
                        first: Box::new(Timeline.into()),
                        second: Box::new(Sidebar.into()),
                    }),
                    LayoutSlot::fixed(64., Toolbar.into()),
                ],
            },
            shortcuts: Default::default(),
            portrait: None,
            palette: None,
        }
    }
}

impl LayoutNode {
    /// Direct children in display order, including inactive tabs.
    pub fn children(&self) -> Vec<&Self> {
        match self {
            Self::Row { children } | Self::Column { children } => {
                children.iter().map(|slot| &slot.child).collect()
            }
            Self::Split { first, second, .. } => vec![first, second],
            Self::Grid { children, .. } | Self::Stack { children } => children.iter().collect(),
            Self::Tabs { pages } => pages.iter().map(|page| &page.child).collect(),
            Self::Scroll { child, .. } | Self::Floating { child, .. } => vec![child],
            _ => Vec::new(),
        }
    }

    pub fn contains(&self, view: NativeView) -> bool {
        matches!(self, Self::Native{view:v} if *v==view)
            || self.children().iter().any(|child| child.contains(view))
    }

    /// Collapse empty branches while preserving the order of the surviving views.
    fn remove_view(&mut self, view: NativeView) -> bool {
        use LayoutNode::*;
        let empty = match self {
            Native { view: v } => *v == view,
            Row { children } | Column { children } => {
                children.retain_mut(|s| !s.child.remove_view(view));
                children.is_empty()
            }
            Split { first, second, .. } => {
                if first.remove_view(view) {
                    *self = *std::mem::replace(second, Box::new(Space));
                } else if second.remove_view(view) {
                    *self = *std::mem::replace(first, Box::new(Space));
                }
                false
            }
            Grid { columns, children } => {
                children.retain_mut(|n| !n.remove_view(view));
                *columns = (*columns).min(children.len());
                children.is_empty()
            }
            Stack { children } => {
                children.retain_mut(|n| !n.remove_view(view));
                children.is_empty()
            }
            Tabs { pages } => {
                pages.retain_mut(|p| !p.child.remove_view(view));
                pages.is_empty()
            }
            Floating { child, .. } | Scroll { child, .. } => child.remove_view(view),
            _ => false,
        };
        if empty {
            *self = Space
        }
        empty
    }

    pub fn hide(&mut self, view: NativeView) {
        self.remove_view(view);
    }

    /// Dock a native view against the outer edge, relocating its existing instance.
    pub fn dock(&mut self, view: NativeView, side: DockSide, size: f32) {
        self.hide(view);
        let mut children = vec![
            LayoutSlot::fixed(size, view.into()),
            LayoutSlot::fill(std::mem::replace(self, Self::Space)),
        ];
        if matches!(side, DockSide::Right | DockSide::Bottom) {
            children.reverse();
        }
        *self = match side {
            DockSide::Left | DockSide::Right => Self::Row { children },
            DockSide::Top | DockSide::Bottom => Self::Column { children },
        }
    }

    fn validate_tree(
        &self,
        owned: &[Contribution],
        targets: &mut Vec<LayoutTarget>,
        access: &mut BTreeSet<crate::Capability>,
    ) -> Result<(), String> {
        let mut views = BTreeSet::new();
        let mut panels = BTreeSet::new();
        let mut pending = vec![(self, 1)];
        let mut count = 0;
        let size = |n: &f32| (16.0..=8192.).contains(n);
        let label = |s: &str| !s.trim().is_empty() && s.len() <= 256;
        while let Some((node, depth)) = pending.pop() {
            count += 1;
            if count > 128 || depth > 12 {
                return Err("Layout exceeds 128 nodes or 12 levels".into());
            }
            use LayoutNode::*;
            let valid = match node {
                Native { view } => views.insert(*view),
                Surface { id } | Panel { id } => {
                    if matches!(node, Surface { .. }) {
                        access.insert(crate::Capability::Input);
                    }
                    panels.insert(id)
                        && owned.iter().any(|entry| {
                            matches!(entry, Contribution::Panel {
                            id: registered, location: PanelLocation::Window, ..
                        } if registered == id)
                        })
                }
                Row { children } | Column { children } => {
                    (1..=64).contains(&children.len())
                        && children
                            .iter()
                            .all(|slot| slot.size.as_ref().is_none_or(size))
                }
                Split { fraction, .. } => (0.05..=0.95).contains(fraction),
                Grid { columns, children } => {
                    (1..=children.len()).contains(columns) && children.len() <= 64
                }
                Stack { children } => (1..=64).contains(&children.len()),
                Tabs { pages } => {
                    (1..=32).contains(&pages.len()) && pages.iter().all(|page| label(&page.title))
                }
                Scroll { height, .. } => size(height),
                Floating {
                    title,
                    size: dimensions,
                    ..
                } => label(title) && dimensions.iter().all(size),
                Bar { buttons } | Menu { buttons, .. } => {
                    if matches!(node, Menu { title, .. } if !label(title)) {
                        return Err("Invalid menu title".into());
                    }
                    if !(1..=64).contains(&buttons.len()) || targets.len() + buttons.len() > 512 {
                        return Err("Layout button limit exceeded".into());
                    }
                    for button in buttons {
                        if !label(&button.title) {
                            return Err("Invalid button title".into());
                        }
                        match &button.target {
                            LayoutTarget::Tool { id }
                                if !owned.iter().any(
                                    |c| matches!(c,Contribution::Tool{id:key,..} if key==id),
                                ) =>
                            {
                                return Err("Unknown layout tool".into());
                            }
                            LayoutTarget::Command { id } => check_command(owned, id)?,
                            LayoutTarget::Action { action } => action.validate()?,
                            _ => {}
                        }
                        targets.push(button.target.clone());
                    }
                    true
                }
                Space => true,
            };
            if !valid {
                return Err(
                    "Invalid layout dimensions, duplicate view or unowned component".into(),
                );
            }
            pending.extend(node.children().into_iter().map(|child| (child, depth + 1)));
        }
        Ok(())
    }
}

fn check_command(owned: &[Contribution], id: &str) -> Result<(), String> {
    if owned
        .iter()
        .any(|c| matches!(c,Contribution::Command{id:c,..} if c==id))
    {
        Ok(())
    } else {
        Err("Layout command is not owned by this plugin".into())
    }
}

pub const ON_EDITOR_MOUNTED: &str = "host.editor.mounted";
pub const ON_EDITOR_UNMOUNTED: &str = "host.editor.unmounted";
impl EditorLayout {
    pub fn validate(&self, owned: &[Contribution]) -> Result<(), String> {
        self.required_access(owned).map(|_| ())
    }

    pub fn required_access(
        &self,
        owned: &[Contribution],
    ) -> Result<BTreeSet<crate::Capability>, String> {
        use crate::Capability;
        let mut access = BTreeSet::from([Capability::Ui, Capability::Layout]);
        let mut targets = vec![];
        if self.shortcuts.len() > 64 {
            return Err("Layout supports at most 64 shortcuts".into());
        }
        let mut keys = BTreeSet::new();
        for (key, id) in &self.shortcuts {
            if key.is_empty()
                || key.len() > 64
                || !key.is_ascii()
                || key.eq_ignore_ascii_case("Escape")
                || !keys.insert(key.to_ascii_lowercase())
            {
                return Err("Invalid, reserved or duplicate layout shortcut".into());
            }
            check_command(owned, id)?;
        }
        for root in std::iter::once(&self.root).chain(&self.portrait) {
            root.validate_tree(owned, &mut targets, &mut access)?;
        }
        for target in targets {
            match target {
                LayoutTarget::Tool { .. } => {
                    access.insert(Capability::Input);
                }
                LayoutTarget::Action { action } => {
                    access.insert(Capability::EditorControl);
                    if action.edits_document() {
                        access.insert(Capability::DocumentEdit);
                    }
                    if action == EditorAction::Copy {
                        access.insert(Capability::DocumentRead);
                    }
                }
                LayoutTarget::Save
                | LayoutTarget::TogglePlayback
                | LayoutTarget::Navigate { .. } => {
                    access.insert(Capability::EditorControl);
                }
                _ => {}
            }
        }
        Ok(access)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn docking_replaces_views_and_privileged_buttons_need_access() {
        use crate::Capability;
        let mut layout = EditorLayout::default();
        for view in NativeView::ALL {
            let value = serde_json::to_value(view).unwrap();
            assert_eq!(view.id(), format!("editor.{}", value.as_str().unwrap()));
        }
        layout.root.hide(NativeView::Header);
        layout.root.dock(NativeView::Sidebar, DockSide::Left, 256.);
        layout.root.dock(NativeView::Toolbar, DockSide::Top, 64.);
        assert!(!layout.root.contains(NativeView::Header));
        assert!(layout.root.contains(NativeView::Timeline));
        layout.validate(&[]).unwrap();
        layout.portrait = Some(LayoutNode::Bar {
            buttons: vec![LayoutButton {
                title: "Undo".into(),
                target: LayoutTarget::Action {
                    action: EditorAction::Undo,
                },
            }],
        });
        let access = layout.required_access(&[]).unwrap();
        assert!(access.contains(&Capability::DocumentEdit));
        assert!(access.contains(&Capability::EditorControl));
        layout.shortcuts.insert("Escape".into(), "hidden".into());
        assert!(layout.validate(&[]).is_err());
    }

    #[test]
    fn surfaces_and_tools_check_ownership_on_both_orientations() {
        let mut layout = EditorLayout {
            root: LayoutNode::Surface {
                id: "surface".into(),
            },
            ..Default::default()
        };
        let mut owned = vec![Contribution::Panel {
            id: "surface".into(),
            title: "Surface".into(),
            location: PanelLocation::Window,
            snapshot: false,
        }];
        assert!(layout.validate(&[]).is_err());
        assert!(
            layout
                .required_access(&owned)
                .unwrap()
                .contains(&crate::Capability::Input)
        );
        layout.portrait = Some(LayoutNode::Bar {
            buttons: vec![LayoutButton {
                title: "Brush".into(),
                target: LayoutTarget::Tool { id: "brush".into() },
            }],
        });
        assert!(layout.validate(&owned).is_err());
        owned.push(Contribution::Tool {
            id: "brush".into(),
            title: "Brush".into(),
            surfaces: crate::default_input_surfaces(),
            buttons: crate::default_input_buttons(),
            gesture: Default::default(),
        });
        layout.validate(&owned).unwrap();
    }
    #[test]
    fn layout_validation_includes_hidden_and_portrait_views() {
        let mut layout = EditorLayout::default();
        assert_eq!(
            serde_json::from_value::<EditorLayout>(serde_json::to_value(&layout).unwrap()).unwrap(),
            layout
        );
        layout.validate(&[]).unwrap();
        layout.portrait = Some(LayoutNode::Tabs {
            pages: vec![LayoutTab {
                title: "Panel".into(),
                child: LayoutNode::Panel { id: "other".into() },
            }],
        });
        assert!(layout.validate(&[]).is_err());
        layout.portrait = Some(LayoutNode::Grid {
            columns: 1,
            children: vec![NativeView::Timeline.into(); 2],
        });
        assert!(layout.validate(&[]).is_err());
        let mut child = LayoutNode::Space;
        for _ in 0..12 {
            child = LayoutNode::Scroll {
                height: 200.,
                child: Box::new(child),
            }
        }
        layout.portrait = Some(child);
        assert!(layout.validate(&[]).is_err());
    }
}
