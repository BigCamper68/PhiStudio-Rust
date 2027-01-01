use super::*;

impl Workbench {
    pub(super) fn transform_tools_ui(&mut self, ui: &mut egui::Ui) {
        let selection = match self.timing_selection() {
            Ok(s) => s,
            Err(e) => {
                ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
                return;
            }
        };
        let notes = !selection.notes.is_empty();
        let count = selection.len() + self.story_selection().len();
        let any = count > 0;
        ui.label(RichText::new(crate::i18n::tr("Transform selection")).strong());
        ui.vertical(|ui| {
            let [left, right] = rows::pair(ui, ("←", notes), ("→", notes));
            if left.clicked() {
                self.request_editor_action(phistudio_sdk::EditorAction::Nudge {
                    steps: 0,
                    lanes: -1,
                });
            }
            if right.clicked() {
                self.request_editor_action(phistudio_sdk::EditorAction::Nudge {
                    steps: 0,
                    lanes: 1,
                });
            }
            let [earlier, later] = rows::pair(ui, ("Earlier", any), ("Later", any));
            if earlier.clicked() {
                self.request_editor_action(phistudio_sdk::EditorAction::Nudge {
                    steps: -1,
                    lanes: 0,
                });
            }
            if later.clicked() {
                self.request_editor_action(phistudio_sdk::EditorAction::Nudge {
                    steps: 1,
                    lanes: 0,
                });
            }
            if rows::enabled_row(ui, "Quantize", any).clicked() {
                self.request_editor_action(phistudio_sdk::EditorAction::Quantize);
            }
        });
        ui.small({
            let __i18n_arg_0 = &(self.timeline.division);
            crate::i18n::format(
                "Nudge: one lane or 1/{0} beat. Quantize uses the current Grid division.",
                &[__i18n_arg_0.to_string()],
            )
        });
        let form = Form::new(
            ui,
            &[
                "Shift beats",
                "Shift note X",
                "Time scale",
                "Arrange from X",
                "Arrange to X",
                "Hold length",
                "Destination line",
                "Layer",
                "Additional copies",
                "Repeat every",
            ],
        );
        form.text(ui, "Shift beats", &mut self.tools.shift);
        if notes {
            form.number(ui, "Shift note X", &mut self.tools.shift_x, 1., 5);
        }
        let beats = self.tools.shift.parse::<Beat>();
        if rows::enabled_row(ui, "Apply shift", any && beats.is_ok()).clicked()
            && let Ok(beats) = beats
        {
            self.transform_selection(Transform::Shift {
                beats,
                x: if notes { self.tools.shift_x } else { 0. },
            });
        }
        ui.separator();
        self.mirror_controls(ui, "editor.tools.mirror");
        let mirror = self.tools.mirror_options();
        if rows::enabled_row(
            ui,
            "Mirror selection",
            !mirror.is_empty() && !selection.is_empty(),
        )
        .clicked()
        {
            self.transform_selection(Transform::Mirror(mirror));
        }
        ui.separator();
        ui.vertical(|ui| {
            if rows::caption_button(
                ui,
                "Reverse time",
                self.shortcut_hint("Reverse time"),
                any,
                false,
                ui.available_width(),
            )
            .clicked()
            {
                self.request_editor_action(phistudio_sdk::EditorAction::ReverseTime);
            }
            if rows::enabled_row(ui, "Flip above / below", notes).clicked() {
                self.transform_selection(Transform::FlipSide);
            }
            if rows::enabled_row(ui, "Align start beats", count > 1).clicked() {
                self.transform_selection(Transform::AlignTime);
            }
        });
        form.text(ui, "Time scale", &mut self.tools.factor);
        let factor = self
            .tools
            .factor
            .parse::<Beat>()
            .ok()
            .filter(|v| *v > Beat::ZERO);
        if rows::enabled_row(ui, "Scale from selection start", any && factor.is_some()).clicked()
            && let Some(factor) = factor
        {
            self.transform_selection(Transform::ScaleTime(factor));
        }
        ui.separator();
        form.number(ui, "Arrange from X", &mut self.tools.arrange_x[0], 1., 5);
        form.number(ui, "Arrange to X", &mut self.tools.arrange_x[1], 1., 5);
        if rows::enabled_row(ui, "Distribute note X evenly", selection.notes.len() > 1).clicked() {
            self.transform_selection(Transform::ArrangeX {
                from: self.tools.arrange_x[0],
                to: self.tools.arrange_x[1],
            });
        }
        choice(ui, "convert-kind", &mut self.tools.convert_kind, &KINDS);
        if self.tools.convert_kind == NoteKind::Hold {
            form.text(ui, "Hold length", &mut self.tools.convert_length);
        }
        let duration =
            ToolsState::hold_duration(self.tools.convert_kind, &self.tools.convert_length);
        if let Err(e) = &duration {
            ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
        }
        if rows::enabled_row(ui, "Convert note type", notes && duration.is_ok()).clicked()
            && let Ok(hold_length) = duration
        {
            self.transform_selection(Transform::NoteType {
                kind: self.tools.convert_kind,
                hold_length,
            });
        }
        ui.vertical(|ui| {
            for (label, operation) in [
                ("Above", Transform::Side(1)),
                ("Below", Transform::Side(2)),
                ("Make real", Transform::Fake(false)),
                ("Make Fake", Transform::Fake(true)),
            ] {
                if rows::enabled_row(ui, label, notes).clicked() {
                    self.transform_selection(operation);
                }
            }
        });
        ui.separator();
        if !self.story_selection().is_empty() {
            ui.small(crate::i18n::format(
                "Applies to {0} of {1} selected objects",
                &[selection.len().to_string(), count.to_string()],
            ));
        }
        form.field(ui, "Destination line", |ui| {
            ui.add(
                crate::numeric::Value::field(&mut self.tools.target_line)
                    .range(0..=self.editor.document().line_count() - 1),
            );
        });
        form.field(ui, "Layer", |ui| {
            ui.add(crate::numeric::Value::field(&mut self.tools.target_layer).range(0..=3));
        });
        ui.vertical(|ui| {
            for (label, copy) in [
                ("Move to line / layer", false),
                ("Copy to line / layer", true),
            ] {
                if rows::enabled_row(ui, label, !selection.is_empty()).clicked() {
                    self.apply_tool(tools::relocate(
                        self.editor.document(),
                        &selection,
                        self.tools.target_line,
                        self.tools.target_layer,
                        copy,
                    ));
                }
            }
        });
        ui.separator();
        if std::mem::take(&mut self.tools.scroll_to_repeat) {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
        }
        form.field(ui, "Additional copies", |ui| {
            ui.add(crate::numeric::Value::field(&mut self.tools.repeat_count).range(1..=4096));
        });
        form.text(ui, "Repeat every", &mut self.tools.repeat_spacing);
        if rows::enabled_row(
            ui,
            "Repeat selection",
            !selection.is_empty()
                && self
                    .tools
                    .repeat_spacing
                    .parse::<Beat>()
                    .is_ok_and(|v| v > Beat::ZERO),
        )
        .clicked()
        {
            let edit = self
                .tools
                .repeat_spacing
                .parse::<Beat>()
                .and_then(|spacing| {
                    tools::repeat(
                        self.editor.document(),
                        &selection,
                        self.tools.repeat_count,
                        spacing,
                    )
                });
            self.apply_tool(edit);
        }
    }

