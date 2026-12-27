//! Compose once per change. A release always rebuilds from the native tree.
use super::*;
use phistudio_sdk::{ButtonLocation, UiContent, UiEdit, UiPatch, UiPlacement, UiTree};
use std::sync::Arc;

pub(crate) struct Composition {
    pub tree: Arc<UiTree>,
    patches: BTreeMap<String, (Origin, UiPatch)>,
    origins: Vec<Origin>,
    dirty: bool,
    pub(crate) original: bool,
    pub frame: phistudio_sdk::UiFrame,
    moves: UiPatch,
    pub(super) draft: UiPatch,
    dragging: Option<String>,
    drag_groups: BTreeMap<String, usize>,
    pub(super) assets: BTreeMap<String, phistudio_plugins::UiAsset>,
    pub icons: BTreeMap<String, egui::TextureHandle>,
    fonts: BTreeMap<String, egui::FontData>,
}
impl Default for Composition {
    fn default() -> Self {
        Self {
            tree: Arc::new(UiTree::editor()),
            patches: BTreeMap::new(),
            origins: Vec::new(),
            dirty: false,
            original: false,
            frame: Default::default(),
            moves: Default::default(),
            draft: Default::default(),
            dragging: None,
            drag_groups: BTreeMap::new(),
            assets: Default::default(),
            icons: Default::default(),
            fonts: Default::default(),
        }
    }
}

impl Composition {
    pub(super) fn replace(&mut self, origin: Origin, patch: UiPatch) {
        self.moves.edits.clear();
        self.dirty = true;
        if patch.edits.is_empty() {
            self.patches.remove(&origin.plugin);
        } else {
            self.patches.insert(origin.plugin.clone(), (origin, patch));
        }
    }

    pub(crate) fn refresh_layout(&mut self) {
        self.dirty = true;
    }
    pub(super) fn set_draft(&mut self, patch: UiPatch) {
        self.original = false;
        self.draft = patch;
        self.dirty = true;
    }
    pub(crate) fn restore(&mut self) -> bool {
        if self.patches.is_empty() && self.draft.edits.is_empty() {
            return false;
        }
        self.patches.clear();
        self.draft.edits.clear();
        self.moves.edits.clear();
        self.dirty = true;
        true
    }

    pub(super) fn refresh(&mut self, registry: &Registry, runtime: Option<&Runtime>) {
        let current = |owner: &Origin| runtime.is_some_and(|r| r.is_current(owner));
        let active = || {
            registry
                .plugins
                .iter()
                .filter_map(|p| p.origin.as_ref().filter(|o| current(o)))
        };
        if !self.dirty && self.origins.iter().eq(active()) {
            return;
        }
        if !self.origins.iter().eq(active()) {
            self.moves.edits.clear();
            self.dragging = None;
        }
        self.origins = active().cloned().collect();
        self.patches.retain(|_, (owner, _)| current(owner));
        let mut tree = UiTree::editor();
        let mut buttons = vec![];
        for info in &registry.plugins {
            if let Some(origin) = &info.origin
                && current(origin)
                && let Some(list) = info.editor_buttons()
            {
                buttons.extend(list.iter().map(|b| (&origin.plugin, b)));
            }
        }
        buttons.sort_by_key(|(_, b)| b.order);
        for (plugin, button) in buttons {
            use ButtonLocation::*;
            let at = match button.location {
                SidebarBeforePreview => UiPlacement::Before("editor.sidebar.before-preview".into()),
                SidebarAfterPreview => UiPlacement::Before("editor.sidebar.after-preview".into()),
                ToolbarBeforeTools => UiPlacement::Before("editor.toolbar.before-tools".into()),
                ToolbarAfterTools => UiPlacement::Before("editor.toolbar.after-tools".into()),
                Inspector => UiPlacement::Before("editor.inspector.plugins".into()),
                Tools => UiPlacement::Before("editor.tools.plugins".into()),
                File => UiPlacement::Last("editor.file".into()),
                Windows => UiPlacement::Last("editor.windows".into()),
            };
            tree.apply(
                plugin,
                &UiPatch {
                    priority: 0,
                    edits: vec![UiEdit::Insert {
                        id: button.id.clone(),
                        at,
                        content: UiContent::Button {
                            title: button.title.clone(),
                            target: button.target.clone(),
                        },
                    }],
                },
            );
        }
        let mut patches: Vec<_> = self.patches.values().collect();
        patches.sort_by_key(|(_, patch)| patch.priority);
        for (origin, patch) in patches {
            tree.apply(&origin.plugin, patch);
        }
        tree.apply("session", &self.moves);
        if self.original {
            tree = UiTree::editor();
        } else {
            tree.apply("devtools", &self.draft);
        }
        // A single highlighted control has no drop target. Keep its original
        // layout and let scroll gestures pass through until it has a peer.
        self.drag_groups.clear();
        for node in tree.children.values().flatten() {
            if let Some(group) = &node.style.drag_group
                && node.style.hidden != Some(true)
                && node.style.disabled != Some(true)
            {
                *self.drag_groups.entry(group.clone()).or_default() += 1;
            }
        }
        self.tree = Arc::new(tree);
        self.dirty = false;
    }
}

