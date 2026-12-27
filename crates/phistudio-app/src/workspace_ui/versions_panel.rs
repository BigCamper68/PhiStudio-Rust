use super::repository::{Action, Group, HEADER, Page, ROW, State, local_time};
use super::*;
use crate::i18n::{format as translate, tr};
use egui::{Button, ScrollArea, Ui, vec2};
use phistudio_core::vcs::HistoryEntry;

impl Workbench {
    pub(super) fn versions_ui(&mut self, ui: &mut Ui, workspace: PathBuf) {
        let mut state = std::mem::take(&mut self.workspace.repository);
        state.active_project = self.current_workspace().as_ref() == Some(&workspace);
        let mut action = None;
        let compact = ui.available_width() < 530.;
        if !compact {
            state.compact_detail = false;
        }

        let browse = state.page == Page::Browse;
        let list = browse && !state.compact_detail;
        ui.spacing_mut().interact_size.y = 32.;
        // Legacy UI. This toolbar wraps at narrow widths. Use the VUI-1 Tools
        // selector and theme::rows for new panels.
        ui.horizontal_wrapped(|ui| {
            if list {
                if ui
                    .button(RichText::new(tr("+ Create version")).color(crate::theme::accent()))
                    .clicked()
                {
                    state.page = Page::Create;
                    state.name.clear();
                    state.description.clear();
                    state.notice.clear();
                }
                let group = state.group;
                for g in [Group::Manual, Group::Automatic, Group::Backups] {
                    let count = state.counts[g as usize];
                    if count > 0 && (g != Group::Manual || group != Group::Manual) {
                        let text = format!("{} ({count})", tr(g.label()));
                        if ui.selectable_label(g == group, text).clicked() {
                            state.switch_group(if g == group && state.counts[0] > 0 {
                                Group::Manual
                            } else {
                                g
                            });
                        }
                    }
                }
                if ui.button("•••").clicked() {
                    state.page = Page::Archive;
                    action = Some(Action::Storage);
                }
            } else if ui.button(tr("Back")).clicked() {
                state.back();
            }
            if self.files.busy {
                ui.spinner();
            } else if self.error.is_some() && ui.button("↻").clicked() {
                action = Some(Action::Refresh);
            }
        });
        ui.separator();
        let entries = std::mem::take(&mut state.entries);
        let height = ui.available_height().max(40.);
        let error = self.error.as_deref();
        if state.revision.is_none() {
            if let Some(message) = error {
                ui.colored_label(crate::theme::flick(), tr(message));
            } else {
                ui.spinner();
            }
        } else if matches!(
            state.page,
            Page::Archive | Page::Clean | Page::Compare | Page::Choose
        ) {
            self.version_tools(ui, &entries, &mut state, &mut action);
        } else if list && !compact {
            ui.columns(2, |cols| {
                history_list(&mut cols[0], height, &entries, &mut state, false);
                details(
                    &mut cols[1],
                    height,
                    &entries,
                    &mut state,
                    error,
                    &mut action,
                );
            });
        } else if list {
            if let Some(message) = error {
                ui.colored_label(crate::theme::flick(), tr(message));
            }
            history_list(ui, ui.available_height(), &entries, &mut state, true);
        } else {
            details(ui, height, &entries, &mut state, error, &mut action);
        }
        state.entries = entries;
        self.workspace.repository = state;
        if let Some(action) = action {
            self.repository_request(workspace.clone(), action);
        }
        if std::mem::take(&mut self.workspace.repository.import_requested) {
            self.files.request = Some(FileRequest::ImportRepository(workspace));
        }
    }
}

pub(super) fn name(entry: &HistoryEntry) -> String {
    if !entry.details.name.is_empty() {
        return entry.details.name.clone();
    }
    let v = &entry.snapshot;
    if v.kind == "automatic" {
        return format!(
            "{} · {}",
            tr("Automatic version"),
            date(v.created_ms, "%H:%M:%S")
        );
    }
    v.system_name
        .as_ref()
        .map(tr)
        .unwrap_or_else(|| v.name.clone())
}

pub(super) fn date(ms: u64, pattern: &str) -> String {
    local_time(ms)
        .map(|d| d.format(pattern).to_string())
        .unwrap_or_default()
}