    pub(super) fn value_tools_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(crate::i18n::tr("Batch values")).strong());
        choice(
            ui,
            "value-field",
            &mut self.tools.field,
            &[
                (ValueField::X, "Note X"),
                (ValueField::Size, "Note size"),
                (ValueField::Speed, "Note speed"),
                (ValueField::Alpha, "Note alpha"),
                (ValueField::VisibleTime, "Note visible time"),
                (ValueField::YOffset, "Note Y offset"),
                (ValueField::EventEasing, "Event easing"),
                (ValueField::EventStart, "Event start value"),
                (ValueField::EventEnd, "Event end value"),
                (ValueField::EventBoth, "Both event values"),
                (ValueField::ChainEventValues, "Chain event values"),
                (ValueField::LinkGroup, "Event link group"),
            ],
        );
        choice(
            ui,
            "value-mode",
            &mut self.tools.mode,
            &[
                (ValueMode::Set, "Set to"),
                (ValueMode::Add, "Add"),
                (ValueMode::Multiply, "Multiply by"),
                (ValueMode::Min, "Limit maximum to"),
                (ValueMode::Max, "Limit minimum to"),
            ],
        );
        choice(
            ui,
            "value-profile",
            &mut self.tools.profile,
            &[
                (Profile::Ramp, "Eased ramp"),
                (Profile::Constant, "Constant"),
                (Profile::Sequence, "Repeating sequence"),
                (Profile::Sine, "Sine wave"),
                (Profile::Random, "Seeded random"),
            ],
        );
        let form = Form::new(
            ui,
            &[
                "From / value",
                "To",
                "Easing",
                "Cycles",
                "Random disturbance ±",
                "Random seed",
            ],
        );
        let chain = self.tools.field == ValueField::ChainEventValues;
        if self.tools.profile == Profile::Ramp {
            let multipliers = if chain {
                &mut self.tools.chain_multiply_sequence
            } else {
                &mut self.tools.multiply_sequence
            };
            crate::theme::checkbox(
                ui,
                multipliers,
                crate::i18n::tr("RPE profile: (eased ramp + variation) × multipliers"),
            );
        }
        if self.tools.profile != Profile::Sequence {
            form.number(ui, "From / value", &mut self.tools.values[0], 1., 5);
            if self.tools.profile != Profile::Constant {
                form.number(ui, "To", &mut self.tools.values[1], 1., 5);
            }
        }
        if self.tools.profile == Profile::Ramp {
            crate::authoring_ui::easing_picker(ui, &form, "Easing", &mut self.tools.easing, true);
        }
        if self.tools.uses_sequence() {
            crate::form::wide_text(ui, "Sequence", &mut self.tools.sequence);
        }
        if self.tools.profile == Profile::Sine {
            form.number(ui, "Cycles", &mut self.tools.cycles, 1., 5);
        }
        form.number(
            ui,
            "Random disturbance ±",
            &mut self.tools.disturbance,
            1.,
            5,
        );
        if self.tools.profile == Profile::Random || self.tools.disturbance != 0. {
            form.field(ui, "Random seed", |ui| {
                ui.add(crate::numeric::Value::field(&mut self.tools.seed));
            });
        }
        let (matched, total) = self.profile_counts();
        if matched != total {
            ui.small(crate::i18n::format(
                "Applies to {0} of {1} selected objects",
                &[matched.to_string(), total.to_string()],
            ));
        }
        ui.small(RichText::new(crate::i18n::tr("Values follow start-beat order. Equal-beat objects keep source order. Every field change retains custom hitsound/control data.")).color(muted()));
        match self.profile_samples(6) {
            Ok(values) => {
                ui.small({
                    let __i18n_arg_0 = &(values
                        .iter()
                        .take(6)
                        .map(|&v| format!("{:.2}", if v == 0. { 0. } else { v }))
                        .collect::<Vec<_>>()
                        .join(if chain { " → " } else { ", " }));
                    crate::i18n::format("Preview: {0}", std::slice::from_ref(__i18n_arg_0))
                });
                if crate::theme::rows::row(ui, "Apply batch values").clicked() {
                    let edit = self.profile_values().and_then(|values| {
                        tools::batch_values(
                            self.editor.document(),
                            &self.selection(),
                            self.tools.field,
                            self.tools.mode,
                            &values,
                        )
                    });
                    self.apply_tool(edit);
                }
            }
            Err(e) => {
                ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
                rows::enabled_row(ui, "Apply batch values", false);
            }
        }
    }
}
