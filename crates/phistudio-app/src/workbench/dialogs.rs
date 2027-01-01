use super::*;

impl Workbench {
    pub(super) fn problems(&self) -> impl Iterator<Item = String> + '_ {
        [
            self.error.as_deref(),
            self.render_error.as_deref(),
            self.resource_warning.as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(crate::i18n::tr)
        .chain(self.numeric_reset.into_iter().map(|value| {
            crate::i18n::format(
                "Invalid number or formula. The value was reset to {0}.",
                &[value.to_string()],
            )
        }))
    }

    fn problem_window(&mut self, ctx: &egui::Context) {
        if !self.windows.problems {
            return;
        }
        let details = self.problems().collect::<Vec<_>>().join("\n\n");
        if details.is_empty() {
            self.windows.problems = false;
            return;
        }
        let mut open = true;
        let screen = ctx.viewport_rect();
        crate::i18n::window("Problems")
            .open(&mut open)
            .default_width((screen.width() - 34.).clamp(160., 460.))
            .show(ctx, |ui| {
                if crate::theme::rows::row(ui, "Copy all").clicked() {
                    ui.ctx().copy_text(details.clone());
                }
                egui::ScrollArea::vertical()
                    .max_height((screen.height() - 120.).max(60.))
                    .touch_show(ui, |ui| {
                        ui.add(egui::Label::new(&details).wrap());
                    });
            });
        if !open {
            self.numeric_reset = None;
        }
        self.windows.problems = open;
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        self.multiplayer_window(ctx);
        self.problem_window(ctx);
        self.custom_easing_window(ctx);
        self.speed_curve_window(ctx);
        self.editor_sounds_window(ctx);
        self.plugin_windows(ctx);
        self.workspace_window(ctx);
        self.playtest_setup(ctx);
        self.video_window(ctx);
        self.project_dialogs(ctx);
        self.panel_windows(ctx);
        self.inspector_prompt(ctx);
        self.advanced_windows(ctx);
        self.audio_guide_window(ctx);
        self.audio_notes_window(ctx);
        if !self.windows.dock.contains(Panel::NoiseGenerator) {
            self.close_noise_generator();
        }
        self.multi_line_window(ctx);
        crate::selection_controls::window(self, ctx);
        self.settings_window(ctx);
        if !self.show_projects
            && self.preview.floating
            && !self.preview.in_workspace
            && !self.options.preview_behind_grid
        {
            let mut open = true;
            self.preview.rect = egui::Rect::NOTHING;
            crate::i18n::window("Preview")
                .open(&mut open)
                .default_width(340.)
                .default_pos([ctx.viewport_rect().right() - 360., 48.])
                .show_with_state(ctx, |ui, maximized| self.preview_panel(ui, maximized));
            self.preview.floating = open;
        }
        if !self.show_projects && self.windows.grid {
            self.grid_window(ctx);
        }
        if !self.show_projects {
            self.line_texture_window(ctx);
        }
        if let Some(project) = &self.files.imported_project {
            let mut selected = None;
            let mut cancel = false;
            crate::i18n::window("Choose a chart")
                .dialog()
                .resizable(true)
                .default_width(360.)
                .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.label(&project.name);
                    egui::ScrollArea::vertical()
                        .max_height((ctx.viewport_rect().height() - 140.).max(80.))
                        .touch_show(ui, |ui| {
                            for (index, chart) in project.charts.iter().enumerate() {
                                if ui
                                    .button({
                                        let __i18n_arg_0 = &(chart.name);
                                        let __i18n_arg_1 = &(crate::i18n::tr(chart.format.label()));
                                        let __i18n_arg_2 = &(chart.notes);
                                        let __i18n_arg_3 = &(chart
                                            .source
                                            .strip_prefix(&project.assets)
                                            .unwrap_or(&chart.source)
                                            .display());
                                        crate::i18n::format(
                                            "{0} · {1} · {2} notes\n{3}",
                                            &[
                                                __i18n_arg_0.to_string(),
                                                __i18n_arg_1.to_string(),
                                                __i18n_arg_2.to_string(),
                                                __i18n_arg_3.to_string(),
                                            ],
                                        )
                                    })
                                    .clicked()
                                {
                                    selected = Some(index);
                                }
                            }
                        });
                    if crate::theme::rows::row(ui, "Cancel").clicked() {
                        cancel = true;
                    }
                });
            if let Some(index) = selected {
                let project = self.files.imported_project.take().unwrap();
                self.files.pending_asset_directory = Some(project.assets);
                self.open(project.charts[index].path.clone());
            } else if cancel {
                self.files.imported_project = None;
            }
        }
        if self.files.package_dialog {
            crate::i18n::window("Import ZIP/PEZ package")
                .dialog()
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.set_min_width(360.);
                    ui.label(crate::i18n::tr("Package path"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.files.path_input).desired_width(360.),
                    );
                    ui.small(crate::i18n::tr(
                        "ZIP/PEZ packages include the chart, music and artwork.",
                    ));
                    ui.vertical(|ui| {
                        if crate::theme::rows::row(ui, "Import package").clicked()
                            && !self.files.path_input.trim().is_empty()
                        {
                            let path = PathBuf::from(self.files.path_input.trim());
                            self.files.package_dialog = false;
                            self.files.request = Some(crate::files::FileRequest::ImportPath {
                                name: path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into(),
                                path,
                            });
                        }
                        if crate::theme::rows::row(ui, "Cancel").clicked() {
                            self.files.package_dialog = false;
                        }
                    });
                });
        }
        if !self.files.saving
            && let Some(path) = self
                .files
                .pending_open
                .clone()
                .filter(|_| !self.files.package_dialog)
        {
            crate::i18n::window("Unsaved changes")
                .dialog()
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.label(crate::i18n::tr(
                        "Save this chart before opening another file.",
                    ));
                    if crate::theme::rows::enabled_row(
                        ui,
                        if self.multiplayer.temporary() {
                            "Save a copy"
                        } else {
                            "Save current chart"
                        },
                        self.multiplayer.copies_allowed(),
                    )
                    .clicked()
                    {
                        self.save_action();
                    }
                    if crate::theme::rows::row(ui, "Discard and open").clicked() {
                        self.files.request = Some(crate::files::FileRequest::DiscardAndOpen(path));
                    }
                    if crate::theme::rows::row(ui, "Keep editing").clicked() {
                        self.files.pending_open = None;
                        self.files.pending_asset_directory = None;
                    }
                });
        }
        if self.windows.help {
            crate::i18n::window("PhiStudio Rust · Help").open(&mut self.windows.help).default_width(440.).show(ctx,|ui| {
                egui::ScrollArea::vertical().id_salt("help-scroll").max_height((ctx.viewport_rect().height()-110.).max(80.)).touch_show(ui,|ui|{
                ui.label(crate::i18n::tr("Tap / Flick / Drag: tap to place, swipe to scroll. Hold: drag upward. Select: tap an object, then drag to move it; drag the endpoints to resize a Hold. Repeated taps on overlapping objects cycle from front to back. Two fingers: zoom and pan. Mouse wheel: scroll. Ctrl+wheel: zoom."));
                ui.separator();
                ui.label(crate::i18n::tr("Box (B): select an area across either grid. Add or Shift/Ctrl: toggle objects with taps. Drag a selected object to move the whole group. Erase (E): swipe to erase, with one Undo for the entire stroke. Select and the beat ruler scroll time."));
                ui.separator();
                ui.label(crate::i18n::tr("Edit: Cut/Copy/Paste, mirrored paste, duplicate, select all/invert and clear. Ctrl+X/C/V/D/A/I use these actions; Ctrl+Shift+V pastes mirrored. Arrows nudge a selection; Shift+arrows nudge four steps. M: mirror X. R: reverse time. Q: quantize. 1–4: Tap/Hold/Flick/Drag. V: Select. Escape: close Tools or clear the selection."));
                ui.separator();
                ui.label(crate::i18n::tr("Tools: range filters, timing/position transforms, note type/side/Fake conversion, line/layer transfer, repeats, batch profiles, note patterns, event split/subdivide/join/connect/easing and paired motion generators. Beat and scale fields accept exact rational values such as 2:1/3. Every tool action has one Undo; failed operations keep the chart unchanged."));
                ui.separator();
                ui.label(crate::i18n::tr("Space: play/pause. Ctrl+Z: undo. Ctrl+Shift+Z or Ctrl+Y: redo. Ctrl+S: save. Delete: delete the selection."));
                ui.separator();
                ui.label(crate::i18n::tr("Events: choose a layer and Create, then drag upward in one of the five tracks. Select an event first, then drag to move it; drag its endpoints to resize. Properties apply values and the native easing curve. Layers above 3 are read only. Windows: floating preview, properties, judge line properties, BPM timeline and grid settings. File: import ZIP/PEZ packages and save projects in the library. Preview uses Phira autoplay and package music. Playtest uses native judgement: Perfect keeps the AP line color, Good changes it to FC, and Bad/Miss turns it white."));
                ui.separator();
                ui.label(crate::i18n::tr("Shaders: choose Shaders in the Events/Storyboard selector. Use + Shader to draw an interval upward. Effect, Parameters, Animation and FX BPM stay above the grid. Choose a parameter, Apply its value or Animate it. Back to effect and Escape/Android Back return from parameter editing. The Animation grid edits only the selected parameter's keyframes."));
                });
            });
        }
        if self.close_requested && !self.files.package_dialog && !self.files.saving {
            crate::i18n::window("Quit the editor?")
                .dialog()
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.label(crate::i18n::tr("This chart has unsaved changes."));
                    if crate::theme::rows::enabled_row(
                        ui,
                        if self.multiplayer.temporary() {
                            "Save a copy"
                        } else {
                            "Save"
                        },
                        self.multiplayer.copies_allowed(),
                    )
                    .clicked()
                    {
                        self.save_action();
                    }
                    if crate::theme::rows::row(ui, "Discard and quit").clicked() {
                        self.close_confirmed = true;
                    }
                    if crate::theme::rows::row(ui, "Keep editing").clicked() {
                        self.close_requested = false;
                    }
                });
        }
    }
}

