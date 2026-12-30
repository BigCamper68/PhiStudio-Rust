use super::*;
use crate::{form::Form, i18n::tr, numeric::Value};

impl Workbench {
    pub(crate) fn line_properties_ui(&mut self, ui: &mut egui::Ui) {
        self.judge_line_selector(ui);
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Line);
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::EventLayer);
        ui.visuals_mut().collapsing_header_frame = true;
        ui.collapsing(tr("Manage lines"), |ui| self.line_management_controls(ui));
        let revision = self.editor.revision();
        if self
            .line_draft
            .as_ref()
            .is_none_or(|v| v.index != self.line || v.revision != revision)
        {
            match self.editor.document().line_properties(self.line) {
                Ok(properties) => {
                    self.line_draft = Some(LineDraft {
                        index: self.line,
                        revision,
                        properties,
                    })
                }
                Err(e) => {
                    ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
                    return;
                }
            }
        }
        let line_summaries = self.line_summaries();
        let draft = self.line_draft.as_mut().unwrap();
        let p = &mut draft.properties;
        let form = Form::with_value_width(
            ui,
            &[
                "Name",
                "Group",
                "Texture",
                "Anchor X",
                "Anchor Y",
                "Z order",
                "BPM factor",
                "Parent",
                "HUD binding",
            ],
            110.,
        );
        form.text(ui, "Name", &mut p.name);
        let names = self.editor.document().group_names().unwrap_or_default();
        form.field(ui, "Group", |ui| {
            let group = names
                .get(p.group.max(0) as usize)
                .cloned()
                .unwrap_or_else(|| crate::i18n::format("Group {0}", &[p.group.to_string()]));
            TouchCombo::from_id_salt("line-group")
                .width(ui.available_width())
                .selected_text(rows::combo(ui, group))
                .touch_show_ui(ui, |ui| {
                    for (i, name) in names.iter().enumerate() {
                        ui.selectable_value(&mut p.group, i as i32, format!("{i} · {name}"));
                    }
                });
        });

        ui.separator();
        let choose_texture = form.field(ui, "Texture", |ui| {
            let label = if p.texture.is_empty() {
                tr("Choose texture…")
            } else {
                p.texture.clone()
            };
            rows::caption_button(
                ui,
                "Choose texture…",
                label,
                true,
                true,
                ui.available_width(),
            )
            .on_hover_text(tr("Choose texture…"))
            .clicked()
        });
        for (label, value) in ["Anchor X", "Anchor Y"].into_iter().zip(&mut p.anchor) {
            form.field(ui, label, |ui| {
                ui.add(Value::field(value).speed(0.01).max_decimals(5))
                    .on_hover_text(tr(
                        "0 = left/bottom, 0.5 = center. Moves the line image without moving notes.",
                    ));
            });
        }
        form.field(ui, "Z order", |ui| ui.add(Value::field(&mut p.z_order)));
        let mut cover = p.cover != 0;
        if crate::theme::checkbox(ui, &mut cover, tr("Cover notes")).changed() {
            p.cover = u8::from(cover);
        }

        ui.separator();
        form.field(ui, "BPM factor", |ui| {
            ui.add(Value::field(&mut p.bpm_factor).speed(0.01).max_decimals(5))
                .on_hover_text(tr(
                    "Saved in RPE. The current prpr preview does not apply this factor.",
                ));
        });
        form.field(ui, "HUD binding", |ui| {
            TouchCombo::from_id_salt("hud-binding")
                .width(ui.available_width())
                .selected_text(rows::combo(
                    ui,
                    tr(p.attach_ui.map_or("None", AttachedUi::label)),
                ))
                .touch_show_ui(ui, |ui| {
                    ui.selectable_value(&mut p.attach_ui, None, tr("None"));
                    for binding in AttachedUi::ALL {
                        ui.selectable_value(&mut p.attach_ui, Some(binding), tr(binding.label()));
                    }
                });
        });
        form.field(ui, "Parent", |ui| {
            let parent = if p.father < 0 {
                tr("None")
            } else {
                crate::i18n::format("Line {0}", &[p.father.to_string()])
            };
            TouchCombo::from_id_salt("parent-line")
                .width(ui.available_width())
                .selected_text(rows::combo(ui, parent))
                .touch_show_ui(ui, |ui| {
                    ui.selectable_value(&mut p.father, -1, tr("None"));
                    for line in line_summaries.iter() {
                        if line.index != self.line {
                            ui.selectable_value(
                                &mut p.father,
                                line.index as i32,
                                format!("{} · {}", line.index, line.name),
                            );
                        }
                    }
                });
        });
        crate::theme::checkbox(ui, &mut p.rotate_with_father, tr("Inherit rotation"));
        ui.separator();
        let [apply, reset] = rows::pair(ui, ("Apply line", true), ("Reset", true));
        if apply.clicked() {
            let properties = draft.properties.clone();
            self.commit_authoring(Command::EditLine {
                index: self.line,
                properties,
            });
        } else if reset.clicked() {
            self.line_draft = None;
        } else if choose_texture {
            self.open_line_textures();
        }
    }

    fn judge_line_selector(&mut self, ui: &mut egui::Ui) {
        let summaries = self.line_summaries();
        let before = self.line;
        let current = summaries
            .get(self.line)
            .map_or("", |line| line.name.as_str());
        TouchCombo::from_id_salt("judge-properties-line")
            .width(ui.available_width())
            .selected_text(rows::combo(ui, format!("L{} · {current}", self.line)))
            .touch_show_ui(ui, |ui| {
                for line in summaries.iter() {
                    ui.selectable_value(
                        &mut self.line,
                        line.index,
                        format!("L{} · {}", line.index, line.name),
                    );
                }
            });
        if before != self.line {
            self.select(None);
            self.line_draft = None;
            self.timeline.cancel_gesture();
        }
    }

    fn line_management_controls(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let count = self.editor.document().line_count();
        let create = ui
            .horizontal(|ui| {
                let width = (ui.available_width() * 0.32).clamp(46., 88.);
                ui.allocate_ui(egui::vec2(width, 32.), |ui| {
                    ui.set_width(width);
                    ui.add(
                        Value::field(&mut self.line_tools.count)
                            .range(1..=phistudio_core::line_management::MAX_NEW_LINES),
                    )
                    .on_hover_text(tr("New lines"));
                });
                rows::row(ui, "Create lines").clicked()
            })
            .inner;
        if create {
            action = Some(Command::AddLines {
                count: self.line_tools.count,
            });
        }
        ui.small(crate::i18n::format(
            "Total lines: {0} → {1}",
            &[
                count.to_string(),
                count.saturating_add(self.line_tools.count).to_string(),
            ],
        ));
        let [up, down] = rows::pair(
            ui,
            ("Move up", self.line > 0),
            ("Move down", self.line + 1 < count),
        );
        if up.clicked() {
            action = Some(Command::MoveLine {
                from: self.line,
                to: self.line - 1,
            });
        } else if down.clicked() {
            action = Some(Command::MoveLine {
                from: self.line,
                to: self.line + 1,
            });
        }
        let [duplicate, delete] = rows::pair(
            ui,
            ("Duplicate line", true),
            ("Delete line", self.line != 0),
        );
        if duplicate.clicked() {
            action = Some(Command::DuplicateLine(self.line));
        } else if delete.clicked() {
            action = Some(Command::DeleteLine(self.line));
        }
        if let Some(action) = action {
            self.commit_authoring(action);
        }
    }
}
