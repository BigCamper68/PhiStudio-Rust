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
                "Hold length",
                "Destination line",
                "Layer",
                "Additional copies",
                "Repeat every",
            ],
        );
        let reveal = std::mem::take(&mut self.tools.scroll_to_repeat);
        self.ui_region(ui, "editor.tools.transform", |app, ui, id| match id {
            "editor.tools.transform.shift" => app
                .tool_section(id, "Shift")
                .summary(app.tools.shift.clone())
                .show(ui, |ui| {
                    form.text(ui, "Shift beats", &mut app.tools.shift);
                    if notes {
                        form.number(ui, "Shift note X", &mut app.tools.shift_x, 1., 5);
                    }
                    let beats = app.tools.shift.parse::<Beat>();
                    if rows::enabled_row(ui, "Apply shift", any && beats.is_ok()).clicked()
                        && let Ok(beats) = beats
                    {
                        app.transform_selection(Transform::Shift {
                            beats,
                            x: if notes { app.tools.shift_x } else { 0. },
                        });
                    }
                }),
            "editor.tools.transform.mirror" => app
                .tool_section(id, "Mirror options")
                .collapsed()
                .show(ui, |ui| {
                    app.mirror_controls(ui, "editor.tools.mirror");
                    let mirror = app.tools.mirror_options();
                    if rows::enabled_row(
                        ui,
                        "Mirror selection",
                        !mirror.is_empty() && !selection.is_empty(),
                    )
                    .clicked()
                    {
                        app.transform_selection(Transform::Mirror(mirror));
                    }
                }),
            "editor.tools.transform.time" => app
                .tool_section(id, "Time transforms")
                .collapsed()
                .summary(format!("×{}", app.tools.factor))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        if rows::caption_button(
                            ui,
                            "Reverse time",
                            app.shortcut_hint("Reverse time"),
                            any,
                            false,
                            ui.available_width(),
                        )
                        .clicked()
                        {
                            app.request_editor_action(phistudio_sdk::EditorAction::ReverseTime);
                        }
                        if rows::enabled_row(ui, "Flip above / below", notes).clicked() {
                            app.transform_selection(Transform::FlipSide);
                        }
                        if rows::enabled_row(ui, "Align start beats", count > 1).clicked() {
                            app.transform_selection(Transform::AlignTime);
                        }
                    });
                    form.text(ui, "Time scale", &mut app.tools.factor);
                    let factor = app
                        .tools
                        .factor
                        .parse::<Beat>()
                        .ok()
                        .filter(|v| *v > Beat::ZERO);
                    if rows::enabled_row(ui, "Scale from selection start", any && factor.is_some())
                        .clicked()
                        && let Some(factor) = factor
                    {
                        app.transform_selection(Transform::ScaleTime(factor));
                    }
                }),
            "editor.tools.transform.x" => app
                .tool_section(id, "Arrange notes")
                .collapsed()
                .summary(format!(
                    "{} → {}",
                    app.tools.arrange_x[0], app.tools.arrange_x[1]
                ))
                .show(ui, |ui| {
                    number_pair(
                        ui,
                        ["Arrange from X", "Arrange to X"],
                        &mut app.tools.arrange_x,
                    );
                    if rows::enabled_row(ui, "Distribute note X evenly", selection.notes.len() > 1)
                        .clicked()
                    {
                        app.transform_selection(Transform::ArrangeX {
                            from: app.tools.arrange_x[0],
                            to: app.tools.arrange_x[1],
                        });
                    }
                }),
            "editor.tools.transform.kind" => app
                .tool_section(id, "Note type and side")
                .collapsed()
                .show(ui, |ui| {
                    choice(ui, "convert-kind", &mut app.tools.convert_kind, &KINDS);
                    if app.tools.convert_kind == NoteKind::Hold {
                        form.text(ui, "Hold length", &mut app.tools.convert_length);
                    }
                    let duration = ToolsState::hold_duration(
                        app.tools.convert_kind,
                        &app.tools.convert_length,
                    );
                    if let Err(e) = &duration {
                        ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
                    }
                    if rows::enabled_row(ui, "Convert note type", notes && duration.is_ok())
                        .clicked()
                        && let Ok(hold_length) = duration
                    {
                        app.transform_selection(Transform::NoteType {
                            kind: app.tools.convert_kind,
                            hold_length,
                        });
                    }
                    for [(a, left), (b, right)] in [
                        [("Above", Transform::Side(1)), ("Below", Transform::Side(2))],
                        [
                            ("Real", Transform::Fake(false)),
                            ("Fake", Transform::Fake(true)),
                        ],
                    ] {
                        let [first, second] = rows::pair(ui, (a, notes), (b, notes));
                        if first.clicked() {
                            app.transform_selection(left);
                        }
                        if second.clicked() {
                            app.transform_selection(right);
                        }
                    }
                }),
            "editor.tools.transform.line" => app
                .tool_section(id, "Line and layer")
                .collapsed()
                .summary(format!(
                    "L{} · {}",
                    app.tools.target_line, app.tools.target_layer
                ))
                .show(ui, |ui| {
                    if !app.story_selection().is_empty() {
                        ui.small(crate::i18n::format(
                            "Applies to {0} of {1} selected objects",
                            &[selection.len().to_string(), count.to_string()],
                        ));
                    }
                    form.field(ui, "Destination line", |ui| {
                        ui.add(
                            crate::numeric::Value::field(&mut app.tools.target_line)
                                .range(0..=app.editor.document().line_count() - 1),
                        );
                    });
                    form.field(ui, "Layer", |ui| {
                        ui.add(
                            crate::numeric::Value::field(&mut app.tools.target_layer).range(0..=3),
                        );
                    });
                    ui.vertical(|ui| {
                        for (label, copy) in [
                            ("Move to line / layer", false),
                            ("Copy to line / layer", true),
                        ] {
                            if rows::enabled_row(ui, label, !selection.is_empty()).clicked() {
                                app.apply_tool(tools::relocate(
                                    app.editor.document(),
                                    &selection,
                                    app.tools.target_line,
                                    app.tools.target_layer,
                                    copy,
                                ));
                            }
                        }
                    });
                }),
            "editor.tools.transform.repeat" => app
                .tool_section(id, "Repeat settings")
                .collapsed()
                .reveal(reveal)
                .summary(format!(
                    "×{} · {}",
                    app.tools.repeat_count, app.tools.repeat_spacing
                ))
                .show(ui, |ui| {
                    form.field(ui, "Additional copies", |ui| {
                        ui.add(
                            crate::numeric::Value::field(&mut app.tools.repeat_count)
                                .range(1..=4096),
                        );
                    });
                    form.text(ui, "Repeat every", &mut app.tools.repeat_spacing);
                    if rows::enabled_row(
                        ui,
                        "Repeat selection",
                        !selection.is_empty()
                            && app
                                .tools
                                .repeat_spacing
                                .parse::<Beat>()
                                .is_ok_and(|v| v > Beat::ZERO),
                    )
                    .clicked()
                    {
                        let edit = app
                            .tools
                            .repeat_spacing
                            .parse::<Beat>()
                            .and_then(|spacing| {
                                tools::repeat(
                                    app.editor.document(),
                                    &selection,
                                    app.tools.repeat_count,
                                    spacing,
                                )
                            });
                        app.apply_tool(edit);
                    }
                }),
            _ => {}
        });
    }

    pub(super) fn value_tools_ui(&mut self, ui: &mut egui::Ui) {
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

        self.ui_region(ui, "editor.tools.values", |app, ui, id| match id {
            "editor.tools.values.target" => {
                app.tool_section(id, "Field and operation").show(ui, |ui| {
                    choice(
                        ui,
                        "value-field",
                        &mut app.tools.field,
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
                        &mut app.tools.mode,
                        &[
                            (ValueMode::Set, "Set to"),
                            (ValueMode::Add, "Add"),
                            (ValueMode::Multiply, "Multiply by"),
                            (ValueMode::Min, "Limit maximum to"),
                            (ValueMode::Max, "Limit minimum to"),
                        ],
                    );
                })
            }
            "editor.tools.values.profile" => app.tool_section(id, "Value profile").show(ui, |ui| {
                let chain = app.tools.field == ValueField::ChainEventValues;
                choice(
                    ui,
                    "value-profile",
                    &mut app.tools.profile,
                    &[
                        (Profile::Ramp, "Eased ramp"),
                        (Profile::Constant, "Constant"),
                        (Profile::Sequence, "Repeating sequence"),
                        (Profile::Sine, "Sine wave"),
                        (Profile::Random, "Seeded random"),
                    ],
                );
                if app.tools.profile == Profile::Ramp {
                    let multipliers = if chain {
                        &mut app.tools.chain_multiply_sequence
                    } else {
                        &mut app.tools.multiply_sequence
                    };
                    crate::theme::checkbox(
                        ui,
                        multipliers,
                        crate::i18n::tr("RPE profile: (eased ramp + variation) × multipliers"),
                    );
                }
                if app.tools.profile != Profile::Sequence {
                    form.number(ui, "From / value", &mut app.tools.values[0], 1., 5);
                    if app.tools.profile != Profile::Constant {
                        form.number(ui, "To", &mut app.tools.values[1], 1., 5);
                    }
                }
                if app.tools.profile == Profile::Ramp {
                    crate::authoring_ui::easing_picker(
                        ui,
                        &form,
                        "Easing",
                        &mut app.tools.easing,
                        true,
                    );
                }
                if app.tools.uses_sequence() {
                    crate::form::wide_text(ui, "Sequence", &mut app.tools.sequence);
                }
                if app.tools.profile == Profile::Sine {
                    form.number(ui, "Cycles", &mut app.tools.cycles, 1., 5);
                }
            }),
            "editor.tools.values.random" => app
                .tool_section(id, "Random variation")
                .collapsed()
                .summary(format!("±{}", app.tools.disturbance))
                .show(ui, |ui| {
                    form.number(
                        ui,
                        "Random disturbance ±",
                        &mut app.tools.disturbance,
                        1.,
                        5,
                    );
                    if app.tools.profile == Profile::Random || app.tools.disturbance != 0. {
                        form.field(ui, "Random seed", |ui| {
                            ui.add(crate::numeric::Value::field(&mut app.tools.seed));
                        });
                    }
                }),
            _ => {}
        });
        let chain = self.tools.field == ValueField::ChainEventValues;
        let (matched, total) = self.profile_counts();
        if matched != total {
            ui.small(crate::i18n::format(
                "Applies to {0} of {1} selected objects",
                &[matched.to_string(), total.to_string()],
            ));
        }
        let hint = "Values follow start-beat order. Equal-beat objects keep source order. Every field change retains custom hitsound/control data.";
        ui.small(RichText::new(crate::i18n::tr(hint)).color(muted()));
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
