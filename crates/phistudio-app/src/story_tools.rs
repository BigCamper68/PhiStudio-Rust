//! Storyboard uses the same sparse authoring history and touch-safe forms.
use crate::{advanced_ui::StoryId, scroll::TouchCombo, workbench::Workbench};
use phistudio_core::{
    Beat, ChartError,
    story_tools::{self, StoryEdit},
    tools::Transform,
};

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct StoryToolsState {
    shift: String,
    scale: String,
    spacing: String,
    count: usize,
    destination: usize,
    move_source: bool,
    range: [String; 2],
}
impl Default for StoryToolsState {
    fn default() -> Self {
        Self {
            shift: "1".into(),
            scale: "2".into(),
            spacing: "4".into(),
            count: 1,
            destination: 0,
            move_source: false,
            range: ["0".into(), "4".into()],
        }
    }
}
impl Workbench {
    pub(crate) fn story_selection(&self) -> Vec<StoryId> {
        if self.advanced.story_selection.is_empty() {
            self.advanced.story_selected.into_iter().collect()
        } else {
            self.advanced.story_selection.clone()
        }
    }
    pub(crate) fn set_story_selection(&mut self, mut ids: Vec<StoryId>) {
        ids.sort_unstable();
        ids.dedup();
        self.set_object_selection(phistudio_core::tools::Selection::default(), ids);
    }
    pub(crate) fn set_object_selection(
        &mut self,
        normal: phistudio_core::tools::Selection,
        mut ids: Vec<StoryId>,
    ) {
        ids.sort_unstable();
        ids.dedup();
        self.set_selection(normal);
        self.advanced.story_selected = ids.first().copied();
        self.advanced.story_selection = ids;
        self.advanced.story = None;
        if self.advanced.story_selected.is_some() {
            self.windows.sidebar = true;
            self.windows.scroll_to_properties = true;
            self.tools.scope = if self.tools.selection.is_empty() {
                crate::toolkit::Scope::Events
            } else {
                crate::toolkit::Scope::Both
            };
        }
        if self.options.auto_copy_selection && self.selected_object_count() > 1 {
            self.copy_selection_now(false);
        }
    }
    pub(crate) fn apply_object_tool(
        &mut self,
        edit: Result<phistudio_core::objects::ObjectEdit, ChartError>,
    ) -> bool {
        if edit.is_ok() {
            self.remember_tool_parameters();
        }
        let anchor = self.anchor();
        match edit.and_then(|edit| edit.apply(&mut self.editor)) {
            Ok(Some(selected)) => {
                self.remember_anchor(anchor);
                if let Some(line) = selected
                    .normal
                    .notes
                    .first()
                    .map(|id| id.line)
                    .or_else(|| selected.normal.events.first().map(|id| id.line))
                    .or_else(|| selected.story.first().map(|id| id.line))
                {
                    self.line = line;
                }
                if let Some(id) = selected.normal.events.first() {
                    self.events.layer = id.layer;
                }
                self.set_object_selection(selected.normal, selected.story);
                self.timeline.cancel_gesture();
                self.transport.playing = false;
                self.error = None;
                self.status = self.editor.undo_label().unwrap_or("Objects updated").into();
                true
            }
            Ok(None) => {
                self.error = None;
                self.status = "No changes".into();
                false
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }
    pub(crate) fn toggle_story(&mut self, id: Option<StoryId>, additive: bool) {
        if !additive {
            self.select_story(id);
            if id.is_none() {
                self.reveal_grid_selection(false);
            }
            return;
        }
        let mut ids = self.story_selection();
        if let Some(id) = id {
            if let Some(at) = ids.iter().position(|i| *i == id) {
                ids.remove(at);
            } else {
                ids.push(id);
            }
            self.set_object_selection(self.selection(), ids);
        }
    }
    pub(crate) fn apply_story_tool(&mut self, edit: Result<StoryEdit, ChartError>) -> bool {
        if edit.is_ok() {
            self.remember_tool_parameters();
        }
        let anchor = self.anchor();
        match edit.and_then(|edit| edit.apply(&mut self.editor)) {
            Ok(Some(ids)) => {
                self.remember_anchor(anchor);
                if let Some(id) = ids.first() {
                    self.line = id.line;
                }
                self.set_story_selection(ids);
                self.timeline.cancel_gesture();
                self.transport.playing = false;
                self.error = None;
                self.status = self
                    .editor
                    .undo_label()
                    .unwrap_or("Storyboard updated")
                    .into();
                true
            }
            Ok(None) => {
                self.error = None;
                self.status = "No changes".into();
                false
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }
    fn ensure_story_grid(&mut self) -> bool {
        if !crate::story_grid::active(self) {
            self.request_editor_action(phistudio_sdk::EditorAction::SetMode {
                mode: phistudio_sdk::GridMode::Storyboard,
            });
        }
        crate::story_grid::active(self)
    }

    pub(crate) fn select_all_stories(&mut self, invert: bool) {
        if self.ensure_story_grid() {
            self.select_scope(crate::toolkit::Scope::Events, invert);
        }
    }
    pub(crate) fn story_tools_ui(&mut self, ui: &mut egui::Ui) {
        if !crate::story_grid::active(self) {
            if crate::theme::rows::row(ui, "Storyboard").clicked() {
                self.ensure_story_grid();
            }
            return;
        }
        let [all, invert] = crate::theme::rows::pair(ui, ("Select all", true), ("Invert", true));
        if all.clicked() {
            self.select_all_stories(false);
        }
        if invert.clicked() {
            self.select_all_stories(true);
        }
        let form = crate::form::Form::new(
            ui,
            &[
                "From beat",
                "To beat",
                "Shift (beats)",
                "Time scale",
                "Copies",
                "Spacing (beats)",
            ],
        );
        let reveal = std::mem::take(&mut self.tools.scroll_to_repeat);
        self.ui_region(ui, "editor.tools.story", |app, ui, id| match id {
            "editor.tools.story.range" => app
                .tool_section(id, "Select time range (beats)")
                .summary(format!(
                    "{} – {}",
                    app.story_tools.range[0], app.story_tools.range[1]
                ))
                .show(ui, |ui| {
                    form.beat(
                        ui,
                        "From beat",
                        &mut app.story_tools.range[0],
                        app.transport.beat,
                    );
                    form.beat(
                        ui,
                        "To beat",
                        &mut app.story_tools.range[1],
                        app.transport.beat,
                    );
                    if crate::theme::rows::row(ui, "Select range").clicked() {
                        let [start, end] = app.story_tools.range.clone();
                        app.select_grid_range(crate::toolkit::Scope::Events, &start, &end);
                    }
                }),
            "editor.tools.story.time" => app.tool_section(id, "Time transforms").show(ui, |ui| {
                let selected = !app.story_selection().is_empty();
                ui.vertical(|ui| {
                    form.text(ui, "Shift (beats)", &mut app.story_tools.shift);
                    if crate::theme::rows::enabled_row(ui, "Shift", selected).clicked() {
                        let edit = app.story_tools.shift.parse::<Beat>().and_then(|beats| {
                            story_tools::transform(
                                app.editor.document(),
                                &app.story_selection(),
                                Transform::Shift { beats, x: 0. },
                            )
                        });
                        app.apply_story_tool(edit);
                    }
                });
                ui.vertical(|ui| {
                    form.text(ui, "Time scale", &mut app.story_tools.scale);
                    if crate::theme::rows::enabled_row(ui, "Scale", selected).clicked() {
                        let edit = app.story_tools.scale.parse::<Beat>().and_then(|factor| {
                            story_tools::transform(
                                app.editor.document(),
                                &app.story_selection(),
                                Transform::ScaleTime(factor),
                            )
                        });
                        app.apply_story_tool(edit);
                    }
                });
                ui.vertical(|ui| {
                    for (label, op) in [
                        ("Reverse time", Transform::ReverseTime),
                        ("Swap values", Transform::ReverseValues),
                        ("Quantize", Transform::Quantize(app.timeline.division)),
                    ] {
                        if crate::theme::rows::enabled_row(ui, label, selected).clicked() {
                            match op {
                                Transform::ReverseTime => app.request_editor_action(
                                    phistudio_sdk::EditorAction::ReverseTime,
                                ),
                                Transform::Quantize(_) => {
                                    app.request_editor_action(phistudio_sdk::EditorAction::Quantize)
                                }
                                _ => app.transform_selection(op),
                            }
                        }
                    }
                });
            }),
            "editor.tools.story.clone" => app
                .tool_section(id, "Clone / move")
                .reveal(reveal)
                .summary(format!(
                    "×{} · {}",
                    app.story_tools.count, app.story_tools.spacing
                ))
                .show(ui, |ui| {
                    TouchCombo::from_id_salt("story-clone-line")
                        .selected_text(crate::theme::rows::combo(ui, {
                            let __i18n_arg_0 = &(app.story_tools.destination);
                            crate::i18n::format("L{0}", &[__i18n_arg_0.to_string()])
                        }))
                        .touch_show_ui(ui, |ui| {
                            for line in app.line_summaries().iter() {
                                ui.selectable_value(
                                    &mut app.story_tools.destination,
                                    line.index,
                                    {
                                        let __i18n_arg_0 = &(line.index);
                                        let __i18n_arg_1 = &(line.name);
                                        crate::i18n::format(
                                            "L{0} · {1}",
                                            &[__i18n_arg_0.to_string(), __i18n_arg_1.to_string()],
                                        )
                                    },
                                );
                            }
                        });
                    form.field(ui, "Copies", |ui| {
                        ui.add(
                            crate::numeric::Value::field(&mut app.story_tools.count)
                                .range(1..=2000),
                        );
                    });
                    form.text(ui, "Spacing (beats)", &mut app.story_tools.spacing);
                    crate::theme::checkbox(
                        ui,
                        &mut app.story_tools.move_source,
                        crate::i18n::tr("Move source"),
                    );
                    if crate::theme::rows::enabled_row(
                        ui,
                        "Apply clone / move",
                        !app.story_selection().is_empty(),
                    )
                    .clicked()
                    {
                        let edit = app.story_tools.spacing.parse::<Beat>().and_then(|spacing| {
                            story_tools::repeat(
                                app.editor.document(),
                                &app.story_selection(),
                                app.story_tools.count,
                                spacing,
                                Some(app.story_tools.destination),
                                app.story_tools.move_source,
                            )
                        });
                        app.apply_story_tool(edit);
                    }
                }),
            _ => {}
        });
    }
}
