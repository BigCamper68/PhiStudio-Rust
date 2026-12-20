use phistudio_sdk::*;

struct Explorer {
    tree: UiTree,
    parent: String,
    selected: String,
    edits: Vec<UiEdit>,
    caption: String,
}

fn button(id: &str, title: &str) -> Widget {
    Widget::Button {
        id: id.into(),
        text: title.into(),
        enabled: true,
    }
}

fn inspect(context: &EditorContext) -> Effect {
    Effect::Call {
        call: ServiceCall {
            request_id: "inspect".into(),
            service: ServiceRef {
                provider: "host".into(),
                id: "editor".into(),
                version: VersionReq::STAR,
            },
            method: "ui_tree_v2".into(),
            arguments: serde_json::json!({ "version": context.version }),
        },
    }
}

impl Explorer {
    fn panel(&mut self) -> Effect {
        let mut widgets = vec![Widget::ActionRow {
            children: vec![
                button("refresh", "Refresh tree"),
                button("reset", "Reset my edits"),
            ],
        }];
        let parents = self
            .tree
            .children
            .iter()
            .filter(|(_, list)| !list.is_empty())
            .map(|(key, _)| (key.clone(), key.clone()))
            .collect::<Vec<_>>();
        if !parents.is_empty() {
            if !parents.iter().any(|(id, _)| id == &self.parent) {
                self.parent = parents[0].0.clone();
            }
            let nodes = &self.tree.children[&self.parent];
            if !nodes.iter().any(|n| n.id == self.selected) {
                self.selected = nodes[0].id.clone();
            }
            widgets.push(Widget::Choice {
                id: "region".into(),
                text: "Container".into(),
                value: self.parent.clone(),
                options: parents,
            });
            widgets.push(Widget::Choice {
                id: "node".into(),
                text: "Node ID".into(),
                value: self.selected.clone(),
                options: nodes.iter().map(|n| (n.id.clone(), n.id.clone())).collect(),
            });
            let node = nodes
                .iter()
                .find(|n| n.id == self.selected)
                .unwrap_or(&nodes[0]);
            widgets.push(Widget::Label {
                text: node.owner.clone().unwrap_or_else(|| "PhiStudio".into()),
            });
            widgets.push(Widget::ActionRow {
                children: vec![
                    button("highlight", "Highlight"),
                    button(
                        "visibility",
                        if node.style.hidden == Some(true) {
                            "Show"
                        } else {
                            "Hide"
                        },
                    ),
                ],
            });
            if !matches!(node.content, UiContent::Section | UiContent::Overlay { .. }) {
                widgets.push(Widget::ActionRow {
                    children: vec![
                        button("sidebar", "Below Preview"),
                        button("toolbar", "Start of toolbar"),
                    ],
                });
                widgets.push(Widget::ActionRow {
                    children: vec![button("float", "Float")],
                });
            }
            if matches!(
                node.content,
                UiContent::Native { .. }
                    | UiContent::Button { .. }
                    | UiContent::Menu { .. }
                    | UiContent::Label { .. }
            ) {
                widgets.push(Widget::Text {
                    id: "caption".into(),
                    text: "New caption".into(),
                    value: self.caption.clone(),
                });
                widgets.push(Widget::ActionRow {
                    children: vec![button("rename", "Rename")],
                });
            }
            for message in self.tree.skipped.iter().take(6) {
                widgets.push(Widget::Label {
                    text: message.clone(),
                });
            }
        }
        Effect::Panel {
            id: "tree".into(),
            widgets,
        }
    }
}

