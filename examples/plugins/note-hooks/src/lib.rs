use phistudio_sdk::*;

struct Snap;

impl Plugin for Snap {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut response = Response::default();
        match request {
            Request::Activate { .. } => {
                response
                    .contributions
                    .push(Contribution::Buttons { buttons: vec![] });
                for point in [
                    BEFORE_DELETE,
                    BEFORE_NOTE_MOVE,
                    BEFORE_NOTE_PLACE,
                    BEFORE_SAVE,
                ] {
                    response.contributions.push(Contribution::Hook {
                        point: point.into(),
                        priority: 10,
                    });
                }
                for topic in [
                    ON_EDITOR_OPEN,
                    ON_UI_CREATED,
                    ON_SELECTION_CHANGED,
                    ON_PREVIEW_FRAME,
                ] {
                    response.contributions.push(Contribution::Event {
                        topic: topic.into(),
                    });
                }
            }
            Request::Hook { point, payload, .. }
                if matches!(point.as_str(), BEFORE_NOTE_PLACE | BEFORE_NOTE_MOVE) =>
            {
                let mut proposal: NoteProposal =
                    serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
                let x = match &mut proposal {
                    NoteProposal::Single(n) => &mut n.x,
                    NoteProposal::Shift(s) => &mut s.x,
                };
                *x = (*x / 45.).round() * 45.;
                response.hook = Some(HookDecision::Replace {
                    payload: serde_json::json!(proposal),
                });
            }
            Request::Hook { point, payload, .. } if point == BEFORE_DELETE => {
                let action: ActionIntercept =
                    serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
                if action.selection.notes > 0 {
                    response.hook = Some(HookDecision::Cancel {
                        reason: "Note hooks protects selected notes".into(),
                    });
                }
            }
            Request::Event { topic, .. } if topic == ON_UI_CREATED => {
                response.effects.push(Effect::Notify {
                    message: "Note hooks ready".into(),
                });
            }
            _ => {}
        }
        Ok(response)
    }
}
phistudio_sdk::export_plugin!(|| Snap);
