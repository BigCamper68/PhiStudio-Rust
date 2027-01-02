use crate::{
    i18n::tr,
    media::{MediaFile, MediaKind},
};
use crate::{scroll::TouchCombo, theme::*, workbench::Workbench};
use phistudio_core::text_composition::{self, Font, Mode, Plan, Spec};
use std::{borrow::Cow, io::Read, sync::mpsc};

#[derive(Clone, Default)]
pub(crate) struct ImportedFont {
    file: Option<MediaFile>,
    pub selected: bool,
}

impl ImportedFont {
    pub fn import(&mut self, file: MediaFile) {
        self.file = Some(file);
        self.selected = true;
    }

    pub fn picker(&mut self, ui: &mut egui::Ui, builtin: &mut Font) -> bool {
        let mut choice = (!self.selected).then_some(*builtin);
        let caption = match choice {
            Some(Font::Phira) => tr("Phira font"),
            Some(Font::Phigros) => tr("Phigros font"),
            None => self
                .file
                .as_ref()
                .map(|f| f.name().to_owned())
                .unwrap_or_default(),
        };
        TouchCombo::from_id_salt("generator-font")
            .width(ui.available_width())
            .selected_text(crate::theme::rows::combo(ui, caption))
            .touch_show_ui(ui, |ui| {
                ui.selectable_value(&mut choice, Some(Font::Phira), tr("Phira font"));
                ui.selectable_value(&mut choice, Some(Font::Phigros), tr("Phigros font"));
                if let Some(file) = &self.file {
                    ui.selectable_value(
                        &mut choice,
                        None,
                        crate::theme::rows::combo(ui, file.name()),
                    );
                }
            });
        self.selected = choice.is_none();
        if let Some(font) = choice {
            *builtin = font;
        }
        crate::theme::rows::row(ui, "Import font…").clicked()
    }

    pub fn bytes(&self, builtin: Font) -> anyhow::Result<Cow<'static, [u8]>> {
        if self.selected
            && let Some(file) = &self.file
        {
            const LIMIT: u64 = 32 * 1024 * 1024;
            let mut data = Vec::new();
            std::fs::File::open(file.path())?
                .take(LIMIT + 1)
                .read_to_end(&mut data)?;
            anyhow::ensure!(data.len() as u64 <= LIMIT, "Font exceeds 32 MiB");
            return Ok(Cow::Owned(data));
        }
        Ok(Cow::Borrowed(match builtin {
            Font::Phira => phistudio_prpr::TEXT_FONT_BYTES,
            Font::Phigros => include_bytes!("../../../assets/fonts/phigros.ttf"),
        }))
    }
}

type Key = (u64, Spec);
type Reply = (Key, Result<Plan, String>);
pub(crate) struct TextState {
    pub spec: Spec,
    font: ImportedFont,
    start: String,
    end: String,
    worker: Option<mpsc::Receiver<Reply>>,
    preview: Option<Reply>,
}
impl Default for TextState {
    fn default() -> Self {
        let spec = Spec::default();
        Self {
            start: spec.start.to_string(),
            end: spec.end.to_string(),
            spec,
            font: Default::default(),
            worker: None,
            preview: None,
        }
    }
}
impl TextState {
    pub(crate) fn load(&mut self, spec: Spec) {
        self.start = spec.start.to_string();
        self.end = spec.end.to_string();
        self.spec = spec;
        self.font.selected = false;
        self.worker = None;
        self.preview = None;
    }
    pub fn import_font(&mut self, file: MediaFile) {
        self.font.import(file);
        self.worker = None;
        self.preview = None;
    }
}
impl Workbench {
    pub(crate) fn text_composition_ui(&mut self, ui: &mut egui::Ui) {
        let mut state = std::mem::take(&mut self.text_composition);
        if let Some(rx) = &state.worker {
            match rx.try_recv() {
                Ok(result) => {
                    state.preview = Some(result);
                    state.worker = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("Text preparation interrupted".into());
                    state.worker = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(25));
                }
            }
        }

