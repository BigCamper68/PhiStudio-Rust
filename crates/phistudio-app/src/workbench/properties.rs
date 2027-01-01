use super::*;

impl Workbench {
    fn tool_hint(&self) -> &'static str {
        match self.timeline.tool {
            Tool::BoxSelect => "Drag to select an area",
            Tool::Erase => "Swipe to erase objects",
            Tool::Event => "Drag upwards to draw an interval",
            Tool::Place(NoteKind::Hold) => {
                "Select a note on the grid to edit it. Drag upward to place a Hold."
            }
            Tool::Place(_) => "Pinch to zoom and pan. Swipe to scroll. Tap to place a note.",
            Tool::Select => "Tap a note to edit it. Drag a selected note to move it.",
        }
    }

    pub(super) fn properties(&mut self, ui: &mut egui::Ui) {
        if self.selected.is_some() {
            self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Note);
        }
        let Some(id) = self.selected else {
            ui.label(RichText::new(crate::i18n::tr("Note properties")).strong());
            ui.label(RichText::new(crate::i18n::tr(self.tool_hint())).color(muted()));
            return;
        };
        let revision = self.editor.revision();
        if self
            .draft
            .as_ref()
            .is_none_or(|d| d.id != id || d.revision != revision)
        {
            match self.editor.document().note(id.line, id.index) {
                Ok(note) => {
                    self.draft = Some(NoteDraft {
                        id,
                        start: note.start_time.to_string(),
                        end: note.end_time.to_string(),
                        volume: self
                            .editor
                            .document()
                            .note_sound_gain(id)
                            .map_or(100., |g| g.volume * 100.),
                        note,
                        revision,
                    })
                }
                Err(_) => {
                    self.select(None);
                    return;
                }
            }
        }
        let Some(mut draft) = self.draft.take() else {
            return;
        };
        let mut commit = false;
        let mut volume_commit = false;
        let mut choose_color = false;
        let mut error = None;
        ui.label(
            RichText::new(crate::i18n::format(
                "Note {0}",
                &[(id.index + 1).to_string()],
            ))
            .strong(),
        );
        ui.add(
            egui::Label::new(
                RichText::new(crate::i18n::tr("Changes apply when editing ends"))
                    .small()
                    .color(muted()),
            )
            .wrap(),
        );
        for choices in [
            [(NoteKind::Tap, "Tap"), (NoteKind::Hold, "Hold")],
            [(NoteKind::Flick, "Flick"), (NoteKind::Drag, "Drag")],
        ] {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
                for (kind, label) in choices {
                    if ui
                        .add_sized(
                            [width, 32.],
                            egui::Button::selectable(
                                draft.note.kind == kind,
                                crate::i18n::tr(label),
                            ),
                        )
                        .clicked()
                        && draft.note.kind != kind
                    {
                        draft.note.kind = kind;
                        commit = true;
                    }
                }
            });
        }
        ui.push_id("note-fields", |ui| {
            let form = crate::form::Form::new(ui, &["Start", "End", "Position X", "Size", "Speed", "Visible time", "Y offset", "Alpha", "Judge area", "Volume (%)"]);
            self.ui_region(ui, "editor.note", |app, ui, id| match id {
                "editor.note.start" => {
                    let response = form.field(ui, &app.ui_section_title(id, "Start"), |ui| ui.add(crate::form::text_field(ui, &mut draft.start).desired_width(ui.available_width()).hint_text("0:1/4")));
                    if crate::beat_input::fill(ui, &response, &mut draft.start, app.transport.beat)
                        || response.lost_focus() || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                        match draft.start.parse::<Beat>() {
                            Ok(beat) => {
                                draft.note.start_time = beat;
                                commit = true;
                            }
                            Err(e) => error = Some(e.to_string()),
                        }
                    }
                }
                "editor.note.end"
                    if draft.note.kind == NoteKind::Hold => {
                        let response = form.field(ui, &app.ui_section_title(id, "End"), |ui| ui.add(crate::form::text_field(ui, &mut draft.end)));
                        if crate::beat_input::fill(ui, &response, &mut draft.end, app.transport.beat)
                            || response.lost_focus() || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                            match draft.end.parse::<Beat>() {
                                Ok(beat) => {
                                    draft.note.end_time = beat;
                                    commit = true;
                                }
                                Err(e) => error = Some(e.to_string()),
                            }
                        }
                    }
                key @ ("editor.note.x" | "editor.note.size" | "editor.note.speed" | "editor.note.visible" | "editor.note.offset") => {
                    let (label, value, speed) = match key {
                        "editor.note.x" => ("Position X", &mut draft.note.x, 5.),
                        "editor.note.size" => ("Size", &mut draft.note.size, 0.01),
                        "editor.note.speed" => ("Speed", &mut draft.note.speed, 0.01),
                        "editor.note.visible" => ("Visible time", &mut draft.note.visible_time, 0.1),
                        _ => ("Y offset", &mut draft.note.y_offset, 1.),
                    };
                    let response = form.field(ui, &app.ui_section_title(key, label), |ui| ui.add(crate::numeric::Value::field(value).speed(speed)));
                    commit |= response.drag_stopped() || response.lost_focus();
                }
                "editor.note.alpha" => {
                    let response = form.field(ui, &app.ui_section_title(id, "Alpha"), |ui| ui.add(crate::numeric::Value::field(&mut draft.note.alpha).range(0..=u16::MAX)));
                    commit |= response.drag_stopped() || response.lost_focus();
                }
                "editor.note.area" => {
                    let mut area = draft.note.judge_area.unwrap_or(1.);
                    let response = form.field(ui, &app.ui_section_title(id, "Judge area"), |ui| {
                        ui.add(crate::numeric::Value::field(&mut area).speed(0.01).range(0. ..=f32::MAX as f64))
                            .on_hover_text(crate::i18n::tr("Hit area multiplier. 1 is the normal Phira judge area; note size is independent."))
                    });
                    if response.changed() {
                        draft.note.judge_area = Some(area);
                    }
                    commit |= response.drag_stopped() || response.lost_focus();
                }
                "editor.note.volume" => {
                    let response = form.field(ui, &app.ui_section_title(id, "Volume (%)"), |ui| ui.add(crate::numeric::Value::field(&mut draft.volume).speed(0.5).range(0. ..=100.)));
                    volume_commit |= response.drag_stopped() || response.lost_focus();
                }
                "editor.note.hint" => {
                    ui.small(crate::i18n::tr("Volume uses a custom WAV from the current sound/skin, included in the package for Phira. 100% restores the original sound."));
                }
                "editor.note.color" => {
                    let mut custom_color = draft.note.tint_hit_effects.is_some();
                    if crate::theme::checkbox(ui, &mut custom_color, crate::i18n::tr("Custom hit effect color")).changed() {
                        draft.note.tint_hit_effects = custom_color.then_some([255, 236, 160]);
                        commit = true;
                    }
                    if let Some(rgb) = draft.note.tint_hit_effects {
                        choose_color = crate::color_ui::swatch(ui, rgb, "Hit effect color").clicked();
                    }
                }
                "editor.note.below" => {
                    let mut below = draft.note.above != 1;
                    if crate::theme::checkbox(ui, &mut below, crate::i18n::tr("Below the line")).changed() {
                        draft.note.above = u8::from(!below);
                        commit = true;
                    }
                }
                "editor.note.fake" => {
                    let mut fake = draft.note.is_fake != 0;
                    if crate::theme::checkbox(ui, &mut fake, crate::i18n::tr("Fake")).changed() {
                        draft.note.is_fake = u8::from(fake);
                        commit = true;
                    }
                }
                _ => {}
            });
        });
        if draft.note.kind != NoteKind::Hold {
            draft.note.end_time = draft.note.start_time;
        }
        let updated = draft.note.clone();
        let volume = draft.volume / 100.;
        let color = draft.note.tint_hit_effects;
        self.draft = Some(draft);
        if let Some(error) = error {
            self.error = Some(error);
        } else if commit {
            self.execute(Command::UpdateNote { id, note: updated });
        }
        if choose_color && let Some(rgb) = color {
            self.open_note_color(id, rgb);
        }
        if volume_commit {
            self.set_note_volume(id, volume);
        }
        self.ui_region(ui, "editor.note.actions", |app, ui, id| match id {
            "editor.note.actions.curve"
                if rows::enabled_row(ui, "Note speed curve…", app.selection().notes.len() == 1)
                    .clicked() =>
            {
                app.open_speed_curve();
            }
            "editor.note.actions.sounds" if rows::link(ui, "Hitsounds").clicked() => {
                app.open_sounds();
            }
            "editor.note.actions.defaults"
                if rows::row(ui, "Use selected note as defaults").clicked() =>
            {
                app.use_selected_note_defaults();
            }
            "editor.note.actions.delete" if rows::row(ui, "Delete note").clicked() => {
                app.delete_selected();
            }
            _ => {}
        });
    }
}
