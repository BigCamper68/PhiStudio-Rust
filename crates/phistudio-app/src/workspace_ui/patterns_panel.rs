use super::*;
use crate::{
    form::{self, Form},
    i18n::{format as translate, tr},
    numeric::Value,
    theme::{self, ButtonKind, rows},
};
use egui::{Ui, vec2};

const ROW_HEIGHT: f32 = 49.;

impl Workbench {
    pub(super) fn patterns_ui(&mut self, ui: &mut Ui) {
        if self.workspace.loading {
            ui.spinner();
            return;
        }
        let mut action = None;
        let height = ui.available_height();
        let footer = 36. + ui.spacing().item_spacing.y;
        let selected = self.workspace.selected_pattern.is_some();
        let body = if selected { height - footer } else { height };
        egui::ScrollArea::vertical()
            .id_salt("patterns-content")
            .min_scrolled_height(0.)
            .max_height(body.max(1.))
            .touch_show_y(ui, |ui| {
                self.pattern_content(ui, &mut action);
                if let Some(error) = &self.error {
                    ui.colored_label(theme::flick(), tr(error));
                }
            });
        if selected {
            self.pattern_actions(ui, &mut action);
        }
        if let Some(job) = action {
            self.workspace_request(job);
        }
    }

    fn pattern_content(&mut self, ui: &mut Ui, action: &mut Option<WorkspaceJob>) {
        let enabled = !self.selection().is_empty() || !self.story_selection().is_empty();
        let save = ui
            .horizontal(|ui| {
                let width = ui.available_width() - ui.spacing().item_spacing.x;
                let action_width = (width * 0.56).min(190.);
                ui.add(
                    form::text_field(ui, &mut self.workspace.name)
                        .hint_text(tr("Name"))
                        .desired_width(width - action_width),
                );
                ButtonKind::Secondary.sized(ui, "Save selection", vec2(action_width, 36.), enabled)
            })
            .inner;
        if save.clicked() {
            match ObjectClipboard::copy(
                self.editor.document(),
                &self.selection(),
                &self.story_selection(),
            ) {
                Ok(c) => self.workspace_request(WorkspaceJob::SavePattern {
                    name: self.workspace.name.clone(),
                    clipboard: Arc::new(c),
                }),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        ui.separator();
        if self.workspace.patterns.is_empty() {
            ui.label(tr(
                "Select notes, events or Storyboard events, then save a pattern.",
            ));
            return;
        }
        let gap = ui.spacing().item_spacing.y;
        let step = ROW_HEIGHT + gap;
        let rows = if self.workspace.selected_pattern.is_some() {
            ((ui.available_height() - 295. + gap) / step)
                .floor()
                .clamp(3., 4.)
        } else {
            ((ui.available_height() - 40. + gap) / step).floor().max(3.)
        };
        let list_height = rows * step - gap;
        self.pattern_list(ui, action, list_height);
        ui.separator();
        self.pattern_settings(ui);
    }

    fn pattern_list(&mut self, ui: &mut Ui, action: &mut Option<WorkspaceJob>, height: f32) {
        egui::ScrollArea::vertical()
            .id_salt("pattern-list")
            .min_scrolled_height(0.)
            .max_height(height)
            .touch_show_y(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                for p in &self.workspace.patterns {
                    ui.push_id(&p.id, |ui| {
                        ui.horizontal(|ui| {
                            let width = ui.available_width() - 36. - ui.spacing().item_spacing.x;
                            let (_, response) = ui
                                .allocate_exact_size(vec2(width, ROW_HEIGHT), egui::Sense::click());
                            let detail = translate(
                                "Objects {0} · Lines {1} · Beats {2}",
                                &[
                                    p.objects.to_string(),
                                    p.lines.to_string(),
                                    format!("{:.3}", p.duration),
                                ],
                            );
                            entry_row(
                                ui,
                                &response,
                                self.workspace.selected_pattern.as_ref() == Some(&p.id),
                                &p.name,
                                &detail,
                            );
                            if response.clicked() {
                                self.workspace.selected_pattern = Some(p.id.clone());
                                self.workspace.confirm_delete = None;
                            }
                            if favorite_button(ui, p.favorite) {
                                *action = Some(WorkspaceJob::Favorite {
                                    id: p.id.clone(),
                                    value: !p.favorite,
                                });
                            }
                        })
                    });
                }
            });
    }

    fn pattern_settings(&mut self, ui: &mut Ui) {
        let Some(pattern) = self
            .workspace
            .patterns
            .iter()
            .find(|p| Some(&p.id) == self.workspace.selected_pattern.as_ref())
        else {
            ui.label(tr("Select a pattern to adjust insertion settings."));
            return;
        };
        ui.add(
            egui::Label::new(
                egui::RichText::new(&pattern.name)
                    .strong()
                    .color(theme::accent()),
            )
            .truncate(),
        )
        .on_hover_text(&pattern.name);
        let form = Form::new(
            ui,
            &[
                "Target line ID",
                "Layer",
                "Time scale",
                "X offset",
                "Y offset",
            ],
        );
        form.field(ui, "Target line ID", |ui| {
            ui.add(Value::field(&mut self.workspace.line).range(0..=4095))
        });
        form.field(ui, "Layer", |ui| {
            ui.add(Value::field(&mut self.workspace.layer).range(0..=3))
        });
        form.field(ui, "Time scale", |ui| {
            ui.add(
                Value::field(&mut self.workspace.scale)
                    .speed(0.05)
                    .range(0.01..=100.),
            )
        });
        for (label, offset) in ["X offset", "Y offset"]
            .into_iter()
            .zip(&mut self.workspace.offset)
        {
            form.field(ui, label, |ui| ui.add(Value::field(offset).speed(1.)));
        }
        theme::checkbox(ui, &mut self.workspace.mirrored, tr("Mirror pattern"));
        if self.workspace.mirrored {
            self.mirror_controls(ui, "editor.patterns.mirror");
        }
        ui.small(translate("Insert at beat {0}. Missing target lines are created. Events use the destination line's textures and controls.", &[format!("{:.3}", self.transport.beat)]));
    }

    fn pattern_actions(&mut self, ui: &mut Ui, action: &mut Option<WorkspaceJob>) {
        let Some(id) = self.workspace.selected_pattern.as_deref() else {
            return;
        };
        if !self.workspace.patterns.iter().any(|p| p.id == id) {
            return;
        }
        if self.workspace.confirm_delete.as_deref() == Some(id) {
            let [cancel, delete] = rows::pair(ui, ("Cancel", true), ("Confirm delete", true));
            if delete.clicked() {
                *action = Some(WorkspaceJob::DeletePattern(id.to_owned()));
            }
            if cancel.clicked() || delete.clicked() {
                self.workspace.confirm_delete = None;
            }
        } else {
            let [delete, insert] = ui
                .horizontal(|ui| {
                    let width = ui.available_width() - ui.spacing().item_spacing.x;
                    [
                        ButtonKind::Danger.sized(ui, "Delete", vec2(width * 0.35, 36.), true),
                        ButtonKind::Primary.sized(
                            ui,
                            "Insert pattern",
                            vec2(width * 0.65, 36.),
                            !self.workspace.mirrored || !self.tools.mirror_options().is_empty(),
                        ),
                    ]
                })
                .inner;
            if delete.clicked() {
                self.workspace.confirm_delete = Some(id.to_owned());
            }
            if insert.clicked() {
                match (
                    Beat::from_grid(self.transport.beat, self.timeline.division),
                    Beat::from_grid(self.workspace.scale, 1000),
                ) {
                    (Ok(beat), Ok(scale)) => {
                        *action = Some(WorkspaceJob::InsertPattern {
                            id: id.to_owned(),
                            settings: Insertion {
                                line: self.workspace.line,
                                layer: self.workspace.layer,
                                beat,
                                scale,
                                offset: self.workspace.offset,
                                mirror: if self.workspace.mirrored {
                                    self.tools.mirror_options()
                                } else {
                                    Default::default()
                                },
                            },
                        })
                    }
                    _ => self.error = Some("Invalid pattern timing".into()),
                }
            }
        }
    }
}

fn favorite_button(ui: &mut Ui, favorite: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(36., 36.), egui::Sense::click());
    let label = tr(if favorite {
        "Remove favorite"
    } else {
        "Add favorite"
    });
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), favorite, &label)
    });
    ButtonKind::Ghost.paint(ui, &response);
    let color = if favorite {
        theme::accent()
    } else {
        theme::text()
    };
    let points: Vec<_> = (0..10)
        .map(|i| {
            let angle = std::f32::consts::PI * (i as f32 / 5. - 0.5);
            rect.center() + egui::Vec2::angled(angle) * if i % 2 == 0 { 10. } else { 5. }
        })
        .collect();
    if favorite {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(rect.center(), color);
        for &point in &points {
            mesh.colored_vertex(point, color);
        }
        for i in 0..10 {
            mesh.add_triangle(0, i + 1, (i + 1) % 10 + 1);
        }
        ui.painter().add(mesh);
    }
    ui.painter().add(egui::Shape::closed_line(
        points,
        egui::Stroke::new(1.6, color),
    ));
    response.on_hover_text(label).clicked()
}

fn entry_row(ui: &egui::Ui, response: &egui::Response, selected: bool, title: &str, detail: &str) {
    use crate::theme;
    use egui::{FontId, Rect, vec2};
    let rect = response.rect;
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 5., ui.visuals().selection.bg_fill);
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(3., rect.height())),
            2.,
            theme::accent(),
        );
    } else if response.hovered() {
        painter.rect_filled(rect, 5., ui.visuals().widgets.hovered.weak_bg_fill);
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::ListBoxOption, ui.is_enabled(), title)
    });
    for (text, y, size, color) in [
        (
            title,
            14.,
            15.,
            if selected {
                theme::accent()
            } else {
                theme::text()
            },
        ),
        (detail, 35., 13., theme::caption()),
    ] {
        let line = theme::rows::single_line(
            ui,
            text,
            rect.width() - 20.,
            FontId::proportional(size),
            color,
        );
        let pos = rect.min + vec2(12., y - line.size().y * 0.5);
        if line.elided {
            response.clone().on_hover_text(text);
        }
        painter.galley(pos, line, color);
    }
}
