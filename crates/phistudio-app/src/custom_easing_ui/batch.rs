use super::*;
use phistudio_core::{ChartError, EventType, tools::Selection};

pub(super) struct Key {
    pub session: u64,
    pub revision: u64,
    linked: bool,
    selection: Selection,
}

impl Workbench {
    pub(crate) fn batch_custom_easing_button(
        &mut self,
        ui: &mut egui::Ui,
        has_events: bool,
    ) -> egui::Response {
        let button = ui.add_enabled(
            has_events,
            egui::Button::new(crate::i18n::tr("Edit easing for selection…")),
        );
        if button.clicked() {
            self.open_batch_custom_easing();
        }
        button
    }

    pub(super) fn open_batch_custom_easing(&mut self) {
        let key = Key {
            session: self.session,
            revision: self.editor.revision(),
            linked: self.options.xy_link,
            selection: self.selection(),
        };
        let result = (|| {
            let snapshot =
                Snapshot::capture(self.editor.document(), &key.selection.events, key.revision)?;
            let first = snapshot
                .sources
                .first()
                .ok_or_else(|| ChartError::Invalid("The curve draft has no source event".into()))?;
            let lead = self
                .events
                .selected
                .and_then(|id| {
                    snapshot
                        .sources
                        .iter()
                        .find(|source| source.members.contains(&id))
                })
                .unwrap_or(first);
            let curve = match self.tools.legacy_batch_curve() {
                Some(event) => phistudio_prpr::editable_easing(EventType::MoveX, &event)?,
                None => phistudio_prpr::editable_easing(lead.id.kind, &lead.event)?,
            };
            Ok::<_, ChartError>((snapshot, curve))
        })();
        match result {
            Ok((snapshot, curve)) => {
                self.start_custom_easing(Owner::Batch(key), snapshot, curve, [0., 1.])
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(super) fn apply_batch_custom_easing(&mut self, key: Key, edit: Edit) {
        if key.session != self.session
            || key.revision != self.editor.revision()
            || key.linked != self.options.xy_link
            || key.selection != self.selection()
        {
            self.error = Some("The chart changed. Reopen custom easing before applying".into());
            return;
        }
        let anchor = self.anchor();
        match edit.apply(&mut self.editor, key.linked) {
            Ok(Some(mut updated)) => {
                self.remember_anchor(anchor);
                updated.notes = key.selection.notes;
                self.set_selection(updated);
                self.timeline.cancel_gesture();
                self.transport.playing = false;
                self.tools.finish_legacy_batch_curve();
                self.remember_tool_parameters();
                self.error = None;
                self.status = "Apply custom easing".into();
            }
            Ok(None) => self.status = "No changes".into(),
            Err(error) => self.error = Some(error.to_string()),
        }
    }
}