impl Workbench {
    fn grid_window(&mut self, ctx: &egui::Context) {
        use crate::advanced_ui::RightMode;
        use crate::i18n::tr;

        let mut open = true;
        let screen = ctx.viewport_rect();
        crate::i18n::window("Grid")
            .open(&mut open)
            .default_width((screen.width() - 34.).clamp(180., 310.))
            .show(ctx, |ui| {
                if self.modal_open() { ui.disable() };
                egui::ScrollArea::vertical()
                    .id_salt("grid-settings-scroll")
                    .min_scrolled_height(0.)
                    .max_height((screen.height() - 80.).max(40.))
                    .touch_show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        let mode = self.advanced.right_mode;
                        if mode != RightMode::Shaders {
                            if mode == RightMode::NoiseFields {
                                ui.label(format!("{} · {}", tr("Field preview grid"), tr("Vertical grid lines")));
                            } else {
                                ui.label(tr("Vertical grid lines"));
                            }
                            grid_choices(ui, &mut self.timeline.lanes, &[3, 5, 7, 9, 11, 13, 17, 21, 25, 33]);
                            ui.separator();
                        }
                        ui.label(tr("Horizontal grid lines per beat"));
                        grid_choices(ui, &mut self.timeline.division, &[1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64]);
                        ui.separator();
                        crate::theme::checkbox(ui, &mut self.options.snap_time, tr("Snap time to grid"));
                        crate::theme::checkbox(ui, &mut self.options.snap_x, tr(match mode {
                            RightMode::Shaders => "Snap shader X to grid",
                            RightMode::NoiseFields => "Snap field X to grid",
                            _ => "Snap note X to lanes",
                        }));
                        if mode == RightMode::NoiseFields {
                            crate::theme::checkbox(ui, &mut self.options.noise_preview_grid, tr("Field preview grid"));
                        }
                        ui.separator();
                        ui.label(tr("px / beat"));
                        ui.scope(|ui| {
                            ui.spacing_mut().slider_width = (ui.available_width() - 64.).max(64.);
                            ui.add(egui::Slider::new(&mut self.timeline.zoom, 24. ..=280.));
                        });
                        if crate::theme::rows::row(ui,"Reset zoom").clicked() {
                            self.timeline.zoom = 96.;
                        }
                        ui.small(tr(if mode == RightMode::Shaders {
                            "Pinch to zoom. Swipe to scrub time. Draw upwards with + Shader or + Keyframe."
                        } else if mode == RightMode::NoiseFields {
                            "Choose + Field and draw its lifetime upwards, or select an existing field."
                        } else {
                            "Pinch to zoom and pan. Swipe to scroll. Tap to place a note."
                        }));
                    });
            });
        self.windows.grid = open;
    }
}

fn grid_choices<T: Copy + PartialEq + ToString>(ui: &mut egui::Ui, value: &mut T, choices: &[T]) {
    let gap = ui.spacing().item_spacing.x;
    let columns = ((ui.available_width() + gap) / (40. + gap))
        .floor()
        .clamp(1., 6.) as usize;
    let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
    for row in choices.chunks(columns) {
        ui.horizontal(|ui| {
            for &choice in row {
                let button = egui::Button::selectable(*value == choice, choice.to_string());
                if ui.add_sized([width, 36.], button).clicked() {
                    *value = choice;
                }
            }
        });
    }
}
