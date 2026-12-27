use super::*;

impl Workbench {
    pub(crate) fn open_storyboard(&mut self) {
        self.advanced.right_mode = RightMode::Storyboard;
        self.select(None);
        self.tools.scope = crate::toolkit::Scope::Events;
    }

    pub(crate) fn select_story(&mut self, id: Option<StoryId>) {
        self.select(None);
        self.advanced.story_selected = id;
        self.advanced.story_selection = id.into_iter().collect();
        if let Some(id) = id {
            self.windows.sidebar = true;
            self.windows.scroll_to_properties = true;
            self.load_story(id.line, id.kind, Some(id.index));
        }
    }

    pub(crate) fn apply_story(
        &mut self,
        id: Option<StoryId>,
        kind: StoryKind,
        event: Option<StoryEvent>,
    ) {
        let line = id.map_or(self.line, |i| i.line);
        if self.commit_authoring(Command::EditStoryboard {
            line,
            kind,
            index: id.map(|i| i.index),
            event: event.clone(),
        }) && let Some(event) = event
        {
            let index = self
                .editor
                .document()
                .story_events(line, kind)
                .ok()
                .and_then(|v| {
                    v.iter().position(|e| {
                        e.start_time == event.start_time && e.end_time == event.end_time
                    })
                });
            self.select_story(index.map(|index| StoryId { line, kind, index }));
        }
    }

    pub(super) fn load_story(&mut self, line: usize, kind: StoryKind, index: Option<usize>) {
        let event = index
            .and_then(|i| {
                self.editor
                    .document()
                    .story_events(line, kind)
                    .ok()?
                    .get(i)
                    .cloned()
            })
            .unwrap_or_else(|| {
                let start = Beat::from_grid(self.transport.beat.max(0.), self.timeline.division)
                    .unwrap_or(Beat::ZERO);
                StoryEvent::new(kind, start, start.checked_add(Beat::ONE).unwrap_or(start))
            });
        self.advanced.story = Some(StoryDraft {
            line,
            kind,
            index,
            start: event.start_time.to_string(),
            end: event.end_time.to_string(),
            event,
            revision: self.editor.revision(),
        });
    }

