//! Keep inspector drafts separate from project history until explicit Apply.
use super::*;
use crate::{advanced_ui::RightMode, i18n::tr};

pub(super) struct PendingLeave {
    saving: bool,
    stamp: (u64, u64),
    resume: Box<dyn FnOnce(&mut Workbench) + Send + Sync>,
}

impl Workbench {
    fn inspector_form(&self) -> Option<(&'static str, bool)> {
        match self.advanced.right_mode {
            RightMode::Shaders if self.shaders.selection_len() <= 1 => self.shader_form(),
            RightMode::NoiseFields if self.noise.selection.len() <= 1 => self.noise_form(),
            _ => None,
        }
    }

    pub(crate) fn inspector_dirty(&self) -> bool {
        match self.advanced.right_mode {
            RightMode::Events => self.event_draft_dirty(),
            RightMode::Storyboard => self.story_draft_dirty(),
            _ => self.inspector_form().is_some_and(|(_, dirty)| dirty),
        }
    }

    pub(crate) fn unsaved_edits(&self) -> bool {
        self.files.working_copy || self.editor.is_dirty() || self.inspector_dirty()
    }

    pub(crate) fn request_close(&mut self) {
        if self.preview.fullscreen && self.unsaved_edits() {
            self.close_expanded_preview();
        }
        self.transport.playing = false;
        if !self.guard_inspector(Self::request_close) {
            self.close_requested = true;
        }
    }

    fn apply_inspector(&mut self) -> bool {
        let mode = self.advanced.right_mode;
        let ok = match mode {
            RightMode::Events => self.apply_event_draft(),
            RightMode::Storyboard => self.apply_story_draft(),
            RightMode::Shaders => self.apply_shader_form(),
            RightMode::NoiseFields if self.flush_noise_draft() => {
                self.reset_noise_form();
                true
            }
            _ => false,
        };
        self.windows.dock.validation_error = if ok { None } else { self.error.clone() };
        ok
    }

    fn discard_inspector(&mut self) {
        if self
            .windows
            .dock
            .validation_error
            .take()
            .is_some_and(|message| self.error.as_ref() == Some(&message))
        {
            self.error = None;
        }
        match self.advanced.right_mode {
            RightMode::Events => self.clear_event_draft(),
            RightMode::Storyboard => self.advanced.story = None,
            _ => self.reset_dedicated_form(),
        }
    }

    /// Never replay a pointer gesture or carry navigation into another revision.
    pub(crate) fn guard_inspector(
        &mut self,
        resume: impl FnOnce(&mut Self) + Send + Sync + 'static,
    ) -> bool {
        self.guard_draft(false, resume)
    }

    pub(super) fn guard_draft(
        &mut self,
        saving: bool,
        resume: impl FnOnce(&mut Self) + Send + Sync + 'static,
    ) -> bool {
        if !self.inspector_dirty() {
            return false;
        }
        if self.windows.dock.leave.is_none() {
            if !self.options.warn_event_drafts {
                self.discard_inspector();
                self.windows.dock.draft_focus = None;
                resume(self);
                return true;
            }
            self.windows.dock.leave = Some(PendingLeave {
                saving,
                stamp: (self.session, self.editor.revision()),
                resume: Box::new(resume),
            });
        }
        true
    }

    pub(crate) fn resolve_inspector(&mut self, apply: bool) {
        let Some(pending) = self.windows.dock.leave.take() else {
            return;
        };
        if pending.stamp != (self.session, self.editor.revision()) {
            return;
        }
        if apply {
            if !self.apply_inspector() {
                return;
            }
        } else if !pending.saving {
            self.discard_inspector();
        }
        (pending.resume)(self);
    }

