use super::*;
use designer::reference;
use phistudio_sdk::{UiBounds, UiContent, UiTree};

fn hit(c: &tree::Composition, pos: egui::Pos2) -> Option<&UiBounds> {
    c.frame
        .nodes
        .iter()
        .filter(|n| tree::bounds(n).contains(pos))
        .min_by(|a, b| tree::bounds(a).area().total_cmp(&tree::bounds(b).area()))
}
fn drop_at(tree: &UiTree, n: &UiBounds, pos: egui::Pos2) -> (UiPlacement, egui::Rect) {
    let r = tree::bounds(n);
    let id = reference(&n.id);
    let horizontal = matches!(
        n.parent.as_str(),
        "editor.header" | "editor.toolbar" | "editor.navigation" | "editor.status" | "editor.menus"
    ) || matches!(
        tree.get(&n.parent).map(|p| &p.content),
        Some(UiContent::Group {
            axis: phistudio_sdk::Axis::Horizontal
        })
    );
    if tree.children.contains_key(&n.id) && r.shrink(6.).contains(pos) {
        return (UiPlacement::Last(id), r);
    }
    let before = if horizontal {
        pos.x < r.center().x
    } else {
        pos.y < r.center().y
    };
    let mut line = r;
    if horizontal {
        let x = if before { r.left() } else { r.right() };
        line.min.x = x - 1.;
        line.max.x = x + 1.;
    } else {
        let y = if before { r.top() } else { r.bottom() };
        line.min.y = y - 1.;
        line.max.y = y + 1.;
    }
    (
        if before {
            UiPlacement::Before(id)
        } else {
            UiPlacement::After(id)
        },
        line,
    )
}

impl DevTools {
    pub(super) fn drag_input(&mut self, ctx: &egui::Context, c: &mut tree::Composition) {
        let events = ctx.input_mut(|i| {
            let mut events = vec![];
            i.pointer = Default::default();
            i.events.retain(|e| match e {
                egui::Event::PointerButton { pos, pressed, .. } => {
                    events.push((*pos, Some(*pressed)));
                    false
                }
                egui::Event::PointerMoved(pos) => {
                    events.push((*pos, None));
                    false
                }
                egui::Event::Touch { .. } => false,
                _ => true,
            });
            events
        });
        for (pos, press) in events {
            if press == Some(true) {
                self.drag = hit(c, pos).map(|n| (n.id.clone(), pos));
            } else if let Some((_, p)) = &mut self.drag {
                *p = pos;
            }
            if press == Some(false) {
                if let Some((id, _)) = self.drag.take()
                    && let Some(n) = hit(c, pos)
                    && n.id != id
                {
                    let (at, _) = drop_at(&c.tree, n, pos);
                    self.select(id.clone());
                    self.relocate(c, &id, at);
                }
                self.picking = false;
                self.arranging = false;
                return;
            }
        }
        if let Some((id, pos)) = &self.drag {
            let painter = ctx.debug_painter();
            for n in &c.frame.nodes {
                if &n.id == id || c.tree.children.contains_key(&n.id) {
                    painter.rect_stroke(
                        tree::bounds(n),
                        2.,
                        (1., theme::accent()),
                        egui::StrokeKind::Middle,
                    );
                }
            }
            if let Some(n) = hit(c, *pos)
                && &n.id != id
            {
                let (_, r) = drop_at(&c.tree, n, *pos);
                painter.rect_filled(r, 0., theme::accent().linear_multiply(0.6));
            }
        }
    }

    fn relocate(&mut self, c: &mut tree::Composition, id: &str, at: UiPlacement) {
        let edit = UiEdit::Move {
            id: reference(id),
            at,
        };
        let mut test = (*c.tree).clone();
        test.skipped.clear();
        test.apply(
            "devtools",
            &UiPatch {
                priority: 0,
                edits: vec![edit.clone()],
            },
        );
        if let Some(e) = test.skipped.pop() {
            self.error = e;
        } else {
            self.add(c, edit);
        }
    }

