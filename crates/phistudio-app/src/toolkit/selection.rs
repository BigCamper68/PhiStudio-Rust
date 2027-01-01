use super::*;
use crate::advanced_ui::StoryId;
use phistudio_core::story_tools;
type Targets = (Selection, Vec<StoryId>);

impl Workbench {
    pub(crate) fn selected_object_count(&self) -> usize {
        let counts = self.selection_counts();
        counts.notes + counts.events + counts.story
    }

    pub(crate) fn selection(&self) -> Selection {
        let mut selection = self.tools.selection.clone();
        if selection.is_empty() {
            selection.notes.extend(self.selected);
            selection.events.extend(self.events.selected);
        }
        selection.normalized()
    }

    pub(crate) fn link_selection(&self, s: &Selection) -> Result<Selection, ChartError> {
        if self.options.xy_link {
            phistudio_core::linked_selection(self.editor.document(), s)
        } else {
            Ok(s.clone())
        }
    }

    pub(crate) fn timing_selection(&self) -> Result<Selection, ChartError> {
        self.link_selection(&self.selection())
    }

    pub(crate) fn set_selection(&mut self, selection: Selection) {
        self.advanced.story_selection.clear();
        self.advanced.story_selected = None;
        self.advanced.story = None;
        let selection = selection.normalized();
        self.windows.scroll_to_properties |= !selection.is_empty();
        self.selected = selection.notes.first().copied();
        self.events.selected = if self.selected.is_none() {
            selection.events.first().copied()
        } else {
            None
        };
        self.draft = None;
        self.clear_event_draft();
        if self.options.auto_copy_selection
            && selection.len() > 1
            && let Ok(clipboard) = phistudio_core::objects::ObjectClipboard::copy(
                self.editor.document(),
                &selection,
                &[],
            )
        {
            self.tools.clipboard = Some(Arc::new(clipboard));
        }
        self.tools.selection = selection;
    }

    pub(crate) fn toggle_note(&mut self, id: Option<NoteId>, additive: bool) {
        self.tools.scope = Scope::Notes;
        if !additive {
            self.select(id);
            if id.is_none() {
                self.reveal_grid_selection(false);
            }
            return;
        }
        if let Some(id) = id {
            let mut selection = self.selection();
            if let Some(at) = selection.notes.iter().position(|n| *n == id) {
                selection.notes.remove(at);
            } else {
                selection.notes.push(id);
            }
            self.set_object_selection(selection, self.story_selection());
        }
    }

    pub(crate) fn toggle_event(&mut self, id: Option<EventId>, additive: bool) {
        self.tools.scope = Scope::Events;
        if !additive {
            self.select_event(id);
            if id.is_none() {
                self.reveal_grid_selection(false);
            }
            return;
        }
        if let Some(id) = id {
            let mut selection = self.selection();
            if let Some(at) = selection.events.iter().position(|e| *e == id) {
                selection.events.remove(at);
            } else {
                selection.events.push(id);
            }
            self.set_object_selection(selection, self.story_selection());
        }
    }

    pub(crate) fn select_scope(&mut self, scope: Scope, invert: bool) {
        self.request_editor_action(phistudio_sdk::EditorAction::SelectScope {
            scope: scope.into(),
            invert,
        });
    }

    /// All selection methods follow the same visible lines and right-hand grid.
    /// Filter before enforcing the operation limit, even on very large charts.
    fn grid_targets(
        &self,
        scope: Scope,
        range: Option<(Beat, Beat)>,
    ) -> Result<Targets, ChartError> {
        let doc = self.editor.document();
        let mut normal = Selection::default();
        let mut stories = vec![];
        if scope != Scope::Events {
            for line in self.target_lines(false) {
                normal.notes.extend(
                    doc.iter_notes(line)
                        .filter(|(_, n)| {
                            range.is_none_or(|(start, end)| {
                                n.start_time >= start
                                    && n.start_time <= end
                                    && (self.tools.x_range[0]..=self.tools.x_range[1])
                                        .contains(&n.x)
                                    && self.tools.filter_kind.is_none_or(|v| v == n.kind)
                                    && self
                                        .tools
                                        .filter_side
                                        .is_none_or(|v| (v == 1) == n.is_above())
                                    && self.tools.filter_fake.is_none_or(|v| v == (n.is_fake != 0))
                            })
                        })
                        .map(|(index, _)| NoteId { line, index }),
                );
            }
        }
        if scope != Scope::Notes && !self.advanced.right_mode.dedicated() {
            let layer = self.events.layer;
            for line in self.target_lines(true) {
                if crate::story_grid::active(self) {
                    stories.extend(match range {
                        Some((start, end)) => story_tools::range(doc, line, start, end)?,
                        None => story_tools::all(doc, line)?,
                    });
                    continue;
                }
                for kind in EventType::ALL {
                    if range.is_some() && self.tools.filter_track.is_some_and(|track| track != kind)
                    {
                        continue;
                    }
                    normal.events.extend(
                        doc.events(line, layer, kind)?
                            .into_iter()
                            .filter(|(_, e)| {
                                range.is_none_or(|(start, end)| {
                                    e.start_time <= end && e.end_time >= start
                                })
                            })
                            .map(|(index, _)| EventId {
                                line,
                                layer,
                                kind,
                                index,
                            }),
                    );
                }
            }
        }
        Ok((normal, stories))
    }