        let form = crate::form::Form::new(
            ui,
            &[
                "Name",
                "Start beat",
                "End beat",
                "Text height",
                "Center X",
                "Center Y",
                "Rotate",
                "Letter spacing",
                "Line spacing",
                "Outline flatness",
                "Stroke width",
                "Point spacing",
                "Note size",
            ],
        );
        const TEXT_HINT: &str = "Builds font outlines from ordinary chart objects. Preview first; the whole insertion has one Undo.";
        self.ui_region(ui, "editor.tools.text", |app, ui, id| match id {
            "editor.tools.text.source" => app.tool_section(id, "Text and font").show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut state.spec.text)
                        .desired_rows(2)
                        .desired_width(ui.available_width()),
                );
                form.text(ui, "Name", &mut state.spec.name);
                let modes = [
                    (Mode::Lines, "Judge lines"),
                    (Mode::Tap, "Fake Tap"),
                    (Mode::Drag, "Fake Drag"),
                    (Mode::Flick, "Fake Flick"),
                ];
                TouchCombo::from_id_salt("text-composition-mode")
                    .width(ui.available_width())
                    .selected_text(crate::theme::rows::combo(
                        ui,
                        crate::i18n::tr(
                            modes.iter().find(|(m, _)| *m == state.spec.mode).unwrap().1,
                        ),
                    ))
                    .touch_show_ui(ui, |ui| {
                        for (mode, label) in modes {
                            ui.selectable_value(&mut state.spec.mode, mode, crate::i18n::tr(label));
                        }
                    });
                let before = (state.spec.font, state.font.selected);
                if state.font.picker(ui, &mut state.spec.font) {
                    app.open_media_picker(MediaKind::TextFont);
                }
                if before != (state.spec.font, state.font.selected) {
                    state.preview = None;
                    state.worker = None;
                }
            }),
            "editor.tools.text.position" => app
                .tool_section(id, "Time and position")
                .summary(format!("{} – {}", state.start, state.end))
                .show(ui, |ui| {
                    form.beat(ui, "Start beat", &mut state.start, app.transport.beat);
                    form.beat(ui, "End beat", &mut state.end, app.transport.beat);
                    form.number(ui, "Text height", &mut state.spec.height, 0.1, 3);
                    form.number(ui, "Center X", &mut state.spec.center[0], 0.1, 3);
                    form.number(ui, "Center Y", &mut state.spec.center[1], 0.1, 3);
                    form.number(ui, "Rotate", &mut state.spec.rotation, 0.1, 3);
                }),
            "editor.tools.text.style" => app.tool_section(id, "Style").show(ui, |ui| {
                form.number(ui, "Letter spacing", &mut state.spec.tracking, 0.1, 3);
                form.number(ui, "Line spacing", &mut state.spec.line_spacing, 0.1, 3);
                form.number(ui, "Outline flatness", &mut state.spec.flatness, 0.1, 3);
                if state.spec.mode == Mode::Lines {
                    form.number(ui, "Stroke width", &mut state.spec.thickness, 0.1, 3);
                } else {
                    form.number(ui, "Point spacing", &mut state.spec.spacing, 0.1, 3);
                    form.number(ui, "Note size", &mut state.spec.note_size, 0.1, 3);
                }
            }),
            "editor.tools.text.help" => app.tool_section(id, "Help").collapsed().show(ui, |ui| {
                ui.small(crate::i18n::tr(TEXT_HINT));
                ui.small(crate::i18n::tr(
                    "The first generated line controls the position and rotation of the text.",
                ));
            }),
            _ => {}
        });
        let parsed = (|| {
            state.spec.start = state.start.parse::<phistudio_core::Beat>()?;
            state.spec.end = state.end.parse()?;
            Ok::<_, phistudio_core::ChartError>(())
        })();
        state.spec.aspect = f64::from(
            self.project_options
                .aspect_ratio(self.editor.document())
                .unwrap_or(16. / 9.),
        );
        let key = (self.editor.revision(), state.spec.clone());
        if crate::theme::rows::enabled_row(
            ui,
            "Preview text",
            state.worker.is_none() && parsed.is_ok(),
        )
        .clicked()
        {
            let (tx, rx) = mpsc::channel();
            let spec = state.spec.clone();
            let tempo = self.editor.document().tempo().clone();
            let key = key.clone();
            state.worker = Some(rx);
            let font = state.font.clone();
            std::thread::spawn(move || {
                let result = font
                    .bytes(spec.font)
                    .and_then(|bytes| Ok(text_composition::prepare(spec, &bytes, &tempo)?))
                    .map_err(|e| e.to_string());
                let _ = tx.send((key, result));
            });
        }
        if let Err(error) = parsed {
            ui.colored_label(flick(), crate::i18n::tr(error.to_string()));
        }
        let ready = state
            .preview
            .as_ref()
            .is_some_and(|(k, p)| *k == key && p.is_ok());
        if let Some((preview_key, result)) = &state.preview {
            match result {
                Ok(plan) => {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 104.),
                        egui::Sense::hover(),
                    );
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, 3., base());
                    let points = plan.contours.iter().flatten();
                    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                    for v in points {
                        for axis in 0..2 {
                            let n = if axis == 1 {
                                v[axis] / plan.spec.aspect * 1.5
                            } else {
                                v[axis]
                            };
                            lo[axis] = lo[axis].min(n);
                            hi[axis] = hi[axis].max(n);
                        }
                    }
                    let scale = ((rect.width() - 12.) as f64 / (hi[0] - lo[0]).max(1.))
                        .min((rect.height() - 12.) as f64 / (hi[1] - lo[1]).max(1.));
                    for contour in plan
                        .contours
                        .iter()
                        .filter(|_| plan.spec.mode == Mode::Lines)
                    {
                        let path = contour
                            .iter()
                            .map(|v| {
                                egui::pos2(
                                    rect.center().x
                                        + ((v[0] - (lo[0] + hi[0]) / 2.) * scale) as f32,
                                    rect.center().y
                                        - ((v[1] / plan.spec.aspect * 1.5 - (lo[1] + hi[1]) / 2.)
                                            * scale)
                                            as f32,
                                )
                            })
                            .collect();
                        p.add(egui::Shape::line(path, egui::Stroke::new(1_f32, accent())));
                    }
                    for mark in &plan.marks {
                        let at = egui::pos2(
                            rect.center().x + ((mark[0] - (lo[0] + hi[0]) / 2.) * scale) as f32,
                            rect.center().y
                                - ((mark[1] / plan.spec.aspect * 1.5 - (lo[1] + hi[1]) / 2.)
                                    * scale) as f32,
                        );
                        p.circle_filled(
                            at,
                            (plan.spec.note_size * 25.).clamp(0.8, 5.) as f32,
                            accent(),
                        );
                    }
                    ui.label(crate::i18n::format(
                        "{0} lines · {1} notes",
                        &[plan.lines.to_string(), plan.notes.to_string()],
                    ));
                    if *preview_key != key {
                        ui.small(crate::i18n::tr("Parameters changed; refresh the preview"));
                    }
                }
                Err(error) => {
                    ui.colored_label(flick(), crate::i18n::tr(error));
                }
            }
        }
        if crate::toolkit::primary(ui, "Insert text objects", ready).clicked()
            && let Some((_, Ok(plan))) = state.preview.take()
            && self.create_notes(crate::note_creation::Action::Text(Box::new(plan)))
            && let Ok(mut v) = self.parameter_snapshot()
        {
            v["text_composition"] = serde_json::to_value(&state.spec).unwrap();
            self.presets.remember(v);
        }
        self.text_composition = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phistudio_core::{ChartDocument, noise_fields::generation};

    #[test]
    fn both_generators_use_selected_bytes_and_import_replaces_pending_preview() {
        let doc = ChartDocument::empty("Font selection", 120.).unwrap();
        let mut state = TextState::default();
        for font in [Font::Phira, Font::Phigros] {
            let bytes = state.font.bytes(font).unwrap();
            let spec = Spec {
                font,
                text: "A".into(),
                ..Spec::default()
            };
            text_composition::prepare(spec, &bytes, doc.tempo()).unwrap();
            generation::text_mask("A", &bytes, 64).unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("import.ttf");
        let bytes = state.font.bytes(Font::Phigros).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let (sender, receiver) = mpsc::channel();
        state.worker = Some(receiver);
        state.preview = Some(((0, Spec::default()), Err("old result".into())));
        let file = MediaFile::new(path.clone(), "import.ttf".into(), true);
        state.import_font(file.validate(MediaKind::TextFont).unwrap());
        assert!(
            sender
                .send(((0, Spec::default()), Err("late result".into())))
                .is_err()
        );
        assert!(state.preview.is_none());
        assert_eq!(
            state.font.bytes(Font::Phira).unwrap().as_ref(),
            bytes.as_ref()
        );
        state.load(Spec::default());
        assert!(!state.font.selected);
        assert!(state.font.bytes(Font::Phira).unwrap().as_ref() == phistudio_prpr::TEXT_FONT_BYTES);
        drop(state);
        assert!(!path.exists());
    }
}
