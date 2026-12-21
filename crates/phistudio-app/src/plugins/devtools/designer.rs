use super::*;
use phistudio_sdk::{Presentation, UiContent, UiNode};

pub(super) fn choice<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    key: &str,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    ui.label(tr(key));
    let before = current.clone();
    let value = options
        .iter()
        .find(|(v, _)| v == current)
        .map_or("…", |(_, s)| *s);
    egui::ComboBox::from_id_source(ui.next_auto_id())
        .width(ui.available_width())
        .selected_text(rows::combo(ui, tr(value)))
        .touch_show_ui(ui, |ui| {
            for (v, s) in options {
                ui.selectable_value(current, v.clone(), tr(s));
            }
        });
    *current != before
}

pub(super) fn reference(id: &str) -> String {
    id.strip_prefix("plugin:devtools/")
        .map_or_else(|| id.to_owned(), |s| format!("@{s}"))
}

impl DevTools {
    pub(super) fn presentation(
        &mut self,
        ui: &mut egui::Ui,
        c: &mut tree::Composition,
        node: &UiNode,
    ) {
        use Presentation::*;
        if !matches!(
            node.content,
            UiContent::Macro { .. } | UiContent::Button { .. } | UiContent::Native { .. }
        ) {
            return;
        }
        let mut kind = node.style.presentation.unwrap_or_default();
        if choice(
            ui,
            "Button type",
            &mut kind,
            &[
                (Auto, "Automatic"),
                (Original, "Original"),
                (Button, "Button"),
                (Sidebar, "Sidebar"),
                (Text, "Text"),
                (Icon, "Icon"),
                (IconText, "Icon and text"),
                (Toggle, "Toggle"),
                (MenuItem, "Menu item"),
                (Dropdown, "Dropdown"),
                (Round, "Round"),
            ],
        ) {
            self.add(
                c,
                UiEdit::Style {
                    id: reference(&node.id),
                    style: UiStyle {
                        presentation: Some(kind),
                        ..Default::default()
                    },
                },
            );
        }
    }
}
#[derive(Default)]
pub(super) struct Builder {
    kind: usize,
    gestures: phistudio_sdk::Gestures,
    columns: u8,
    points: f32,
    pub(super) source: String,
    name: String,
    pub(super) parent: String,
    anchor: String,
    place: usize,
}

pub(super) fn action(n: &UiNode) -> bool {
    matches!(
        n.content,
        UiContent::Macro { .. } | UiContent::Button { .. } | UiContent::Native { .. }
    )
}

fn ids(
    ui: &mut egui::Ui,
    key: &str,
    current: &mut String,
    tree: &phistudio_sdk::UiTree,
    items: impl Iterator<Item = String>,
) {
    let list = items
        .map(|id| {
            let caption = tree.get(&id).and_then(|n| {
                n.style.title.as_deref().or(match &n.content {
                    UiContent::Macro { title, .. }
                    | UiContent::Button { title, .. }
                    | UiContent::Menu { title } => Some(title.as_str()),
                    _ => None,
                })
            });
            let label = if let Some(title) = caption {
                format!("{} · {id}", tr(title))
            } else if let Some(key) = id.strip_prefix("editor.") {
                let name = key.rsplit('.').next().unwrap_or(key);
                let translated = match name {
                    "bpm" => tr("BPM"),
                    "tools" => tr("Tools"),
                    "event" => tr("+ Event"),
                    "box" => tr("Box"),
                    "play" => tr("Play"),
                    "monitor" => tr("Line monitor"),
                    "line" => tr("Line properties"),
                    "video" => tr("Export MP4…"),
                    "properties" => tr("Properties"),
                    "multi-line" => tr("Multiple lines"),
                    _ => {
                        let mut chars = name.chars();
                        let first = chars
                            .next()
                            .map(|x| x.to_ascii_uppercase())
                            .unwrap_or_default();
                        tr(format!("{first}{}", chars.as_str().replace('-', " ")))
                    }
                };
                format!("{translated} · {id}")
            } else {
                id.clone()
            };
            (id, label)
        })
        .collect::<Vec<_>>();
    choice(
        ui,
        key,
        current,
        &list
            .iter()
            .map(|(id, label)| (id.clone(), label.as_str()))
            .collect::<Vec<_>>(),
    );
}

