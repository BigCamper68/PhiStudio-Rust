//! Run one action at a time through the same continuations as editor controls.
use super::*;
use phistudio_sdk::{Gestures, UiContent, UiStep};

#[derive(Default)]
pub(crate) struct Runner {
    pub(crate) hide_toolbar: bool,
    held: Option<egui::Id>,
    tap: Option<(egui::Id, f64)>,
    job: Option<Job>,
    saved: u64,
}
struct Job {
    session: u64,
    source: String,
    gestures: Gestures,
    steps: VecDeque<UiStep>,
    due: f64,
    deadline: f64,
    saving: Option<u64>,
}
impl Runner {
    pub(crate) fn stop(&mut self) {
        self.job = None;
        self.held = None;
        self.tap = None;
    }
    pub(crate) fn saved(&mut self) {
        self.saved = self.saved.wrapping_add(1);
    }
}
impl Workbench {
    pub(crate) fn macro_input(&mut self, r: &egui::Response, id: &str, g: &Gestures) -> bool {
        if !r.enabled() || self.plugins.devtools.picking {
            return false;
        }
        let (now, held) = r.ctx.input(|i| {
            let p = &i.pointer;
            (
                i.time,
                p.primary_down()
                    && p.press_start_time().is_some_and(|t| i.time - t >= 0.5)
                    && p.press_origin()
                        .zip(p.interact_pos())
                        .is_some_and(|(a, b)| a.distance(b) < 7. && r.rect.contains(b)),
            )
        });
        let run = &mut self.plugins.macros;
        let (steps, delay) = if !g.hold.is_empty()
            && r.is_pointer_button_down_on()
            && r.ctx.input(|i| i.pointer.primary_down())
        {
            r.ctx
                .request_repaint_after(std::time::Duration::from_millis(32));
            if !held || run.held == Some(r.id) {
                return false;
            }
            run.tap = None;
            run.held = Some(r.id);
            (&g.hold, 0.)
        } else if run.held == Some(r.id) {
            return false;
        } else if r.clicked() && !g.double.is_empty() {
            if run
                .tap
                .take()
                .is_some_and(|(key, until)| key == r.id && now < until)
            {
                (&g.double, 0.)
            } else {
                run.tap = Some((r.id, now + 0.32));
                (&g.tap, 0.32)
            }
        } else if r.clicked() {
            run.tap = None;
            (&g.tap, 0.)
        } else {
            return false;
        };
        run.job = Some(Job {
            session: self.session,
            source: id.into(),
            gestures: g.clone(),
            steps: steps.clone().into(),
            due: now + delay,
            deadline: now + 120.,
            saving: None,
        });
        r.ctx.request_repaint();
        true
    }
    pub(crate) fn macro_tick(&mut self, ctx: &egui::Context, canceled: bool) {
        let now = ctx.input(|i| i.time);
        if canceled || !ctx.input(|i| i.raw.has_focus) || self.plugins.devtools.picking {
            self.plugins.macros.stop();
            return;
        }
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.plugins.macros.held = None;
        }
        let Some(mut job) = self.plugins.macros.job.take() else {
            return;
        };
        if job.session != self.session
            || self.error.is_some()
            || now > job.deadline
            || !self
                .plugins
                .composition
                .tree
                .get(&job.source)
                .is_some_and(|n| {
                    matches!(&n.content,UiContent::Macro{gestures,..} if **gestures==job.gestures)
                        && n.style.disabled != Some(true)
                })
        {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(25));
        if now < job.due
            || self.plugins.busy()
            || self.plugin_editor_action_modal()
            || self.plugin_file_hook_modal()
            || self.files.busy
            || self.files.request.is_some()
        {
            self.plugins.macros.job = Some(job);
            return;
        }
        if self.modal_open() {
            return;
        }
        if job
            .saving
            .take()
            .is_some_and(|v| v == self.plugins.macros.saved)
        {
            self.status = tr("Macro stopped");
            return;
        }
        let Some(step) = job.steps.pop_front() else {
            return;
        };
        if step == UiStep::Save {
            job.saving = Some(self.plugins.macros.saved);
        }
        if let UiStep::Wait(ms) = step {
            job.due = now + f64::from(ms) / 1000.;
        }
        if !job.steps.is_empty() {
            self.plugins.macros.job = Some(job);
        }
        match step {
            UiStep::Editor(a) => self.request_editor_action(a),
            UiStep::Wait(_) => {}
            UiStep::Sidebar(v) => self.windows.sidebar = v,
            UiStep::Toolbar(v) => self.plugins.macros.hide_toolbar = !v,
            UiStep::Save => self.save_action(),
            UiStep::Command { plugin, id } => {
                if self.plugins.registry.plugins.iter().any(|p| {
                    p.manifest.id == plugin
                        && p.origin.as_ref().is_some_and(|o| {
                            self.plugins
                                .runtime
                                .as_ref()
                                .is_some_and(|r| r.is_current(o))
                        })
                        && p.contributions
                            .iter()
                            .any(|c| matches!(c,Contribution::Command{id:key,..} if key==&id))
                }) {
                    self.plugin_command(&plugin, &id, Value::Null);
                } else {
                    self.plugins.macros.stop();
                    self.status = tr("Macro stopped");
                }
            }
        }
    }
}
use crate::i18n::tr;
