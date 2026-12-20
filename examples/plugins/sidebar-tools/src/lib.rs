use phistudio_sdk::*;

struct SidebarTools;

impl Plugin for SidebarTools {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut response = Response::default();
        if matches!(request, Request::Activate { .. }) {
            response.contributions.push(Contribution::Buttons {
                buttons: vec![EditorButton {
                    id: "tools".into(),
                    title: "Tools".into(),
                    location: ButtonLocation::SidebarAfterPreview,
                    order: 0,
                    target: ButtonTarget::Navigate {
                        page: EditorPage::Tools,
                    },
                }],
            });
        }
        Ok(response)
    }
}

phistudio_sdk::export_plugin!(|| SidebarTools);
