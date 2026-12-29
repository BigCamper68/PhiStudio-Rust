use super::*;

impl Workbench {
    pub(crate) fn refresh_shaders(&mut self) {
        let key = (self.session, self.editor.revision());
        if self.shaders.key == Some(key) {
            return;
        }
        if self
            .shaders
            .key
            .is_some_and(|(session, _)| session != self.session)
        {
            self.shaders = Default::default();
        }
        let selected = self.shaders.selected;
        let animation_index = self.shaders.animation.as_ref().map_or(0, |a| a.index);
        self.shaders.key = Some(key);
        self.shaders.selection.clear();
        self.shaders.draft = None;
        self.shaders.animation = None;

        self.shaders.library.clear();
        if let Some(sources) = self.editor.document().as_json()[SOURCES_KEY].as_object() {
            self.shaders
                .library
                .extend(sources.keys().map(|path| (format!("/{path}"), 0)));
        }
        let result =
            load_shader_extra(self.editor.document(), self.asset_root()).and_then(|source| {
                let effects = shader_effects(&source)?;
                let tempo = shader_tempo(&source)?;
                Ok((source, effects, tempo))
            });
        match result {
            Ok((source, effects, tempo)) => {
                for effect in &effects {
                    if effect.shader.starts_with('/') {
                        *self
                            .shaders
                            .library
                            .entry(effect.shader.clone())
                            .or_default() += 1;
                    }
                }
                if self
                    .shaders
                    .custom_placement
                    .as_ref()
                    .is_some_and(|name| !self.shaders.library.contains_key(name))
                {
                    self.shaders.custom_placement = None;
                }
                self.shaders.source = source;
                self.shaders.effects = effects;
                self.shaders.tempo = Some(tempo);
                self.shaders.error = None;
                self.shaders.selected = selected.filter(|&i| i < self.shaders.effects.len());
                if let Some(index) = self.shaders.selected {
                    self.load_shader_draft(index);
                    if matches!(
                        self.shaders.page,
                        ShaderPage::Parameters | ShaderPage::Animation
                    ) && !self
                        .shaders
                        .parameters
                        .iter()
                        .any(|p| Some(&p.name) == self.shaders.track.as_ref())
                    {
                        self.shaders.track =
                            self.shaders.parameters.first().map(|p| p.name.clone());
                    }
                    if self.shaders.page == ShaderPage::Animation
                        && let Some(name) = &self.shaders.track
                    {
                        self.shaders.animation = self.shaders.draft.as_ref().and_then(|d| {
                            animation_draft(&d.raw, name, animation_index)
                                .or_else(|| animation_draft(&d.raw, name, 0))
                        });
                    }
                } else {
                    self.shaders.parameters.clear();
                    self.shaders.track = None;
                    if self.shaders.page != ShaderPage::Tempo {
                        self.shaders.page = ShaderPage::Effect;
                    }
                }
            }
            Err(e) => {
                self.shaders.error = Some(e.to_string());
                self.shaders.effects.clear();
                self.shaders.selected = None;
            }
        }
    }

    pub(super) fn shader_source_text(&self, shader: &str) -> Result<String, String> {
        if let Some(path) = shader.strip_prefix('/') {
            read_shader_source(self.editor.document(), self.asset_root(), path)
                .map_err(|e| e.to_string())
        } else {
            phistudio_prpr::shader_preset(shader)
                .map(str::to_owned)
                .ok_or_else(|| format!("Unknown shader: {shader}"))
        }
    }

    pub(crate) fn shader_form(&self) -> Option<(&'static str, bool)> {
        if self.shaders.key != Some((self.session, self.editor.revision()))
            || self.shaders.error.is_some()
        {
            return None;
        }
        if self.shaders.page == ShaderPage::Tempo {
            let rows = self.shaders.tempo_rows.as_ref()?;
            let count = self.shaders.source["bpm"].as_array().map_or(1, Vec::len);
            return Some((
                "Apply BPM",
                rows.len() != count
                    || rows.iter().enumerate().any(|(i, row)| {
                        self.shaders.source["bpm"]
                            .as_array()
                            .is_some_and(|original| original.get(i) != Some(&row.raw))
                            || row.raw["bpm"].as_f64() != Some(row.bpm)
                            || row.beat != beat_text(&row.raw["time"])
                    }),
            ));
        }
        let draft = self.shaders.draft.as_ref()?;
        let source = &self.shaders.source["effects"][draft.index];
        let effect = self.shaders.effects.get(draft.index)?;
        let changed = draft.raw != *source
            || draft.start != effect.start.to_string()
            || draft.end != effect.end.to_string();
        match self.shaders.page {
            ShaderPage::Animation => {
                let a = self.shaders.animation.as_ref()?;
                let key = &source["vars"][&a.name][a.index];
                Some((
                    "Apply keyframe",
                    changed
                        || a.raw != *key
                        || a.start != beat_text(&key["startTime"])
                        || a.end != beat_text(&key["endTime"]),
                ))
            }
            ShaderPage::Parameters => Some(("Apply value", changed)),
            _ => Some(("Apply effect", changed)),
        }
    }

    pub(crate) fn apply_shader_form(&mut self) -> bool {
        if self.shaders.page == ShaderPage::Tempo {
            self.apply_shader_tempo()
        } else if self.apply_shader_draft() {
            self.reset_shader_form();
            true
        } else {
            false
        }
    }

    pub(crate) fn reset_shader_form(&mut self) {
        self.refresh_shaders();
        if let Some(index) = self.shaders.selected {
            self.restore_effect(index);
            if let Some(a) = &self.shaders.animation {
                self.shaders.animation =
                    animation_draft(&self.shaders.source["effects"][index], &a.name, a.index);
            }
        }
        self.shaders.tempo_rows = None;
    }

    fn restore_effect(&mut self, index: usize) {
        let e = &self.shaders.effects[index];
        self.shaders.draft = Some(EffectDraft {
            index,
            raw: self.shaders.source["effects"][index].clone(),
            start: e.start.to_string(),
            end: e.end.to_string(),
        });
    }

    pub(super) fn load_shader_draft(&mut self, index: usize) {
        self.restore_effect(index);
        let name = self.shaders.effects[index].shader.clone();
        self.shaders.animation = None;
        match self.shader_source_text(&name) {
            Ok(code) => {
                self.shaders.parameters = shader_parameters(&code);
            }
            Err(e) => {
                self.shaders.parameters.clear();
                self.error = Some(e);
            }
        }
        if let Some(vars) = self.shaders.source["effects"][index]["vars"].as_object() {
            for (name, value) in vars {
                if !self.shaders.parameters.iter().any(|p| p.name == *name) {
                    let default = if is_animated(value) {
                        value[0]["start"].clone()
                    } else {
                        value.clone()
                    };
                    if uniform_type(&default).is_some() {
                        self.shaders.parameters.push(ShaderParameter {
                            name: name.clone(),
                            default,
                        });
                    }
                }
            }
        }
    }
}

fn beat_text(value: &Value) -> String {
    use serde::Deserialize;
    Beat::deserialize(value).unwrap_or(Beat::ZERO).to_string()
}