impl Builder {
    pub(super) fn placement(
        &mut self,
        ui: &mut egui::Ui,
        tree: &phistudio_sdk::UiTree,
    ) -> Option<UiPlacement> {
        ids(
            ui,
            "Container",
            &mut self.parent,
            tree,
            tree.children
                .keys()
                .filter(|s| *s != "editor.overlay")
                .cloned(),
        );
        let children = tree.children.get(&self.parent)?;
        choice(
            ui,
            "Position",
            &mut self.place,
            &[(0, "Last"), (1, "First"), (2, "Before"), (3, "After")],
        );
        let parent = reference(&self.parent);
        if self.place == 0 {
            return Some(UiPlacement::Last(parent));
        }
        if self.place == 1 {
            return Some(UiPlacement::First(parent));
        }
        ids(
            ui,
            "Anchor",
            &mut self.anchor,
            tree,
            children.iter().map(|n| n.id.clone()),
        );
        if !children.iter().any(|n| n.id == self.anchor) {
            return None;
        }
        let anchor = reference(&self.anchor);
        Some(if self.place == 2 {
            UiPlacement::Before(anchor)
        } else {
            UiPlacement::After(anchor)
        })
    }
}
impl DevTools {
    pub(super) fn begin_create(&mut self, c: &tree::Composition, duplicate: bool) {
        let selected = &self.selected;
        let parent = c
            .tree
            .children
            .iter()
            .find(|(_, ns)| ns.iter().any(|n| &n.id == selected))
            .map(|(k, _)| k.clone());
        self.builder = Builder {
            source: if duplicate {
                selected.clone()
            } else {
                "editor.toolbar.tools".into()
            },
            parent: if c.tree.children.contains_key(selected) {
                selected.clone()
            } else {
                parent.unwrap_or_else(|| "editor.sidebar".into())
            },
            anchor: selected.clone(),
            place: if duplicate { 3 } else { 0 },
            ..Default::default()
        };
        self.tab = 5;
    }
    pub(super) fn create(&mut self, ui: &mut egui::Ui, c: &mut tree::Composition) {
        let b = &mut self.builder;
        choice(
            ui,
            "Type",
            &mut b.kind,
            &[
                (0, "Button"),
                (1, "Vertical list"),
                (2, "Horizontal row"),
                (3, "Menu"),
                (4, "Collapsible group"),
                (5, "Grid"),
                (6, "Tabs"),
                (7, "Floating window"),
                (8, "Toolbar"),
                (9, "Separator"),
                (10, "Text"),
                (11, "Space"),
                (12, "Macro"),
            ],
        );
        if b.kind == 5 {
            b.columns = b.columns.max(2);
            ui.add(egui::Slider::new(&mut b.columns, 2..=8).text(tr("Columns")));
        }
        if b.kind == 11 {
            ui.add(egui::Slider::new(&mut b.points, 0.0..=512.0).text("pt"));
        }
        if b.parent.is_empty() {
            b.parent = "editor.sidebar".into();
        }
        ui.add(
            egui::TextEdit::singleline(&mut b.name)
                .hint_text(tr("Name"))
                .desired_width(ui.available_width()),
        );
        if b.kind == 0 {
            ids(
                ui,
                "Action",
                &mut b.source,
                &c.tree,
                c.tree
                    .children
                    .values()
                    .flatten()
                    .filter(|n| action(n))
                    .map(|n| n.id.clone()),
            );
            if rows::row(ui, "Copy action from element").clicked() {
                self.picking = true;
            }
        }
        if b.kind == 12 {
            super::actions::editor(ui, &mut b.gestures, &self.commands);
        }
        let at = if b.kind == 7 {
            Some(UiPlacement::Last("editor.overlay".into()))
        } else {
            b.placement(ui, &c.tree)
        };
        let name = b.name.trim();
        let valid = match b.kind {
            0 => c.tree.get(&b.source).is_some_and(action),
            12 => !name.is_empty() && b.gestures.valid(),
            3 | 4 | 10 => !name.is_empty(),
            _ => true,
        };
        let [cancel, create] = rows::pair(ui, ("Cancel", true), ("Create", at.is_some() && valid));
        if cancel.clicked() {
            self.tab = 0;
        }
        if create.clicked()
            && let Some(at) = at
        {
            let mut patch = c.draft.clone();
            let id = (1..)
                .map(|i| format!("item{i}"))
                .find(|k| {
                    c.tree
                        .get(&phistudio_sdk::ui_node_id("devtools", k))
                        .is_none()
                })
                .unwrap();
            let full = phistudio_sdk::ui_node_id("devtools", &id);
            if b.kind == 0 {
                patch.edits.push(UiEdit::Copy {
                    id: id.clone(),
                    source: reference(&b.source),
                    at,
                });
            } else {
                use phistudio_sdk::Axis;
                let content = match b.kind {
                    12 => UiContent::Macro {
                        title: name.into(),
                        gestures: Box::new(b.gestures.clone()),
                    },
                    3 => UiContent::Menu { title: name.into() },
                    7 => UiContent::Overlay {
                        position: [0.15, 0.15],
                        width: 220.,
                    },
                    9 => UiContent::Separator,
                    10 => UiContent::Label { text: name.into() },
                    11 => UiContent::Space { points: b.points },
                    _ => UiContent::Group {
                        axis: if matches!(b.kind, 2 | 8) {
                            Axis::Horizontal
                        } else {
                            Axis::Vertical
                        },
                    },
                };
                patch.edits.push(UiEdit::Insert {
                    id: id.clone(),
                    at,
                    content,
                });
            }
            use phistudio_sdk::GroupLayout::*;
            let layout = match b.kind {
                1 => Some(List),
                2 => Some(Row),
                4 => Some(Collapse),
                5 => Some(Grid(b.columns)),
                6 => Some(Tabs),
                8 => Some(Strip),
                _ => None,
            };
            if layout.is_some() || !name.is_empty() {
                patch.edits.push(UiEdit::Style {
                    id: format!("@{id}"),
                    style: UiStyle {
                        layout,
                        title: (!name.is_empty()).then(|| name.into()),
                        ..Default::default()
                    },
                });
            }
            self.apply(c, patch);
            if self.error.is_empty() {
                self.tab = 0;
                self.select(full);
            }
        }
    }
}