    pub(super) fn position_editor(
        &mut self,
        ui: &mut egui::Ui,
        c: &mut tree::Composition,
        id: &str,
    ) {
        egui::CollapsingHeader::new(tr("Position"))
            .id_salt(("place", id))
            .show(ui, |ui| {
                if self.placement.parent.is_empty() {
                    self.placement.parent = c
                        .tree
                        .children
                        .iter()
                        .find(|(_, ns)| ns.iter().any(|n| n.id == id))
                        .map(|(k, _)| k.clone())
                        .unwrap_or_default();
                }
                let at = self.placement.placement(ui, &c.tree);
                if rows::enabled_row(ui, "Move", at.is_some()).clicked()
                    && let Some(at) = at
                {
                    self.relocate(c, id, at);
                }
            });
        let key = reference(id);
        let local = key.starts_with('@');
        if rows::row(ui, if local { "Delete" } else { "Restore element" }).clicked() {
            let mut patch = c.draft.clone();
            remove_edits(&mut patch, &key);
            self.apply(c, patch);
            if local {
                self.select(String::new());
            }
        }
    }

    pub(super) fn hierarchy(&mut self, ui: &mut egui::Ui, t: &UiTree, query: &str) {
        for root in t.children.keys().filter(|k| !k.starts_with("plugin:")) {
            if !matches_branch(t, root, query) {
                continue;
            }
            egui::CollapsingHeader::new(root)
                .id_salt(("dev", root, !query.is_empty()))
                .default_open(!query.is_empty())
                .show(ui, |ui| {
                    self.branch(ui, t, root, query);
                });
        }
    }
    fn branch(&mut self, ui: &mut egui::Ui, t: &UiTree, parent: &str, q: &str) {
        let Some(list) = t.children.get(parent) else {
            return;
        };
        let q = if parent.to_lowercase().contains(q) {
            ""
        } else {
            q
        };
        for node in list {
            let id = &node.id;
            if !matches_branch(t, id, q) {
                continue;
            }
            let key = id.rsplit(['.', '/']).next().unwrap_or(id);
            let name = node.style.title.as_deref().unwrap_or(key);
            let mut text = egui::RichText::new(name);
            if node.style.hidden == Some(true) {
                text = text.weak().strikethrough();
            }
            if ui
                .selectable_label(&self.selected == id, text)
                .on_hover_text(id)
                .clicked()
            {
                self.select(id.clone());
            }
            if t.children.contains_key(id) {
                ui.indent(id, |ui| self.branch(ui, t, id, q));
            }
        }
    }
}

fn matches_branch(t: &UiTree, id: &str, q: &str) -> bool {
    q.is_empty()
        || id.to_lowercase().contains(q)
        || t.get(id)
            .and_then(|n| n.style.title.as_ref())
            .is_some_and(|s| s.to_lowercase().contains(q))
        || t.children
            .get(id)
            .is_some_and(|ns| ns.iter().any(|n| matches_branch(t, &n.id, q)))
}

fn remove_edits(p: &mut UiPatch, key: &str) {
    let mut removed = vec![key.to_string()];
    p.edits.retain(|e| {
        let new_id = match e {
            UiEdit::Insert { id, .. } | UiEdit::Copy { id, .. } => Some(format!("@{id}")),
            _ => None,
        };
        let depends = |s: &String| s.starts_with('@') && removed.contains(s);
        let invalid = match e {
            UiEdit::Move { id, .. } | UiEdit::Style { id, .. } | UiEdit::Replace { id, .. } => {
                removed.contains(id)
            }
            UiEdit::Copy { source, .. } => depends(source),
            _ => false,
        } || match e {
            UiEdit::Move { at, .. } | UiEdit::Insert { at, .. } | UiEdit::Copy { at, .. } => {
                let (UiPlacement::After(a)
                | UiPlacement::Before(a)
                | UiPlacement::First(a)
                | UiPlacement::Last(a)) = at;
                depends(a)
            }
            _ => false,
        };
        if let Some(id) = new_id {
            if invalid {
                removed.push(id);
                return false;
            }
            return !removed.contains(&id);
        }
        !invalid
    });
}

#[test]
fn deleting_container_restores_moved_native_children() {
    let mut p:UiPatch=serde_json::from_str(r#"{"edits":[{"op":"insert","id":"menu","at":{"first":"editor.sidebar"},"content":{"kind":"menu","title":"Test"}},{"op":"move","id":"editor.toolbar.tools","at":{"last":"@menu"}}]}"#).unwrap();
    remove_edits(&mut p, "@menu");
    assert!(p.edits.is_empty());
}
