use super::*;
use crate::{i18n::tr, theme::rows};

pub(super) struct SourceDraft {
    path: String,
    original: String,
    text: String,
    editing: bool,
}

impl ShaderState {
    pub(super) fn placement(&self) -> &str {
        self.custom_placement
            .as_deref()
            .unwrap_or(PRESETS[self.preset])
    }

    pub(super) fn shader_choices(&self, ui: &mut egui::Ui, selected: &mut String) {
        for preset in PRESETS {
            ui.selectable_value(selected, preset.into(), preset);
        }
        if !self.library.is_empty() {
            ui.separator();
            for name in self.library.keys() {
                ui.selectable_value(selected, name.clone(), name.trim_start_matches('/'));
            }
        }
    }
}

impl Workbench {
    pub(crate) fn shader_library_ui(&mut self, ui: &mut egui::Ui) {
        self.refresh_shaders();
        let available = self.shaders.code.is_none();
        if rows::enabled_row(ui, "New GLSL", available).clicked() {
            self.new_shader_code(TEMPLATE.into());
        }
        if rows::enabled_row(ui, "Import GLSL", available).clicked() {
            self.open_media_picker(MediaKind::Shader);
        }
        ui.small(tr("Save a source here, then draw its interval with + Shader. Only unused sources can be deleted."));
        let mut edit = None;
        let mut delete = None;
        for (reference, count) in &self.shaders.library {
            let path = reference.trim_start_matches('/');
            ui.separator();
            ui.strong(path);
            ui.small(crate::i18n::format(
                "Used by {0} effects",
                &[count.to_string()],
            ));
            let [open, remove] = rows::pair(
                ui,
                ("Edit", available),
                (
                    "Delete",
                    available && *count == 0 && self.shaders.error.is_none(),
                ),
            );
            if open.clicked() {
                edit = Some(reference.clone());
            }
            if remove.clicked() {
                delete = Some(path.to_owned());
            }
        }
        if let Some(name) = edit {
            self.open_shader_source(&name);
        }
        if let Some(path) = delete {
            self.execute(Command::DeleteShaderSource {
                path,
                baseline: self.shaders.source.clone(),
            });
            self.refresh_shaders();
        }
    }

    pub(crate) fn shader_source_view(&mut self, ui: &mut egui::Ui) -> bool {
        if self.shaders.code.is_none() {
            return false;
        }
        self.timeline.area = Rect::NOTHING;
        self.timeline.hover = None;
        self.timeline.cancel_gesture();
        self.shader_code_ui(ui);
        true
    }

    pub(crate) fn close_shader_source(&mut self) -> bool {
        self.shaders.code.take().is_some()
    }

    fn source_exists(&self, path: &str) -> bool {
        self.editor.document().as_json()[SOURCES_KEY]
            .get(path)
            .is_some()
            || self.shaders.library.contains_key(&format!("/{path}"))
            || self
                .asset_root()
                .is_some_and(|root| root.join(path).exists())
    }

    pub(super) fn new_shader_code(&mut self, source: String) {
        self.refresh_shaders();
        let mut n = 1;
        let path = loop {
            let path = format!("shaders/custom-{n}.glsl");
            if !self.source_exists(&path) {
                break path;
            }
            n += 1;
        };
        self.shaders.code = Some(SourceDraft {
            path,
            original: source.clone(),
            text: source,
            editing: false,
        });
    }

    pub(super) fn open_shader_source(&mut self, reference: &str) {
        match self.shader_source_text(reference) {
            Ok(source) => {
                if let Some(path) = reference.strip_prefix('/') {
                    self.shaders.code = Some(SourceDraft {
                        path: path.to_owned(),
                        original: source.clone(),
                        text: source,
                        editing: true,
                    });
                } else {
                    let path = format!("shaders/{reference}-custom.glsl");
                    self.new_shader_code(source);
                    if !self.source_exists(&path)
                        && let Some(code) = &mut self.shaders.code
                    {
                        code.path = path;
                    }
                }
            }
            Err(error) => self.error = Some(error),
        }
    }

    pub(crate) fn accept_shader_file(&mut self, file: MediaFile) {
        match std::fs::read_to_string(file.path()) {
            Ok(source) => {
                let path = format!("shaders/{}", file.name());
                let use_name =
                    validate_shader_source(&path, &source).is_ok() && !self.source_exists(&path);
                self.new_shader_code(source);
                if use_name && let Some(code) = &mut self.shaders.code {
                    code.path = path;
                }
            }
            Err(e) => self.error = Some(format!("Could not read shader: {e}")),
        }
    }

