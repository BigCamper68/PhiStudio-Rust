use super::*;

impl Workbench {
    pub fn event_properties(&mut self, ui: &mut egui::Ui) {
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Event);
        let Some(id) = self.events.selected else {
            ui.label(crate::i18n::tr(
                "Select an event to edit its values and curve.",
            ));
            return;
        };
        let revision = self.editor.revision();
        let modern_speed = self.project_options.modern_speed(self.editor.document());
        if self
            .events
            .draft
            .as_ref()
            .is_none_or(|v| v.id != id || v.revision != revision)
        {
            match self.editor.document().event(id) {
                Ok(event) => {
                    self.events.draft = Some(EventDraft {
                        id,
                        revision,
                        start: event.start_time.to_string(),
                        end: event.end_time.to_string(),
                        event,
                    })
                }
                Err(_) => {
                    self.select_event(None);
                    return;
                }
            }
        }
        let draft = self.events.draft.as_mut().unwrap();
        let key = crate::custom_easing_ui::DraftKey {
            session: self.session,
            revision,
            id,
            event: draft.event.clone(),
            times: [draft.start.clone(), draft.end.clone()],
        };
        if let Some(event) = self.custom_easing.take_completed(&key) {
            draft.event = event;
        }
        ui.label(
            RichText::new({
                let __i18n_arg_0 = &(crate::i18n::tr(id.kind.label()));
                let __i18n_arg_1 = &(id.layer);
                let __i18n_arg_2 = &(id.index + 1);
                crate::i18n::format(
                    "{0} · Layer {1} · #{2}",
                    &[
                        __i18n_arg_0.to_string(),
                        __i18n_arg_1.to_string(),
                        __i18n_arg_2.to_string(),
                    ],
                )
            })
            .strong()
            .color(accent()),
        );
        let editable = id.layer < 4;
        ui.add_enabled_ui(editable, |ui| {
            ui.push_id("event-fields", |ui| {
                let form = crate::form::Form::new(
                    ui,
                    &[
                        "Start beat",
                        "End beat",
                        "Start value",
                        "End value",
                        "Constant value",
                        "Link group",
                    ],
                );
                form.field(ui, "Start beat", |ui| {
                    let response = ui.add(crate::form::text_field(ui, &mut draft.start));
                    crate::beat_input::fill(ui, &response, &mut draft.start, self.transport.beat);
                });
                form.field(ui, "End beat", |ui| {
                    let response = ui.add(crate::form::text_field(ui, &mut draft.end));
                    crate::beat_input::fill(ui, &response, &mut draft.end, self.transport.beat);
                });
                let mut edited_end = false;
                for (label, value) in [
                    ("Start value", &mut draft.event.start),
                    ("End value", &mut draft.event.end),
                ] {
                    let changed = form.field(ui, label, |ui| {
                        ui.add(crate::numeric::Value::new(value).speed(0.2).max_decimals(5))
                            .changed()
                    });
                    if changed && label == "End value" {
                        edited_end = true;
                    }
                }
                form.field(ui, "Constant value", |ui| {
                    ui.checkbox(&mut draft.event.constant, crate::i18n::tr("Link endpoints"));
                });
                if draft.event.constant {
                    if edited_end {
                        draft.event.start = draft.event.end;
                    } else {
                        draft.event.end = draft.event.start;
                    }
                }
                if id.kind == EventType::Speed {
                    super::curves::speed_easing_fields(ui, &mut draft.event);
                } else {
                    event_easing_fields(ui, &mut draft.event);
                }
                form.field(ui, "Link group", |ui| {
                    ui.add(
                        crate::numeric::Value::new(&mut draft.event.link_group)
                            .clamp_range(0..=i32::MAX),
                    )
                });
            });
        });
        let mut speed_mode = modern_speed;
        let change_speed_mode = id.kind == EventType::Speed
            && ui
                .checkbox(
                    &mut speed_mode,
                    crate::i18n::tr("Use RPE 1.7 speed playback"),
                )
                .changed();
        if id.kind == EventType::Speed && !speed_mode {
            ui.small(crate::i18n::tr("Enable RPE 1.7 speed playback for standard Speed curves. This setting applies to the whole chart."));
        }
        let curve_editor = crate::theme::rows::enabled_row(ui, "Edit custom easing…", editable);
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::new("event-custom-easing-open"), curve_editor.rect)
        });
        let curve_request = curve_editor
            .clicked()
            .then(|| crate::custom_easing_ui::DraftKey {
                session: self.session,
                revision,
                id,
                event: draft.event.clone(),
                times: [draft.start.clone(), draft.end.clone()],
            });
        draw_curve(ui, id.kind, &draft.event);
        let apply_button = crate::theme::rows::enabled_row(ui, "Apply event", editable);
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("event-apply"), apply_button.rect));
        let apply = apply_button.clicked();
        let delete = crate::theme::rows::enabled_row(ui, "Delete event", editable).clicked();
        if apply {
            match draft
                .start
                .parse::<Beat>()
                .and_then(|start| draft.end.parse::<Beat>().map(|end| (start, end)))
            {
                Ok((start, end)) => {
                    let mut event = draft.event.clone();
                    event.start_time = start;
                    event.end_time = end;
                    self.commit_authoring(Command::UpdateEvent { id, event });
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        } else if delete {
            self.commit_authoring(Command::DeleteEvent(id));
        } else if change_speed_mode {
            let anchor = self.anchor();
            match self.editor.set_modern_speed(speed_mode) {
                Ok(changed) => {
                    self.error = None;
                    if changed {
                        self.transport.playing = false;
                        self.remember_anchor(anchor);
                        if let Some(draft) = &mut self.events.draft {
                            draft.revision = self.editor.revision();
                        }
                    }
                }
                Err(error) => self.error = Some(error.to_string()),
            }
        } else if let Some(key) = curve_request {
            self.open_custom_easing(key);
        }
    }
}