fn history_list(
    ui: &mut Ui,
    height: f32,
    entries: &[HistoryEntry],
    state: &mut State,
    compact: bool,
) {
    let mut list = ScrollArea::vertical()
        .id_salt("versions-list")
        .max_height(height);
    if std::mem::take(&mut state.reveal) {
        list = list.vertical_scroll_offset(
            (state
                .offsets
                .get(state.selected)
                .copied()
                .unwrap_or_default()
                - HEADER)
                .max(0.),
        );
    }
    list.touch_show_y(ui, |ui| {
        if entries.is_empty() {
            ui.label(tr("No versions yet"));
            return;
        }
        let start = ui.cursor().min;
        let clip = ui.clip_rect();
        let width = ui.available_width();
        ui.set_min_height(state.offsets.last().copied().unwrap_or_default() + ROW);
        let first = state
            .offsets
            .partition_point(|y| start.y + y + ROW < clip.top());
        for (index, entry) in entries.iter().enumerate().skip(first) {
            let y = state.offsets[index];
            if start.y + y - HEADER > clip.bottom() {
                break;
            }
            let origin = start + vec2(0., y);
            let v = &entry.snapshot;
            if index == 0 || y - state.offsets[index - 1] > ROW {
                let title = if entry.details.pinned {
                    tr("Pinned")
                } else {
                    date(v.created_ms, "%Y-%m-%d")
                };
                ui.painter().text(
                    origin + vec2(6., -HEADER / 2.),
                    egui::Align2::LEFT_CENTER,
                    title,
                    egui::FontId::proportional(13.),
                    crate::theme::accent(),
                );
            }
            let rect = egui::Rect::from_min_size(origin, vec2(width, ROW - 3.));
            let response = ui.interact(rect, ui.scope_id().with(&v.id), egui::Sense::click());
            if response.clicked() {
                state.selected = index;
                state.compact_detail = compact;
                state.notice.clear();
            }
            let painter = ui.painter_at(rect);
            if state.selected == index {
                painter.rect_filled(rect, 5., ui.visuals().selection.bg_fill);
                painter.rect_filled(
                    egui::Rect::from_min_size(origin, vec2(3., rect.height())),
                    2.,
                    crate::theme::accent(),
                );
            } else if response.hovered() {
                painter.rect_filled(rect, 5., ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let time = date(
                v.created_ms,
                if entry.details.pinned {
                    "%Y-%m-%d %H:%M"
                } else {
                    "%H:%M"
                },
            );
            let title = name(entry);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::ListBoxOption, ui.is_enabled(), &title)
            });
            painter.text(
                origin + vec2(12., 14.),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional(15.),
                ui.visuals().text_color(),
            );
            let summary = translate("{0} notes · {1}", &[v.notes.to_string(), time]);
            let summary = if state.current.as_ref() == Some(&v.id) {
                format!("{} · {summary}", tr("Current version"))
            } else if state.current.is_none() && state.base.as_ref() == Some(&v.id) {
                format!("{} · {summary}", tr("Modified version"))
            } else {
                summary
            };
            painter.text(
                origin + vec2(12., 35.),
                egui::Align2::LEFT_CENTER,
                summary,
                egui::FontId::proportional(13.),
                if state.selected == index {
                    ui.visuals().text_color()
                } else {
                    crate::theme::muted()
                },
            );
        }
    });
}

pub(super) fn button(ui: &mut Ui, label: &str) -> bool {
    ui.add_sized([ui.available_width(), 34.], Button::new(tr(label)).wrap())
        .clicked()
}

fn details(
    ui: &mut Ui,
    height: f32,
    entries: &[HistoryEntry],
    state: &mut State,
    error: Option<&str>,
    action: &mut Option<Action>,
) {
    ScrollArea::vertical()
        .id_salt(("version-details", state.page, state.selected))
        .max_height(height)
        .touch_show_y(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            if let Some(message) = error {
                ui.colored_label(crate::theme::flick(), tr(message));
            } else if !state.notice.is_empty() && state.page == Page::Browse {
                ui.label(tr(&state.notice));
            }
            if state.page == Page::Create {
                form(ui, state, None, action);
            } else if let Some(entry) = entries.get(state.selected) {
                selected_details(ui, entry, state, action);
            }
        });
}

