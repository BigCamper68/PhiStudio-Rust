use super::*;
use crate::workspace_ui::View;

impl Workbench {
    fn projects_blocked(&self) -> bool {
        self.multiplayer.open
            || self.speed_curve.open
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
            || self.files.delete_project.is_some()
    }

    pub(in super::super) fn projects_home(&mut self, ctx: &egui::Context) {
        self.project_covers
            .get_or_insert_with(crate::covers::Covers::new)
            .update(ctx);
        let picking = self.lobby.picking_project();
        let blocked = self.projects_blocked();
        let short = ctx.viewport_rect().height() < 400.;
        let background = ctx.content_rect();
        let gradient_enabled = self.options.theme_gradient.enabled;
        ctx.root_ui(|root| {
            egui::CentralPanel::default_margins()
                .frame(
                    egui::Frame::new()
                        .fill(if gradient_enabled {
                            egui::Color32::TRANSPARENT
                        } else {
                            base()
                        })
                        .inner_margin(egui::Margin::symmetric(20, if short { 8 } else { 20 })),
                )
                .show(root, |ui| {
                    if gradient_enabled {
                        crate::theme::gradient::paint(
                            ui.painter(),
                            background,
                            &self.options.theme_gradient,
                        );
                    }
                    let gutter = ui.spacing().scroll.bar_width
                        + ui.spacing().scroll.bar_inner_margin
                        + ui.spacing().scroll.bar_outer_margin;
                    let content_width = (ui.available_width() - gutter).max(1.);
                    if self.lobby.open && !picking {
                        self.multiplayer_home(ui, content_width, short);
                        return;
                    }
                    let current_counts = self.view.counts(&self.editor, self.session);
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
                    let labels = if full_minimum.iter().sum::<f32>()
                        + ui.spacing().item_spacing.x * 2.
                        > content_width
                    {
                        ["+ Create chart", "Import…", "Export…"]
                    } else {
                        full_labels
                    };
                    let natural = minimum(labels);
                    let spare = content_width
                        - natural.iter().sum::<f32>()
                        - ui.spacing().item_spacing.x * 2.;
                    let action_widths = if spare >= 0. {
                        natural.map(|w| w + spare / 3.)
                    } else {
                        [content_width; 3]
                    };
                    let mut query_changed = false;
                    let search = !self.files.project_search.is_empty()
                        || self
                            .library
                            .as_ref()
                            .is_some_and(|library| !library.projects.is_empty());
                    ui.scope(|ui| {
                        ui.set_max_width(content_width);
                        if picking {
                            if blocked {
                                ui.disable()
                            };
                            query_changed = self.room_picker_header(ui, content_width, short);
                            return;
                        }
                        let gap = ui.spacing().item_spacing.x;
                        let buttons = button_width(ui, "Plugins").max(76.)
                            + button_width(ui, "Multiplayer").max(76.)
                            + 36.
                            + gap * 2.;
                        let title = crate::i18n::tr("Projects");
                        let title_width = ui
                            .painter()
                            .layout_no_wrap(
                                title.clone(),
                                egui::TextStyle::Heading.resolve(ui.style()),
                                crate::theme::text(),
                            )
                            .size()
                            .x;
                        let separate_title = title_width + gap + buttons > content_width;
                        if separate_title {
                            ui.heading(&title);
                        }
                        let mut inline_search = false;
                        ui.horizontal(|ui| {
                            if !separate_title {
                                ui.heading(title);
                            }
                            let available = ui.available_width() - buttons - gap;
                            if search && available >= 130. {
                                inline_search = true;
                                ui.add_enabled_ui(!blocked, |ui| {
                                    query_changed = crate::form::search(
                                        ui,
                                        "project-search",
                                        &mut self.files.project_search,
                                        "Search projects…",
                                        available.min(380.),
                                    );
                                });
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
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
                                    if ui
                                        .add_enabled(
                                            !blocked && !self.files.recovery_loading,
                                            egui::Button::new(crate::i18n::tr("Multiplayer"))
                                                .min_size(egui::vec2(76., 32.)),
                                        )
                                        .clicked()
                                    {
                                        self.open_room_browser();
                                    }
                                },
                            );
                        });
                        ui.add_space(if short { 2. } else { 12. });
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
                        ui.add_space(if short { 2. } else { 12. });
                        if search && !inline_search {
                            ui.horizontal(|ui| {
                                if blocked {
                                    ui.disable()
                                };
                                query_changed = crate::form::search(
                                    ui,
                                    "project-search",
                                    &mut self.files.project_search,
                                    "Search projects…",
                                    content_width,
                                );
                            });
                        }
                        ui.separator();
                        if self.files.busy {
                            ui.label(RichText::new(crate::i18n::tr(&self.status)).color(muted()));
                        }
                        if let Some(error) = &self.error {
                            ui.colored_label(flick(), crate::i18n::tr(error));
                        }
                    });
                    let blocked = self.projects_blocked();
                    let query = if picking {
                        &self.lobby.project_query
                    } else {
                        &self.files.project_search
                    };
                    let terms: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
                    let mut selected = None;
                    let mut export = None;
                    let mut delete = None;
                    let mut manage = None;
                    if let Some(library) = &self.library {
                        let mut list = egui::ScrollArea::vertical()
                            .id_salt(if picking {
                                "room-project-list"
                            } else {
                                "project-list"
                            })
                            .min_scrolled_height(0.);
                        if query_changed {
                            list = list.vertical_scroll_offset(0.);
                        }
                        list.max_height(
                            (ui.available_height()
                                - if !picking && self.files.last_deleted.is_some() {
                                    52.
                                } else {
                                    0.
                                })
                            .max(1.),
                        )
                        .touch_show(ui, |ui| {
                            ui.set_max_width(content_width);
                            if blocked {
                                ui.disable()
                            };
                            let more_width =
                                button_width(ui, "More…").max(ui.spacing().interact_size.x);
                            let compact_actions = content_width < 960.;
                            let delete_width = button_width(ui, "Delete").max(64.);
                            let mut found = false;
                            for project in &library.projects {
                                if !terms.is_empty() {
                                    let name = project.name.to_lowercase();
                                    let source = project.source_name.to_lowercase();
                                    if !terms
                                        .iter()
                                        .all(|term| name.contains(term) || source.contains(term))
                                    {
                                        continue;
                                    }
                                }
                                found = true;
                                let current = self
                                    .file
                                    .as_ref()
                                    .is_some_and(|p| p.starts_with(&project.workspace));
                                ui.horizontal(|ui| {
                                    let width = if picking {
                                        content_width
                                    } else {
                                        (content_width
                                            - more_width
                                            - ui.spacing().item_spacing.x
                                            - if compact_actions {
                                                0.
                                            } else {
                                                delete_width + ui.spacing().item_spacing.x
                                            })
                                        .max(90.)
                                    };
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
                                            "{}\n{}\n{}",
                                            project.name, metadata, project.source_name
                                        ));
                                        let compact = width < 340.;
                                        let texture = project.cover.as_deref().and_then(|path| {
                                            self.project_covers.as_mut().unwrap().texture(ctx, path)
                                        });
                                        let visuals = ui.style().interact(&response);
                                        let painter = ui.painter().with_clip_rect(rect);
                                        painter.rect_filled(
                                            rect,
                                            visuals.corner_radius,
                                            visuals.bg_fill,
                                        );
                                        if current {
                                            painter.rect_stroke(
                                                rect.shrink(1.),
                                                visuals.corner_radius,
                                                egui::Stroke::new(1.5_f32, accent()),
                                                egui::StrokeKind::Middle,
                                            );
                                        }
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
                                        let mut title = egui::text::LayoutJob::simple(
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
                                            if current {
                                                accent()
                                            } else {
                                                visuals.text_color()
                                            },
                                            text_rect.width().max(1.),
                                        );
                                        title.wrap.max_rows = 1;
                                        let title = ui.fonts_mut(|fonts| fonts.layout_job(title));
                                        text.galley(
                                            egui::pos2(
                                                text_rect.left(),
                                                rect.top() + 20. - title.size().y * 0.5,
                                            ),
                                            title,
                                            egui::Color32::WHITE,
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
                                        if current && !picking {
                                            self.show_projects = false;
                                        } else {
                                            selected = Some(project.workspace.clone());
                                        }
                                    }
                                    if picking {
                                        return;
                                    }
                                    match project_actions(
                                        ui,
                                        &project.workspace,
                                        more_width,
                                        (!compact_actions).then_some(delete_width),
                                    ) {
                                        Some(ProjectAction::Export) => {
                                            export = Some(project.workspace.clone())
                                        }
                                        Some(ProjectAction::Rename) => {
                                            manage = Some((
                                                View::Project(project.workspace.clone()),
                                                project.name.clone(),
                                            ))
                                        }
                                        Some(ProjectAction::Versions) => {
                                            manage = Some((
                                                View::Versions(project.workspace.clone()),
                                                String::new(),
                                            ))
                                        }
                                        Some(ProjectAction::Delete) => {
                                            delete = Some((
                                                project.workspace.clone(),
                                                project.name.clone(),
                                            ))
                                        }
                                        None => {}
                                    }
                                });
                                ui.add_space(4.);
                            }
                            if library.projects.is_empty() && !picking {
                                ui.label(crate::i18n::tr(
                                    "Create a chart or import a ZIP/PEZ package to start.",
                                ));
                            }
                            if !found && !library.projects.is_empty() {
                                ui.label(crate::i18n::tr("No matching projects"));
                            }
                            if !picking && !library.issues.is_empty() {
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
                    if picking {
                        if let Some(path) = selected {
                            self.choose_room_project(path);
                        }
                        return;
                    }
                    if let Some(trash) = &self.files.last_deleted {
                        ui.separator();
                        ui.horizontal(|ui| {
                            let undo = crate::i18n::tr("Undo delete");
                            let width = (content_width
                                - button_width(ui, "Undo delete")
                                - ui.spacing().item_spacing.x)
                                .max(1.);
                            let label = crate::i18n::format(
                                "Deleted: {0}",
                                std::slice::from_ref(&trash.name),
                            );
                            let mut job = egui::text::LayoutJob::simple(
                                label.clone(),
                                egui::TextStyle::Body.resolve(ui.style()),
                                text(),
                                width,
                            );
                            job.wrap.max_rows = 1;
                            ui.label(ui.fonts_mut(|fonts| fonts.layout_job(job)))
                                .on_hover_text(label);
                            if ui.add_enabled(!blocked, egui::Button::new(undo)).clicked() {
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
                })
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

enum ProjectAction {
    Export,
    Rename,
    Versions,
    Delete,
}

fn project_actions(
    ui: &mut egui::Ui,
    workspace: &std::path::Path,
    more_width: f32,
    delete_width: Option<f32>,
) -> Option<ProjectAction> {
    use crate::i18n::tr;
    let popup = ui.make_persistent_id(("project-more", workspace));
    let more = ui.add_sized([more_width, 64.], egui::Button::new(tr("More…")));
    if more.clicked() {
        egui::Popup::toggle_id(ui.ctx(), popup);
    }
    let mut action = None;
    if ui.is_enabled() && ui.is_rect_visible(more.rect) {
        let screen = ui.ctx().viewport_rect();
        let side = if more.rect.center().y < screen.center().y {
            egui::RectAlign::BOTTOM_START
        } else {
            egui::RectAlign::TOP_START
        };
        egui::Popup::from_response(&more)
            .id(popup)
            .open_memory(None)
            .align(side)
            .show(|ui| {
                ui.set_width(210.);
                egui::ScrollArea::vertical()
                    .id_salt("project-menu")
                    .max_height((screen.height() - 32.).max(36.))
                    .min_scrolled_height(0.)
                    .touch_show_y(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                            for (label, choice) in [
                                ("Export…", ProjectAction::Export),
                                ("Rename / duplicate…", ProjectAction::Rename),
                                ("Versions…", ProjectAction::Versions),
                            ] {
                                if ui.button(tr(label)).clicked() {
                                    action = Some(choice);
                                }
                            }
                            if delete_width.is_none() {
                                ui.separator();
                                if ui
                                    .button(RichText::new(tr("Delete")).color(flick()))
                                    .clicked()
                                {
                                    action = Some(ProjectAction::Delete);
                                }
                            }
                        });
                    });
            });
    } else if egui::Popup::is_id_open(ui.ctx(), popup) {
        egui::Popup::close_all(ui.ctx());
    }
    if let Some(width) = delete_width
        && ui
            .add_sized(
                [width, 64.],
                egui::Button::new(RichText::new(tr("Delete")).color(flick())),
            )
            .clicked()
    {
        action = Some(ProjectAction::Delete);
    }
    action
}
