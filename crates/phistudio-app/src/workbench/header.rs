use super::*;
impl Workbench {
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        // Menu bars in egui 0.21 have their own state, separate from popup memory.
        let dismiss = std::mem::take(&mut self.windows.header_menu) == state::HeaderMenu::Dismiss;
        egui::TopBottomPanel::top("titlebar")
            .exact_height(40.)
            .frame(
                Frame::none()
                    .fill(panel())
                    .inner_margin(egui::Margin::symmetric(6., 4.)),
            )
            .show(ctx, |ui| {
                ui.set_enabled(!self.modal_open());
                ui.horizontal(|ui| {
                    let compact = ctx.screen_rect().width() < 720.;
                    let narrow = ctx.screen_rect().width() < 440.;
                    if narrow {
                        ui.spacing_mut().item_spacing.x = 2.;
                        ui.spacing_mut().button_padding.x = 4.;
                    }
                    ui.menu_button(crate::i18n::tr("File"), |ui| {
                        if dismiss {
                            ui.close_menu();
                            return;
                        }
                        self.windows.header_menu = state::HeaderMenu::Open;
                        egui::ScrollArea::vertical()
                            .id_source("file-menu-scroll")
                            .max_height((ctx.screen_rect().height() - 60.).max(60.))
                            .touch_show(ui, |ui| {
                                if ui
                                    .add_enabled(
                                        self.managed_storage,
                                        egui::Button::new(crate::i18n::tr("Projects…")),
                                    )
                                    .clicked()
                                {
                                    self.open_projects();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .button(crate::i18n::tr("Import ZIP/PEZ package…"))
                                    .clicked()
                                {
                                    self.open_package_action();
                                    ui.close_menu();
                                }
                                if ui.button(crate::i18n::tr("Export project…")).clicked()
                                    && self.finish_shader_source()
                                {
                                    self.files.request =
                                        Some(crate::files::FileRequest::ExportCurrent);
                                    ui.close_menu();
                                }
                                if ui.button(crate::i18n::tr("Multiplayer")).clicked() {
                                    self.multiplayer.open = true;
                                    ui.close_menu();
                                }
                                if ui.button(crate::i18n::tr("Patterns…")).clicked() {
                                    self.open_workspace(crate::workspace_ui::View::Patterns);
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        self.current_workspace().is_some(),
                                        egui::Button::new(crate::i18n::tr("Project resources…")),
                                    )
                                    .clicked()
                                {
                                    self.open_workspace(crate::workspace_ui::View::Resources);
                                    ui.close_menu();
                                }
                                if let Some(workspace) = self.current_workspace()
                                    && ui.button(crate::i18n::tr("Project versions…")).clicked()
                                {
                                    self.open_workspace(crate::workspace_ui::View::Versions(
                                        workspace,
                                    ));
                                    ui.close_menu();
                                }
                                if ui.button(crate::i18n::tr("Chart properties…")).clicked() {
                                    self.open_chart_properties();
                                    ui.close_menu();
                                }
                                if ui.button(crate::i18n::tr("Playtest…")).clicked() {
                                    self.playtest.setup = true;
                                    ui.close_menu();
                                }
                                if ui.button(crate::i18n::tr("Export MP4…")).clicked() {
                                    self.open_video();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button(crate::i18n::tr("Save")).clicked() {
                                    self.save_action();
                                    ui.close_menu();
                                }
                                self.plugin_editor_menu(ui, phistudio_sdk::EditorMenu::File);
                            });
                    });
                    ui.menu_button(crate::i18n::tr("Windows"), |ui| {
                        if dismiss {
                            ui.close_menu();
                            return;
                        }
                        self.windows.header_menu = state::HeaderMenu::Open;
                        if compact {
                            ui.set_min_width((ctx.screen_rect().width() - 24.).min(260.));
                        }
                        egui::ScrollArea::vertical()
                            .id_source("windows-menu-scroll")
                            .max_height((ctx.screen_rect().height() - 60.).max(60.))
                            .touch_show(ui, |ui| {
                                ui.checkbox(&mut self.windows.sidebar, crate::i18n::tr("Sidebar"));
                                ui.add_enabled(
                                    !self.options.preview_behind_grid,
                                    egui::Checkbox::new(
                                        &mut self.preview.floating,
                                        crate::i18n::tr("Floating preview"),
                                    ),
                                );
                                if ui
                                    .checkbox(
                                        &mut self.windows.floating_properties,
                                        crate::i18n::tr("Floating properties"),
                                    )
                                    .changed()
                                {
                                    self.windows.scroll_to_properties = true;
                                }
                                if ui
                                    .checkbox(
                                        &mut self.multi_line.show,
                                        crate::i18n::tr("Multiple lines"),
                                    )
                                    .changed()
                                {
                                    if self.multi_line.show {
                                        self.open_multi_line();
                                    }
                                    ui.close_menu();
                                }
                                if ui
                                    .checkbox(
                                        &mut self.audio_guide.show,
                                        crate::i18n::tr("Audio guide"),
                                    )
                                    .changed()
                                {
                                    ui.close_menu();
                                }
                                if ui
                                    .checkbox(
                                        &mut self.windows.settings,
                                        crate::i18n::tr("Settings"),
                                    )
                                    .changed()
                                {
                                    ui.close_menu();
                                }
                                for (page, key) in [
                                    (Panel::Line, "Judge line properties"),
                                    (Panel::Bpm, "BPM timeline"),
                                ] {
                                    if ui
                                        .selectable_label(
                                            self.windows.dock.current() == Some(page),
                                            crate::i18n::tr(key),
                                        )
                                        .clicked()
                                    {
                                        self.toggle_panel(page);
                                        ui.close_menu();
                                    }
                                }
                                ui.checkbox(
                                    &mut self.windows.grid,
                                    crate::i18n::tr("Grid settings"),
                                );
                                ui.checkbox(&mut self.advanced.history, crate::i18n::tr("History"));
                                self.plugin_editor_menu(ui, phistudio_sdk::EditorMenu::Windows);
                                if narrow {
                                    ui.checkbox(
                                        &mut self.options.seek_notes_only,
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
                                                &mut self.advanced.playback_rate,
                                                rate,
                                                format!("{rate}×"),
                                            );
                                        }
                                    });
                                }
                                if ui.button(crate::i18n::tr("Controls and help")).clicked() {
                                    self.windows.help = true;
                                    ui.close_menu();
                                }
                            });
                    });
                    if !compact {
                        playback_rate(ui, &mut self.advanced.playback_rate, "playback-rate");
                    }
                    ui.separator();
                    if ui
                        .add_sized(
                            [36., 32.],
                            egui::Button::new(if self.transport.playing { "Ⅱ" } else { "▶" }),
                        )
                        .on_hover_text(crate::i18n::tr("Play / pause · Space"))
                        .clicked()
                    {
                        self.request_editor_playback(!self.transport.playing, true);
                    }
                    let dirty = self.editor.is_dirty();
                    let save = if compact {
                        Action::Save.button(ui, Vec2::new(36., 32.), dirty, !self.files.busy)
                    } else {
                        ui.add_enabled(!self.files.busy, egui::Button::new(crate::i18n::tr("Save")))
                    };
                    if dirty {
                        ui.painter().circle_filled(
                            save.rect.right_top() + egui::vec2(-4., 4.),
                            3.,
                            accent(),
                        );
                    }
                    if save.clicked() {
                        self.save_action();
                    }
                    if history_button(ui, false, self.editor.can_undo()).clicked() {
                        self.history_step(false);
                    }
                    if history_button(ui, true, self.editor.can_redo()).clicked() {
                        self.history_step(true);
                    }
                    if narrow {
                        self.seek_bar(ui, ui.available_width().max(32.));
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
                        let name = self
                            .project_options
                            .display_field(self.editor.document(), "name");
                        let mut job = egui::text::LayoutJob::simple(
                            self.multiplayer
                                .title(name.to_string(), self.editor.read_only()),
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
                            egui::SelectableLabel::new(self.options.seek_notes_only, notes_text),
                        )
                        .on_hover_text(crate::i18n::tr(
                            "Limit seek range to notes · Off: seek across the whole song",
                        ))
                        .clicked()
                    {
                        self.options.seek_notes_only = !self.options.seek_notes_only;
                    }
                    self.seek_bar(ui, seek_width);
                });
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
