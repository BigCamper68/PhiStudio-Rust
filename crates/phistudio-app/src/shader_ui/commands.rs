use super::*;
use phistudio_core::ChartError;

pub(super) fn interval_fields(keyframe: bool) -> [&'static str; 2] {
    if keyframe {
        ["startTime", "endTime"]
    } else {
        ["start", "end"]
    }
}

pub(super) fn shift_interval(
    raw: &mut Value,
    keyframe: bool,
    delta: Beat,
) -> Result<(), ChartError> {
    for field in interval_fields(keyframe) {
        let time: Beat = serde_json::from_value(raw[field].clone())?;
        raw[field] = json!(time.checked_add(delta)?);
    }
    if !keyframe {
        shift_shader_keyframes(raw, delta)?;
    }
    Ok(())
}

impl Workbench {
    pub(super) fn shader_cursor(&self) -> Result<Beat, ChartError> {
        Beat::from_grid(self.grid_beat(), self.timeline.division)
    }

    pub(super) fn paste_shader_effect_at_cursor(&mut self) {
        if !self.finish_shader_source() {
            return;
        }
        self.refresh_shaders();
        if let Some(mut effect) = self.shaders.clipboard.clone() {
            let shifted = (|| {
                let start: Beat = serde_json::from_value(effect["start"].clone())?;
                let delta = self.shader_cursor()?.checked_sub(start)?;
                shift_interval(&mut effect, false, delta)
            })();
            if let Err(error) = shifted {
                self.error = Some(error.to_string());
                return;
            }
            let index = self.shaders.effects.len();
            super::layout::place(&mut effect, index as f64);
            if self.shader_command(ShaderAction::Insert { index, effect }) {
                self.shaders.selected = Some(index);
                self.shaders.track = None;
                self.shaders.selection.clear();
                self.shaders.key = None;
                self.refresh_shaders();
                self.status = "Pasted shader effect".into();
            }
        }
    }

    pub(super) fn shader_command(&mut self, action: ShaderAction) -> bool {
        let result = self.commit_shader_action(action);
        match result {
            Ok(changed) => {
                if changed {
                    self.transport.playing = false;
                    self.remember_anchor(self.anchor());
                }
                self.error = None;
                true
            }
            Err(e) => {
                self.error = Some(e.to_string());
                false
            }
        }
    }

    fn commit_shader_action(
        &mut self,
        mut action: ShaderAction,
    ) -> Result<bool, phistudio_core::ChartError> {
        let source = match &mut action {
            ShaderAction::Insert { effect, .. } | ShaderAction::Update { effect, .. } => {
                self.materialize_shader_preset(effect)?
            }
            _ => None,
        };
        let edit = Command::EditShader {
            baseline: self.shaders.source.clone(),
            action,
        };
        if let Some(source) = source {
            self.editor
                .execute_batch("Use bundled shader", vec![source, edit])
        } else {
            self.editor.execute(edit)
        }
    }

    fn materialize_shader_preset(
        &self,
        effect: &mut Value,
    ) -> Result<Option<Command>, phistudio_core::ChartError> {
        let Some(name) = effect["shader"].as_str() else {
            return Ok(None);
        };
        let Some(source) = phistudio_core::shaders::bundled_shader(name) else {
            return Ok(None);
        };
        let sources = shader_sources(self.editor.document())?;
        for index in 0..=4096 {
            let path = if index == 0 {
                format!("phistudio-{name}.glsl")
            } else {
                format!("phistudio-{name}-{index}.glsl")
            };
            if let Some(existing) = sources.get(&path) {
                if existing.as_str() == Some(source) {
                    effect["shader"] = json!(format!("/{path}"));
                    return Ok(None);
                }
                continue;
            }
            if self
                .asset_root()
                .is_some_and(|root| root.join(&path).exists())
            {
                continue;
            }
            effect["shader"] = json!(format!("/{path}"));
            return Ok(Some(Command::SetShaderSource {
                path,
                source: source.into(),
            }));
        }
        Err(phistudio_core::ChartError::Invalid(
            "No available project path for the bundled shader".into(),
        ))
    }

    // The GLSL editor has its own source buffer. Never commit inspector
    // fields as a side effect of transport, file or navigation commands.
    pub(crate) fn finish_shader_source(&mut self) -> bool {
        self.advanced.right_mode != RightMode::Shaders
            || self.shaders.code == self.shaders.code_original
            || self.save_shader_code()
    }

    pub(super) fn apply_shader_draft(&mut self) -> bool {
        if self.advanced.right_mode != RightMode::Shaders {
            return true;
        }
        self.refresh_shaders();
        if !self.apply_shader_animation() {
            return false;
        }
        if let Some(d) = &mut self.shaders.draft {
            let range = d
                .start
                .parse::<Beat>()
                .and_then(|start| d.end.parse::<Beat>().map(|end| (start, end)));
            match range {
                Ok((start, end)) => {
                    for (key, value) in [("start", start), ("end", end)] {
                        if serde_json::from_value::<Beat>(d.raw[key].clone()).ok() != Some(value) {
                            d.raw[key] = json!(value);
                        }
                    }
                }
                Err(e) => {
                    self.error = Some(e.to_string());
                    return false;
                }
            }
            let (index, effect) = (d.index, d.raw.clone());
            if !self.shader_command(ShaderAction::Update { index, effect }) {
                return false;
            }
        }
        true
    }