fn selected_details(
    ui: &mut Ui,
    entry: &HistoryEntry,
    state: &mut State,
    action: &mut Option<Action>,
) {
    let v = &entry.snapshot;
    let title = name(entry);
    let id = &v.id;
    if state.page != Page::Edit {
        ui.heading(&title);
    }
    match state.page {
        Page::Browse => {
            ui.small(date(v.created_ms, "%Y-%m-%d %H:%M"));
            ui.label(translate(
                "{0} notes · {1} events · {2} files",
                &[
                    v.notes.to_string(),
                    v.events.to_string(),
                    v.files.to_string(),
                ],
            ));
            ui.add_space(4.);
            if state.active_project && state.current.as_ref() == Some(id) {
                ui.add_enabled_ui(false, |ui| {
                    button(ui, "Current version");
                });
            } else if state.current.is_some() {
                if button(ui, "Restore version") {
                    *action = Some(Action::Restore {
                        id: id.clone(),
                        confirmed: false,
                    });
                }
            } else if button(ui, "Restore version…") {
                state.page = Page::Restore;
            }
            if button(ui, "Create project copy") {
                state.name = title.clone();
                state.page = Page::Copy;
            }
            // Legacy UI. Keep the existing wrapping version actions together.
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Compare")).clicked() {
                    *action = Some(Action::Compare(id.clone(), None));
                }
                if ui.button(tr("Edit version")).clicked() {
                    state.name = title.clone();
                    state.description = entry.details.description.clone();
                    state.page = Page::Edit;
                }
                if ui
                    .button(tr(if entry.details.pinned { "Unpin" } else { "Pin" }))
                    .clicked()
                {
                    *action = Some(Action::Edit(
                        id.clone(),
                        title.clone(),
                        entry.details.description.clone(),
                        !entry.details.pinned,
                    ));
                }
            });
            if !entry.details.description.is_empty() {
                ui.separator();
                ui.label(&entry.details.description);
            }
        }
        Page::Edit => form(ui, state, Some(entry), action),
        Page::Delete => {
            ui.label(tr("Remove this version from history?"));
            if ui
                .button(RichText::new(tr("Confirm delete")).color(crate::theme::flick()))
                .clicked()
            {
                *action = Some(Action::Delete(id.clone()));
            }
        }
        Page::Restore => {
            ui.label(tr("Your current work will be backed up. Press Save after restoring to keep the changes."));
            if button(ui, "Confirm restore") {
                *action = Some(Action::Restore {
                    id: id.clone(),
                    confirmed: true,
                });
            }
        }
        Page::Copy => {
            ui.label(tr("Project name in Projects"));
            ui.add(egui::TextEdit::singleline(&mut state.name).desired_width(ui.available_width()));
            if button(ui, "Create project copy") {
                *action = Some(Action::Copy(id.clone(), state.name.clone()));
            }
        }
        _ => {}
    }
}

fn form(ui: &mut Ui, state: &mut State, entry: Option<&HistoryEntry>, action: &mut Option<Action>) {
    if entry.is_none() {
        ui.small(tr("Includes unsaved edits and project files."));
    }
    let fallback = translate("Version {0}", &[(state.offsets.len() + 1).to_string()]);
    ui.label(tr("Name"));
    ui.add(
        egui::TextEdit::singleline(&mut state.name)
            .hint_text(&fallback)
            .id_salt("version-title")
            .desired_width(ui.available_width()),
    );
    ui.label(tr("Description (optional)"));
    ui.add(
        egui::TextEdit::multiline(&mut state.description)
            .id_salt("version-description")
            .desired_rows(2)
            .desired_width(ui.available_width()),
    );
    if button(ui, "Save version") {
        let name = if state.name.trim().is_empty() {
            fallback
        } else {
            state.name.clone()
        };
        *action = Some(match entry {
            Some(e) => Action::Edit(
                e.snapshot.id.clone(),
                name,
                state.description.clone(),
                e.details.pinned,
            ),
            None => Action::Create(name, state.description.clone()),
        });
    }
    if entry.is_some()
        && ui
            .button(RichText::new(tr("Delete")).color(crate::theme::flick()))
            .clicked()
    {
        state.page = Page::Delete;
    }
}
