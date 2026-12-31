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
        ui.label(RichText::new(crate::i18n::tr("Transform selection")).strong());
        crate::theme::checkbox(
            ui,
            &mut self.options.selection_handles,
            crate::i18n::tr("Selection handles"),
        );
        if self.options.selection_handles {
            crate::theme::checkbox(
                ui,
                &mut self.options.snap_event_scale,
                crate::i18n::tr("Snap value scale to 0.05"),
            );
            ui.small(crate::i18n::tr("Drag the middle event handle vertically to resize or horizontally to scale values. Tap to toggle axes."));
            self.tools.axes.settings(ui, &selection);
        }
        ui.label(crate::i18n::tr("X scaling anchor"));
        choice(
            ui,
            "x-scale-anchor",
            &mut self.tools.scale_anchor,
            &[
                (crate::selection_scaling::Anchor::First, "First note"),
                (crate::selection_scaling::Anchor::Center, "Selection center"),
                (crate::selection_scaling::Anchor::Last, "Last note"),
            ],
        );
        ui.small(crate::i18n::tr("In Select mode, drag the square handles above selected notes to scale X. Release to apply; Escape or a second finger cancels."));
        ui.vertical(|ui| {
            let [left, right] = rows::pair(ui, ("←", true), ("→", true));
            if left.clicked() {
                self.nudge(0, -1);
            }
            if right.clicked() {
                self.nudge(0, 1);
            }
            let [earlier, later] = rows::pair(ui, ("Earlier", true), ("Later", true));
            if earlier.clicked() {
                self.nudge(-1, 0);
            }
            if later.clicked() {
                self.nudge(1, 0);
            }
            if crate::theme::rows::row(ui, "Quantize").clicked() {
                self.transform_selection(Transform::Quantize(self.timeline.division));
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
                "Mirror center X",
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
        form.number(ui, "Shift note X", &mut self.tools.shift_x, 1., 5);
        if crate::theme::rows::row(ui, "Apply shift").clicked() {
            let edit = self.tools.shift.parse::<Beat>().and_then(|beats| {
                tools::transform(
                    self.editor.document(),
                    &selection,
                    Transform::Shift {
                        beats,
                        x: self.tools.shift_x,
                    },
                )
            });
            self.apply_tool(edit);
        }
        form.number(ui, "Mirror center X", &mut self.tools.mirror, 1., 5);
        ui.vertical(|ui| {
            if crate::theme::rows::row(ui, "Mirror X · M").clicked() {
                self.transform_selection(Transform::MirrorX(self.tools.mirror));
            }
            if crate::theme::rows::row(ui, "Reverse time · R").clicked() {
                self.transform_selection(Transform::ReverseTime);
            }
            if crate::theme::rows::row(ui, "Flip above / below").clicked() {
                self.transform_selection(Transform::FlipSide);
            }
            if crate::theme::rows::row(ui, "Align start beats").clicked() {
                self.transform_selection(Transform::AlignTime);
            }
        });
        form.text(ui, "Time scale", &mut self.tools.factor);
        if crate::theme::rows::row(ui, "Scale from selection start").clicked() {
            let edit = self.tools.factor.parse::<Beat>().and_then(|factor| {
                tools::transform(
                    self.editor.document(),
                    &selection,
                    Transform::ScaleTime(factor),
                )
            });
            self.apply_tool(edit);
        }
        ui.separator();
        form.number(ui, "Arrange from X", &mut self.tools.pattern_x[0], 1., 5);
        form.number(ui, "Arrange to X", &mut self.tools.pattern_x[1], 1., 5);
        if crate::theme::rows::row(ui, "Distribute note X evenly").clicked() {
            self.transform_selection(Transform::ArrangeX {
                from: self.tools.pattern_x[0],
                to: self.tools.pattern_x[1],
            });
        }
        choice(ui, "convert-kind", &mut self.tools.note_kind, &KINDS);
        form.text(ui, "Hold length", &mut self.tools.hold_length);
        if crate::theme::rows::row(ui, "Convert note type").clicked() {
            let edit = self
                .tools
                .hold_length
                .parse::<Beat>()
                .and_then(|hold_length| {
                    tools::transform(
                        self.editor.document(),
                        &selection,
                        Transform::NoteType {
                            kind: self.tools.note_kind,
                            hold_length,
                        },
                    )
                });
            self.apply_tool(edit);
        }
        ui.vertical(|ui| {
            for (label, operation) in [
                ("Above", Transform::Side(1)),
                ("Below", Transform::Side(2)),
                ("Make real", Transform::Fake(false)),
                ("Make Fake", Transform::Fake(true)),
            ] {
                if crate::theme::rows::row(ui, label).clicked() {
                    self.transform_selection(operation);
                }
            }
        });
        ui.separator();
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
                if crate::theme::rows::row(ui, label).clicked() {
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
        form.field(ui, "Additional copies", |ui| {
            ui.add(crate::numeric::Value::field(&mut self.tools.repeat_count).range(1..=4096));
        });
        form.text(ui, "Repeat every", &mut self.tools.repeat_spacing);
        if crate::theme::rows::row(ui, "Repeat selection").clicked() {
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
        form.number(ui, "From / value", &mut self.tools.values[0], 1., 5);
        form.number(ui, "To", &mut self.tools.values[1], 1., 5);
        crate::authoring_ui::easing_picker(ui, &form, "Easing", &mut self.tools.easing, true);
        crate::form::wide_text(ui, "Sequence", &mut self.tools.sequence);
        form.number(ui, "Cycles", &mut self.tools.cycles, 1., 5);
        form.number(
            ui,
            "Random disturbance ±",
            &mut self.tools.disturbance,
            1.,
            5,
        );
        let chain = self.tools.field == ValueField::ChainEventValues;
        let mut multipliers = self.tools.uses_multipliers();
        if crate::theme::checkbox(
            ui,
            &mut multipliers,
            crate::i18n::tr("RPE profile: (eased ramp + variation) × multipliers"),
        )
        .changed()
        {
            if chain {
                self.tools.chain_multiply_sequence = multipliers;
                if multipliers {
                    self.tools.profile = Profile::Ramp;
                }
            } else {
                self.tools.multiply_sequence = multipliers;
            }
        }
        form.field(ui, "Random seed", |ui| {
            ui.add(crate::numeric::Value::field(&mut self.tools.seed));
        });
        ui.small(RichText::new(crate::i18n::tr("Values follow start-beat order. Equal-beat objects keep source order. Every field change retains custom hitsound/control data.")).color(muted()));
        match self.profile_values() {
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
                    self.apply_tool(tools::batch_values(
                        self.editor.document(),
                        &self.selection(),
                        self.tools.field,
                        self.tools.mode,
                        &values,
                    ));
                }
            }
            Err(e) => {
                ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
            }
        }
    }
}
