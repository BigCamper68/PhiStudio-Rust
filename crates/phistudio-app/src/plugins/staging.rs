//! Prepare an isolated candidate. Only Apply enters the normal scoped edit path.
use super::*;
use phistudio_core::Editor;
use phistudio_sdk::PatchOperation;
use std::sync::mpsc::{self, Receiver};

struct Summary {
    notes: Vec<(f64, f64)>,
    paths: Vec<String>,
    motion: Vec<[(f64, f64); 2]>,
}
pub(super) struct Preview {
    owned: OwnedEffect,
    line: usize,
    receiver: Receiver<Result<Summary, String>>,
    summary: Option<Summary>,
}
impl Preview {
    pub(super) fn ready(&self) -> bool {
        self.summary.is_some()
    }
    fn current(&self, app: &Workbench) -> bool {
        !app.show_projects
            && matches!(&self.owned.effect,Effect::PreviewEdit{transaction} if transaction.version==app.plugin_version())
            && app
                .plugins
                .runtime
                .as_ref()
                .is_some_and(|r| r.is_effect_current(&self.owned))
    }
}
impl Workbench {
    pub(super) fn confirm_preview(&mut self, mut p: Preview) {
        if p.ready()
            && p.current(self)
            && let Effect::PreviewEdit { transaction } = p.owned.effect
        {
            p.owned.effect = Effect::Edit { transaction };
            self.apply_plugin_effect(p.owned);
        }
    }
    pub(super) fn stage_plugin_edit(&mut self, owned: OwnedEffect) {
        let Effect::PreviewEdit { transaction } = &owned.effect else {
            return;
        };
        if self.modal_open()
            || self.plugins.staged.is_some()
            || transaction.version != self.plugin_version()
        {
            return;
        }
        let doc = self.editor.document().clone();
        let line = self.line;
        let tx = transaction.clone();
        let layer = self.events.layer;
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let result = (|| -> Result<Summary, String> {
                let paths = tx
                    .operations
                    .iter()
                    .take(32)
                    .map(|op| match op {
                        PatchOperation::Add { path, .. }
                        | PatchOperation::Replace { path, .. }
                        | PatchOperation::Remove { path }
                        | PatchOperation::Test { path, .. } => path.chars().take(160).collect(),
                        PatchOperation::PluginData { plugin, .. } => plugin.clone(),
                    })
                    .collect();
                let path = format!("/judgeLineList/{line}/eventLayers/{layer}/moveXEvents");
                let before = doc.as_json().pointer(&path).cloned();
                let mut candidate = Editor::new(doc);
                if !candidate
                    .apply_patch(candidate.revision(), tx.label, tx.operations)
                    .map_err(|e| e.to_string())?
                {
                    return Err("No changes".into());
                }
                let notes = candidate
                    .document()
                    .notes(line)
                    .into_iter()
                    .map(|(_, n)| (n.start_time.as_f64(), n.x))
                    .collect();
                let motion = if candidate.document().as_json().pointer(&path) != before.as_ref() {
                    candidate
                        .document()
                        .events(line, layer, phistudio_core::EventType::MoveX)
                        .unwrap_or_default()
                        .into_iter()
                        .take(4096)
                        .map(|(_, e)| {
                            [
                                (e.start_time.as_f64(), e.start),
                                (e.end_time.as_f64(), e.end),
                            ]
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                Ok(Summary {
                    notes,
                    paths,
                    motion,
                })
            })();
            let _ = sender.send(result);
        });
        self.plugins.staged = Some(Preview {
            owned,
            line,
            receiver,
            summary: None,
        });
    }
    pub(crate) fn paint_staged_notes(&self, ui: &egui::Ui) {
        let Some(p) = &self.plugins.staged else {
            return;
        };
        if p.line != self.line
            || !p.current(self)
            || !self.timeline.area.is_positive()
            || self.advanced.right_mode.dedicated()
            || self.multi_line.enabled
        {
            return;
        }
        let Some(s) = &p.summary else { return };
        let grid = crate::grid_input::geometry(self.timeline.area, self);
        let painter = ui.painter_at(grid.rect);
        for &(beat, x) in s.notes.iter().take(20000) {
            let pos = egui::pos2(grid.x(x), grid.y(beat));
            if grid.rect.contains(pos) {
                painter.circle_stroke(pos, 6., (2., crate::theme::accent()));
            }
        }
    }
    pub(super) fn plugin_edit_preview(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.plugins.staged.take() else {
            return;
        };
        if !p.current(self) {
            return;
        }
        if p.summary.is_none() {
            match p.receiver.try_recv() {
                Ok(Ok(s)) => p.summary = Some(s),
                Ok(Err(e)) => {
                    self.error = Some(e);
                    return;
                }
                Err(mpsc::TryRecvError::Disconnected) => return,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(32))
                }
            }
        }
        let Effect::PreviewEdit { transaction } = &p.owned.effect else {
            return;
        };
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        crate::i18n::window("Preview")
            .id(egui::Id::unique("plugin-edit-preview"))
            .open(&mut open)
            .default_width(300.)
            .resize(|r| r.max_size(ctx.viewport_rect().size() * 0.9))
            .show(ctx, |ui| {
                if self.modal_open() {
                    ui.disable()
                };
                ui.small(&p.owned.origin.plugin);
                ui.strong(&transaction.label);
                ui.horizontal_wrapped(|ui| {
                    apply = ui
                        .add_enabled(
                            p.summary.is_some(),
                            egui::Button::new(crate::i18n::tr("Apply")),
                        )
                        .clicked();
                    cancel = ui.button(crate::i18n::tr("Cancel")).clicked();
                });
                if let Some(s) = &p.summary {
                    ui.small(format!(
                        "{} · {}",
                        crate::i18n::tr("Operations"),
                        transaction.operations.len()
                    ));
                    if !s.motion.is_empty() {
                        ui.small(crate::i18n::tr("Move X"));
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width().max(1.), 84.),
                            egui::Sense::hover(),
                        );
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 3., crate::theme::base());
                        let mut min = [f64::INFINITY; 2];
                        let mut max = [f64::NEG_INFINITY; 2];
                        for &(t, x) in s.motion.iter().flatten() {
                            min[0] = min[0].min(t);
                            min[1] = min[1].min(x);
                            max[0] = max[0].max(t);
                            max[1] = max[1].max(x);
                        }
                        let norm = |i: usize, v: f64| {
                            if min[i] == max[i] {
                                0.5
                            } else {
                                ((v - min[i]) / (max[i] - min[i])) as f32
                            }
                        };
                        for endpoints in &s.motion {
                            painter.line_segment(
                                endpoints.map(|(t, x)| {
                                    egui::pos2(
                                        rect.left() + norm(0, t) * rect.width(),
                                        rect.bottom() - 3. - norm(1, x) * (rect.height() - 6.),
                                    )
                                }),
                                (1.5, crate::theme::accent()),
                            );
                        }
                    } else if !s.notes.is_empty() {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width().max(1.), 76.),
                            egui::Sense::hover(),
                        );
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 3., crate::theme::base());
                        let end = s.notes.iter().take(4096).map(|p| p.0).fold(1., f64::max);
                        for &(beat, x) in s.notes.iter().take(4096) {
                            let pos = egui::pos2(
                                rect.left() + (x / 1350. + 0.5) as f32 * rect.width(),
                                rect.bottom() - (beat / end) as f32 * rect.height(),
                            );
                            painter.circle_filled(pos, 2., crate::theme::accent());
                        }
                    }
                    use crate::scroll::TouchScroll as _;
                    egui::ScrollArea::vertical()
                        .max_height((ctx.viewport_rect().height() * 0.32).min(180.))
                        .touch_show_y(ui, |ui| {
                            for path in &s.paths {
                                ui.monospace(path);
                            }
                            if transaction.operations.len() > s.paths.len() {
                                ui.label("…");
                            }
                        });
                } else {
                    ui.spinner();
                }
            });
        if apply {
            self.confirm_preview(p);
        } else if open && !cancel {
            self.plugins.staged = Some(p);
        }
    }
}
