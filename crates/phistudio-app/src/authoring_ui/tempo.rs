use super::*;

impl Workbench {
    pub(crate) fn bpm_ui(&mut self, ui: &mut egui::Ui) {
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Bpm);
        let mut changes = self.editor.document().bpm_changes();
        changes.sort_by_key(|(_, v)| v.start);
        let first = changes[0].0;
        let revision = self.editor.revision();
        if self
            .bpm_draft
            .as_ref()
            .is_some_and(|v| v.revision != revision)
        {
            self.bpm_draft = None;
        }
        let selected = self.bpm_draft.as_ref().and_then(|v| v.index);
        let gap = ui.spacing().item_spacing.y;
        let action = ui.spacing().interact_size.y.max(36.);
        // Reserve the bottom action and, while editing, two fields and an action pair.
        // On very short screens the enclosing panel can still scroll past one list row.
        let editor = if self.bpm_draft.is_some() {
            2. * (32. + gap) + action + gap
        } else {
            0.
        };
        let height = (ui.available_height() - action - gap - editor).max(36.);
        egui::ScrollArea::vertical()
            .id_salt("bpm-list")
            .min_scrolled_height(0.)
            .max_height(height)
            .touch_show_y(ui, |ui| {
                ui.set_min_height(height);
                for (index, change) in &changes {
                    let label = crate::i18n::format(
                        "Beat {0}  ·  {1} BPM{2}",
                        &[
                            change.start.to_string(),
                            format!("{:.3}", change.bpm),
                            crate::i18n::tr(if *index == first { "  ·  first" } else { "" }),
                        ],
                    );
                    if ui
                        .selectable_label(selected == Some(*index), label)
                        .clicked()
                    {
                        self.bpm_draft = Some(BpmDraft {
                            index: Some(*index),
                            revision,
                            start: change.start.to_string(),
                            bpm: change.bpm,
                        });
                    }
                }
            });
        if let Some(draft) = self.bpm_draft.as_mut() {
            let form = crate::form::Form::new(ui, &["Beat", "BPM"]);
            form.field(ui, "Beat", |ui| {
                ui.add_enabled_ui(draft.index != Some(first), |ui| {
                    crate::beat_input::edit(ui, &mut draft.start, self.transport.beat);
                });
            });
            form.number(ui, "BPM", &mut draft.bpm, 0.1, 5);
            let [apply, delete] = rows::pair(
                ui,
                ("Apply BPM", true),
                ("Delete BPM", draft.index.is_some_and(|v| v != first)),
            );
            if apply.clicked() {
                match draft.start.parse::<Beat>() {
                    Ok(start) => {
                        let change = BpmChange {
                            start,
                            bpm: draft.bpm,
                        };
                        let command = draft.index.map_or(Command::AddBpm(change), |index| {
                            Command::UpdateBpm { index, change }
                        });
                        self.commit_authoring(command);
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            } else if delete.clicked()
                && let Some(index) = draft.index
            {
                self.commit_authoring(Command::DeleteBpm(index));
            }
        }
        if rows::row(ui, "+ BPM change").clicked() {
            let at = Beat::from_grid(self.transport.beat, self.timeline.division)
                .unwrap_or(Beat::ZERO)
                .max(
                    changes
                        .last()
                        .unwrap()
                        .1
                        .start
                        .checked_add(Beat::ONE)
                        .unwrap_or(Beat::ONE),
                );
            self.bpm_draft = Some(BpmDraft {
                index: None,
                revision,
                start: at.to_string(),
                bpm: self.editor.document().tempo().bpm_at(self.transport.beat),
            });
        }
    }
}
