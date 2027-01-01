use super::*;
impl Workbench {
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        ctx.root_ui(|root| {
            egui::Panel::top("titlebar")
                .exact_size(40.)
                .frame(
                    Frame::new()
                        .fill(panel())
                        .inner_margin(egui::Margin::symmetric(6, 4)),
                )
                .show(root, |ui| {
                    self.header_contents(ui);
                })
        });
    }
    pub(super) fn header_contents(&mut self, ui: &mut egui::Ui) {
        // Menu bars in egui 0.21 have their own state, separate from popup memory.
        let dismiss = std::mem::take(&mut self.windows.header_menu) == state::HeaderMenu::Dismiss;
        if self.modal_open() {
            ui.disable()
        };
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
                        let title = ui.fonts_mut(|fonts| fonts.layout_job(job));
                        ui.painter().with_clip_rect(rect).galley(
                            rect.left_center() - egui::vec2(0., title.size().y * 0.5),
                            title,
                            egui::Color32::WHITE,
                        );
                    }
                    if ui
                        .add_sized(
                            [notes_width, 32.],
                            egui::Button::selectable(app.options.seek_notes_only, notes_text),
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
        use egui::PopupCloseBehavior::{CloseOnClick, CloseOnClickOutside};
        let narrow = ui.available_width() < 440.;
        let wide = ui.available_width() >= 960.;
        self.ui_region(ui, "editor.menus", |app, ui, id| match id {
            "editor.menus.file" => {
                crate::scroll::menu(
                    ui,
                    super::ui_tree::icons::menu_title(app.ui_section_title(id, "File"), true, wide),
                    150.,
                    CloseOnClickOutside,
                    |ui| {
                        if dismiss {
                            ui.close();
                            return;
                        }
                        app.windows.header_menu = state::HeaderMenu::Open;
                        app.ui_region(ui, "editor.file", |app, ui, id| match id {
                            "editor.file.first-divider" | "editor.file.save-divider" => {
                                ui.separator();
                            }
                            "editor.file.plugins" => {
                                app.plugin_editor_menu(ui, phistudio_sdk::EditorMenu::File)
                            }
                            _ => {}
                        });
                    },
                );
            }
            "editor.menus.windows" => {
                crate::scroll::menu(
                    ui,
                    super::ui_tree::icons::menu_title(
                        app.ui_section_title(id, "Windows"),
                        false,
                        wide,
                    ),
                    if compact { 260. } else { 150. },
                    CloseOnClick,
                    |ui| {
                        if dismiss {
                            ui.close();
                            return;
                        }
                        app.windows.header_menu = state::HeaderMenu::Open;
                        app.ui_region(ui, "editor.windows", |app, ui, id| match id {
                            "editor.windows.plugins" => {
                                app.plugin_editor_menu(ui, phistudio_sdk::EditorMenu::Windows)
                            }
                            "editor.windows.compact" => {
                                if narrow {
                                    crate::theme::checkbox(
                                        ui,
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
                    },
                );
            }
            _ => {}
        });
    }
}

fn playback_rate(ui: &mut egui::Ui, selected: &mut f64, id: &str) {
    TouchCombo::from_id_salt(id)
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
        face: super::ui_tree::Face,
    ) {
        use crate::i18n::tr;
        match key {
            "play" => {
                if !(if face.stock() && !menu {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(36., 32.), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            ui.is_enabled(),
                            tr("Play / pause"),
                        )
                    });
                    let fg = ButtonKind::Primary.paint(ui, &response);
                    let c = rect.center();
                    if self.transport.playing {
                        for x in [-3., 3.] {
                            ui.painter().rect_filled(
                                egui::Rect::from_center_size(
                                    c + egui::vec2(x, 0.),
                                    Vec2::new(3., 13.),
                                ),
                                0.5,
                                fg,
                            );
                        }
                    } else {
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![
                                c + egui::vec2(-4., -7.),
                                c + egui::vec2(7., 0.),
                                c + egui::vec2(-4., 7.),
                            ],
                            fg,
                            egui::Stroke::NONE,
                        ));
                    }
                    response
                } else {
                    face.draw(
                        ui,
                        tr(title.unwrap_or("Play / pause")),
                        true,
                        self.transport.playing,
                    )
                })
                .on_hover_text(self.shortcut_hint("Play / pause"))
                .clicked()
                {
                    return;
                }
                self.request_editor_playback(!self.transport.playing);
            }
            "save" => {
                let dirty = self.unsaved_edits();
                let enabled =
                    !self.files.busy && !self.files.saving && self.multiplayer.copies_allowed();
                let save = if face.stock() && !menu {
                    let width = if ui.ctx().viewport_rect().width() >= 960. {
                        let label = ui.painter().layout_no_wrap(
                            tr("Save"),
                            egui::TextStyle::Button.resolve(ui.style()),
                            text(),
                        );
                        36. + label.size().x
                    } else {
                        36.
                    };
                    Action::Save
                        .button(ui, Vec2::new(width, 32.), dirty, enabled)
                        .on_hover_text(self.shortcut_hint("Save"))
                } else {
                    face.draw(ui, tr(title.unwrap_or("Save")), enabled, dirty)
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
                let response = if !face.original() {
                    face.draw(
                        ui,
                        tr(title.unwrap_or(if redo { "Redo" } else { "Undo" })),
                        enabled,
                        false,
                    )
                } else if let Some(title) = title {
                    ui.add_enabled(enabled, egui::Button::new(tr(title)))
                } else {
                    (if redo { Action::Redo } else { Action::Undo })
                        .button(ui, Vec2::splat(32.), false, enabled)
                        .on_hover_text(self.shortcut_hint(if redo { "Redo" } else { "Undo" }))
                };
                if !response.clicked() {
                    return;
                }
                self.history_step(redo);
            }
            _ => return,
        }
        if menu {
            ui.close();
        }
    }

    pub(super) fn file_control(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        title: Option<&str>,
        menu: bool,
        face: super::ui_tree::Face,
    ) {
        use crate::workspace_ui::View;
        let label = match key {
            "projects" => "Projects…",
            "import" => "Import ZIP/PEZ package…",
            "export" => "Export project…",
            "multiplayer" => "Multiplayer",
            "patterns" => "Patterns…",
            "resources" => "Project resources…",
            "versions" if self.current_workspace().is_some() => "Project versions",
            "properties" => "Chart properties…",
            "playtest" => "Playtest…",
            "video" => "Export MP4…",
            "save" if self.multiplayer.temporary() => "Save a copy",
            "save" => "Save",
            _ => return,
        };
        let enabled = match key {
            "projects" => self.managed_storage,
            "save" => !self.files.saving && self.multiplayer.copies_allowed(),
            "export" => self.multiplayer.copies_allowed(),
            "resources" => self.multiplayer.temporary() || self.current_workspace().is_some(),
            _ => true,
        };
        if !face
            .draw(ui, crate::i18n::tr(title.unwrap_or(label)), enabled, false)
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
            ui.close();
        }
    }

    pub(super) fn windows_control(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        title: Option<&str>,
        menu: bool,
        face: super::ui_tree::Face,
    ) {
        let label = |default: &str| crate::i18n::tr(title.unwrap_or(default));
        let close = match key {
            "participants" if self.multiplayer.active() => {
                let hit = face
                    .select(
                        ui,
                        self.participants_label(),
                        true,
                        self.windows.dock.current() == Some(Panel::Participants),
                    )
                    .clicked();
                if hit {
                    self.toggle_panel(Panel::Participants);
                }
                hit
            }
            "devtools" => {
                let open = face.draw(ui, label("DevTools"), true, false).clicked();
                if open {
                    self.plugins.devtools.open = true;
                }
                open
            }
            "sidebar" => face
                .check(ui, &mut self.windows.sidebar, label("Sidebar"), true)
                .changed(),
            "preview" => face
                .check(
                    ui,
                    &mut self.preview.floating,
                    label("Floating preview"),
                    !self.options.preview_behind_grid,
                )
                .changed(),
            "properties" => {
                let changed = face
                    .check(
                        ui,
                        &mut self.windows.floating_properties,
                        label("Floating properties"),
                        true,
                    )
                    .changed();
                if changed {
                    self.windows.scroll_to_properties = true;
                }
                changed
            }
            "multi-line" => {
                let changed = face
                    .check(ui, &mut self.multi_line.show, label("Multiple lines"), true)
                    .changed();
                if changed && self.multi_line.show {
                    self.open_multi_line();
                }
                changed
            }
            "audio" => face
                .check(ui, &mut self.audio_guide.show, label("Audio guide"), true)
                .changed(),
            "settings" => face
                .check(ui, &mut self.windows.settings, label("Settings"), true)
                .changed(),
            "line" | "bpm" => {
                let (page, name) = if key == "line" {
                    (Panel::Line, "Judge line properties")
                } else {
                    (Panel::Bpm, "BPM timeline")
                };
                if face
                    .select(
                        ui,
                        label(name),
                        true,
                        self.windows.dock.current() == Some(page),
                    )
                    .clicked()
                {
                    self.toggle_panel(page);
                    true
                } else {
                    false
                }
            }
            "grid" => face
                .check(ui, &mut self.windows.grid, label("Grid settings"), true)
                .changed(),
            "history" => face
                .check(
                    ui,
                    &mut self.advanced.history,
                    label("Action history"),
                    true,
                )
                .changed(),
            "help" => {
                let hit = face
                    .draw(ui, label("Controls and help"), true, false)
                    .clicked();
                if hit {
                    self.windows.help = true;
                }
                hit
            }
            _ => false,
        };
        if menu && close {
            ui.close();
        }
    }
}
