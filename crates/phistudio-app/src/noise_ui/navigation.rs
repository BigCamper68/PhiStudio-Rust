use super::*;
impl Workbench {
    pub(crate) fn noise_navigation(
        &mut self,
        ui: &mut egui::Ui,
        keys: bool,
        grid: crate::grid_input::Grid,
    ) {
        self.refresh_noise();
        if self.modal_open() {
            ui.disable()
        };
        crate::timeline::navigation_row(
            ui,
            if keys {
                "noise-animation-navigation"
            } else {
                "noise-field-navigation"
            },
            |ui| {
                if keys {
                    self.ui_region(ui, "editor.timeline.noise.right", |app, ui, id| {
                        if app.advanced.right_mode != RightMode::NoiseFields {
                            return;
                        }
                        match id {
                            "editor.timeline.noise.right.mode" => app.workspace_selector(ui),
                            "editor.timeline.noise.right.field" => app.noise_field_picker(ui, grid),
                            _ => {}
                        }
                    });
                } else {
                    self.ui_region(ui, "editor.timeline.noise.left", |app, ui, id| match id {
                        "editor.timeline.noise.left.format" => {
                            TouchCombo::from_id_salt("noise-format")
                                .width(90.)
                                .selected_text(match app.noise.format {
                                    Format::Native => "Phigros",
                                    Format::Next => "rpe-next",
                                })
                                .touch_show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut app.noise.format,
                                        Format::Next,
                                        "rpe-next",
                                    );
                                    ui.selectable_value(
                                        &mut app.noise.format,
                                        Format::Native,
                                        "Phigros",
                                    );
                                });
                        }
                        "editor.timeline.noise.left.subtract" => {
                            let title = app.ui_section_title(id, "Subtract");
                            // Keep the unchecked box visible against the grid background.
                            ui.scope(|ui| {
                                let widgets = &mut ui.visuals_mut().widgets;
                                for state in [
                                    &mut widgets.inactive,
                                    &mut widgets.hovered,
                                    &mut widgets.active,
                                ] {
                                    state.bg_stroke.color = crate::theme::border();
                                }
                                crate::theme::checkbox(ui, &mut app.noise.subtract, title);
                            });
                        }
                        "editor.timeline.noise.left.x"
                            if crate::timeline::offset_control(ui, &mut app.noise.offset) =>
                        {
                            app.timeline.cancel_gesture();
                        }
                        _ => {}
                    });
                }
            },
        );
    }
    fn noise_field_picker(&mut self, ui: &mut egui::Ui, grid: crate::grid_input::Grid) {
        let mut jump = false;
        let mut selected = self.noise.selected;
        let label = selected
            .and_then(|i| {
                self.noise
                    .rows
                    .get(i)
                    .map(|v| format!("#{} · {}", i + 1, noise::name(v)))
            })
            .unwrap_or_else(|| crate::i18n::tr("Select field"));
        let font = egui::TextStyle::Button.resolve(ui.style());
        let mut job = egui::text::LayoutJob::simple(label, font, ui.visuals().text_color(), 74.);
        job.wrap.max_rows = 1;
        let label = ui.fonts_mut(|fonts| fonts.layout_job(job));
        TouchCombo::from_id_salt("noise-field-list")
            .width(104.)
            .selected_text(label)
            .touch_show_ui(ui, |ui| {
                for (i, field) in self.noise.rows.iter().enumerate() {
                    jump |= ui
                        .selectable_value(
                            &mut selected,
                            Some(i),
                            format!("#{} · {}", i + 1, noise::name(field)),
                        )
                        .clicked();
                }
            });
        if jump && let Some(index) = selected {
            self.jump_noise_field(index, grid);
        }
    }
    pub(crate) fn jump_noise_field(&mut self, index: usize, grid: crate::grid_input::Grid) -> bool {
        self.refresh_noise();
        if index >= self.noise.rows.len() {
            return false;
        }
        if self.guard_inspector(move |app| {
            app.jump_noise_field(index, grid);
        }) {
            return false;
        }
        self.noise.animation = false;
        self.noise.selected = Some(index);
        self.noise.key_selected = None;
        self.noise.key_draft = None;
        self.noise.selection = [index].into();
        self.noise.cycle = None;
        self.noise.cache = None;
        self.refresh_noise();
        let row = &self.noise.rows[index];
        self.noise.offset = layout::centered_offset(grid, layout::lane(row, index));
        if let Ok(start) = noise::beat(
            row,
            "appearTime",
            self.noise_format(),
            self.editor.document().tempo(),
        ) {
            self.set_grid_beat((start.as_f64() - 1.).max(0.));
        }
        self.timeline.cancel_gesture();
        self.transport.playing = false;
        self.windows.scroll_to_properties = true;
        true
    }
    pub(crate) fn noise_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        face: crate::workbench::ui_tree::Face,
        title: Option<&str>,
    ) {
        self.ui_region(ui, "editor.noise.toolbar", |app, ui, id| match id {
            "editor.noise.toolbar.generate"
                if face
                    .select(
                        ui,
                        app.ui_section_title(id, title.unwrap_or("Noise Field generators")),
                        true,
                        app.windows.dock.current() == Some(crate::workbench::Panel::NoiseGenerator)
                            && app.windows.sidebar,
                    )
                    .clicked() =>
            {
                app.open_noise_generator();
            }
            "editor.noise.toolbar.inversion" => app.noise_inversion(ui),
            _ => {}
        });
    }
    fn noise_inversion(&mut self, ui: &mut egui::Ui) {
        if !self.noise.animation
            && self
                .noise
                .rows
                .iter()
                .any(|v| noise::format(v).ok() == Some(Format::Next))
        {
            let mut options = self.editor.document().as_json()["noiseAreaOptions"].clone();
            if !options.is_object() {
                options = json!({});
            }
            let mut single = options["ignoreTripleInversion"].as_bool().unwrap_or(false);
            if crate::theme::checkbox(ui, &mut single, crate::i18n::tr("Single inversion only"))
                .changed()
            {
                options["ignoreTripleInversion"] = json!(single);
                if self.inspector_dirty() {
                    self.guard_inspector(move |app| {
                        app.noise_actions(
                            "Edit Noise Field options",
                            vec![Action::Options(options)],
                        );
                    });
                } else {
                    self.noise_actions("Edit Noise Field options", vec![Action::Options(options)]);
                }
            }
        }
    }

    pub(crate) fn noise_edit_availability(&mut self) -> (bool, bool) {
        self.refresh_noise();
        let animating = self.noise.animation;
        let selected = !self.noise.selection.is_empty()
            || if animating {
                self.noise.key_selected.is_some()
            } else {
                self.noise.selected.is_some()
            };
        let paste = self.noise.clipboard.as_ref().is_some_and(|clip| {
            clip.track == animating.then_some(self.noise.track)
                && (!animating || clip.format == self.noise_format())
                && (!animating || self.noise.selected.is_some())
        });
        (selected, paste)
    }
}
