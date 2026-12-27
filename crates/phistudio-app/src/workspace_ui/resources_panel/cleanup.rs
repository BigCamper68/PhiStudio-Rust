use super::*;
use resources::{Review, Usage};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
enum Tab {
    #[default]
    Unused,
    Duplicates,
    Missing,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
enum Step {
    #[default]
    List,
    Confirm,
    Choose(usize),
    Link(usize, usize),
}

#[derive(Default)]
pub(super) struct Panel {
    revision: u64,
    pub(super) report: Option<Review>,
    tab: Tab,
    step: Step,
    selected: BTreeSet<usize>,
}

impl Browser {
    pub(in crate::workspace_ui) fn accept_review(&mut self, report: Review) {
        if let Some(panel) = &mut self.review {
            panel.report = Some(report);
        }
    }

    pub(in crate::workspace_ui) fn dismiss_review(&mut self) {
        self.review = None;
    }

    pub(super) fn review_back(&mut self) -> bool {
        if let Some(panel) = &mut self.review {
            if !panel.back() {
                self.dismiss_review();
            }
            return true;
        }
        false
    }
}

impl Panel {
    fn back(&mut self) -> bool {
        self.step = match self.step {
            Step::List => return false,
            Step::Link(i, _) => Step::Choose(i),
            _ => Step::List,
        };
        true
    }

    fn tabs(&mut self, ui: &mut Ui, report: &Review) {
        let unused = report.files.iter().filter(|f| !f.referenced).count();
        let duplicates = report
            .files
            .iter()
            .filter(|f| f.duplicate_of.is_some())
            .count();
        for (tab, key, count) in [
            (Tab::Unused, "Unused", unused),
            (Tab::Duplicates, "Duplicates", duplicates),
            (Tab::Missing, "Missing files", report.missing.len()),
        ] {
            let text = format!("{} · {count}", tr(key));
            if ui.selectable_value(&mut self.tab, tab, text).changed() {
                self.selected.clear();
            }
        }
    }

    fn list(&mut self, ui: &mut Ui, report: &Review, editable: bool) {
        let duplicates = self.tab == Tab::Duplicates;
        let items: Vec<_> = report
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| {
                if duplicates {
                    file.duplicate_of.is_some()
                } else {
                    !file.referenced
                }
            })
            .collect();
        let total: u64 = self.selected.iter().map(|&i| report.files[i].bytes).sum();
        let available = items.iter().filter(|(_, f)| !f.referenced).count();
        ui.horizontal(|ui| {
            let all = available > 0 && self.selected.len() == available;
            if ui
                .add_enabled(
                    editable && available > 0,
                    egui::Button::new(tr(if all { "Clear selection" } else { "Select all" })),
                )
                .clicked()
            {
                self.selected.clear();
                if !all {
                    self.selected
                        .extend(items.iter().filter(|(_, f)| !f.referenced).map(|(i, _)| *i));
                }
            }
            ui.colored_label(
                theme::accent(),
                format!("{} · {}", self.selected.len(), size(total)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        editable && !self.selected.is_empty(),
                        egui::Button::new(RichText::new(tr("Delete…")).color(theme::flick())),
                    )
                    .clicked()
                {
                    self.step = Step::Confirm;
                }
            });
        });
        if items.is_empty() {
            ui.label(tr("No matching resources"));
            return;
        }
        file_rows(ui, self.tab, items.len(), |ui, n| {
            let (index, file) = items[n];
            let checked = self.selected.contains(&index);
            let detail = if duplicates {
                file.duplicate_of
                    .as_ref()
                    .map(|name| translate("Same as {0}", std::slice::from_ref(name)))
                    .unwrap_or_default()
            } else {
                ResourceKind::from_name(&file.name)
                    .map(|kind| tr(kind.label()))
                    .unwrap_or_default()
            };
            let size = size(file.bytes);
            let subtitle = if file.referenced {
                format!("{} · {detail}", tr("In use"))
            } else {
                detail
            };
            let enabled = editable && !file.referenced;
            if !enabled {
                ui.disable()
            };
            let (rect, response) =
                ui.allocate_exact_size(ui.available_size(), egui::Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::CheckBox,
                    ui.is_enabled(),
                    checked,
                    &file.name,
                )
            });
            if response.clicked() {
                if checked {
                    self.selected.remove(&index);
                } else {
                    self.selected.insert(index);
                }
            }
            let paint = ui.painter_at(rect);
            let color = if checked {
                ui.visuals().selection.bg_fill
            } else {
                ui.style().interact(&response).weak_bg_fill
            };
            paint.rect_filled(rect, 4., color);
            let mark = Rect::from_center_size(rect.left_center() + vec2(19., 0.), vec2(18., 18.));
            paint.rect(
                mark,
                4.,
                theme::base(),
                egui::Stroke::new(
                    1.0_f32,
                    if checked {
                        theme::accent()
                    } else {
                        theme::muted()
                    },
                ),
                egui::StrokeKind::Middle,
            );
            if checked {
                paint.text(
                    mark.center(),
                    egui::Align2::CENTER_CENTER,
                    "✓",
                    FontId::proportional(14.),
                    theme::accent(),
                );
            }
            paint.text(
                rect.right_center() - vec2(10., 0.),
                egui::Align2::RIGHT_CENTER,
                size,
                FontId::proportional(13.),
                theme::text(),
            );
            for (text, y, font, color) in [
                (&file.name, 4., 15., theme::text()),
                (
                    &subtitle,
                    24.,
                    12.,
                    if checked {
                        theme::text()
                    } else {
                        theme::muted()
                    },
                ),
            ] {
                let line = rows::single_line(
                    ui,
                    text,
                    rect.width() - 128.,
                    FontId::proportional(font),
                    color,
                );
                paint.galley(rect.min + vec2(38., y), line, egui::Color32::WHITE);
            }
            response.on_hover_text(format!("{}\n{subtitle}", file.name));
        });
    }
}

