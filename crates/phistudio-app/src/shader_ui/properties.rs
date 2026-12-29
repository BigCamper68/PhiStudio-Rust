use super::*;

impl Workbench {
    pub(crate) fn shader_properties(&mut self, ui: &mut egui::Ui) {
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Shader);
        self.refresh_shaders();
        if let Some(e) = &self.shaders.error {
            ui.colored_label(flick(), crate::i18n::tr(e));
            return;
        }
        self.ui_region(ui, "editor.shader.inspector", |app, ui, id| match id {
            "editor.shader.inspector.page" => app.shader_page_selector(ui),
            "editor.shader.inspector.back"
                if app.shaders.page != ShaderPage::Effect
                    && crate::theme::rows::row(ui, "Back to effect").clicked() =>
            {
                app.shader_navigate(ShaderPage::Effect, None);
            }
            _ => {}
        });
        match self.shaders.page {
            ShaderPage::Parameters => {
                self.shader_parameter_ui(ui);
                return;
            }
            ShaderPage::Animation => {
                self.shader_animation_page(ui);
                return;
            }
            ShaderPage::Tempo => {
                self.shader_tempo_ui(ui);
                return;
            }
            ShaderPage::Effect => {}
        }
        if self.shaders.selected.is_none() {
            ui.label(crate::i18n::tr(
                "Select + Shader, choose a preset above the grid, then draw its interval upwards.",
            ));
            return;
        }
        let clean = !self.inspector_dirty();
        let Some(mut d) = self.shaders.draft.take() else {
            ui.label(crate::i18n::tr(
                "Select an effect on the timeline or in the effect list above.",
            ));
            return;
        };

        ui.label({
            let __i18n_arg_0 = &(d.index + 1);
            let __i18n_arg_1 = &(d.raw["shader"].as_str().unwrap_or(""));
            crate::i18n::format(
                "Effect {0} · {1}",
                &[__i18n_arg_0.to_string(), __i18n_arg_1.to_string()],
            )
        });
        ui.push_id("shader-effect-fields", |ui| {
            let form = crate::form::Form::new(ui, &["Start FX beat", "End FX beat", "Pass"]);
            form.field(ui, "Start FX beat", |ui| {
                crate::beat_input::edit(ui, &mut d.start, self.grid_beat());
            });
            form.field(ui, "End FX beat", |ui| {
                crate::beat_input::edit(ui, &mut d.end, self.grid_beat());
            });
            form.field(ui, "Pass", |ui| {
                let mut global = d.raw["global"].as_bool().unwrap_or(false);
                if crate::theme::checkbox(ui, &mut global, crate::i18n::tr("Global")).changed() {
                    d.raw["global"] = json!(global);
                }
            });
        });
        ui.small(crate::i18n::tr("Local effects run before the HUD; global effects include it. Order is significant within each pass."));
        let mut shader = d.raw["shader"].as_str().unwrap_or("grayscale").to_owned();
        TouchCombo::from_id_salt("effect-shader")
            .width(ui.available_width())
            .selected_text(crate::theme::rows::combo(
                ui,
                shader.trim_start_matches('/'),
            ))
            .touch_show_ui(ui, |ui| self.shaders.shader_choices(ui, &mut shader));
        if d.raw["shader"].as_str() != Some(&shader) {
            d.raw["shader"] = json!(&shader);
        }
        ui.separator();
        let mut open_parameters = false;
        if crate::theme::rows::row(ui, "Edit parameters").clicked() {
            open_parameters = true;
        }
        if crate::theme::rows::row(ui, "Jump to start").clicked()
            && let Ok(start) = d.start.parse::<Beat>()
        {
            self.set_grid_beat(start.as_f64());
        }
        let targets = [
            d.index.checked_sub(1),
            (d.index + 1 < self.shaders.effects.len()).then_some(d.index + 1),
        ];
        let order = crate::theme::rows::pair(
            ui,
            ("Earlier", clean && targets[0].is_some()),
            ("Later", clean && targets[1].is_some()),
        );
        for (response, target) in order.into_iter().zip(targets) {
            if response.clicked()
                && let Some(target) = target
                && self.shader_command(ShaderAction::Move {
                    from: d.index,
                    to: target,
                })
            {
                self.shaders.selected = Some(target);
                self.refresh_shaders();
                return;
            }
        }
        let [copy, paste] = rows::pair(
            ui,
            ("Copy", true),
            ("Paste at cursor", clean && self.shaders.clipboard.is_some()),
        );
        if copy.clicked() {
            self.shaders.clipboard = Some(self.shaders.source["effects"][d.index].clone());
            self.shaders.selection_clipboard.clear();
        }
        if paste.clicked() {
            self.shaders.draft = Some(d);
            self.paste_shader_effect_at_cursor();
            return;
        }
        self.shaders.draft = Some(d);
        if rows::enabled_row(ui, "Source ↗", self.shaders.code.is_none() && clean).clicked() {
            self.open_shader_source(&shader);
        }
        if open_parameters {
            self.shader_navigate(ShaderPage::Parameters, None);
        }
    }

    pub(crate) fn apply_shader_color(
        &mut self,
        name: &str,
        keyframe: Option<(usize, bool)>,
        rgba: [u8; 4],
    ) {
        if let Some((index, end)) = keyframe {
            if let Some(a) = &mut self.shaders.animation
                && a.name == name
                && a.index == index
            {
                a.raw[if end { "end" } else { "start" }] = json!(rgba);
            }
        } else if let Some(d) = &mut self.shaders.draft {
            d.raw["vars"][name] = json!(rgba);
        }
    }
}