    pub(crate) fn story_properties(&mut self, ui: &mut egui::Ui) {
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Storyboard);
        ui.strong(crate::i18n::tr("Storyboard properties"));
        let Some(id) = self.advanced.story_selected else {
            ui.label(crate::i18n::tr("Use + Event and drag a track to create a storyboard event. Select an event to edit it."));
            return;
        };
        if self.advanced.story.as_ref().is_none_or(|d| {
            d.revision != self.editor.revision()
                || d.line != id.line
                || d.kind != id.kind
                || d.index != Some(id.index)
        }) {
            self.load_story(id.line, id.kind, Some(id.index));
        }
        let Some(mut d) = self.advanced.story.take() else {
            return;
        };
        let session = self.session;
        let curve_key = |d: &StoryDraft| crate::custom_easing_ui::StoryKey {
            session,
            revision: d.revision,
            id,
            event: d.event.clone(),
            times: [d.start.clone(), d.end.clone()],
        };
        if let Some(event) = self.custom_easing.take_story(&curve_key(&d)) {
            d.event = event;
        }
        ui.label({
            let __i18n_arg_0 = &(d.line);
            let __i18n_arg_1 = &(crate::i18n::tr(d.kind.label()));
            crate::i18n::format(
                "L{0} · {1}",
                &[__i18n_arg_0.to_string(), __i18n_arg_1.to_string()],
            )
        });
        let count = self.story_selection().len();
        if count > 1 {
            ui.label(crate::i18n::format(
                "{0} Storyboard events selected",
                &[format!("{}", count)],
            ));
            if crate::theme::rows::row(ui, "Storyboard tools…").clicked() {
                self.open_panel(crate::workbench::Panel::Tools);
            }
        }
        let mut apply = false;
        let mut delete = false;
        let mut apply_selection = false;
        let mut apply_easing = false;
        ui.push_id("story-fields", |ui| {
            let form = crate::form::Form::new(
                ui,
                &[
                    "Start beat",
                    "End beat",
                    "Start value",
                    "End value",
                    "Link group",
                ],
            );
            for (label, text) in [("Start beat", &mut d.start), ("End beat", &mut d.end)] {
                form.field(ui, label, |ui| {
                    crate::beat_input::edit(ui, text, self.transport.beat);
                });
            }
            for (end, label, value) in [
                (false, "Start value", &mut d.event.start),
                (true, "End value", &mut d.event.end),
            ] {
                form.field(ui, label, |ui| match d.kind {
                    StoryKind::Color => {
                        let rgb = std::array::from_fn(|i| {
                            value.get(i).and_then(|v| v.as_u64()).unwrap_or(255) as u8
                        });
                        if crate::color_ui::swatch(ui, rgb, "Choose color…").clicked() {
                            self.open_story_color(id, end, rgb);
                        }
                    }
                    StoryKind::Text => {
                        let mut text = value.as_str().unwrap_or_default().to_owned();
                        if ui.text_edit_singleline(&mut text).changed() {
                            *value = serde_json::json!(text);
                        }
                    }
                    _ => {
                        let mut n = value.as_f64().unwrap_or(0.);
                        if ui
                            .add(
                                crate::numeric::Value::new(&mut n)
                                    .speed(0.02)
                                    .max_decimals(5),
                            )
                            .changed()
                        {
                            *value = serde_json::json!(n);
                        }
                    }
                });
            }
            easing_properties(ui, &mut d.event);
            form.field(ui, "Link group", |ui| {
                ui.add(crate::numeric::Value::new(&mut d.event.linkgroup).range(0..=i32::MAX))
            });
        });
        let edit_curve = crate::theme::rows::row(ui, "Edit custom easing…");
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique("story-custom-easing-open"),
                edit_curve.rect,
            )
        });
        if edit_curve.clicked() {
            self.open_story_easing(curve_key(&d));
        }
        draw_story_curve(ui, &d.event);
        ui.vertical(|ui| {
            let button = crate::theme::rows::row(ui, "Apply storyboard event");
            ui.ctx().data_mut(|data| {
                data.insert_temp(egui::Id::unique("story-custom-easing-apply"), button.rect)
            });
            apply = button.clicked();
            delete =
                crate::theme::rows::enabled_row(ui, "Delete storyboard event", d.index.is_some())
                    .clicked();
        });
        if count > 1 {
            apply_selection = ui
                .button({
                    let __i18n_arg_0 = &(crate::i18n::tr(d.kind.label()));
                    crate::i18n::format(
                        "Apply values and easing to selected {0} events",
                        std::slice::from_ref(__i18n_arg_0),
                    )
                })
                .clicked();
            apply_easing =
                crate::theme::rows::row(ui, "Apply easing to all selected events").clicked();
        }

        if apply_selection || apply_easing {
            let edit = if apply_selection {
                phistudio_core::story_tools::properties(
                    self.editor.document(),
                    &self.story_selection(),
                    d.kind,
                    &d.event,
                )
            } else {
                phistudio_core::story_tools::easing(
                    self.editor.document(),
                    &self.story_selection(),
                    &d.event,
                )
            };
            if !self.apply_story_tool(edit) {
                self.advanced.story = Some(d);
            }
            return;
        }

        if apply || delete {
            let result = (|| -> Result<_, phistudio_core::ChartError> {
                if delete {
                    return Ok(None);
                }
                d.event.start_time = d.start.parse()?;
                d.event.end_time = d.end.parse()?;
                d.event.validate(d.kind)?;
                Ok(Some(d.event.clone()))
            })();
            match result {
                Ok(event) => self.apply_story(Some(id), id.kind, event),
                Err(e) => {
                    self.error = Some(e.to_string());
                    self.advanced.story = Some(d);
                }
            }
        } else {
            self.advanced.story = Some(d);
        }
    }
}

fn easing_properties(ui: &mut egui::Ui, event: &mut StoryEvent) {
    if event.custom_easing.is_some() || event.bezier != 0 {
        ui.strong(crate::i18n::tr(if event.custom_easing.is_some() {
            "Custom easing"
        } else {
            "Bezier"
        }));
        if let Some(binding) = &event.custom_easing
            && !binding.curve.name.trim().is_empty()
        {
            ui.label(&binding.curve.name);
        }
        if crate::theme::rows::row(ui, "Use standard easing").clicked() {
            event.custom_easing = None;
            event.easing_type = 1;
            event.easing_left = 0.;
            event.easing_right = 1.;
            event.bezier = 0;
        }
    } else {
        let mut window = [event.easing_left, event.easing_right];
        crate::authoring_ui::standard_easing_fields(ui, &mut event.easing_type, &mut window);
        [event.easing_left, event.easing_right] = window;
    }
}

fn draw_story_curve(ui: &mut egui::Ui, event: &StoryEvent) {
    if let Some(binding) = &event.custom_easing
        && let Ok(geometry) = binding.curve.geometry()
    {
        let reversed = binding.domain == [1., 0.];
        crate::authoring_ui::draw_sampled_curve(ui, |t| {
            if reversed {
                (1. - geometry.sample_in_direction(1. - t, true)) as f32
            } else {
                geometry.sample(t) as f32
            }
        });
    } else {
        let easing = phistudio_prpr::LegacyEasing::rpe(
            event.easing_type,
            [event.easing_left, event.easing_right],
            (event.bezier != 0).then_some(event.bezier_points),
        );
        crate::authoring_ui::draw_sampled_curve(ui, |t| easing.sample(t as f32));
    }
}
