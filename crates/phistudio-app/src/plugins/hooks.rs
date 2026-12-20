//! Keep native gesture continuations local and reject stale worker results.
use super::*;
use phistudio_core::{Beat, Command, Note, NoteId};
use phistudio_plugins::{Completion, Invocation};
use phistudio_sdk::*;

type Resume = Box<dyn FnOnce(&mut Workbench, Value) -> Result<(), String> + Send>;
pub(super) struct Pending {
    job: u64,
    invocation: Invocation,
    version: DocumentVersion,
    line: usize,
    snapshot: editor_actions::Snapshot,
    expected: Vec<Origin>,
    resume: Resume,
}
#[derive(Default)]
pub(super) struct Hooks {
    pub pending: Option<Pending>,
    pub jobs: BTreeSet<u64>,
    opened: BTreeSet<(String, u64, u64, String)>,
    selection: Option<(u64, Value)>,
    frame: Option<(u64, DocumentVersion, f64, bool)>,
}
impl Hooks {
    pub fn cancel(&mut self) -> bool {
        if let Some(pending) = self.pending.take() {
            pending.invocation.cancel();
            true
        } else {
            false
        }
    }
}
fn beat([a, b, c]: [i32; 3]) -> Result<Beat, String> {
    Beat::new(a, b, c).map_err(|e| e.to_string())
}
impl Workbench {
    pub(crate) fn has_gesture_hook(&self, point: &str) -> bool {
        self.plugins.registry.plugins.iter().any(|p| {
            p.origin.is_some()
                && p.contributions
                    .iter()
                    .any(|c| matches!(c,Contribution::Hook{point:name,..} if name==point))
        })
    }
    pub(crate) fn guard_gesture(
        &mut self,
        point: &str,
        payload: Value,
        resume: impl FnOnce(&mut Self, Value) -> Result<(), String> + Send + 'static,
    ) {
        if self.plugin_editor_action_modal() {
            return;
        }
        let Some(runtime) = &self.plugins.runtime else {
            return;
        };
        let expected: Vec<_> = self
            .plugins
            .registry
            .plugins
            .iter()
            .filter_map(|p| {
                p.origin
                    .as_ref()
                    .filter(|o| {
                        runtime.is_current(o)
                            && p.contributions.iter().any(
                                |c| matches!(c,Contribution::Hook{point:name,..} if name==point),
                            )
                    })
                    .cloned()
            })
            .collect();
        if expected.is_empty() {
            if let Err(error) = resume(self, payload) {
                self.error = Some(error);
            }
            return;
        }
        let version = self.plugin_version();
        let invocation = runtime.invocation(version);
        let context = self.plugin_metadata_context();
        match self.plugins.submit(
            Action::ScopedHook {
                point: point.into(),
                invocation: invocation.clone(),
                payload,
                context,
            },
            Some(version),
        ) {
            Ok(job) => {
                self.plugins.hooks.jobs.insert(job);
                self.plugins.hooks.pending = Some(Pending {
                    job,
                    version,
                    line: self.line,
                    snapshot: editor_actions::Snapshot::capture(self),
                    expected,
                    invocation,
                    resume: Box::new(resume),
                });
            }
            Err(error) => {
                invocation.cancel();
                self.error = Some(error);
            }
        }
    }

    pub(super) fn finish_gesture_hook(&mut self, completion: Completion) {
        if self
            .plugins
            .hooks
            .pending
            .as_ref()
            .is_none_or(|p| p.job != completion.id)
        {
            return;
        }
        let Some(pending) = self.plugins.hooks.pending.take() else {
            return;
        };
        let current = |app: &Self| {
            pending.version == app.plugin_version()
                && pending.line == app.line
                && !app.modal_open()
                && pending.snapshot.current(app)
                && app.plugins.runtime.as_ref().is_some_and(|r| {
                    r.is_invocation_current(&pending.invocation, &pending.expected)
                })
        };
        let output = match completion.result {
            Ok(output)
                if current(self)
                    && self
                        .plugins
                        .runtime
                        .as_ref()
                        .is_some_and(|r| r.is_output_current(&output)) =>
            {
                output
            }
            Ok(_) => {
                pending.invocation.cancel();
                return;
            }
            Err(error) => {
                pending.invocation.cancel();
                self.error = Some(error);
                return;
            }
        };
        for effect in output.effects {
            self.apply_plugin_effect(effect);
        }
        if let Some(reason) = output.cancelled {
            pending.invocation.cancel();
            self.status = reason;
            return;
        }
        if !current(self) {
            pending.invocation.cancel();
            return;
        }
        self.plugins.calls.extend(output.calls);
        if let Err(error) = (pending.resume)(self, output.result) {
            self.error = Some(error);
        }
    }