impl Composition {
    pub fn record(&mut self, parent: &str, id: &str, rect: egui::Rect, enabled: bool) {
        if rect.is_positive() && rect.is_finite() {
            self.frame.nodes.push(phistudio_sdk::UiBounds {
                id: id.into(),
                parent: parent.into(),
                rect: [rect.left(), rect.top(), rect.width(), rect.height()],
                enabled,
            });
        }
    }

    pub fn begin_frame(&mut self, ctx: &egui::Context, canceled: bool) {
        if canceled {
            self.dragging = None;
        }
        if let Some(id) = &self.dragging {
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                    self.drop_node(id.clone(), pos);
                    ctx.request_repaint();
                }
                self.dragging = None;
            } else if !ctx.input(|i| i.pointer.any_down()) {
                self.dragging = None;
            }
        }
        self.frame.nodes.clear();
        self.frame.viewport = ctx.viewport_rect().size().into();
        self.frame.pixels_per_point = ctx.pixels_per_point();
        self.sync_assets(ctx);
    }

    pub fn handle(&mut self, ui: &mut egui::Ui, id: &str, group: &str) {
        if !ui.is_enabled() || self.drag_groups.get(group).copied().unwrap_or_default() < 2 {
            return;
        }
        let response = crate::theme::rows::drag_grip(ui);
        crate::scroll::reserve(ui, response.rect.intersect(ui.clip_rect()));
        if response.drag_started() {
            self.dragging = Some(id.into());
        }
        if response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            ui.ctx().debug_painter().text(
                p,
                egui::Align2::CENTER_BOTTOM,
                id,
                egui::FontId::proportional(14.),
                egui::Color32::WHITE,
            );
        }
    }

    fn drop_node(&mut self, id: String, pos: egui::Pos2) {
        let Some(group) = self.tree.get(&id).and_then(|n| n.style.drag_group.as_ref()) else {
            return;
        };
        let Some(target) = self
            .frame
            .nodes
            .iter()
            .filter(|n| {
                n.enabled
                    && n.id != id
                    && bounds(n).contains(pos)
                    && self
                        .tree
                        .get(&n.id)
                        .and_then(|t| t.style.drag_group.as_ref())
                        == Some(group)
            })
            .min_by(|a, b| bounds(a).area().total_cmp(&bounds(b).area()))
        else {
            return;
        };
        let rect = bounds(target);
        let before = if rect.width() >= rect.height() {
            pos.x < rect.center().x
        } else {
            pos.y < rect.center().y
        };
        let at = if before {
            UiPlacement::Before(target.id.clone())
        } else {
            UiPlacement::After(target.id.clone())
        };
        if self.moves.edits.len() < 256 {
            self.moves.edits.push(UiEdit::Move { id, at });
            self.dirty = true;
        }
    }

    fn sync_assets(&mut self, ctx: &egui::Context) {
        if self.assets.is_empty() && self.icons.is_empty() && self.fonts.is_empty() {
            return;
        }
        let used = |path: &str| {
            self.tree.children.values().flatten().any(|n| {
                n.style.icon.as_deref() == Some(path) || n.style.font.as_deref() == Some(path)
            })
        };
        let old = self.fonts.len();
        self.fonts.retain(|k, _| used(k));
        self.icons.retain(|k, _| used(k));
        let mut changed = old != self.fonts.len();
        for (key, asset) in std::mem::take(&mut self.assets) {
            if !used(&key) {
                continue;
            }
            match asset {
                phistudio_plugins::UiAsset::Icon(size, data) => {
                    let image = egui::ColorImage::from_rgba_unmultiplied(size, &data);
                    self.icons.insert(
                        key.clone(),
                        ctx.load_texture(key, image, egui::TextureOptions::LINEAR),
                    );
                }
                phistudio_plugins::UiAsset::Font(data) => {
                    self.fonts.insert(key, egui::FontData::from_owned(data));
                    changed = true;
                }
            }
        }
        if changed {
            let mut defs = crate::fonts::definitions();
            for (key, data) in &self.fonts {
                defs.font_data.insert(key.clone(), data.clone().into());
                let mut family = defs.families[&egui::FontFamily::Proportional].clone();
                family.insert(0, key.clone());
                defs.families
                    .insert(egui::FontFamily::Name(key.clone().into()), family);
            }
            ctx.set_fonts(defs);
            ctx.request_repaint();
        }
    }
}

