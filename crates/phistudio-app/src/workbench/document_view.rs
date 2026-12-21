//! Revision-scoped read models. A new document/session invalidates them together.
use crate::note_index::NoteIndex;
use phistudio_core::{Editor, LineSummary, Note, TrackChange, tools::Track};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::Arc};
struct Notes {
    values: Arc<Vec<(usize, Note)>>,
    index: NoteIndex,
}
impl Notes {
    fn apply(&mut self, changes: &[TrackChange<'_>]) -> Option<()> {
        // Bulk insertions (including Undo) can interleave with survivors.
        // Decode the final line lazily instead of repeatedly shifting it.
        if changes.len() > 1 && changes.iter().any(|change| change.after.is_some()) {
            return None;
        }
        let values = Arc::make_mut(&mut self.values);
        // A multi-note eraser stroke supplies descending source indices.
        // Consume them in source order without shifting the suffix for every hit.
        if changes.len() > 1 && changes.iter().all(|c| c.after.is_none()) {
            let mut removed = changes.iter().rev().peekable();
            let mut next = 0;
            values.retain_mut(|(id, _)| {
                if removed
                    .next_if(|change| change.before.is_some_and(|(index, _)| index == *id))
                    .is_some()
                {
                    return false;
                }
                *id = next;
                next += 1;
                true
            });
            if removed.next().is_some() {
                return None;
            }
            self.index = NoteIndex::new(values);
            return Some(());
        }
        let mut first = values.len();
        let mut reindex = false;
        for change in changes {
            let added = match change.after {
                Some((index, raw)) => Some((index, Note::deserialize(raw).ok()?)),
                None => None,
            };
            if let (Some((before, _)), Some((after, _))) = (change.before, change.after)
                && before == after
            {
                let (_, note) = added?;
                let old = &mut values.get_mut(before)?.1;
                reindex |= (old.start_time, old.end_time, old.kind)
                    != (note.start_time, note.end_time, note.kind);
                *old = note;
                continue;
            }
            if let Some((index, _)) = change.before {
                first = first.min(index);
                values.get(index)?;
                values.remove(index);
            }
            if let Some((index, note)) = added {
                first = first.min(index);
                if index > values.len() {
                    return None;
                }
                values.insert(index, (index, note));
            }
            reindex = true;
        }
        // Rebuild once for the whole eraser stroke, including Undo.
        if reindex {
            for (index, (id, _)) in values.iter_mut().enumerate().skip(first) {
                *id = index;
            }
            self.index = NoteIndex::new(values);
        }
        Some(())
    }
}

fn extent(raw: &serde_json::Value) -> Option<f64> {
    let n = Note::deserialize(raw).ok()?;
    Some(n.end_time.as_f64().max(n.start_time.as_f64()))
}

#[derive(Default)]
pub(super) struct DocumentView {
    key: Option<(u64, u64)>,
    notes: BTreeMap<usize, Notes>,
    lines: Option<Arc<Vec<LineSummary>>>,
    last_note: Option<Option<f64>>,
    counts: Option<(usize, usize)>,
}
impl DocumentView {
    fn refresh(&mut self, editor: &Editor, session: u64) {
        let key = (session, editor.revision());
        if self.key == Some(key) {
            return;
        }
        if let Some((old_session, revision)) = self.key
            && old_session == session
            && let Some(changes) = editor.track_changes_since(revision)
        {
            for rows in changes.chunk_by(|a, b| a.track == b.track) {
                let Track::Notes(line) = rows[0].track else {
                    continue;
                };
                if let Some(notes) = self.notes.get_mut(&line)
                    && notes.apply(rows).is_none()
                {
                    self.notes.remove(&line);
                }
                for change in rows {
                    if change.before.is_some() != change.after.is_some() {
                        self.lines = None;
                    }
                    if let Some(last) = self.last_note {
                        let old = change.before.and_then(|(_, n)| extent(n));
                        let new = change.after.and_then(|(_, n)| extent(n));
                        self.last_note = if old.is_some() && old == last && new < old {
                            None
                        } else {
                            Some(last.into_iter().chain(new).reduce(f64::max))
                        };
                    }
                }
            }
            self.counts = None;
            self.key = Some(key);
        } else {
            *self = Self {
                key: Some(key),
                ..Self::default()
            };
        }
    }
    fn line(&mut self, editor: &Editor, session: u64, line: usize) -> &Notes {
        self.refresh(editor, session);
        self.notes.entry(line).or_insert_with(|| {
            let values = editor.document().notes(line);
            Notes {
                index: NoteIndex::new(&values),
                values: Arc::new(values),
            }
        })
    }
    pub fn notes(&mut self, editor: &Editor, session: u64, line: usize) -> Arc<Vec<(usize, Note)>> {
        Arc::clone(&self.line(editor, session, line).values)
    }
    pub fn candidates(
        &mut self,
        editor: &Editor,
        session: u64,
        line: usize,
        first: f64,
        last: f64,
    ) -> Vec<usize> {
        self.line(editor, session, line).index.query(first, last)
    }
    pub fn summaries(&mut self, editor: &Editor, session: u64) -> Arc<Vec<LineSummary>> {
        self.refresh(editor, session);
        Arc::clone(
            self.lines
                .get_or_insert_with(|| Arc::new(editor.document().lines())),
        )
    }
    pub fn counts(&mut self, editor: &Editor, session: u64) -> (usize, usize) {
        self.refresh(editor, session);
        *self.counts.get_or_insert_with(|| {
            let doc = editor.document();
            (doc.note_count(), doc.event_count())
        })
    }
    pub fn last_note_beat(&mut self, editor: &Editor, session: u64) -> Option<f64> {
        self.refresh(editor, session);
        *self.last_note.get_or_insert_with(|| {
            let document = editor.document();
            (0..document.line_count())
                .flat_map(|line| document.iter_notes(line))
                .map(|(_, note)| note.end_time.as_f64().max(note.start_time.as_f64()))
                .reduce(f64::max)
        })
    }