    pub(super) fn save_shader_code(&mut self) -> bool {
        let Some(draft) = &self.shaders.code else {
            return false;
        };
        let path = draft.path.trim().to_owned();
        if let Err(e) = validate_shader_source(&path, &draft.text) {
            self.error = Some(e.to_string());
            return false;
        }
        let reference = format!("/{path}");
        if reference.len() > 512 || path.split('/').any(|part| part.is_empty() || part == ".") {
            self.error = Some("Invalid shader path".into());
            return false;
        }
        if draft.editing {
            if self.shader_source_text(&reference).as_deref() != Ok(draft.original.as_str()) {
                self.error = Some("Shader source changed. Reopen it before editing.".into());
                return false;
            }
        } else if self.source_exists(&path) {
            self.error = Some("Shader path already exists".into());
            return false;
        }
        let creating = !draft.editing;
        if creating || draft.text != draft.original {
            self.execute(Command::SetShaderSource {
                path,
                source: draft.text.clone(),
            });
            if self.error.is_some() {
                return false;
            }
            self.transport.playing = false;
            self.refresh_shaders();
        }
        if creating {
            self.focus_shader_grid(None);
            self.shaders.custom_placement = Some(reference);
        }
        self.close_shader_source();
        true
    }

    fn shader_code_ui(&mut self, ui: &mut egui::Ui) {
        let mut save = false;
        let mut cancel = false;
        rows::strip(ui, |ui| {
            self.ui_region(ui, "editor.shader.source", |app, ui, id| match id {
                "editor.shader.source.apply"
                | "editor.shader.source.discard"
                | "editor.shader.source.revert" => {
                    let key = match id {
                        "editor.shader.source.apply" => "Apply source",
                        "editor.shader.source.discard" => "Close without applying",
                        _ => "Reset text",
                    };
                    let label = app.ui_section_title(id, key);
                    let width = ui
                        .painter()
                        .layout_no_wrap(
                            label.clone(),
                            egui::TextStyle::Button.resolve(ui.style()),
                            text(),
                        )
                        .size()
                        .x
                        .ceil()
                        + 24.;
                    let enabled = key != "Reset text"
                        || app
                            .shaders
                            .code
                            .as_ref()
                            .is_some_and(|code| code.original != code.text);
                    if rows::caption_button(ui, key, label, enabled, false, width).clicked() {
                        match id {
                            "editor.shader.source.apply" => save = true,
                            "editor.shader.source.discard" => cancel = true,
                            _ => {
                                if let Some(code) = &mut app.shaders.code {
                                    code.text.clone_from(&code.original);
                                }
                            }
                        }
                    }
                }
                _ => {}
            });
        });
        let Some(code) = &mut self.shaders.code else {
            return;
        };
        if save {
            self.save_shader_code();
            return;
        }
        if cancel {
            self.close_shader_source();
            return;
        }
        if code.editing {
            ui.strong(&code.path);
            let count = self
                .shaders
                .library
                .get(&format!("/{}", code.path))
                .copied()
                .unwrap_or(0);
            ui.small(crate::i18n::format(
                "Used by {0} effects",
                &[count.to_string()],
            ));
        } else {
            crate::form::Form::new(ui, &["Project path"]).field(ui, "Project path", |ui| {
                ui.add(crate::form::text_field(ui, &mut code.path));
            });
            ui.small(tr("Save a source here, then draw its interval with + Shader. Only unused sources can be deleted."));
        }
        ui.small(tr("GLSL ES 100 · screenTexture / uv · time / screenSize / UVScale. Parameters: float, vec2, vec4; // %default% annotations."));
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
            let mut job = glsl_layout(text.as_str());
            job.wrap.max_width = width;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        egui::ScrollArea::both()
            .id_salt("shader-code")
            .auto_shrink([false, false])
            .touch_show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut code.text)
                        .code_editor()
                        .layouter(&mut layouter)
                        .desired_width(f32::INFINITY)
                        .desired_rows(25),
                );
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phistudio_core::ChartDocument;

    #[test]
    fn imports_edits_and_name_collisions_do_not_overwrite_unrelated_sources() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("ocean.glsl");
        std::fs::write(&file, TEMPLATE).unwrap();
        let mut app = Workbench::new(ChartDocument::empty("Sources", 120.).unwrap(), None);
        app.advanced.right_mode = RightMode::Shaders;
        let import = || MediaFile::new(file.clone(), "ocean.glsl".into(), false);
        app.accept_shader_file(import());
        assert!(!app.editor.is_dirty());
        assert!(app.save_shader_code());
        let path = "shaders/ocean.glsl";
        let reference = format!("/{path}");
        assert_eq!(app.shaders.placement(), reference);
        app.add_shader();
        let original = app.editor.document().as_json().clone();
        app.accept_shader_file(import());
        let draft = app.shaders.code.as_mut().unwrap();
        assert_ne!(draft.path, path);
        draft.path = path.into();
        draft.text.push_str("// imported");
        assert!(!app.save_shader_code());
        assert_eq!(app.editor.document().as_json(), &original);
        app.close_shader_source();
        app.open_shader_source(&reference);
        let draft = app.shaders.code.as_mut().unwrap();
        assert_eq!(draft.text, TEMPLATE);
        draft.text.push_str("// edited");
        assert!(app.save_shader_code());
        assert_eq!(
            app.editor.document().as_json()[SOURCES_KEY][path],
            format!("{TEMPLATE}// edited")
        );
        assert_eq!(
            app.editor.document().as_json()[EXTRA_KEY],
            original[EXTRA_KEY]
        );
        assert_eq!(std::fs::read_to_string(file).unwrap(), TEMPLATE);
        app.history_step(false);
        assert_eq!(app.editor.document().as_json(), &original);
    }
}
