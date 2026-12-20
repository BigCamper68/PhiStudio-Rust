use super::*;
impl Workbench {
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("titlebar")
            .exact_height(40.)
            .frame(
                Frame::none()
                    .fill(panel())
                    .inner_margin(egui::Margin::symmetric(6., 4.)),
            )
            .show(ctx, |ui| {
                self.header_contents(ui);
            });
    }
    pub(super) fn header_contents(&mut self, ui: &mut egui::Ui) {
        // Menu bars in egui 0.21 have their own state, separate from popup memory.
        let dismiss = std::mem::take(&mut self.windows.header_menu) == state::HeaderMenu::Dismiss;
        ui.set_enabled(!self.modal_open());
        ui.horizontal(|ui| {
            let compact = ui.available_width() < 720.;
            let narrow = ui.available_width() < 440.;
            if narrow {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding.x = 4.;
            }
            self.ui_region(ui, "editor.header", |app, ui, id| match id {
                "editor.header.menus" => app.editor_menus(ui, compact, dismiss),
                "editor.header.rate" if !compact => {
                    playback_rate(ui, &mut app.advanced.playback_rate, "playback-rate")
                }
                "editor.header.divider" => {
                    ui.separator();
                }
                "editor.header.seek" => {
                    if narrow {
                        app.seek_bar(ui, ui.available_width().max(32.));
                        return;
                    }
                    let notes_text = crate::i18n::tr("Notes");
                    let notes_width = (ui
                        .painter()
                        .layout_no_wrap(
                            notes_text.clone(),
                            egui::TextStyle::Button.resolve(ui.style()),
                            text(),
                        )
                        .size()
                        .x
                        + ui.spacing().button_padding.x * 2.
                        + 2.)
                        .max(52.);
                    let seek_width = (ui.available_width() * 0.42).clamp(80., 260.).min(
                        (ui.available_width() - notes_width - ui.spacing().item_spacing.x * 2.)
                            .max(32.),
                    );
                    let width = ui.available_width()
                        - seek_width
                        - notes_width
                        - ui.spacing().item_spacing.x * 2.;
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(width.max(0.), 32.), Sense::hover());
                    if rect.width() >= 40. {
                        let name = app
                            .project_options
                            .display_field(app.editor.document(), "name");
                        let mut job = egui::text::LayoutJob::simple(
                            app.multiplayer
                                .title(name.to_string(), app.editor.read_only()),
                            egui::TextStyle::Body.resolve(ui.style()),
                            muted(),
                            rect.width(),
                        );
                        job.wrap.max_rows = 1;
                        let title = ui.fonts(|fonts| fonts.layout_job(job));
                        ui.painter().with_clip_rect(rect).galley(
                            rect.left_center() - egui::vec2(0., title.size().y * 0.5),
                            title,
                        );
                    }
                    if ui
                        .add_sized(
                            [notes_width, 32.],
                            egui::SelectableLabel::new(app.options.seek_notes_only, notes_text),
                        )
                        .on_hover_text(crate::i18n::tr(
                            "Limit seek range to notes · Off: seek across the whole song",
                        ))
                        .clicked()
                    {
                        app.options.seek_notes_only = !app.options.seek_notes_only;
                    }
                    app.seek_bar(ui, seek_width);
                }
                _ => {}
            });
        });
    }
    pub(super) fn editor_menus(&mut self, ui: &mut egui::Ui, compact: bool, dismiss: bool) {
        let ctx = ui.ctx().clone();
        let narrow = ui.available_width() < 440.;
        self.ui_region(ui, "editor.menus", |app, ui, id| match id {
            "editor.menus.file" => {
                ui.menu_button(app.ui_section_title(id, "File"), |ui| {
                    if dismiss {
                        ui.close_menu();
                        return;
                    }
                    app.windows.header_menu = state::HeaderMenu::Open;
                    egui::ScrollArea::vertical()
                        .id_source("file-menu-scroll")
                        .max_height((ctx.screen_rect().height() - 60.).max(60.))
                        .touch_show(ui, |ui| {
                            app.ui_region(ui, "editor.file", |app, ui, id| match id {
                                "editor.file.first-divider" | "editor.file.save-divider" => {
                                    ui.separator();
                                }
                                "editor.file.plugins" => {
                                    app.plugin_editor_menu(ui, phistudio_sdk::EditorMenu::File)
                                }
                                _ => {}
                            });
                        });
                });
            }
            "editor.menus.windows" => {
                ui.menu_button(app.ui_section_title(id, "Windows"), |ui| {
                    if dismiss {
                        ui.close_menu();
                        return;
                    }
                    app.windows.header_menu = state::HeaderMenu::Open;
                    if compact {
                        ui.set_min_width((ctx.screen_rect().width() - 24.).min(260.));
                    }
                    egui::ScrollArea::vertical()
                        .id_source("windows-menu-scroll")
                        .max_height((ctx.screen_rect().height() - 60.).max(60.))
                        .touch_show(ui, |ui| {
                            app.ui_region(ui, "editor.windows", |app, ui, id| match id {
                                "editor.windows.plugins" => {
                                    app.plugin_editor_menu(ui, phistudio_sdk::EditorMenu::Windows)
                                }
                                "editor.windows.compact" => {
                                    if narrow {
                                        ui.checkbox(
                                            &mut app.options.seek_notes_only,
                                            crate::i18n::tr("Notes range"),
                                        );
                                    }
                                    if compact {
                                        ui.separator();
                                        ui.with_layout(egui::Layout::top_down(Align::Min), |ui| {
                                            ui.label(crate::i18n::tr("Playback speed"));
                                        });
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().button_padding.x = 4.;
                                            ui.spacing_mut().item_spacing.x = 4.;
                                            for rate in phistudio_core::PLAYBACK_RATES {
                                                ui.selectable_value(
                                                    &mut app.advanced.playback_rate,
                                                    rate,
                                                    format!("{rate}×"),
                                                );
                                            }
                                        });
                                    }
                                }
                                _ => {}
                            });
                        });
                });
            }
            _ => {}
        });
    }
}

