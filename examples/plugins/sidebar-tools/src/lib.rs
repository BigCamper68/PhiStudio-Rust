use phistudio_sdk::*;

struct SidebarTools;

impl Plugin for SidebarTools {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut response = Response::default();
        match request {
            Request::Activate { .. } => {
                response.contributions.push(Contribution::Panel {
                    id: "shortcut".into(),
                    title: String::new(),
                    location: PanelLocation::Sidebar,
                    snapshot: false,
                });
                response.effects.push(Effect::Panel {
                    id: "shortcut".into(),
                    widgets: vec![Widget::Button {
                        id: "tools".into(),
                        text: "Tools".into(),
                        enabled: true,
                    }],
                });
            }
            Request::Ui { event, context }
                if event.panel == "shortcut" && event.widget == "tools" =>
            {
                response.effects.push(Effect::Call {
                    call: ServiceCall {
                        request_id: "open-tools".into(),
                        service: ServiceRef {
                            provider: "host".into(),
                            id: "editor".into(),
                            version: VersionReq::parse("^1").map_err(|e| e.to_string())?,
                        },
                        method: "action".into(),
                        arguments: serde_json::json!(EditorActionRequest {
                            version: context.version,
                            action: EditorAction::Navigate {
                                page: EditorPage::Tools
                            },
                        }),
                    },
                });
            }
            Request::ServiceResult { reply, .. } => {
                if let ServiceOutcome::Error { message, .. } = &reply.outcome {
                    response.effects.push(Effect::Notify {
                        message: message.clone(),
                    });
                }
            }
            _ => {}
        }
        Ok(response)
    }
}

phistudio_sdk::export_plugin!(|| SidebarTools);