    pub fn seek_extent(&mut self, editor: &Editor, session: u64) -> f64 {
        let last = self.last_note_beat(editor, session).unwrap_or_default();
        ((last + 8.) / 16.).ceil().max(4.) * 16.
    }
}
impl super::Workbench {
    pub(crate) fn sync_preview_notes(&mut self, preview: &phistudio_prpr::Preview) {
        preview.update_highlights(&mut self.note_highlights);
        self.sync_preview_extent(preview);
    }

    pub(crate) fn sync_preview_extent(&mut self, preview: &phistudio_prpr::Preview) {
        if self.render_error.is_none() {
            self.view.refresh(&self.editor, self.session);
            self.view.last_note = Some(preview.last_note_beat());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phistudio_core::{Beat, ChartDocument, Command, NoteId};
    #[test]
    fn nonadjacent_erasures_reindex_surviving_notes_and_undo_in_source_order() {
        let mut editor = Editor::new(ChartDocument::empty("Batch", 120.).unwrap());
        for beat in [8, 2, 7, 5] {
            let start = Beat::new(beat, 0, 1).unwrap();
            editor
                .execute(Command::AddNote {
                    line: 0,
                    note: Note {
                        start_time: start,
                        end_time: start,
                        ..Default::default()
                    },
                })
                .unwrap();
        }
        let mut view = DocumentView::default();
        let original = view.notes(&editor, 0, 0);
        let selection = phistudio_core::tools::Selection {
            notes: vec![NoteId { line: 0, index: 0 }, NoteId { line: 0, index: 2 }],
            events: vec![],
        };
        assert!(editor.erase_objects(&selection, vec![]).unwrap());
        assert_eq!(view.candidates(&editor, 0, 0, 4., 6.), [1]);
        assert_eq!(*view.notes(&editor, 0, 0), editor.document().notes(0));
        assert_eq!(original.len(), 4);
        assert_eq!(view.last_note_beat(&editor, 0), Some(5.));
        assert!(editor.undo());
        assert_eq!(view.notes(&editor, 0, 0), original);
        assert!(editor.redo());
        assert_eq!(*view.notes(&editor, 0, 0), editor.document().notes(0));
    }
    #[test]
    fn notes_index_summaries_and_extent_follow_edits_history_and_session() {
        let mut editor = Editor::new(ChartDocument::empty("First", 120.).unwrap());
        let mut view = DocumentView::default();
        let empty = view.notes(&editor, 0, 0);
        assert!(Arc::ptr_eq(&empty, &view.notes(&editor, 0, 0)));
        assert_eq!(view.seek_extent(&editor, 0), 64.);
        editor
            .execute(Command::AddNote {
                line: 0,
                note: Note {
                    start_time: Beat::new(100, 0, 1).unwrap(),
                    end_time: Beat::new(100, 0, 1).unwrap(),
                    ..Default::default()
                },
            })
            .unwrap();
        assert_eq!(view.summaries(&editor, 0)[0].note_count, 1);
        assert_eq!(view.candidates(&editor, 0, 0, 99., 101.), vec![0]);
        assert_eq!(view.seek_extent(&editor, 0), 112.);
        assert!(!Arc::ptr_eq(&empty, &view.notes(&editor, 0, 0)));
        editor
            .execute(Command::DeleteNote(NoteId { line: 0, index: 0 }))
            .unwrap();
        assert!(view.candidates(&editor, 0, 0, 99., 101.).is_empty());
        assert!(editor.undo());
        assert_eq!(view.candidates(&editor, 0, 0, 99., 101.), vec![0]);
        assert!(editor.redo());
        assert_eq!(view.seek_extent(&editor, 0), 64.);
        // An independently opened project can have the same revision.
        let other = Editor::new(ChartDocument::empty("Other", 120.).unwrap());
        let before = view.notes(&other, 1, 0);
        assert!(!Arc::ptr_eq(&empty, &before));
        assert!(before.is_empty());
        assert_eq!(view.summaries(&other, 1).len(), 1);
    }
}