/// Keep long scans cheap while the user scrolls. A complete row is a touch target.
fn file_rows(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    count: usize,
    mut row: impl FnMut(&mut Ui, usize),
) {
    const HEIGHT: f32 = 48.;
    ScrollArea::vertical()
        .id_salt(("resource-scan", id))
        .min_scrolled_height(0.)
        .touch_show_y(ui, |ui| {
            let start = ui.cursor().min;
            let width = ui.available_width();
            let clip = ui.clip_rect();
            ui.set_min_height(count as f32 * HEIGHT);
            let first = ((clip.top() - start.y) / HEIGHT).floor() as usize;
            for i in first..count {
                let top = start + vec2(0., i as f32 * HEIGHT);
                if top.y > clip.bottom() {
                    break;
                }
                let rect = Rect::from_min_size(top, vec2(width, HEIGHT - 3.));
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    ui.set_clip_rect(clip.intersect(rect));
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                        ui.spacing_mut().interact_size.y = HEIGHT - 3.;
                        ui.push_id(i, |ui| row(ui, i));
                    });
                });
            }
        });
}

impl Workbench {
    pub(crate) fn begin_review(&mut self, state: &mut Browser) {
        state.review = Some(Panel {
            revision: self.editor.revision(),
            ..Default::default()
        });
        self.workspace.audition = Some(None);
        self.workspace.confirm_delete = None;
        self.error = None;
        self.workspace_request(WorkspaceJob::ReviewResources);
    }