    pub(crate) fn select_shader(&mut self, index: usize) {
        if self.shaders.selected == Some(index) {
            return;
        }
        if !self.finish_shader_source() {
            return;
        }
        self.shaders.selected = Some(index);
        self.shaders.selection.clear();
        self.shaders.offsets[1] = 0.;
        self.shaders.track = None;
        self.shaders.page = ShaderPage::Effect;
        self.shaders.key = None;
        self.refresh_shaders();
        self.windows.sidebar = true;
    }

    pub(super) fn add_shader(&mut self) {
        if !self.finish_shader_source() {
            return;
        }
        self.refresh_shaders();
        if self.shaders.error.is_some() {
            return;
        }
        let track = self.shaders.animation_track().map(str::to_owned);
        let duration = if track.is_some() {
            Beat::new(0, 1, self.timeline.division)
        } else {
            Beat::new(4, 0, 1)
        };
        let range = Beat::from_grid(self.grid_beat(), self.timeline.division)
            .and_then(|start| start.checked_add(duration?).map(|end| (start, end)));
        let (start, end) = match range {
            Ok(range) => range,
            Err(error) => {
                self.error = Some(error.to_string());
                return;
            }
        };
        if let Some(name) = track {
            if let Some(index) = self.shaders.selected
                && let Some(keyframe) = self.new_shader_keyframe(&name, start, end)
                && self.commit_shader_keyframe(index, &name, None, keyframe)
            {
                self.windows.scroll_to_properties = true;
            }
            return;
        }
        let index = self.shaders.effects.len();
        let effect = self.new_shader_effect(start, end, index as f64);
        if self.shader_command(ShaderAction::Insert { index, effect }) {
            self.shaders.selected = Some(index);
            self.shaders.page = ShaderPage::Effect;
            self.refresh_shaders();
            if self.timeline.area.is_positive() {
                let grid = crate::grid_input::geometry(self.timeline.area, self);
                let col = layout::column(self, grid, false, index as f64);
                if col.left() < grid.rect.left() || col.right() > grid.rect.right() {
                    self.shaders.offsets[0] = layout::centered_offset(grid, index as f64);
                }
            }
            self.windows.scroll_to_properties = true;
        }
    }

    pub(super) fn new_shader_effect(&self, start: Beat, end: Beat, lane: f64) -> Value {
        let mut raw = json!(ShaderEffect::new(start, end));
        raw["shader"] = json!(PRESETS[self.shaders.preset]);
        layout::place(&mut raw, lane);
        raw
    }

    pub(super) fn new_shader_keyframe(&self, name: &str, start: Beat, end: Beat) -> Option<Value> {
        let parameter = self.shaders.parameters.iter().find(|p| p.name == name)?;
        let value = self
            .shaders
            .draft
            .as_ref()
            .and_then(|d| d.raw["vars"].get(name))
            .filter(|v| uniform_type(v).is_some())
            .unwrap_or(&parameter.default);
        Some(json!({"startTime":start,"endTime":end,"start":value,"end":value,"easingType":1}))
    }

    pub(super) fn commit_shader_keyframe(
        &mut self,
        effect_index: usize,
        name: &str,
        replace: Option<usize>,
        keyframe: Value,
    ) -> bool {
        let mut effect = self.shaders.source["effects"][effect_index].clone();
        let value = &mut effect["vars"][name];
        let index = if let Some(index) = replace {
            let Some(row) = value.as_array_mut().and_then(|rows| rows.get_mut(index)) else {
                return false;
            };
            *row = keyframe;
            index
        } else if let Some(rows) = value
            .as_array_mut()
            .filter(|rows| rows.first().is_some_and(Value::is_object))
        {
            let index = rows.len();
            rows.push(keyframe);
            index
        } else {
            *value = json!([keyframe]);
            0
        };
        if !self.shader_command(ShaderAction::Update {
            index: effect_index,
            effect,
        }) {
            return false;
        }
        self.refresh_shaders();
        self.shaders.animation = self
            .shaders
            .draft
            .as_ref()
            .and_then(|draft| animation_draft(&draft.raw, name, index));
        true
    }

    pub(super) fn shader_delete(&mut self) {
        if let Some(name) = self.shaders.animation_track().map(str::to_owned) {
            let Some(index) = self.shaders.animation.as_ref().map(|a| a.index) else {
                return;
            };
            if !self.finish_shader_source() {
                return;
            }
            self.refresh_shaders();
            let Some(effect_index) = self.shaders.selected else {
                return;
            };
            let mut effect = self.shaders.source["effects"][effect_index].clone();
            if let Some(rows) = effect["vars"][&name].as_array_mut() {
                let value = rows.remove(index)["start"].clone();
                let next = index.min(rows.len().saturating_sub(1));
                if rows.is_empty() {
                    effect["vars"][&name] = value;
                }
                if self.shader_command(ShaderAction::Update {
                    index: effect_index,
                    effect,
                }) {
                    self.refresh_shaders();
                    self.shaders.animation = self
                        .shaders
                        .draft
                        .as_ref()
                        .and_then(|d| animation_draft(&d.raw, &name, next));
                }
            }
        } else if let Some(index) = self.shaders.selected {
            self.shaders.animation = None;
            self.shaders.draft = None;
            if self.shader_command(ShaderAction::Delete(index)) {
                self.shaders.selected = None;
                self.refresh_shaders();
            }
        }
    }
}
