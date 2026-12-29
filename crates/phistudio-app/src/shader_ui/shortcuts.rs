use super::*;

impl Workbench {
    pub(super) fn shader_keyframe_shortcut(&mut self, key: egui::Key) {
        self.refresh_shaders();
        if matches!(key, egui::Key::C | egui::Key::X | egui::Key::D) {
            self.shaders.selection_clipboard.clear();
        }
        let Some(name) = self.shaders.animation_track().map(str::to_owned) else {
            return;
        };
        let Some(effect_index) = self.shaders.selected else {
            return;
        };
        if matches!(key, egui::Key::C | egui::Key::X | egui::Key::D) {
            let Some(a) = &self.shaders.animation else {
                return;
            };
            self.shaders.keyframe_clipboard =
                Some(self.shaders.source["effects"][effect_index]["vars"][&name][a.index].clone());
            if key == egui::Key::C {
                return;
            }
            if key == egui::Key::X {
                self.shader_delete();
                return;
            }
        }
        let Some(mut keyframe) = self.shaders.keyframe_clipboard.clone() else {
            return;
        };
        let expected = self
            .shaders
            .parameters
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| uniform_type(&p.default));
        if uniform_type(&keyframe["start"]) != expected
            || uniform_type(&keyframe["end"]) != expected
        {
            self.error = Some("Paste a keyframe with the same parameter type".into());
            return;
        }
        if key == egui::Key::V {
            let shifted = (|| {
                let start: Beat = serde_json::from_value(keyframe["startTime"].clone())?;
                let delta = self.shader_cursor()?.checked_sub(start)?;
                super::commands::shift_interval(&mut keyframe, true, delta)
            })();
            if let Err(error) = shifted {
                self.error = Some(error.to_string());
                return;
            }
        }
        let mut effect = self.shaders.source["effects"][effect_index].clone();
        let index = if let Some(rows) = effect["vars"][&name]
            .as_array_mut()
            .filter(|rows| rows.is_empty() || rows[0].is_object())
        {
            let index = self
                .shaders
                .animation
                .as_ref()
                .map_or(rows.len(), |a| (a.index + 1).min(rows.len()));
            rows.insert(index, keyframe);
            index
        } else {
            effect["vars"][&name] = json!([keyframe]);
            0
        };
        if self.shader_command(ShaderAction::Update {
            index: effect_index,
            effect,
        }) {
            self.refresh_shaders();
            self.shaders.animation = self
                .shaders
                .draft
                .as_ref()
                .and_then(|d| animation_draft(&d.raw, &name, index));
        }
    }

    pub(crate) fn shader_key(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> bool {
        use egui::{Key, Modifiers};
        if self.shaders.code.is_some() {
            return key == Key::Escape && self.close_shader_source();
        }
        self.refresh_shaders();
        if (modifiers.matches_exact(Modifiers::COMMAND)
            && matches!(key, Key::A | Key::D | Key::X | Key::V)
            || modifiers.matches_exact(Modifiers::NONE)
                && matches!(key, Key::Delete | Key::Backspace))
            && self.guard_inspector(move |app| {
                app.shader_key(key, modifiers);
            })
        {
            return true;
        }
        if (modifiers.matches_exact(Modifiers::COMMAND)
            && matches!(key, Key::C | Key::X | Key::D | Key::V)
            || modifiers.matches_exact(Modifiers::NONE) && key == Key::Delete)
            && grid::selection_key(self, key)
        {
            return true;
        }
        if modifiers.matches_exact(Modifiers::COMMAND | Modifiers::SHIFT) && key == Key::Z {
            self.history_step(true);
            return true;
        }
        if modifiers.matches_exact(Modifiers::COMMAND)
            && self.shaders.animation_track().is_some()
            && matches!(key, Key::C | Key::X | Key::D | Key::V)
        {
            self.shader_keyframe_shortcut(key);
            return true;
        }
        if modifiers.matches_exact(Modifiers::COMMAND) {
            match key {
                Key::Z => self.history_step(false),
                Key::Y => self.history_step(true),
                Key::S => self.save_action(),
                Key::A => grid::select_all(self),
                Key::C | Key::X | Key::D => {
                    self.shaders.selection_clipboard.clear();
                    self.refresh_shaders();
                    if let Some(i) = self.shaders.selected {
                        let mut effect = self.shaders.source["effects"][i].clone();
                        if key == Key::D {
                            let lane = layout::lane(&effect, i) + 1.;
                            layout::place(&mut effect, lane);
                            self.shader_command(ShaderAction::Insert {
                                index: i + 1,
                                effect,
                            });
                            self.shaders.selected = Some(i + 1);
                        } else {
                            self.shaders.clipboard = Some(effect);
                            if key == Key::X {
                                self.shader_command(ShaderAction::Delete(i));
                                self.shaders.selected = None;
                            }
                        }
                    }
                }
                Key::V => self.paste_shader_effect_at_cursor(),
                _ => return false,
            }
        } else if modifiers.matches_exact(Modifiers::NONE) {
            match key {
                Key::Space => {
                    self.transport.playing = !self.transport.playing;
                }
                Key::Delete => self.shader_delete(),
                Key::Escape => self.back(),
                _ => return false,
            }
        } else {
            return false;
        }
        true
    }
}
