use super::*;

impl Workbench {
    pub(in super::super) fn project_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(snapshot) = &self.files.recovery {
            let name = snapshot.document.name().to_owned();
            crate::i18n::window("Restore unsaved changes?").dialog().resizable(false)
                .default_width((ctx.viewport_rect().width() - 80.).clamp(260., 420.))
                .anchor(Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
                    ui.label(RichText::new(name).strong());
                    ui.label(crate::i18n::tr("A recovery copy contains edits from your previous session. Your saved project is unchanged."));
                    ui.vertical(|ui| {
                        if crate::theme::rows::row(ui,"Restore changes").clicked() { self.files.request = Some(FileRequest::RestoreRecovery); }
                        if crate::theme::rows::row(ui,"Discard recovery").clicked() { self.files.request = Some(FileRequest::DiscardRecovery); }
                    });
                });
        }
        if let Some((workspace, name)) = self.files.delete_project.clone() {
            let mut open = true;
            let screen = ctx.viewport_rect();
            crate::i18n::window("Delete project?")
                .open(&mut open)
                .dialog()
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .default_width((screen.width() - 34.).clamp(180., 360.))
                .show(ctx, |ui| {
                    if self.files.busy { ui.disable() };
                    egui::ScrollArea::vertical().id_salt("delete-project-details")
                        .min_scrolled_height(0.)
                        .max_height((screen.height() - 120.).max(36.))
                        .touch_show_y(ui, |ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                            ui.label(RichText::new(&name).strong());
                            ui.label(crate::i18n::tr("Delete this local project and its resources? You can undo the most recent deletion from Projects until you quit PhiStudio."));
                            if self.editor.is_dirty() && self.file.as_ref().is_some_and(|path| path.starts_with(&workspace)) {
                                ui.colored_label(flick(), crate::i18n::tr("Unsaved edits in this project will be discarded."));
                            }
                        });
                    ui.separator();
                    ui.columns(2, |columns| {
                        if columns[0].add_sized([columns[0].available_width(), 36.], egui::Button::new(crate::i18n::tr("Cancel"))).clicked() {
                            self.files.delete_project = None;
                        }
                        if columns[1].add_sized([columns[1].available_width(), 36.], egui::Button::new(RichText::new(crate::i18n::tr("Delete")).color(flick()))).clicked() {
                            self.files.request = Some(FileRequest::TrashProject { workspace, name });
                            self.files.delete_project = None;
                        }
                    });
                });
            if !open {
                self.files.delete_project = None;
            }
        }
        if let Some(draft) = &mut self.files.new_chart {
            let mut open = true;
            let mut create = false;
            let mut pick = None;
            let error = self.error.clone();
            let available = !self.files.busy && self.files.media.is_none();
            crate::i18n::window("Create chart")
                .open(&mut open)
                .dialog()
                .resizable(false)
                .default_width((ctx.viewport_rect().width() - 34.).clamp(180., 350.))
                .anchor(Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    if !available {
                        ui.disable()
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("new-chart-scroll")
                        .min_scrolled_height(0.)
                        .max_height((ctx.viewport_rect().height() - 120.).max(36.))
                        .touch_show(ui, |ui| {
                            ui.spacing_mut().text_edit_width =
                                (ui.available_width() - 112.).max(80.);
                            egui::Grid::new("new-chart-fields")
                                .num_columns(2)
                                .show(ui, |ui| {
                                    ui.label(crate::i18n::tr("Name"));
                                    ui.add(crate::form::text_field(ui, &mut draft.name));
                                    ui.end_row();
                                    ui.label(crate::i18n::tr("BPM"));
                                    ui.add(
                                        crate::numeric::Value::new(&mut draft.bpm)
                                            .range(1. ..=1000.)
                                            .speed(1.),
                                    );
                                    ui.end_row();
                                });
                            for (kind, media) in [
                                (MediaKind::Audio, &draft.audio),
                                (MediaKind::Illustration, &draft.illustration),
                            ] {
                                ui.add_space(5.);
                                ui.horizontal(|ui| {
                                    if ui
                                        .button({
                                            let __i18n_arg_0 = &(crate::i18n::tr(kind.label()));
                                            crate::i18n::format(
                                                "Choose {0}…",
                                                std::slice::from_ref(__i18n_arg_0),
                                            )
                                        })
                                        .clicked()
                                    {
                                        pick = Some(kind);
                                    }
                                    ui.label(
                                        RichText::new(crate::i18n::tr(if media.is_some() {
                                            "Selected"
                                        } else {
                                            "Required"
                                        }))
                                        .color(if media.is_some() { accent() } else { muted() }),
                                    );
                                });
                                if let Some(media) = media {
                                    ui.add(
                                        egui::Label::new(RichText::new(media.name()).small())
                                            .wrap(),
                                    );
                                }
                            }
                            ui.collapsing(crate::i18n::tr("Chart details"), |ui| {
                                egui::Grid::new("new-chart-details").num_columns(2).show(
                                    ui,
                                    |ui| {
                                        ui.label(crate::i18n::tr("Level"));
                                        ui.add(crate::form::text_field(ui, &mut draft.level));
                                        ui.end_row();
                                        ui.label(crate::i18n::tr("Composer"));
                                        ui.add(crate::form::text_field(ui, &mut draft.composer));
                                        ui.end_row();
                                        ui.label(crate::i18n::tr("Charter"));
                                        ui.add(crate::form::text_field(ui, &mut draft.charter));
                                        ui.end_row();
                                        ui.label(crate::i18n::tr("Illustrator"));
                                        ui.add(crate::form::text_field(ui, &mut draft.illustrator));
                                        ui.end_row();
                                    },
                                );
                                crate::advanced_ui::chart_appearance(
                                    ui,
                                    &mut draft.background_dim,
                                    &mut draft.aspect_ratio,
                                );
                            });
                            if let Some(error) = error {
                                ui.colored_label(flick(), crate::i18n::tr(error));
                            }
                        });
                    ui.separator();
                    create = ui
                        .add_enabled_ui(draft.ready(), |ui| {
                            ui.add_sized(
                                [ui.available_width(), 36.],
                                egui::Button::new(crate::i18n::tr("Create chart")),
                            )
                            .clicked()
                        })
                        .inner;
                });
            if create && let Some(media) = draft.media() {
                let document = ChartDocument::empty_with_line_defaults(
                    draft.name.trim(),
                    draft.bpm,
                    &self.options.new_line_defaults,
                )
                .and_then(|document| {
                    let mut value = document.as_json().clone();
                    value["META"]["level"] = draft.level.clone().into();
                    value["META"]["composer"] = draft.composer.clone().into();
                    value["META"]["charter"] = draft.charter.clone().into();
                    value["META"]["illustrator"] = draft.illustrator.clone().into();
                    value["META"]["backgroundDim"] = draft.background_dim.into();
                    if let Some(ratio) = draft.aspect_ratio {
                        value["META"]["aspectRatio"] = ratio.into();
                        value["META"]["forceAspectRatio"] = true.into();
                    }
                    ChartDocument::from_value(value)
                });
                match document {
                    Ok(document) => {
                        self.files.request = Some(FileRequest::CreateProject { document, media })
                    }
                    Err(error) => self.error = Some(error.to_string()),
                }
            }
            if !open && !self.files.busy {
                self.files.new_chart = None;
                self.files.media = None;
            }
            if let Some(kind) = pick {
                self.open_media_picker(kind);
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(kind) = self.files.media {
            let mut open = true;
            crate::window::Window::new(
                crate::i18n::format("Choose {0}", &[crate::i18n::tr(kind.label())]),
                egui::Id::unique(("media-picker", kind.label())),
            )
            .open(&mut open)
            .dialog()
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                let batch = kind == crate::media::MediaKind::Resource
                    && self.workspace.resource_target.is_none();
                if batch {
                    ui.label(crate::i18n::tr("One file path per line"));
                    ui.add(
                        egui::TextEdit::multiline(&mut self.files.media_path)
                            .desired_rows(4)
                            .desired_width(350.),
                    );
                } else {
                    ui.label(crate::i18n::tr("File path"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.files.media_path).desired_width(350.),
                    );
                }
                if crate::theme::rows::enabled_row(
                    ui,
                    "Use file",
                    !self.files.media_path.trim().is_empty(),
                )
                .clicked()
                {
                    if batch {
                        let files = self
                            .files
                            .media_path
                            .lines()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(|s| {
                                let path = std::path::PathBuf::from(s);
                                let name = path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned();
                                crate::media::MediaFile::new(path, name, false)
                            })
                            .collect();
                        self.workspace_request(crate::workspace_ui::WorkspaceJob::ImportResources(
                            files,
                        ));
                    } else {
                        self.files.request = Some(FileRequest::MediaPath {
                            kind,
                            path: std::path::PathBuf::from(self.files.media_path.trim()),
                        });
                    }
                    self.files.media = None;
                }
            });
            if !open {
                self.files.media = None;
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let Some(package) = &self.files.export_package {
            let mut open = true;
            let mut write = false;
            let resource =
                phistudio_core::resources::ResourceKind::from_name(&package.name).is_some();
            crate::i18n::window(if resource {
                "Export resource"
            } else if package.name.ends_with(".phisounds.json") {
                "Export sound pack…"
            } else if package.name.ends_with(".phiversions.zip") {
                "Export history…"
            } else {
                "Export project"
            })
            .open(&mut open)
            .dialog()
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0., 0.])
            .show(ctx, |ui| {
                ui.label(&package.name);
                ui.label(crate::i18n::tr(if resource {
                    "File path"
                } else if package.name.ends_with(".phisounds.json") {
                    "Sound pack destination (.phisounds.json)"
                } else if package.name.ends_with(".phiversions.zip") {
                    "History archive path"
                } else {
                    "Package destination (.pez)"
                }));
                ui.add(egui::TextEdit::singleline(&mut self.files.export_path).desired_width(360.));
                write = ui
                    .add_enabled(
                        !self.files.export_path.trim().is_empty(),
                        egui::Button::new(crate::i18n::tr(if resource {
                            "Export…"
                        } else if package.name.ends_with(".phisounds.json") {
                            "Export sound pack…"
                        } else {
                            "Export project"
                        })),
                    )
                    .clicked();
            });
            if write {
                self.files.request = Some(FileRequest::WriteExport(
                    self.files.export_path.trim().into(),
                ));
            }
            if !open {
                self.files.export_package = None;
            }
        }
    }
}
