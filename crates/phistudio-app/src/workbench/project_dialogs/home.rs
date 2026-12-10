use super::*;
use crate::workspace_ui::View;

impl Workbench {
    pub(in super::super) fn projects_home(&mut self, ctx: &egui::Context) {
        self.project_covers
            .get_or_insert_with(crate::covers::Covers::new)
            .update(ctx);
        let current_counts = self.view.counts(&self.editor, self.session);
        let blocked = self.speed_curve.open
            || self.sounds.open
            || self.release_notes_open()
            || self.plugins.permissions_open()
            || self.plugin_provider_modal()
            || self.plugin_file_hook_modal()
            || self.workspace.view.is_some()
            || self.files.busy
            || self.files.recovery.is_some()
            || self.files.new_chart.is_some()
            || self.files.export_package.is_some()
            || self.files.package_dialog
            || self.files.delete_project.is_some();
        let background = ctx.available_rect();
        let gradient_enabled = self.options.theme_gradient.enabled;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(if gradient_enabled {
                        egui::Color32::TRANSPARENT
                    } else {
                        base()
                    })
                    .inner_margin(20.),
            )
            .show(ctx, |ui| {
                if gradient_enabled {
                    crate::theme::gradient::paint(
                        ui.painter(),
                        background,
                        &self.options.theme_gradient,
                    );
                }
                let gutter = ui.spacing().scroll_bar_width
                    + ui.spacing().scroll_bar_inner_margin
                    + ui.spacing().scroll_bar_outer_margin;
                let content_width = (ui.available_width() - gutter).max(1.);
                let button_width = |ui: &egui::Ui, text: &str| {
                    ui.painter()
                        .layout_no_wrap(
                            crate::i18n::tr(text),
                            egui::TextStyle::Button.resolve(ui.style()),
                            crate::theme::text(),
                        )
                        .size()
                        .x
                        + ui.spacing().button_padding.x * 2.
                };
                let full_labels = ["+ Create chart", "Import ZIP/PEZ…", "Export project…"];
                let minimum = |labels: [&str; 3]| {
                    labels.map(|s| button_width(ui, s).max(ui.spacing().interact_size.x))
                };
                let full_minimum = minimum(full_labels);
                let labels = if full_minimum.iter().sum::<f32>() + ui.spacing().item_spacing.x * 2.
                    > content_width
                {
                    ["+ Create chart", "Import…", "Export…"]
                } else {
                    full_labels
                };
                let natural = minimum(labels);
                let spare =
                    content_width - natural.iter().sum::<f32>() - ui.spacing().item_spacing.x * 2.;
                let action_widths = if spare >= 0. {
                    natural.map(|w| w + spare / 3.)
                } else {
                    [content_width; 3]
                };
                ui.scope(|ui| {
                    ui.set_max_width(content_width);
                    ui.horizontal(|ui| {
                        ui.heading(crate::i18n::tr("Projects"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !blocked,
                                    egui::Button::new("×").min_size(egui::vec2(36., 32.)),
                                )
                                .on_hover_text(crate::i18n::tr("Return to editor"))
                                .clicked()
                            {
                                self.show_projects = false;
                            }
                            if ui
                                .add_enabled(
                                    !blocked,
                                    egui::Button::new(crate::i18n::tr("Plugins"))
                                        .min_size(egui::vec2(76., 32.)),
                                )
                                .clicked()
                            {
                                self.plugins.open = true;
                            }
                        });
                    });
                    ui.add_space(12.);
                    ui.add_enabled_ui(!blocked, |ui| {
                        let layout = if spare >= 0. {
                            egui::Layout::left_to_right(egui::Align::Center)
                        } else {
                            egui::Layout::top_down(egui::Align::Min)
                        };
                        let height = if spare >= 0. {
                            32.
                        } else {
                            96. + ui.spacing().item_spacing.y * 2.
                        };
                        ui.allocate_ui_with_layout(
                            egui::vec2(content_width, height),
                            layout,
                            |ui| {
                                if ui
                                    .add_sized(
                                        [action_widths[0], 32.],
                                        egui::Button::new(
                                            RichText::new(crate::i18n::tr(labels[0]))
                                                .color(accent()),
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.files.new_chart = Some(NewChart::default());
                                }
                                if ui
                                    .add_sized(
                                        [action_widths[1], 32.],
                                        egui::Button::new(crate::i18n::tr(labels[1])),
                                    )
                                    .on_hover_text(crate::i18n::tr("Import ZIP/PEZ…"))
                                    .clicked()
                                {
                                    self.open_package_action();
                                }
                                if ui
                                    .add_enabled(
                                        self.file.is_some() || self.editor.is_dirty(),
                                        egui::Button::new(crate::i18n::tr(labels[2]))
                                            .min_size(egui::vec2(action_widths[2], 32.)),
                                    )
                                    .on_hover_text(crate::i18n::tr("Export project…"))
                                    .clicked()
                                {
                                    self.files.request = Some(FileRequest::ExportCurrent);
                                }
                            },
                        );
                    });
                    ui.add_space(12.);
                    ui.separator();
                    if self.files.busy {
                        ui.label(RichText::new(crate::i18n::tr(&self.status)).color(muted()));
                    }
                    if let Some(error) = &self.error {
                        ui.colored_label(flick(), crate::i18n::tr(error));
                    }
                });
                let blocked = self.speed_curve.open
                    || self.sounds.open
                    || self.release_notes_open()
                    || self.plugin_provider_modal()
                    || self.plugin_file_hook_modal()
                    || self.workspace.view.is_some()
                    || self.files.busy
                    || self.files.recovery.is_some()
                    || self.files.new_chart.is_some()
                    || self.files.export_package.is_some()
                    || self.files.package_dialog
                    || self.files.delete_project.is_some();
                let mut selected = None;
                let mut export = None;
                let mut delete = None;
                let mut manage = None;
                if let Some(library) = &self.library {
                    egui::ScrollArea::vertical()
                        .id_source("project-list")
                        .max_height(
                            (ui.available_height()
                                - if self.files.last_deleted.is_some() {
                                    52.
                                } else {
                                    0.
                                })
                            .max(60.),
                        )
                        .touch_show(ui, |ui| {
                            ui.set_max_width(content_width);
                            ui.set_enabled(!blocked);
                            let more_width =
                                button_width(ui, "More…").max(ui.spacing().interact_size.x);
                            let delete_width = button_width(ui, "Delete").max(64.);
                            for project in &library.projects {
                                let current = self
                                    .file
                                    .as_ref()
                                    .is_some_and(|p| p.starts_with(&project.workspace));
                                ui.horizontal(|ui| {
                                    let width = (content_width
                                        - more_width
                                        - delete_width
                                        - ui.spacing().item_spacing.x * 2.)
                                        .max(90.);
                                    let (rect, mut response) = ui.allocate_exact_size(
                                        egui::vec2(width, 64.),
                                        egui::Sense::click(),
                                    );
                                    if ui.is_rect_visible(rect) {
                                        let (notes, events) = if current {
                                            (current_counts.0, Some(current_counts.1))
                                        } else {
                                            (project.notes, project.events)
                                        };
                                        let time = edit_time_label(project.edit_time_ms);
                                        let event_label = events
                                            .map_or_else(|| "—".to_owned(), |n| n.to_string());
                                        let metadata = crate::i18n::format(
                                            "EditTime {0} · {1} events · {2} notes",
                                            &[time.clone(), event_label.clone(), notes.to_string()],
                                        );
                                        response = response.on_hover_text(format!(
                                            "{}\n{}",
                                            metadata, project.source_name
                                        ));
                                        let compact = width < 340.;
                                        let texture = project.cover.as_deref().and_then(|path| {
                                            self.project_covers.as_mut().unwrap().texture(ctx, path)
                                        });
                                        let visuals = ui.style().interact(&response);
                                        let painter = ui.painter().with_clip_rect(rect);
                                        painter.rect_filled(rect, 3., visuals.bg_fill);
                                        let cover = egui::Rect::from_min_size(
                                            rect.min + egui::vec2(6., 6.),
                                            if compact {
                                                egui::vec2(46., 30.)
                                            } else {
                                                egui::vec2(84., 52.)
                                            },
                                        );
                                        painter.rect_filled(cover, 2., panel());
                                        if let Some(texture) = texture {
                                            painter.image(
                                                texture,
                                                cover,
                                                egui::Rect::from_min_max(
                                                    egui::Pos2::ZERO,
                                                    egui::pos2(1., 1.),
                                                ),
                                                if blocked {
                                                    egui::Color32::from_gray(110)
                                                } else {
                                                    egui::Color32::WHITE
                                                },
                                            );
                                        } else {
                                            let center = cover.center();
                                            let scale = if compact { 0.54 } else { 1. };
                                            painter.circle_stroke(
                                                center + egui::vec2(12., -9.) * scale,
                                                4. * scale,
                                                egui::Stroke::new(1_f32, muted()),
                                            );
                                            painter.add(egui::Shape::line(
                                                vec![
                                                    center + egui::vec2(-23., 13.) * scale,
                                                    center + egui::vec2(-8., -4.) * scale,
                                                    center + egui::vec2(4., 7.),
                                                    center + egui::vec2(12., 0.) * scale,
                                                    center + egui::vec2(23., 13.) * scale,
                                                ],
                                                egui::Stroke::new(1_f32, muted()),
                                            ));
                                        }
                                        let text_rect = egui::Rect::from_min_max(
                                            egui::pos2(cover.right() + 12., rect.top()),
                                            rect.max - egui::vec2(10., 0.),
                                        );
                                        let text = painter.with_clip_rect(text_rect);
                                        text.text(
                                            egui::pos2(text_rect.left(), rect.top() + 20.),
                                            Align2::LEFT_CENTER,
                                            format!(
                                                "{}{}",
                                                project.name,
                                                if current {
                                                    crate::i18n::tr("  ·  Current")
                                                } else {
                                                    String::new()
                                                }
                                            ),
                                            egui::FontId::proportional(14.),
                                            visuals.text_color(),
                                        );
                                        let stats_rect = if compact {
                                            rect.shrink2(egui::vec2(6., 0.))
                                        } else {
                                            text_rect
                                        };
                                        let stats = painter.with_clip_rect(stats_rect);
                                        let font = egui::FontId::proportional(12.);
                                        let full = stats.layout_no_wrap(
                                            metadata.clone(),
                                            font.clone(),
                                            muted(),
                                        );
                                        let label = if full.size().x <= stats_rect.width() {
                                            let with_source =
                                                format!("{metadata} · {}", project.source_name);
                                            if stats
                                                .layout_no_wrap(
                                                    with_source.clone(),
                                                    font.clone(),
                                                    muted(),
                                                )
                                                .size()
                                                .x
                                                <= stats_rect.width()
                                            {
                                                with_source
                                            } else {
                                                metadata
                                            }
                                        } else {
                                            format!(
                                                "◷ {time}  ◇ {}  ♪ {}",
                                                events
                                                    .map_or_else(|| "—".to_owned(), compact_count),
                                                compact_count(notes)
                                            )
                                        };
                                        let galley = stats.layout_no_wrap(
                                            label.clone(),
                                            font.clone(),
                                            muted(),
                                        );
                                        let font = if label.starts_with('◷')
                                            && galley.size().x > stats.clip_rect().width()
                                        {
                                            egui::FontId::proportional(
                                                (12. * (stats.clip_rect().width() - 2.)
                                                    / galley.size().x)
                                                    .floor()
                                                    .clamp(8., 12.),
                                            )
                                        } else {
                                            font
                                        };
                                        stats.text(
                                            egui::pos2(
                                                stats_rect.left(),
                                                rect.top() + if compact { 51. } else { 42. },
                                            ),
                                            Align2::LEFT_CENTER,
                                            label,
                                            font,
                                            muted(),
                                        );
                                    }
                                    if response.clicked() {
                                        if current {
                                            self.show_projects = false;
                                        } else {
                                            selected = Some(project.workspace.clone());
                                        }
                                    }
                                    let popup =
                                        ui.make_persistent_id(("project-more", &project.workspace));
                                    let more = ui.add_sized(
                                        [more_width, 64.],
                                        egui::Button::new(crate::i18n::tr("More…")),
                                    );
                                    if more.clicked() {
                                        ui.memory_mut(|mem| mem.toggle_popup(popup));
                                    }
                                    if !blocked && ui.is_rect_visible(more.rect) {
                                        // Keep the popup clear of both the trigger and the bottom edge.
                                        let side = if more.rect.center().y
                                            < ctx.screen_rect().center().y
                                        {
                                            egui::AboveOrBelow::Below
                                        } else {
                                            egui::AboveOrBelow::Above
                                        };
                                        egui::popup::popup_above_or_below_widget(
                                            ui,
                                            popup,
                                            &more,
                                            side,
                                            |ui| {
                                                ui.set_width(180.);
                                                if ui.button(crate::i18n::tr("Export…")).clicked()
                                                {
                                                    export = Some(project.workspace.clone());
                                                }
                                                if ui
                                                    .button(crate::i18n::tr("Rename / duplicate…"))
                                                    .clicked()
                                                {
                                                    manage = Some((
                                                        View::Project(project.workspace.clone()),
                                                        project.name.clone(),
                                                    ));
                                                }
                                                if ui.button(crate::i18n::tr("Versions…")).clicked()
                                                {
                                                    manage = Some((
                                                        View::Versions(project.workspace.clone()),
                                                        String::new(),
                                                    ));
                                                }
                                            },
                                        );
                                    } else if ui.memory(|mem| mem.is_popup_open(popup)) {
                                        ui.memory_mut(|mem| mem.close_popup());
                                    }
                                    if ui
                                        .add_sized(
                                            [delete_width, 64.],
                                            egui::Button::new(
                                                RichText::new(crate::i18n::tr("Delete"))
                                                    .color(flick()),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        delete =
                                            Some((project.workspace.clone(), project.name.clone()));
                                    }
                                });
                                ui.add_space(4.);
                            }
                            if library.projects.is_empty() {
                                ui.label(crate::i18n::tr(
                                    "Create a chart or import a ZIP/PEZ package to start.",
                                ));
                            }
                            if !library.issues.is_empty() {
                                ui.collapsing(
                                    {
                                        let __i18n_arg_0 = &(library.issues.len());
                                        crate::i18n::format(
                                            "{0} project warnings",
                                            &[__i18n_arg_0.to_string()],
                                        )
                                    },
                                    |ui| {
                                        for issue in &library.issues {
                                            ui.colored_label(flick(), crate::i18n::tr(issue));
                                        }
                                    },
                                );
                            }
                        });
                }
                if let Some(trash) = &self.files.last_deleted {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.label({
                            let __i18n_arg_0 = &(trash.name);
                            crate::i18n::format("Deleted: {0}", std::slice::from_ref(__i18n_arg_0))
                        });
                        if ui
                            .add_enabled(
                                !blocked,
                                egui::Button::new(crate::i18n::tr("Undo delete")),
                            )
                            .clicked()
                        {
                            self.files.request = Some(FileRequest::UndoDelete(trash.clone()));
                        }
                    });
                }
                if let Some(target) = delete {
                    self.files.delete_project = Some(target);
                }
                if let Some((view, name)) = manage {
                    self.workspace.name = name;
                    self.open_workspace(view);
                }
                if let Some(workspace) = selected {
                    self.files.request = Some(FileRequest::OpenProject(workspace));
                }
                if let Some(workspace) = export {
                    self.files.request = Some(FileRequest::ExportProject(workspace));
                }
            });
    }
}

fn edit_time_label(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    if seconds < 3600 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            (seconds / 60) % 60,
            seconds % 60
        )
    }
}
fn compact_count(count: usize) -> String {
    if count >= 1_000_000 {
        format!("{:.1}m", count as f64 / 1_000_000.)
    } else if count >= 10_000 {
        format!("{:.1}k", count as f64 / 1000.)
    } else {
        count.to_string()
    }
}