    pub(crate) fn guard_note(
        &mut self,
        line: usize,
        index: Option<usize>,
        mut note: Note,
        above: Option<bool>,
    ) {
        let proposal = NoteIntercept {
            version: self.plugin_version(),
            line,
            index,
            kind: note.kind as u8,
            start: note.start_time.triple(),
            end: note.end_time.triple(),
            x: note.x,
        };
        self.guard_gesture(
            if index.is_none() {
                BEFORE_NOTE_PLACE
            } else {
                BEFORE_NOTE_MOVE
            },
            json!(proposal),
            move |app, value| {
                let new: NoteIntercept =
                    serde_json::from_value(value).map_err(|e| e.to_string())?;
                new.validate_replacement(&proposal)?;
                note.x = new.x;
                note.start_time = beat(new.start)?;
                note.end_time = beat(new.end)?;
                if let Some(index) = index {
                    app.execute_after_hooks(Command::UpdateNote {
                        id: NoteId { line, index },
                        note,
                    });
                } else {
                    app.place_after_hooks(line, note, above);
                }
                Ok(())
            },
        );
    }

    pub(super) fn send_editor_events(&mut self) {
        if self.show_projects || self.plugins.registry.plugins.is_empty() {
            return;
        }
        let version = self.plugin_version();
        let subscribed = |p: &phistudio_plugins::PluginInfo, topic: &str| {
            p.contributions
                .iter()
                .any(|c| matches!(c,Contribution::Event{topic:name} if name==topic))
        };
        let mut active = BTreeSet::new();
        for p in &self.plugins.registry.plugins {
            let Some(origin) = &p.origin else { continue };
            for topic in [ON_EDITOR_OPEN, ON_UI_CREATED] {
                if subscribed(p, topic) {
                    active.insert((
                        origin.plugin.clone(),
                        origin.generation,
                        version.session,
                        topic.to_owned(),
                    ));
                }
            }
        }
        self.plugins.hooks.opened.retain(|k| active.contains(k));
        for key in active {
            if self.plugins.hooks.opened.contains(&key) {
                continue;
            }
            let ui = key.3 == ON_UI_CREATED;
            if ui
                && self.plugins.composition.frame.nodes.is_empty()
                && self.plugins.layout.is_none()
            {
                continue;
            }
            let payload = if ui {
                json!({"viewport":self.plugins.composition.frame.viewport,"pixels_per_point":self.plugins.composition.frame.pixels_per_point})
            } else {
                json!({"version":version})
            };
            let action = Action::Notify {
                plugin: key.0.clone(),
                topic: key.3.clone(),
                payload,
                context: self.plugin_metadata_context(),
            };
            if self.plugins.submit(action, Some(version)).is_ok() {
                self.plugins.hooks.opened.insert(key);
            }
        }
        if self
            .plugins
            .registry
            .plugins
            .iter()
            .any(|p| subscribed(p, ON_SELECTION_CHANGED))
        {
            let context = self.plugin_context(false);
            // Scrolling changes workspace.visible_beats without changing selection.
            let mut selection = context.selection.clone();
            if let Some(fields) = selection.as_object_mut() {
                fields.remove("workspace");
                fields.insert("line".into(), json!(self.line));
            }
            let changed = self
                .plugins
                .hooks
                .selection
                .as_ref()
                .is_none_or(|(session, last)| *session != version.session || last != &selection);
            if changed
                && self
                    .plugins
                    .submit(
                        Action::Event {
                            topic: ON_SELECTION_CHANGED.into(),
                            payload: json!({"version":version}),
                            context,
                        },
                        Some(version),
                    )
                    .is_ok()
            {
                self.plugins.hooks.selection = Some((version.session, selection));
            }
        } else {
            self.plugins.hooks.selection = None;
        }
        let beat = self.transport.beat;
        let playing = self.transport.playing;
        if self
            .plugins
            .registry
            .plugins
            .iter()
            .any(|p| subscribed(p, ON_PREVIEW_FRAME))
            && self.plugins.hooks.frame.is_none_or(|(job, v, b, p)| {
                !self.plugins.pending.contains_key(&job)
                    && (v != version || beat != b || playing != p)
            })
            && let Ok(job) = self.plugins.submit(
                Action::Event {
                    topic: ON_PREVIEW_FRAME.into(),
                    payload: json!({"beat":beat,"playing":playing}),
                    context: self.plugin_metadata_context(),
                },
                Some(version),
            )
        {
            self.plugins.background.insert(job);
            self.plugins.hooks.frame = Some((job, version, beat, playing));
        }
    }
}

pub(crate) fn shift(value: Value) -> Result<(Beat, f64), String> {
    let new: ShiftIntercept = serde_json::from_value(value).map_err(|e| e.to_string())?;
    Ok((beat(new.beats)?, new.x))
}
