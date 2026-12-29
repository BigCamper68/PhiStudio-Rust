use super::*;

impl Workbench {
    pub(super) fn shader_animation_ui(&mut self, ui: &mut egui::Ui) {
        let clean = !self.inspector_dirty();
        let cursor = self.grid_beat();
        let Some(mut a) = self.shaders.animation.take() else {
            return;
        };
        let Some(d) = &self.shaders.draft else {
            return;
        };
        let Some(rows) = d.raw["vars"][&a.name].as_array() else {
            return;
        };
        if a.index >= rows.len() {
            return;
        }
        let effect = d.index;
        let session = self.session;
        let revision = self.editor.revision();
        let curve_key = |a: &AnimationDraft| crate::custom_easing_ui::ShaderKey {
            session,
            revision,
            effect,
            uniform: a.name.clone(),
            index: a.index,
            event: a.raw.clone(),
            times: [a.start.clone(), a.end.clone()],
        };
        if let Some(raw) = self.custom_easing.take_shader(&curve_key(&a)) {
            a.raw = raw;
        }

        let mut next = a.index;
        TouchCombo::from_id_salt("shader-keyframe")
            .width(ui.available_width())
            .selected_text(crate::theme::rows::combo(ui, {
                let __i18n_arg_0 = &(a.index + 1);
                let __i18n_arg_1 = &(rows.len());
                crate::i18n::format(
                    "Keyframe {0} of {1}",
                    &[__i18n_arg_0.to_string(), __i18n_arg_1.to_string()],
                )
            }))
            .touch_show_ui(ui, |ui| {
                for i in 0..rows.len() {
                    ui.selectable_value(&mut next, i, {
                        let __i18n_arg_0 = &(i + 1);
                        crate::i18n::format("Keyframe {0}", &[__i18n_arg_0.to_string()])
                    });
                }
            });
        ui.push_id("shader-keyframe-fields", |ui| {
            let form = crate::form::Form::new(ui, &["Start FX beat", "End FX beat", "From", "To"]);
            form.field(ui, "Start FX beat", |ui| {
                crate::beat_input::edit(ui, &mut a.start, cursor);
            });
            form.field(ui, "End FX beat", |ui| {
                crate::beat_input::edit(ui, &mut a.end, cursor);
            });
            for (key, label, color_label) in [
                ("start", "From", "Start color…"),
                ("end", "To", "End color…"),
            ] {
                if let Some(rgba) = rgba_value(&a.raw[key]) {
                    ui.push_id(key, |ui| {
                        if crate::color_ui::swatch(ui, [rgba[0], rgba[1], rgba[2]], color_label)
                            .clicked()
                        {
                            self.open_shader_color(
                                a.name.clone(),
                                Some((a.index, key == "end")),
                                rgba,
                            );
                        }
                        uniform_widget(ui, &mut a.raw[key]);
                    });
                } else {
                    form.field(ui, label, |ui| uniform_widget(ui, &mut a.raw[key]));
                }
            }
            crate::authoring_ui::key_easing_properties(ui, &mut a.raw, false);
        });
        let curve = crate::theme::rows::row(ui, "Edit custom easing…");
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("shader-custom-easing-open"), curve.rect)
        });
        if curve.clicked()
            && let Some(tempo) = self.shaders.tempo.clone()
        {
            self.open_shader_easing(curve_key(&a), tempo);
        }
        draw_key_curve(ui, &a.raw);
        let add = rows::enabled_row(ui, "Append keyframe", clean).clicked();
        let constant = rows::enabled_row(ui, "Use constant", clean).clicked();
        ui.separator();
        let remove = rows::enabled_row(ui, "Delete keyframe", clean).clicked();
        let name = a.name.clone();
        let index = a.index;
        if constant && let Some(d) = &mut self.shaders.draft {
            d.raw["vars"][&name] = a.raw["start"].clone();
            if self.apply_shader_draft() {
                self.shader_navigate(ShaderPage::Parameters, None);
            }
            return;
        }
        self.shaders.animation = Some(a);
        if next != index
            && self.guard_inspector(move |app| {
                if let (Some(d), Some(a)) = (&app.shaders.draft, &app.shaders.animation) {
                    app.shaders.animation = animation_draft(&d.raw, &a.name, next);
                }
            })
        {
            return;
        }
        if next != index || add || remove {
            self.reset_shader_form();
        }
        if let Some(d) = &mut self.shaders.draft {
            if add {
                let rows = d.raw["vars"][&name].as_array_mut().unwrap();
                let last = &rows[index];
                let mut value = last.clone();
                let start: Beat = serde_json::from_value(last["endTime"].clone()).unwrap();
                value["startTime"] = json!(start);
                value["endTime"] = json!(start.checked_add(Beat::ONE).unwrap_or(start));
                value["start"] = last["end"].clone();
                rows.insert(index + 1, value);
                next = index + 1;
            }
            if remove {
                let rows = d.raw["vars"][&name].as_array_mut().unwrap();
                let value = rows.remove(index)["start"].clone();
                if rows.is_empty() {
                    d.raw["vars"][&name] = value;
                    self.shaders.animation = None;
                    if self.apply_shader_draft() {
                        self.refresh_shaders();
                    }
                    return;
                }
                next = index.min(rows.len() - 1);
            }
            if next != index || add || remove {
                self.shaders.animation = animation_draft(&d.raw, &name, next);
            }
        }
        if (add || remove) && self.apply_shader_draft() {
            self.refresh_shaders();
        }
    }

    pub(super) fn apply_shader_animation(&mut self) -> bool {
        let Some(a) = &mut self.shaders.animation else {
            return true;
        };
        let result = a
            .start
            .parse::<Beat>()
            .and_then(|s| a.end.parse::<Beat>().map(|e| (s, e)));
        let (start, end) = match result {
            Ok(v) => v,
            Err(e) => {
                self.error = Some(e.to_string());
                return false;
            }
        };
        let (_, [left, right]) = crate::authoring_ui::key_easing_settings(&a.raw);
        let unchanged_instant = end == start
            && serde_json::from_value::<Beat>(a.raw["startTime"].clone()).ok() == Some(start)
            && serde_json::from_value::<Beat>(a.raw["endTime"].clone()).ok() == Some(end);
        if end < start || (end == start && !unchanged_instant) || left >= right {
            self.error = Some("Use a positive keyframe interval and easing window".into());
            return false;
        }
        for (key, beat) in [("startTime", start), ("endTime", end)] {
            if serde_json::from_value::<Beat>(a.raw[key].clone()).ok() != Some(beat) {
                a.raw[key] = json!(beat);
            }
        }
        if let Some(d) = &mut self.shaders.draft
            && let Some(rows) = d.raw["vars"][&a.name].as_array_mut()
            && let Some(row) = rows.get_mut(a.index)
        {
            *row = a.raw.clone();
        }
        true
    }
}

fn draw_key_curve(ui: &mut egui::Ui, raw: &Value) {
    use phistudio_core::custom_easing::{Binding, CURVE_KEY};
    use serde::Deserialize as _;
    if let Ok(binding) = Binding::deserialize(&raw[CURVE_KEY])
        && let Ok(geometry) = binding.curve.geometry()
    {
        crate::authoring_ui::draw_sampled_curve(ui, |t| geometry.sample(t) as f32);
    } else {
        let (easing, window) = crate::authoring_ui::key_easing_settings(raw);
        let legacy = phistudio_prpr::LegacyEasing::rpe(easing, window, None);
        crate::authoring_ui::draw_sampled_curve(ui, |t| legacy.sample(t as f32));
    }
}