    pub(super) fn review_ui(&mut self, ui: &mut Ui) {
        let Some(mut panel) = self.workspace.browser.review.take() else {
            return;
        };
        if panel.revision != self.editor.revision() {
            self.workspace_request(WorkspaceJob::Resources);
            return;
        }
        let report = panel.report.take();
        ui.set_min_height(ui.available_height());
        let mut back = false;
        rows::strip(ui, |ui| {
            back = ui.button(tr("Back")).clicked();
            if let Some(report) = &report
                && panel.step == Step::List
            {
                panel.tabs(ui, report);
            } else {
                ui.colored_label(
                    theme::accent(),
                    tr(match panel.step {
                        Step::List => "Scanning resources…",
                        Step::Confirm => "Confirm delete",
                        _ => "Relink resource",
                    }),
                );
            }
        });
        if back && !panel.back() {
            return;
        }
        ui.separator();
        if let Some(error) = &self.error {
            ui.colored_label(theme::flick(), tr(error));
        }
        let editable = !self.editor.read_only() && !self.multiplayer.active();
        if let Some(report) = &report {
            match panel.step {
                Step::List if panel.tab == Tab::Missing => {
                    if report.missing.is_empty() {
                        ui.label(tr("No matching resources"));
                    }
                    file_rows(ui, Tab::Missing, report.missing.len(), |ui, i| {
                        let missing = &report.missing[i];
                        let label = format!(
                            "{} · {}\n{}",
                            missing.name,
                            translate("References: {0}", &[missing.count.to_string()]),
                            details::usage_label(self.editor.document(), missing.first_use)
                        );
                        if ui.button(label).clicked() {
                            panel.step = Step::Choose(i);
                        }
                    });
                }
                Step::List => panel.list(ui, report, editable),
                Step::Confirm => {
                    let bytes = panel.selected.iter().map(|&i| report.files[i].bytes).sum();
                    ui.label(translate(
                        "Remove {0} files ({1}) from this project?",
                        &[panel.selected.len().to_string(), size(bytes)],
                    ));
                    let [delete, cancel] =
                        rows::pair(ui, ("Confirm delete", editable), ("Cancel", true));
                    if delete.clicked() {
                        self.workspace_request(WorkspaceJob::RemoveReviewed(
                            panel
                                .selected
                                .iter()
                                .map(|&i| report.files[i].clone())
                                .collect(),
                        ));
                    }
                    if cancel.clicked() {
                        panel.step = Step::List;
                    }
                    ScrollArea::vertical()
                        .id_salt("review-delete")
                        .min_scrolled_height(0.)
                        .touch_show_y(ui, |ui| {
                            ui.small(tr("Undo is available until the next resource change or project close."));
                            for &i in &panel.selected {
                                ui.label(&report.files[i].name);
                            }
                        });
                }
                Step::Choose(i) => {
                    let file = &report.missing[i];
                    let usage = file.first_use;
                    ui.horizontal_wrapped(|ui| {
                        if matches!(
                            usage,
                            Usage::Texture(_)
                                | Usage::Hitsound(_)
                                | Usage::GainSource(_)
                                | Usage::GainRendered(_)
                        ) && ui
                            .button(details::usage_label(self.editor.document(), usage))
                            .clicked()
                        {
                            self.open_resource_usage(usage);
                        }
                        ui.label(&file.name);
                    });
                    if file.managed {
                        ui.label(tr("This file is managed by the package manifest"));
                    } else {
                        let candidates: Vec<_> = report
                            .files
                            .iter()
                            .enumerate()
                            .filter(|(_, f)| f.can_replace(file))
                            .collect();
                        if candidates.is_empty() {
                            ui.label(tr("No matching resources"));
                        }
                        file_rows(ui, panel.step, candidates.len(), |ui, n| {
                            let (index, candidate) = candidates[n];
                            if ui
                                .add_enabled(editable, egui::Button::new(&candidate.name))
                                .clicked()
                            {
                                panel.step = Step::Link(i, index);
                            }
                        });
                    }
                }
                Step::Link(i, index) => {
                    let file = &report.missing[i];
                    let target = &report.files[index];
                    ScrollArea::vertical()
                        .id_salt("confirm-link")
                        .min_scrolled_height(0.)
                        .touch_show_y(ui, |ui| {
                            ui.label(translate(
                                "Update {0} references in this chart?",
                                &[file.count.to_string()],
                            ));
                            ui.label(&file.name);
                            ui.colored_label(theme::accent(), format!("→ {}", target.name));
                            let [apply, cancel] =
                                rows::pair(ui, ("Apply", editable), ("Cancel", true));
                            if apply.clicked() {
                                self.workspace_request(WorkspaceJob::RelinkResource {
                                    old: file.name.clone(),
                                    new: target.name.clone(),
                                });
                            }
                            if cancel.clicked() {
                                panel.back();
                            }
                        });
                }
            }
        } else if self.workspace.loading {
            ui.spinner();
        }
        if self.workspace.view == Some(View::Resources) {
            panel.report = report;
            self.workspace.browser.review = Some(panel);
        } else {
            self.workspace.browser.close();
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Browser {
    pub(crate) fn probe_review(&mut self, stage: &str) {
        if let Some(panel) = &mut self.review
            && let Some(report) = &panel.report
        {
            panel.tab = if stage == "missing" {
                Tab::Missing
            } else {
                Tab::Duplicates
            };
            panel.selected.clear();
            if stage != "missing" {
                panel.selected.extend(
                    report
                        .files
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| !f.referenced && f.duplicate_of.is_some())
                        .map(|(i, _)| i),
                );
            }
            if stage == "confirm" {
                panel.step = Step::Confirm;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_cancels_confirmation_before_leaving_the_review() {
        let mut browser = Browser {
            review: Some(Panel {
                step: Step::Confirm,
                selected: [0].into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(browser.review_back());
        let panel = browser.review.as_mut().unwrap();
        assert!(panel.step == Step::List && panel.selected.contains(&0));
        panel.step = Step::Link(2, 1);
        assert!(panel.back() && panel.step == Step::Choose(2));
        assert!(panel.back() && panel.step == Step::List);
        assert!(browser.review_back());
        assert!(browser.review.is_none());
    }
}