fn playback_rate(ui: &mut egui::Ui, selected: &mut f64, id: &str) {
    egui::ComboBox::from_id_source(id)
        .width(70.)
        .selected_text(format!("{selected}×"))
        .touch_show_ui(ui, |ui| {
            for rate in phistudio_core::PLAYBACK_RATES {
                ui.selectable_value(selected, rate, format!("{rate}×"));
            }
        });
}

impl Workbench {
    pub(super) fn header_control(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        title: Option<&str>,
        menu: bool,
    ) {
        use crate::i18n::tr;
        match key {
            "play" => {
                let label = if self.transport.playing { "Ⅱ" } else { "▶" };
                if !ui
                    .add_sized([36., 32.], egui::Button::new(tr(title.unwrap_or(label))))
                    .on_hover_text(tr("Play / pause · Space"))
                    .clicked()
                {
                    return;
                }
                self.request_editor_playback(!self.transport.playing);
            }
            "save" => {
                let dirty = self.editor.is_dirty();
                let save = if title.is_none() && ui.max_rect().width() < 720. {
                    Action::Save.button(ui, Vec2::new(36., 32.), dirty, !self.files.busy)
                } else {
                    ui.add_enabled(
                        !self.files.busy,
                        egui::Button::new(tr(title.unwrap_or("Save"))),
                    )
                };
                if dirty {
                    ui.painter().circle_filled(
                        save.rect.right_top() + egui::vec2(-4., 4.),
                        3.,
                        accent(),
                    );
                }
                if !save.clicked() {
                    return;
                }
                self.save_action();
            }
            "undo" | "redo" => {
                let redo = key == "redo";
                let enabled = if redo {
                    self.editor.can_redo()
                } else {
                    self.editor.can_undo()
                };
                let response = if let Some(title) = title {
                    ui.add_enabled(enabled, egui::Button::new(tr(title)))
                } else {
                    history_button(ui, redo, enabled)
                };
                if !response.clicked() {
                    return;
                }
                self.history_step(redo);
            }
            _ => return,
        }
        if menu {
            ui.close_menu();
        }
    }

