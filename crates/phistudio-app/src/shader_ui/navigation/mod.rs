//! Paired timelines select effects and uniforms; the inspector exposes properties,
//! animation and the independent FX tempo with explicit return navigation.
mod parameters;
mod tempo;
use super::*;
use crate::grid_input::Grid;

fn short_shader_name(reference: &str) -> &str {
    reference
        .rsplit('/')
        .next()
        .unwrap_or(reference)
        .trim_end_matches(".glsl")
}

fn combo_label(ui: &egui::Ui, label: String, width: f32) -> egui::WidgetText {
    let spacing = ui.spacing();
    let text_width =
        width - 2. * spacing.button_padding.x - spacing.icon_spacing - spacing.icon_width;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let mut job =
        egui::text::LayoutJob::simple(label, font, ui.visuals().text_color(), text_width.max(0.));
    job.wrap.max_rows = 1;
    ui.fonts_mut(|fonts| fonts.layout_job(job)).into()
}

impl Workbench {
    pub(crate) fn grid_beat(&self) -> f64 {
        self.chart_to_grid_beat(self.transport.beat)
    }
    pub(crate) fn chart_to_grid_beat(&self, beat: f64) -> f64 {
        if self.advanced.right_mode == RightMode::Shaders
            && let Some(tempo) = &self.shaders.tempo
        {
            tempo.beat_at(self.editor.document().tempo().seconds_at(beat))
        } else {
            beat
        }
    }
    pub(crate) fn grid_bpm(&self) -> f64 {
        if self.advanced.right_mode == RightMode::Shaders {
            self.shaders.tempo.as_ref().map_or_else(
                || self.editor.document().tempo().bpm_at(self.transport.beat),
                |t| t.bpm_at(self.grid_beat()),
            )
        } else {
            self.editor.document().tempo().bpm_at(self.transport.beat)
        }
    }
    pub(crate) fn set_grid_beat(&mut self, beat: f64) {
        self.transport.beat = if self.advanced.right_mode == RightMode::Shaders {
            self.shaders.tempo.as_ref().map_or(beat, |tempo| {
                self.editor
                    .document()
                    .tempo()
                    .beat_at(tempo.seconds_at(beat))
            })
        } else {
            beat
        }
        .max(0.);
    }
    pub(crate) fn shader_placement_label(&self) -> &'static str {
        if self.shaders.animation_track().is_some() {
            "+ Keyframe"
        } else {
            "+ Shader"
        }
    }
    fn shader_parameter(&self) -> Option<ShaderParameter> {
        self.shaders
            .parameters
            .iter()
            .find(|p| Some(&p.name) == self.shaders.track.as_ref())
            .cloned()
    }
    pub(super) fn shader_navigate(&mut self, page: ShaderPage, parameter: Option<String>) {
        if self.inspector_dirty() {
            self.guard_inspector(move |app| app.shader_navigate(page, parameter));
            return;
        }
        self.reset_shader_form();
        self.shaders.selection.clear();
        self.shaders.page = page;
        if let Some(parameter) = parameter {
            self.shaders.track = Some(parameter);
        }
        if matches!(page, ShaderPage::Parameters | ShaderPage::Animation)
            && self.shader_parameter().is_none()
        {
            self.shaders.track = self.shaders.parameters.first().map(|p| p.name.clone());
        }
        self.shaders.animation = if page == ShaderPage::Animation {
            self.shaders.track.as_ref().and_then(|name| {
                self.shaders
                    .draft
                    .as_ref()
                    .and_then(|d| animation_draft(&d.raw, name, 0))
            })
        } else {
            None
        };
        if page == ShaderPage::Tempo {
            self.shaders.tempo_rows = None;
        }
        self.timeline.cancel_gesture();
        self.set_tool_now(crate::workbench::Tool::Select);
        self.windows.sidebar = true;
        self.windows.scroll_to_properties = true;
    }
    pub(crate) fn shader_back(&mut self) -> bool {
        if self.advanced.right_mode != RightMode::Shaders {
            return false;
        }
        if self.guard_inspector(|app| {
            app.shader_back();
        }) {
            return true;
        }
        match self.shaders.page {
            ShaderPage::Animation => self.shader_navigate(ShaderPage::Parameters, None),
            ShaderPage::Parameters | ShaderPage::Tempo => {
                self.shader_navigate(ShaderPage::Effect, None)
            }
            ShaderPage::Effect => {
                self.shader_navigate(ShaderPage::Effect, None);
                self.advanced.right_mode = RightMode::Events;
                self.shaders.track = None;
            }
        }
        true
    }
    pub(super) fn shader_left_navigation(&mut self, ui: &mut egui::Ui) {
        if self.modal_open() {
            ui.disable()
        };
        crate::timeline::navigation_row(ui, "shader-effect-navigation", |ui| {
            self.ui_region(ui, "editor.timeline.shaders.left", |app, ui, id| {
                if id == "editor.timeline.shaders.left.preset" {
                    app.shader_preset_picker(ui);
                } else if id == "editor.timeline.shaders.left.x"
                    && crate::timeline::offset_control(ui, &mut app.shaders.offsets[0])
                {
                    app.timeline.cancel_gesture();
                }
            });
        });
    }
    fn shader_preset_picker(&mut self, ui: &mut egui::Ui) {
        let mut selected = self.shaders.placement().to_owned();
        let caption = crate::i18n::format("New: {0}", &[short_shader_name(&selected).to_owned()]);
        let spacing = ui.spacing();
        let chrome = 2. * spacing.button_padding.x + spacing.icon_width + spacing.icon_spacing;
        let label = crate::theme::rows::single_line(
            ui,
            &caption,
            220. - chrome,
            egui::TextStyle::Button.resolve(ui.style()),
            ui.visuals().text_color(),
        );
        TouchCombo::from_id_salt("shader-placement-preset")
            .width(label.size().x.ceil() + chrome)
            .selected_text(egui::WidgetText::from(label))
            .touch_show_list(ui, 114., |ui| {
                self.shaders.shader_choices(ui, &mut selected)
            });
        if let Some(index) = PRESETS.iter().position(|name| *name == selected) {
            self.shaders.preset = index;
            self.shaders.custom_placement = None;
        } else {
            self.shaders.custom_placement = Some(selected);
        }
    }
    pub(super) fn shader_page_selector(&mut self, ui: &mut egui::Ui) {
        let mut page = self.shaders.page;
        let label = |page| match page {
            ShaderPage::Effect => "Effect",
            ShaderPage::Parameters => "Parameters",
            ShaderPage::Animation => "Animation",
            ShaderPage::Tempo => "FX BPM",
        };
        TouchCombo::from_id_salt("shader-inspector-page")
            .width(ui.available_width())
            .selected_text(rows::combo(ui, crate::i18n::tr(label(page))))
            .touch_show_ui(ui, |ui| {
                for value in [
                    ShaderPage::Effect,
                    ShaderPage::Parameters,
                    ShaderPage::Animation,
                    ShaderPage::Tempo,
                ] {
                    ui.add_enabled_ui(
                        self.shaders.selected.is_some()
                            || matches!(value, ShaderPage::Effect | ShaderPage::Tempo),
                        |ui| {
                            ui.selectable_value(&mut page, value, crate::i18n::tr(label(value)));
                        },
                    );
                }
            });
        if page != self.shaders.page {
            self.shader_navigate(page, None);
        }
    }
    pub(super) fn shader_navigation(&mut self, ui: &mut egui::Ui, grid: Grid) {
        self.refresh_shaders();
        let parameters_grid = grid.events();
        let max_offset = layout::max_offset(self, parameters_grid);
        self.shaders.offsets[1] = self.shaders.offsets[1].clamp(0., max_offset);
        if self.modal_open() {
            ui.disable()
        };
        ui.spacing_mut().button_padding.y = 3.;
        ui.spacing_mut().item_spacing.y = 4.;
        crate::timeline::navigation_row(ui, "shader-main-navigation-scroll", |ui| {
            self.ui_region(ui, "editor.timeline.shaders.right", |app, ui, id| {
                if app.advanced.right_mode != RightMode::Shaders {
                    return;
                }
                match id {
                    "editor.timeline.shaders.right.mode" => app.workspace_selector(ui),
                    "editor.timeline.shaders.right.effect" => app.shader_effect_picker(ui, grid),
                    "editor.timeline.shaders.right.parameter"
                        if !app.shaders.parameters.is_empty() =>
                    {
                        app.shader_parameter_picker(ui, parameters_grid, max_offset)
                    }
                    _ => {}
                }
            });
        });
    }
    fn shader_effect_picker(&mut self, ui: &mut egui::Ui, grid: Grid) {
        let mut selected = self.shaders.selected;
        let label = selected
            .and_then(|i| {
                self.shaders
                    .effects
                    .get(i)
                    .map(|e| format!("#{} · {}", i + 1, short_shader_name(&e.shader)))
            })
            .unwrap_or_else(|| crate::i18n::tr("Select effect"));
        let parameter_width = 80.;
        let remaining = if self.shaders.parameters.is_empty() {
            ui.available_width()
        } else {
            ui.available_width() - parameter_width - ui.spacing().item_spacing.x
        };
        let effect_width = remaining.clamp(56., 160.);
        let mut jump = false;
        TouchCombo::from_id_salt("shader-effect-list")
            .width(effect_width)
            .selected_text(combo_label(ui, label, effect_width))
            .touch_show_ui(ui, |ui| {
                for (i, effect) in self.shaders.effects.iter().enumerate() {
                    jump |= ui
                        .selectable_value(
                            &mut selected,
                            Some(i),
                            format!(
                                "#{} · {} · {}–{}",
                                i + 1,
                                effect.shader,
                                effect.start,
                                effect.end
                            ),
                        )
                        .clicked();
                }
            });
        if jump && let Some(index) = selected {
            self.jump_shader(index, grid);
        }
    }
    fn shader_parameter_picker(
        &mut self,
        ui: &mut egui::Ui,
        parameters_grid: Grid,
        max_offset: f64,
    ) {
        let parameter_width = 80.;
        let mut name = self
            .shaders
            .track
            .clone()
            .unwrap_or_else(|| self.shaders.parameters[0].name.clone());
        let mut chosen = false;
        TouchCombo::from_id_salt("shader-parameter-choice")
            .width(parameter_width)
            .selected_text(combo_label(ui, name.clone(), parameter_width))
            .touch_show_ui(ui, |ui| {
                if max_offset > 0. {
                    ui.spacing_mut().slider_width = parameter_width;
                    if ui
                        .add(
                            egui::Slider::new(&mut self.shaders.offsets[1], 0. ..=max_offset)
                                .show_value(false),
                        )
                        .changed()
                    {
                        self.timeline.cancel_gesture();
                    }
                    ui.separator();
                }
                for parameter in &self.shaders.parameters {
                    chosen |= ui
                        .selectable_value(&mut name, parameter.name.clone(), &parameter.name)
                        .clicked();
                }
            });
        if chosen {
            let page = if self.shaders.page == ShaderPage::Animation {
                ShaderPage::Animation
            } else {
                ShaderPage::Parameters
            };
            self.shader_navigate(page, Some(name.clone()));
            if let Some(index) = self.shaders.parameters.iter().position(|p| p.name == name) {
                let visible = f64::from(
                    parameters_grid.rect.width() / layout::width(self, parameters_grid, true),
                );
                self.shaders.offsets[1] = (index as f64 + 0.5 - visible / 2.)
                    .clamp(0., layout::max_offset(self, parameters_grid));
            }
        }
    }
}
