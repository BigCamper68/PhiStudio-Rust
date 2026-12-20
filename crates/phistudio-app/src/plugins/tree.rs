//! Compose once per change. A release always rebuilds from the native tree.
use super::*;
use phistudio_sdk::{ButtonLocation, UiContent, UiEdit, UiPatch, UiPlacement, UiTree};
use std::sync::Arc;

pub(crate) struct Composition {
    pub tree: Arc<UiTree>,
    patches: BTreeMap<String, (Origin, UiPatch)>,
    origins: Vec<Origin>,
    dirty: bool,
}
impl Default for Composition {
    fn default() -> Self {
        Self {
            tree: Arc::new(UiTree::editor()),
            patches: BTreeMap::new(),
            origins: Vec::new(),
            dirty: false,
        }
    }
}

impl Composition {
    pub(super) fn replace(&mut self, origin: Origin, patch: UiPatch) {
        self.dirty = true;
        if patch.edits.is_empty() {
            self.patches.remove(&origin.plugin);
        } else {
            self.patches.insert(origin.plugin.clone(), (origin, patch));
        }
    }

    pub(crate) fn restore(&mut self) -> bool {
        if self.patches.is_empty() {
            return false;
        }
        self.patches.clear();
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
        self.tree = Arc::new(tree);
        self.dirty = false;
    }
}