impl Plugin for Explorer {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut response = Response::default();
        match request {
            Request::Activate { .. } => {
                response.contributions = vec![
                    Contribution::Translations {
                        locales: serde_json::from_str(include_str!("../locales.json"))
                            .map_err(|e| e.to_string())?,
                    },
                    Contribution::Panel {
                        id: "tree".into(),
                        title: "UI Explorer".into(),
                        location: PanelLocation::Window,
                        snapshot: false,
                    },
                    Contribution::Buttons {
                        buttons: vec![EditorButton {
                            id: "open".into(),
                            title: "UI Explorer".into(),
                            location: ButtonLocation::Windows,
                            order: 0,
                            target: ButtonTarget::Panel { id: "tree".into() },
                        }],
                    },
                ];
                response.effects.push(self.panel());
            }
            Request::Ui { event, context } => {
                let id = self.selected.clone();
                let mut apply = true;
                match event.widget.as_str() {
                    "region" | "node" => {
                        if let Some(value) = event.value.as_str() {
                            self.caption.clear();
                            if event.widget == "region" {
                                self.parent = value.into();
                            } else {
                                self.selected = value.into();
                            }
                        }
                        response.effects.push(self.panel());
                        return Ok(response);
                    }
                    "caption" => {
                        self.caption = event.value.as_str().unwrap_or_default().into();
                        return Ok(response);
                    }
                    "refresh" => apply = false,
                    "reset" => self.edits.clear(),
                    _ if self.edits.len() >= 128 => {
                        response.effects.push(Effect::Notify {
                            message: "Reset edits before adding more".into(),
                        });
                        return Ok(response);
                    }
                    "float" => {
                        let local = "palette";
                        if !self
                            .edits
                            .iter()
                            .any(|e| matches!(e, UiEdit::Insert { id, .. } if id == local))
                        {
                            if self.edits.len() > 126 {
                                response.effects.push(Effect::Notify {
                                    message: "Reset edits before adding more".into(),
                                });
                                return Ok(response);
                            }
                            self.edits.push(UiEdit::Insert {
                                id: local.into(),
                                at: UiPlacement::Last("editor.overlay".into()),
                                content: UiContent::Overlay {
                                    position: [0.08, 0.2],
                                    width: 168.,
                                },
                            });
                        }
                        self.edits.push(UiEdit::Move {
                            id,
                            at: UiPlacement::Last("@palette".into()),
                        });
                    }
                    "rename" => {
                        let text = self.caption.trim();
                        if text.is_empty() || text.len() > 256 || text.chars().any(char::is_control)
                        {
                            response.effects.push(Effect::Notify {
                                message: "Enter a short single-line caption".into(),
                            });
                            return Ok(response);
                        }
                        self.edits.push(UiEdit::Style {
                            id,
                            style: UiStyle {
                                title: Some(text.into()),
                                ..Default::default()
                            },
                        });
                    }
                    "highlight" => self.edits.push(UiEdit::Style {
                        id,
                        style: UiStyle {
                            color: Some([82, 230, 210, 255]),
                            font_size: Some(16.),
                            animation: Some(UiAnimation::Pulse {
                                seconds: 1.6,
                                minimum: 0.6,
                            }),
                            rounding: Some(6.),
                            padding: Some([6., 3.]),
                            drag_group: Some("explorer".into()),
                            ..Default::default()
                        },
                    }),
                    "visibility" => {
                        let hidden = self
                            .tree
                            .get(&id)
                            .is_some_and(|node| node.style.hidden == Some(true));
                        self.edits.push(UiEdit::Style {
                            id,
                            style: UiStyle {
                                hidden: Some(!hidden),
                                ..Default::default()
                            },
                        });
                    }
                    "sidebar" => self.edits.push(UiEdit::Move {
                        id,
                        at: UiPlacement::After("editor.sidebar.preview".into()),
                    }),
                    "toolbar" => self.edits.push(UiEdit::Move {
                        id,
                        at: UiPlacement::First("editor.toolbar".into()),
                    }),
                    _ => return Ok(response),
                }
                if apply {
                    response.effects.push(Effect::UiPatch {
                        version: Some(context.version),
                        patch: UiPatch {
                            priority: 100,
                            edits: self.edits.clone(),
                        },
                    });
                }
                response.effects.push(inspect(context));
            }
            Request::ServiceResult { reply, .. } => match &reply.outcome {
                ServiceOutcome::Success { value } => {
                    self.tree = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
                    if let Some((parent, _)) = self
                        .tree
                        .children
                        .iter()
                        .find(|(_, nodes)| nodes.iter().any(|n| n.id == self.selected))
                    {
                        self.parent = parent.clone();
                    }
                    response.effects.push(self.panel());
                }
                ServiceOutcome::Error { message, .. } => response.effects.push(Effect::Notify {
                    message: message.clone(),
                }),
            },
            _ => {}
        }
        Ok(response)
    }
}
phistudio_sdk::export_plugin!(|| Explorer {
    tree: UiTree::default(),
    parent: "editor.toolbar".into(),
    selected: "editor.toolbar.tools".into(),
    caption: String::new(),
    edits: vec![]
});
