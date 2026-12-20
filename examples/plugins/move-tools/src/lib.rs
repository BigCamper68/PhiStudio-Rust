use phistudio_sdk::*;

struct MoveTools {
    sidebar: bool,
}

impl MoveTools {
    fn patch(&self, version: Option<DocumentVersion>) -> Effect {
        let mut edits = Vec::new();
        if self.sidebar {
            edits.push(UiEdit::Insert {
                id: "row".into(),
                at: UiPlacement::After("editor.sidebar.preview".into()),
                content: UiContent::Group {
                    axis: Axis::Horizontal,
                },
            });
            edits.push(UiEdit::Move {
                id: "editor.toolbar.tools".into(),
                at: UiPlacement::First("@row".into()),
            });
        }
        edits.push(UiEdit::Insert {
            id: "switch".into(),
            at: UiPlacement::After("editor.toolbar.tools".into()),
            content: UiContent::Button {
                title: if self.sidebar { "↓" } else { "→" }.into(),
                target: ButtonTarget::Command {
                    id: "switch".into(),
                },
            },
        });
        Effect::UiPatch {
            version,
            patch: UiPatch { priority: 0, edits },
        }
    }
}

impl Plugin for MoveTools {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut response = Response::default();
        match request {
            Request::Activate { .. } => {
                response.contributions = vec![
                    Contribution::Buttons { buttons: vec![] },
                    Contribution::Command {
                        id: "switch".into(),
                        title: "Switch Tools position".into(),
                        shortcut: None,
                        snapshot: false,
                    },
                ];
                response.effects.push(self.patch(None));
            }
            Request::Command { id, context, .. } if id == "switch" => {
                self.sidebar = !self.sidebar;
                response.effects.push(self.patch(Some(context.version)));
            }
            _ => {}
        }
        Ok(response)
    }
}
phistudio_sdk::export_plugin!(|| MoveTools { sidebar: true });
