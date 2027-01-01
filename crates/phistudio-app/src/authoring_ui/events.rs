use super::*;

use phistudio_core::{Editor, TrackChange, tools::Track};

impl EventState {
    fn refresh(&mut self, editor: &Editor) {
        if self.cache_revision == editor.revision() {
            return;
        }
        if let Some(changes) = editor.track_changes_since(self.cache_revision) {
            for batch in changes.chunk_by(|a, b| a.track == b.track) {
                let Track::Events(line, layer, kind) = batch[0].track else {
                    continue;
                };
                // Rebuild a visible layer once instead of renumbering its
                // entire suffix on each removal and insertion.
                if let Some(rows) = self.cache.get_mut(&(line, layer))
                    && (batch.len() > 1 || !update_rows(rows, line, layer, kind, &batch[0]))
                {
                    self.cache.remove(&(line, layer));
                }
            }
        } else {
            self.cache.clear();
        }
        self.cache_revision = editor.revision();
    }
}

// Rows are grouped by kind in source order. Only the edited track can shift
// indices. Outstanding snapshots used by an in-progress gesture stay immutable.
fn update_rows(
    rows: &mut EventRows,
    line: usize,
    layer: usize,
    kind: EventType,
    change: &TrackChange<'_>,
) -> bool {
    let first = rows.partition_point(|(id, _)| id.kind < kind);
    let end = rows.partition_point(|(id, _)| id.kind <= kind);
    let rows = Arc::make_mut(rows);
    if let Some((index, _)) = change.before {
        if index >= end - first {
            return false;
        }
        rows.remove(first + index);
    }
    let mut count = end - first - usize::from(change.before.is_some());
    if let Some((index, raw)) = change.after {
        let Ok(event) = LineEvent::read(kind, raw) else {
            return false;
        };
        if index > count {
            return false;
        }
        rows.insert(
            first + index,
            (
                EventId {
                    line,
                    layer,
                    kind,
                    index,
                },
                event,
            ),
        );
        count += 1;
    }
    for (index, (id, _)) in rows[first..first + count].iter_mut().enumerate() {
        id.index = index;
    }
    true
}

impl Workbench {
    pub fn event_rows(&mut self) -> EventRows {
        self.events.refresh(&self.editor);
        let key = (self.line, self.events.layer);
        if let Some(rows) = self.events.cache.get(&key) {
            return Arc::clone(rows);
        }
        let mut rows = Vec::new();
        for kind in EventType::ALL {
            match self.editor.document().events(key.0, key.1, kind) {
                Ok(events) => rows.extend(events.into_iter().map(|(index, e)| {
                    (
                        EventId {
                            line: key.0,
                            layer: key.1,
                            kind,
                            index,
                        },
                        e,
                    )
                })),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        let rows = Arc::new(rows);
        self.events.cache.insert(key, Arc::clone(&rows));
        rows
    }

    pub fn select_event(&mut self, id: Option<EventId>) {
        if let Some(id) = id {
            self.line = id.line;
        }
        self.advanced.story_selection.clear();
        self.windows.scroll_to_properties |= id.is_some();
        self.advanced.story_selected = None;
        self.advanced.story = None;
        self.tools.selection = phistudio_core::tools::Selection {
            notes: Vec::new(),
            events: id.into_iter().collect(),
        };
        self.selected = None;
        self.draft = None;
        self.events.selected = id;
        self.events.draft = None;
    }

    pub fn clear_event_selection(&mut self) {
        self.tools.selection.events.clear();
        self.events.selected = None;
        self.events.draft = None;
    }

    pub(crate) fn clear_event_draft(&mut self) {
        self.events.draft = None;
    }

    pub fn commit_authoring(&mut self, command: Command) -> bool {
        let anchor = self.anchor();
        let sound = crate::editor_sounds::command_event(&command);
        if self.options.xy_link || self.options.auto_connect_events {
            let doc = self.editor.document();
            let plan = match &command {
                Command::AddEvent {
                    line,
                    layer,
                    kind,
                    event,
                } => Some(phistudio_core::tools::create_event(
                    doc,
                    *line,
                    *layer,
                    *kind,
                    event.clone(),
                    self.options.xy_link,
                )),
                Command::UpdateEvent { id, event } => {
                    Some(phistudio_core::tools::update_event_auto(
                        doc,
                        *id,
                        event.clone(),
                        self.options.xy_link,
                        self.options.auto_connect_events,
                    ))
                }
                Command::DeleteEvent(id) => Some(
                    self.link_selection(&phistudio_core::tools::Selection {
                        notes: vec![],
                        events: vec![*id],
                    })
                    .and_then(|s| phistudio_core::tools::delete(doc, &s)),
                ),
                _ => None,
            };
            if let Some(plan) = plan {
                let kind = match command {
                    Command::AddEvent { kind, .. } => Some(kind),
                    Command::UpdateEvent { id, .. } => Some(id.kind),
                    _ => None,
                };
                let changed = self.apply_tool(plan);
                if changed {
                    self.sounds.emit(sound);
                }
                if changed
                    && let Some(kind) = kind
                    && let Some(id) = self
                        .selection()
                        .events
                        .into_iter()
                        .find(|id| id.kind == kind)
                {
                    self.select_event(Some(id));
                }
                return changed;
            }
        }
        let line_remap = self.pending_line_remap(&command);
        match self.editor.execute(command) {
            Ok(changed) => {
                self.error = None;
                if changed {
                    self.sounds.emit(sound);
                    if let Some(remap) = line_remap {
                        self.apply_line_remap(remap);
                    }
                    self.remember_anchor(anchor);
                    self.transport.playing = false;
                    self.select(None);
                    self.line_draft = None;
                    self.bpm_draft = None;
                    if let Some(EditTarget::Event(id)) = self.editor.last_target() {
                        self.select_event(Some(id));
                    }
                }
                changed
            }
            Err(e) => {
                self.error = Some(e.to_string());
                false
            }
        }
    }

    pub fn event_layer_picker(&mut self, ui: &mut egui::Ui) {
        let mut next = self.events.layer;
        let compact = ui.clip_rect().width() < 202.;
        TouchCombo::from_id_salt("event-layer")
            .width(if compact { 48. } else { 85. })
            .selected_text({
                let __i18n_arg_0 = &(self.events.layer);
                crate::i18n::format(
                    if compact { "L{0}" } else { "Layer {0}" },
                    &[__i18n_arg_0.to_string()],
                )
            })
            .touch_show_ui(ui, |ui| {
                for layer in 0..self.editor.document().event_layer_count(self.line).max(4) {
                    ui.selectable_value(&mut next, layer, {
                        let __i18n_arg_0 =
                            &(crate::i18n::tr(if layer > 3 { " · read only" } else { "" }));
                        crate::i18n::format(
                            "Layer {0}{1}",
                            &[format!("{}", layer), __i18n_arg_0.to_string()],
                        )
                    });
                }
            });
        self.change_event_layer(next);
        if self.events.layer > 3 {
            ui.small(RichText::new(crate::i18n::tr("Read only")).color(muted()));
        }
    }

    fn change_event_layer(&mut self, next: usize) {
        if next == self.events.layer
            || self.guard_inspector(move |app| app.change_event_layer(next))
        {
            return;
        }
        self.events.layer = next;
        self.clear_event_selection();
        self.timeline.cancel_gesture();
        self.unlink_invalid_xy();
    }
}
