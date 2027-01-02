use super::*;

impl Workbench {
    pub(super) fn generator_range_ui(&mut self, ui: &mut egui::Ui, form: &Form) {
        ui.vertical(|ui| {
            if rows::enabled_row(ui, "Use selection bounds", !self.selection().is_empty()).clicked()
            {
                self.selection_bounds();
            }
        });
        form.beat(ui, "Start beat", &mut self.tools.start, self.transport.beat);
        form.beat(ui, "End beat", &mut self.tools.end, self.transport.beat);
        form.text(ui, "Step in beats", &mut self.tools.step);
    }

    pub(super) fn note_generator_ui(&mut self, ui: &mut egui::Ui) {
        let form = Form::new(
            ui,
            &[
                "Start beat",
                "End beat",
                "Step in beats",
                "Easing",
                "Cycles",
                "Hold length",
                "Random seed",
            ],
        );
        self.ui_region(ui, "editor.tools.notes", |app, ui, id| match id {
            "editor.tools.notes.range" => app
                .tool_section(id, "Time range")
                .summary(format!("{} – {}", app.tools.start, app.tools.end))
                .show(ui, |ui| {
                    app.generator_range_ui(ui, &form);
                }),
            "editor.tools.notes.pattern" => app.tool_section(id, "Pattern").show(ui, |ui| {
                choice(
                    ui,
                    "note-pattern",
                    &mut app.tools.pattern,
                    &[
                        (tools::Pattern::Line, "Curve / stream"),
                        (tools::Pattern::Staircase, "Staircase"),
                        (tools::Pattern::Zigzag, "Zigzag"),
                        (tools::Pattern::Sine, "Sine wave"),
                        (tools::Pattern::Bezier, "Cubic Bezier"),
                        (tools::Pattern::Random, "Seeded random"),
                    ],
                );
                choice(ui, "generate-kind", &mut app.tools.note_kind, &KINDS);
                number_pair(ui, ["From X", "To X"], &mut app.tools.pattern_x);
                if app.tools.pattern == tools::Pattern::Bezier {
                    number_pair(ui, ["Control 1 X", "Control 2 X"], &mut app.tools.controls);
                }
                if app.tools.pattern == tools::Pattern::Line {
                    crate::authoring_ui::easing_picker(
                        ui,
                        &form,
                        "Easing",
                        &mut app.tools.generator_easing,
                        true,
                    );
                }
                if app.tools.pattern.uses_cycles() {
                    form.number(ui, "Cycles", &mut app.tools.generator_cycles, 1., 5);
                }
                if app.tools.note_kind == NoteKind::Hold {
                    form.text(ui, "Hold length", &mut app.tools.hold_length);
                }
                if app.tools.pattern == tools::Pattern::Random {
                    form.field(ui, "Random seed", |ui| {
                        ui.add(crate::numeric::Value::field(&mut app.tools.generator_seed));
                    });
                }
                crate::theme::checkbox(
                    ui,
                    &mut app.tools.include_ends,
                    crate::i18n::tr("Include endpoints"),
                );
            }),
            _ => {}
        });
        match self.generated_notes() {
            Ok(notes) => {
                ui.small({
                    let __i18n_arg_0 = &(notes.len());
                    let __i18n_arg_1 = &(self.line);
                    crate::i18n::format(
                        "Preview: {0} notes on line {1}",
                        &[__i18n_arg_0.to_string(), __i18n_arg_1.to_string()],
                    )
                });
                pattern_preview(ui, &notes);
                if primary(ui, "Generate notes", true).clicked() {
                    self.create_tool_notes(
                        tools::generate_notes(
                            self.editor.document(),
                            self.line,
                            notes.as_ref().clone(),
                        ),
                        phistudio_core::NoteCreationPolicy::Regular,
                    );
                }
            }
            Err(e) => {
                ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
            }
        }
    }

    pub(super) fn motion_generator_ui(&mut self, ui: &mut egui::Ui) {
        use crate::note_tracing_ui::MotionMode;
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).max(1.);
            ui.spacing_mut().button_padding.x = 4.;
            let space = width - 2. * ui.spacing().button_padding.x;
            let color = ui.visuals().text_color();
            let font = egui::TextStyle::Button.resolve(ui.style());
            for (mode, key, short) in [
                (MotionMode::Trajectory, "Trajectory", "Path"),
                (MotionMode::NoteTracing, "Note Tracing", "Trace"),
            ] {
                let label = crate::i18n::tr(key);
                let fit = |caption: &str| {
                    let mut font = font.clone();
                    loop {
                        let text =
                            ui.painter()
                                .layout_no_wrap(caption.to_owned(), font.clone(), color);
                        if text.size().x <= space || font.size <= 10. {
                            return text;
                        }
                        font.size -= 1.;
                    }
                };
                let mut text = fit(&label);
                if text.size().x > space {
                    text = fit(&crate::i18n::tr(short));
                }
                let response = ui
                    .add_sized(
                        [width, 36.],
                        egui::Button::selectable(self.note_tracing.mode == mode, text),
                    )
                    .on_hover_text(label);
                if response.clicked() {
                    self.note_tracing.mode = mode;
                }
                if mode == MotionMode::NoteTracing {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::unique("note-tracing-mode"), response.rect)
                    });
                }
            }
        });
        match self.note_tracing.mode {
            MotionMode::Trajectory => self.trajectory_ui(ui),
            MotionMode::NoteTracing => self.note_tracing_ui(ui),
        }
    }
}
