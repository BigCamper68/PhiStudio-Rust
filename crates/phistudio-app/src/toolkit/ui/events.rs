use super::*;

impl Workbench {
    pub(super) fn event_tools_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(crate::i18n::tr("Event tools")).strong());
        let curve = self.batch_custom_easing_button(ui, !self.selection().events.is_empty());
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("batch-custom-easing-open"), curve.rect));
        if crate::theme::rows::row(ui, "Clone events…").clicked() {
            self.open_clone();
        }
        if crate::theme::rows::row(ui, "Synchronize X/Y timing in this layer").clicked() {
            let edit = tools::synchronize_xy(
                self.editor.document(),
                self.line,
                self.events.layer,
                phistudio_prpr::slice_event,
            );
            self.apply_tool(edit);
            if self
                .editor
                .document()
                .validate_xy_layer(self.line, self.events.layer)
                .is_ok()
            {
                self.options.xy_link = true;
            }
        }
        let selection = match self.timing_selection() {
            Ok(s) => s,
            Err(e) => {
                ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
                return;
            }
        };
        let events = selection.events.len();
        if events == 0 {
            ui.small(crate::i18n::tr("Select objects matching the chosen field"));
        }
        ui.add_enabled_ui(events > 0, |ui| self.selected_event_tools(ui, selection));
        ui.small(RichText::new(crate::i18n::tr("Event tracks reject overlaps. Join requires matching metadata and slopes, so the resulting motion stays the same.")).color(muted()));
    }

    fn selected_event_tools(&mut self, ui: &mut egui::Ui, selection: Selection) {
        ui.small(RichText::new(crate::i18n::tr("Split and subdivision retain the original prpr curve, including Bezier and easing windows. Split fractions account for BPM changes.")).color(muted()));
        if crate::theme::rows::row(ui, "Split selected events at cursor").clicked() {
            let edit =
                Beat::from_grid(self.transport.beat, self.timeline.division).and_then(|beat| {
                    tools::subdivide_events(
                        self.editor.document(),
                        &selection,
                        2,
                        Some(beat),
                        phistudio_prpr::slice_event,
                    )
                });
            self.apply_tool(edit);
        }
        let form = Form::new(
            ui,
            &[
                "Equal beat intervals",
                "Easing",
                "Easing left",
                "Easing right",
            ],
        );
        form.field(ui, "Equal beat intervals", |ui| {
            ui.add(crate::numeric::Value::field(&mut self.tools.parts).range(2..=256));
        });
        if crate::theme::rows::row(ui, "Subdivide selected events").clicked() {
            self.apply_tool(tools::subdivide_events(
                self.editor.document(),
                &selection,
                self.tools.parts,
                None,
                phistudio_prpr::slice_event,
            ));
        }
        if rows::enabled_row(
            ui,
            "Join continuous linear events",
            selection.events.len() >= 2,
        )
        .clicked()
        {
            self.apply_tool(tools::join_events(self.editor.document(), &selection));
        }
        if crate::theme::rows::row(ui, "Connect start values to previous ends").clicked() {
            self.apply_tool(tools::connect_events(
                self.editor.document(),
                &self.selection(),
            ));
        }
        if crate::theme::rows::row(ui, "Swap start / end values").clicked() {
            self.transform_selection(Transform::ReverseValues);
        }
        if crate::theme::rows::row(ui, "Reverse events in time").clicked() {
            let only_events = Selection {
                notes: vec![],
                events: selection.events.clone(),
            };
            self.apply_tool(tools::transform(
                self.editor.document(),
                &only_events,
                Transform::ReverseTime,
            ));
        }
        crate::authoring_ui::easing_picker(ui, &form, "Easing", &mut self.tools.event_easing, true);
        form.number(ui, "Easing left", &mut self.tools.curve_window[0], 1., 5);
        form.number(ui, "Easing right", &mut self.tools.curve_window[1], 1., 5);
        if crate::theme::rows::row(ui, "Apply easing to selection").clicked() {
            self.transform_selection(Transform::Curve {
                easing: self.tools.event_easing,
                window: self.tools.curve_window,
                bezier: None,
            });
        }
        if crate::theme::rows::row(ui, "Select matching X/Y intervals").clicked() {
            self.select_xy_pairs();
        }
    }
}