    fn commit_targets(&mut self, targets: Result<Targets, ChartError>) {
        match targets.and_then(|(normal, mut stories)| {
            let normal = normal.checked(self.editor.document())?;
            stories.sort_unstable();
            stories.dedup();
            if normal.len() + stories.len() > tools::MAX_OBJECTS {
                return Err(ChartError::Invalid(
                    "Select at most 20,000 objects per operation".into(),
                ));
            }
            Ok((normal, stories))
        }) {
            Ok((normal, stories)) => {
                self.set_object_selection(normal, stories);
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub(crate) fn select_scope_now(&mut self, scope: Scope, invert: bool) {
        let result = self
            .grid_targets(scope, None)
            .map(|(mut normal, mut stories)| {
                if invert {
                    let old = self.selection();
                    normal
                        .notes
                        .retain(|id| old.notes.binary_search(id).is_err());
                    normal
                        .events
                        .retain(|id| old.events.binary_search(id).is_err());
                    let mut old = self.story_selection();
                    old.sort_unstable();
                    stories.retain(|id| old.binary_search(id).is_err());
                }
                (normal, stories)
            });
        self.commit_targets(result);
        self.tools.scope = scope;
    }

    pub(crate) fn select_candidates(
        &mut self,
        mut normal: Selection,
        mut stories: Vec<StoryId>,
        additive: bool,
    ) {
        let old = if additive {
            self.selection()
        } else {
            Selection::default()
        };
        let old_stories = if additive {
            self.story_selection()
        } else {
            vec![]
        };
        let doc = self.editor.document();
        normal.thin_notes(doc, self.tools.note_selection_step, &old.notes);
        normal.thin_events(doc, self.tools.event_selection_step, &old.events);
        story_tools::thin(
            doc,
            &mut stories,
            self.tools.event_selection_step,
            &old_stories,
        );
        normal.notes.extend(old.notes);
        normal.events.extend(old.events);
        stories.extend(old_stories);
        self.commit_targets(Ok((normal, stories)));
    }

    pub(super) fn select_range(&mut self) {
        self.select_grid_range(
            self.tools.scope,
            &self.tools.selection_range[0].clone(),
            &self.tools.selection_range[1].clone(),
        );
    }

    pub(crate) fn select_grid_range(&mut self, scope: Scope, start: &str, end: &str) {
        if self.inspector_dirty() {
            let (start, end) = (start.to_owned(), end.to_owned());
            self.guard_inspector(move |app| app.select_grid_range(scope, &start, &end));
            return;
        }
        let result = (|| {
            let start = start.parse::<Beat>()?;
            let end = end.parse::<Beat>()?;
            if start > end
                || (scope != Scope::Events && self.tools.x_range[0] > self.tools.x_range[1])
            {
                return Err(ChartError::Invalid(
                    "Selection range must be ordered".into(),
                ));
            }
            self.grid_targets(scope, Some((start, end)))
        })();
        match result {
            Ok((normal, stories)) => self.select_candidates(normal, stories, self.tools.additive),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub(super) fn select_xy_pairs(&mut self) {
        let result = (|| {
            let mut selected = self.selection();
            let mut marks = std::collections::BTreeSet::new();
            let mut groups = std::collections::BTreeSet::new();
            for id in &selected.events {
                if matches!(id.kind, EventType::MoveX | EventType::MoveY) {
                    let event = self.editor.document().event(*id)?;
                    marks.insert((id.line, id.layer, event.start_time, event.end_time));
                    groups.insert((id.line, id.layer));
                }
            }
            if marks.is_empty() {
                return Err(ChartError::Invalid(
                    "Select Move X or Move Y events first".into(),
                ));
            }
            for (line, layer) in groups {
                for kind in [EventType::MoveX, EventType::MoveY] {
                    for (index, event) in self.editor.document().events(line, layer, kind)? {
                        if marks.contains(&(line, layer, event.start_time, event.end_time)) {
                            selected.events.push(EventId {
                                line,
                                layer,
                                kind,
                                index,
                            });
                        }
                    }
                }
            }
            selected.checked(self.editor.document())
        })();
        match result {
            Ok(selected) => {
                self.set_selection(selected);
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub(super) fn selection_bounds(&mut self) {
        match self
            .timing_selection()
            .and_then(|s| ChartClipboard::copy(self.editor.document(), &s))
        {
            Ok(clipboard) => {
                self.tools.start = clipboard.first.to_string();
                self.tools.end = clipboard.last.to_string();
                let mut notes: Vec<_> = self
                    .selection()
                    .notes
                    .iter()
                    .filter_map(|id| self.editor.document().note(id.line, id.index).ok())
                    .collect();
                notes.sort_by_key(|n| n.start_time);
                if let (Some(a), Some(b)) = (notes.first(), notes.last()) {
                    self.tools.pattern_x = [a.x, b.x];
                }
                self.tools.include_ends = false;
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}