    pub(super) fn inspector_prompt(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.windows.dock.leave else {
            return;
        };
        if pending.stamp != (self.session, self.editor.revision()) {
            self.windows.dock.leave = None;
            return;
        }
        let stamp = pending.stamp;
        let (question, apply, skip) = if pending.saving {
            (
                "Apply changes before saving?",
                "Apply and save",
                "Save without applying",
            )
        } else {
            (
                "Apply these changes before leaving?",
                "Apply",
                "Discard changes",
            )
        };
        let dialog = egui::Modal::new(egui::Id::unique("inspector-leave")).show(ctx, |ui| {
            ui.set_width((ctx.viewport_rect().width() - 40.).clamp(120., 320.));
            ui.strong(tr("Unapplied changes"));
            ui.label(tr(question));
            if rows::row(ui, apply).clicked() {
                self.resolve_inspector(true);
            } else if rows::row(ui, skip).clicked() {
                self.resolve_inspector(false);
            } else if rows::row(ui, "Keep editing").clicked() {
                self.windows.dock.leave = None;
            }
        });
        if dialog.should_close() {
            self.windows.dock.leave = None;
        }
        // A modal click takes focus from the text field. Return it only to
        // the same uncommitted draft after validation or cancellation.
        if self.windows.dock.leave.is_none()
            && stamp == (self.session, self.editor.revision())
            && self.inspector_dirty()
            && let Some(field) = self.windows.dock.draft_focus.take()
        {
            ctx.memory_mut(|m| m.request_focus(field));
        }
    }

    pub(crate) fn scroll_panel(
        &mut self,
        ui: &mut egui::Ui,
        page: Panel,
        scroll: egui::ScrollArea,
    ) {
        let footer = page == Panel::Properties && self.inspector_form().is_some();
        let height = ui.available_height();
        let reserve =
            ui.spacing().interact_size.y.max(36.) + 2. * ui.spacing().item_spacing.y + 18.;
        let fixed = footer && height >= reserve + 64.;
        let scroll = if fixed {
            scroll
                .auto_shrink([false, false])
                .max_height(height - reserve)
        } else {
            scroll
        };
        // The BPM list has its own scrollbar. The outer one is only needed
        // when even the editor and a single list row exceed the panel height.
        let scroll = if page == Panel::Bpm {
            scroll.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        } else {
            scroll
        };
        let body = scroll.touch_show_y(ui, |ui| {
            self.panel_content(ui, page);
            if page == Panel::Properties && !fixed {
                self.inspector_footer(ui);
            }
        });
        if page == Panel::Properties && self.windows.dock.leave.is_none() {
            if !self.inspector_dirty() {
                self.windows.dock.draft_focus = None;
            } else if let Some(id) = ui.memory(|m| m.focused())
                && let Some(response) = ui.ctx().read_response(id)
                && response.layer_id == ui.layer_id()
                && body.inner_rect.intersects(response.rect)
                && egui::TextEdit::load_state(ui.ctx(), id).is_some()
            {
                self.windows.dock.draft_focus = Some(id);
            }
        }
        if fixed {
            ui.scope(|ui| {
                ui.set_max_width(body.inner_rect.width());
                self.inspector_footer(ui);
            });
        }
    }

    fn inspector_footer(&mut self, ui: &mut egui::Ui) {
        let Some((key, dirty)) = self.inspector_form() else {
            return;
        };
        self.ui_region(ui, "editor.inspector.footer", |app, ui, id| {
            if id != "editor.inspector.footer.actions" {
                return;
            }
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 18.), Sense::hover());
            if dirty {
                let label = rows::single_line(
                    ui,
                    &tr("Unapplied changes"),
                    rect.width(),
                    egui::TextStyle::Small.resolve(ui.style()),
                    accent(),
                );
                ui.painter_at(rect).galley(
                    rect.left_center() - egui::vec2(0., label.size().y * 0.5),
                    label,
                    accent(),
                );
            } else {
                ui.painter().hline(
                    rect.x_range(),
                    rect.center().y,
                    ui.visuals().widgets.noninteractive.bg_stroke,
                );
            }
            let [apply, reset] = rows::pair(ui, (key, dirty), ("Reset edits", dirty));
            if key == "Apply keyframe" {
                let id = if app.advanced.right_mode == RightMode::Shaders {
                    "shader-custom-easing-apply"
                } else {
                    "noise-custom-easing-apply"
                };
                ui.ctx()
                    .data_mut(|data| data.insert_temp(egui::Id::unique(id), apply.rect));
            }
            if apply.clicked() {
                app.apply_inspector();
            } else if reset.clicked() {
                app.discard_inspector();
            }
        });
    }
}