pub(super) fn bounds(n: &phistudio_sdk::UiBounds) -> egui::Rect {
    let [x, y, w, h] = n.rect;
    egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_highlight_reserves_no_space_and_shared_grips_are_font_independent() {
        let ctx = egui::Context::default();
        let mut state = Composition::default();
        for (peer_hidden, peer_disabled, expected) in
            [(false, false, 6), (true, false, 0), (false, true, 0)]
        {
            let edits = ["editor.file.projects", "editor.file.import"]
                .into_iter()
                .enumerate()
                .map(|(i, id)| UiEdit::Style {
                    id: id.into(),
                    style: phistudio_sdk::UiStyle {
                        drag_group: Some("example".into()),
                        hidden: Some(i == 1 && peer_hidden),
                        disabled: Some(i == 1 && peer_disabled),
                        ..Default::default()
                    },
                })
                .collect();
            state.set_draft(UiPatch { priority: 0, edits });
            state.refresh(&Registry::default(), None);
            let output = crate::gui::run_headless(ctx.clone(), Default::default(), |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins().show(root, |ui| {
                        let start = ui.cursor();
                        state.handle(ui, "editor.file.projects", "example");
                        assert_eq!(start == ui.cursor(), expected == 0);
                    })
                });
            });
            assert!(
                !output
                    .shapes
                    .iter()
                    .any(|s| matches!(s.shape, egui::Shape::Text(_)))
            );
            assert_eq!(
                output
                    .shapes
                    .iter()
                    .filter(|s| matches!(s.shape, egui::Shape::Circle(_)))
                    .count(),
                expected
            );
        }
    }

    #[test]
    fn drop_only_targets_visible_members_of_same_group() {
        let mut state = Composition::default();
        let source = "editor.toolbar.tools";
        let target = "editor.sidebar.preview";
        let edits = [source, target]
            .into_iter()
            .map(|id| UiEdit::Style {
                id: id.into(),
                style: phistudio_sdk::UiStyle {
                    drag_group: Some("group".into()),
                    ..Default::default()
                },
            })
            .collect();
        Arc::make_mut(&mut state.tree).apply("test", &UiPatch { priority: 0, edits });
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(60., 30.));
        state.record("editor.sidebar", target, rect, false);
        state.drop_node(source.into(), rect.center());
        assert!(state.moves.edits.is_empty());
        state.record("editor.sidebar", target, rect, true);
        state.drop_node(source.into(), rect.center());
        state.refresh(&Registry::default(), None);
        assert!(
            state.tree.children["editor.sidebar"]
                .windows(2)
                .any(|p| p[0].id == target && p[1].id == source)
        );
    }
}