    pub(super) fn file_control(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        title: Option<&str>,
        menu: bool,
    ) {
        use crate::workspace_ui::View;
        let label = match key {
            "projects" => "Projects…",
            "import" => "Import ZIP/PEZ package…",
            "export" => "Export project…",
            "multiplayer" => "Multiplayer",
            "patterns" => "Patterns…",
            "resources" => "Project resources…",
            "versions" if self.current_workspace().is_some() => "Version history",
            "properties" => "Chart properties…",
            "playtest" => "Playtest…",
            "video" => "Export MP4…",
            "save" => "Save",
            _ => return,
        };
        let enabled = match key {
            "projects" => self.managed_storage,
            "resources" => self.current_workspace().is_some(),
            _ => true,
        };
        if !ui
            .add_enabled(
                enabled,
                egui::Button::new(crate::i18n::tr(title.unwrap_or(label))),
            )
            .clicked()
        {
            return;
        }
        match key {
            "projects" => self.open_projects(),
            "import" => self.open_package_action(),
            "export" => self.files.request = Some(crate::files::FileRequest::ExportCurrent),
            "multiplayer" => self.multiplayer.open = true,
            "patterns" => self.open_workspace(View::Patterns),
            "resources" => self.open_workspace(View::Resources),
            "versions" => {
                if let Some(root) = self.current_workspace() {
                    self.open_workspace(View::Versions(root))
                }
            }
            "properties" => self.open_chart_properties(),
            "playtest" => self.playtest.setup = true,
            "video" => self.open_video(),
            "save" => self.save_action(),
            _ => {}
        }
        if menu {
            ui.close_menu();
        }
    }

    pub(super) fn windows_control(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        title: Option<&str>,
        menu: bool,
    ) {
        let label = |default: &str| crate::i18n::tr(title.unwrap_or(default));
        let close = match key {
            "devtools" => {
                let open = ui.button(label("DevTools")).clicked();
                if open {
                    self.plugins.devtools.open = true;
                }
                open
            }
            "sidebar" => {
                ui.checkbox(&mut self.windows.sidebar, label("Sidebar"));
                false
            }
            "preview" => {
                ui.add_enabled(
                    !self.options.preview_behind_grid,
                    egui::Checkbox::new(&mut self.preview.floating, label("Floating preview")),
                );
                false
            }
            "properties" => {
                if ui
                    .checkbox(
                        &mut self.windows.floating_properties,
                        label("Floating properties"),
                    )
                    .changed()
                {
                    self.windows.scroll_to_properties = true;
                }
                false
            }
            "multi-line" => {
                let changed = ui
                    .checkbox(&mut self.multi_line.show, label("Multiple lines"))
                    .changed();
                if changed && self.multi_line.show {
                    self.open_multi_line();
                }
                changed
            }
            "audio" => ui
                .checkbox(&mut self.audio_guide.show, label("Audio guide"))
                .changed(),
            "settings" => ui
                .checkbox(&mut self.windows.settings, label("Settings"))
                .changed(),
            "line" | "bpm" => {
                let (page, name) = if key == "line" {
                    (Panel::Line, "Judge line properties")
                } else {
                    (Panel::Bpm, "BPM timeline")
                };
                if ui
                    .selectable_label(self.windows.dock.current() == Some(page), label(name))
                    .clicked()
                {
                    self.toggle_panel(page);
                    true
                } else {
                    false
                }
            }
            "grid" => {
                ui.checkbox(&mut self.windows.grid, label("Grid settings"));
                false
            }
            "history" => {
                ui.checkbox(&mut self.advanced.history, label("History"));
                false
            }
            "help" => {
                let hit = ui.button(label("Controls and help")).clicked();
                if hit {
                    self.windows.help = true;
                }
                hit
            }
            _ => false,
        };
        if menu && close {
            ui.close_menu();
        }
    }
}
