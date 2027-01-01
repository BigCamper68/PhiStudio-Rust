use super::*;

impl Workbench {
    pub(super) fn selection_tools_ui(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            for (label, scope) in [
                ("All notes", Scope::Notes),
                ("All events", Scope::Events),
                ("Both", Scope::Both),
            ] {
                if crate::theme::rows::row(ui, label).clicked() {
                    self.select_scope(scope, false);
                }
            }
            if crate::theme::rows::row(ui, "Invert").clicked() {
                self.select_scope(self.tools.scope, true);
            }
            if crate::theme::rows::row(ui, "Clear").clicked() {
                self.request_editor_action(phistudio_sdk::EditorAction::ClearSelection);
            }
        });
        ui.vertical(|ui| {
            if ui
                .selectable_label(
                    self.timeline.tool == Tool::BoxSelect,
                    crate::i18n::tr("Box selection · B"),
                )
                .clicked()
            {
                self.set_tool(Tool::BoxSelect);
            }
            crate::theme::checkbox(
                ui,
                &mut self.tools.additive,
                crate::i18n::tr("Add to selection"),
            );
        });
        let form = Form::new(ui, &["Select every Nth note", "Select every Nth event"]);
        for (label, step) in [
            ("Select every Nth note", &mut self.tools.note_selection_step),
            (
                "Select every Nth event",
                &mut self.tools.event_selection_step,
            ),
        ] {
            form.field(ui, label, |ui| {
                ui.add(
                    crate::numeric::Value::field(step)
                        .speed(1.)
                        .range(1..=20_000),
                );
            });
        }
        ui.small(RichText::new(crate::i18n::tr("Drag Box across either grid. Add toggles individual objects; Shift/Ctrl also toggles on desktop. The beat ruler scrolls while Box is active.")).color(muted()));
        ui.separator();
        ui.label(RichText::new(crate::i18n::tr("Select by range")).strong());
        choice(
            ui,
            "select-scope",
            &mut self.tools.scope,
            &[
                (Scope::Notes, "Notes"),
                (Scope::Events, "Events"),
                (Scope::Both, "Notes and events"),
            ],
        );
        let form = Form::new(ui, &["From beat", "To beat", "Minimum X", "Maximum X"]);
        form.beat(
            ui,
            "From beat",
            &mut self.tools.selection_range[0],
            self.transport.beat,
        );
        form.beat(
            ui,
            "To beat",
            &mut self.tools.selection_range[1],
            self.transport.beat,
        );
        if self.tools.scope != Scope::Events {
            form.number(ui, "Minimum X", &mut self.tools.x_range[0], 1., 5);
            form.number(ui, "Maximum X", &mut self.tools.x_range[1], 1., 5);
            choice(
                ui,
                "select-kind",
                &mut self.tools.filter_kind,
                &[
                    (None, "Any note type"),
                    (Some(NoteKind::Tap), "Tap"),
                    (Some(NoteKind::Hold), "Hold"),
                    (Some(NoteKind::Flick), "Flick"),
                    (Some(NoteKind::Drag), "Drag"),
                ],
            );
            choice(
                ui,
                "select-side",
                &mut self.tools.filter_side,
                &[
                    (None, "Either side"),
                    (Some(1), "Above"),
                    (Some(2), "Below"),
                ],
            );
            choice(
                ui,
                "select-fake",
                &mut self.tools.filter_fake,
                &[
                    (None, "Real and Fake"),
                    (Some(false), "Real notes"),
                    (Some(true), "Fake notes"),
                ],
            );
        }
        if self.tools.scope != Scope::Notes && !crate::story_grid::active(self) {
            choice(
                ui,
                "select-track",
                &mut self.tools.filter_track,
                &[
                    (None, "Any event track"),
                    (Some(EventType::MoveX), "Move X"),
                    (Some(EventType::MoveY), "Move Y"),
                    (Some(EventType::Rotate), "Rotate"),
                    (Some(EventType::Alpha), "Alpha"),
                    (Some(EventType::Speed), "Speed"),
                ],
            );
        }
        if crate::theme::rows::row(ui, "Select range").clicked() {
            self.select_range();
        }
        if crate::theme::rows::enabled_row(
            ui,
            "Remove exact duplicate notes",
            !self.selection().notes.is_empty(),
        )
        .clicked()
        {
            self.apply_tool(tools::remove_duplicates(
                self.editor.document(),
                &self.selection(),
            ));
        }
    }
}
