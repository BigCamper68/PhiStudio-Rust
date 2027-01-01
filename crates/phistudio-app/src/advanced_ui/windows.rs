use super::*;
use crate::i18n::tr;
use phistudio_core::{DEFAULT_BACKGROUND_DIM, PreviewAspect};

pub(crate) fn chart_appearance(ui: &mut egui::Ui, dim: &mut f32, aspect: &mut Option<f32>) -> bool {
    ui.add(
        egui::Slider::new(dim, 0. ..=1.)
            .custom_formatter(|value, _| format!("{:.0}%", value * 100.))
            .custom_parser(|text| {
                text.trim()
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .map(|value| value / 100.)
            })
            .text(tr("Background dim")),
    );
    let mut selected = false;
    ui.horizontal_wrapped(|ui| {
        let label = ui.label(tr("Screen ratio"));
        let ratio = aspect.unwrap_or(16. / 9.);
        let presets = PreviewAspect::ALL
            .into_iter()
            .filter_map(|preset| Some((preset.ratio()?, preset.label())));
        let current = presets
            .clone()
            .find(|(value, _)| *value == ratio)
            .map_or_else(|| format!("{ratio:.3}:1"), |(_, name)| name.to_owned());
        TouchCombo::from_id_salt("chart-aspect-ratio")
            .selected_text(current)
            .touch_show_ui(ui, |ui| {
                for (value, name) in presets {
                    if ui.selectable_label(value == ratio, name).clicked() {
                        *aspect = Some(value);
                        selected = true;
                        ui.close();
                    }
                }
            })
            .response
            .labelled_by(label.id);
    });
    selected
}

impl Workbench {
    pub(crate) fn open_chart_properties(&mut self) {
        self.advanced.metadata = Some((
            self.editor.revision(),
            ChartMetadata::read(self.editor.document(), &self.project_options),
        ));
    }

    pub(crate) fn advanced_windows(&mut self, ctx: &egui::Context) {
        if self.show_projects {
            return;
        }
        self.clone_window(ctx);
        self.shortcuts_window(ctx);
        if let Some((revision, mut meta)) = self.advanced.metadata.take() {
            let mut open = true;
            let mut apply = false;
            window("Chart properties", ctx)
                .open(&mut open)
                .show(ctx, |ui| {
                    if self.modal_open() {
                        ui.disable()
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("metadata-scroll")
                        .max_height(ui.available_height().max(90.))
                        .touch_show(ui, |ui| {
                            for (label, text) in [
                                ("Name", &mut meta.name),
                                ("Level", &mut meta.level),
                                ("Composer", &mut meta.composer),
                                ("Charter", &mut meta.charter),
                                (
                                    "Illustrator",
                                    meta.illustrator.get_or_insert_with(String::new),
                                ),
                            ] {
                                ui.label(crate::i18n::tr(label));
                                ui.text_edit_singleline(text);
                            }
                            if chart_appearance(
                                ui,
                                meta.background_dim.get_or_insert(DEFAULT_BACKGROUND_DIM),
                                &mut meta.aspect_ratio,
                            ) {
                                meta.force_aspect_ratio = true;
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.label(crate::i18n::tr("Chart offset (ms)"));
                                ui.add(
                                    crate::numeric::Value::new(&mut meta.offset_ms)
                                        .speed(1.)
                                        .max_decimals(3),
                                );
                            });
                            ui.small({
                                let __i18n_arg_0 = &(self.project_options.manifest_offset_ms);
                                let __i18n_arg_1 = &(meta.offset_ms
                                    + self.project_options.manifest_offset_ms as f64);
                                crate::i18n::format(
                                    "Package offset: {0} ms · Effective offset: {1} ms",
                                    &[__i18n_arg_0.to_string(), format!("{:.3}", __i18n_arg_1)],
                                )
                            });
                            apply = crate::theme::rows::row(ui, "Apply chart properties").clicked();
                        });
                });
            if apply {
                if revision == self.editor.revision() {
                    self.commit_authoring(Command::EditMetadata(meta.clone()));
                } else {
                    self.error =
                        Some("Chart changed. Reopen Chart properties before applying.".into());
                }
            }
            if open && !apply {
                self.advanced.metadata = Some((revision, meta));
            }
        }
        if self.advanced.history {
            let mut open = true;
            window("Action history", ctx)
                .open(&mut open)
                .show(ctx, |ui| {
                    if self.modal_open() {
                        ui.disable()
                    };
                    let [undo, redo] = crate::theme::rows::pair(
                        ui,
                        ("Undo", self.editor.can_undo()),
                        ("Redo", self.editor.can_redo()),
                    );
                    if undo.clicked() {
                        self.history_step(false);
                    }
                    if redo.clicked() {
                        self.history_step(true);
                    }
                    crate::theme::checkbox(
                        ui,
                        &mut self.options.history_jump,
                        crate::i18n::tr("Jump to changed objects on Undo / Redo"),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("history-scroll")
                        .max_height(ui.available_height().max(90.))
                        .touch_show(ui, |ui| {
                            for (i, (label, applied)) in
                                self.editor.history_rows().iter().enumerate()
                            {
                                ui.label(format!(
                                    "{} {} · {}",
                                    crate::i18n::tr(if self.editor.history_waiting(i) {
                                        "Waiting for changes"
                                    } else if *applied {
                                        "Done"
                                    } else {
                                        "Redo"
                                    }),
                                    i + 1,
                                    crate::i18n::tr(label)
                                ));
                            }
                        });
                });
            self.advanced.history = open;
        }
    }

    pub(crate) fn monitor_ui(&mut self, ui: &mut egui::Ui) {
        for (i, line) in self.line_summaries().iter().enumerate() {
            if let Some(state) = self.advanced.line_states.get(i)
                && ui
                    .selectable_label(i == self.line, {
                        let __i18n_arg_0 = &(i);
                        let __i18n_arg_1 = &(line.name);
                        let __i18n_arg_2 = &(state.x);
                        let __i18n_arg_3 = &(state.y);
                        let __i18n_arg_4 = &(state.rotation);
                        let __i18n_arg_5 = &(state.alpha);
                        let __i18n_arg_6 = &(state.remaining);
                        crate::i18n::format(
                            "L{0} · {1} · X {2} Y {3} · {4}° · Alpha {5} · {6} remaining",
                            &[
                                __i18n_arg_0.to_string(),
                                __i18n_arg_1.to_string(),
                                format!("{:.1}", __i18n_arg_2),
                                format!("{:.1}", __i18n_arg_3),
                                format!("{:.1}", __i18n_arg_4),
                                format!("{:.1}", __i18n_arg_5),
                                __i18n_arg_6.to_string(),
                            ],
                        )
                    })
                    .clicked()
            {
                self.line = i;
                self.select(None);
            }
        }
    }
}
