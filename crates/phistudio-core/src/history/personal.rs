//! A remote patch advances the document, never the personal cursor. Only the
//! two adjacent local actions need it. Rebase lazily when crossing a boundary,
//! so receiving a note never walks hundreds of historical charts.
use super::{ChartDocument, ChartError, Delta, Editor, Entry, collaboration::changes};
use crate::patch::{self, PatchDelta};
use serde_json::Value;
use std::sync::Arc;

impl Editor {
    /// A host can undo edits on the current chart, never a project switch.
    pub fn host_access(&mut self, lease: &Arc<()>) {
        self.room = Arc::downgrade(lease);
        self.read_only = false;
        self.floor = self.history[..self.cursor]
            .iter()
            .rposition(|entry| matches!(entry.delta, Delta::Join(_)))
            .map_or(0, |i| i + 1);
    }

    /// The room owns the lease. Closing it releases both restrictions, even
    /// after a network failure or a switch to another project.
    pub fn guest_access(&mut self, lease: &Arc<()>, read_only: bool) {
        if !self.room.ptr_eq(&Arc::downgrade(lease)) {
            self.floor = self.cursor;
            self.history.truncate(self.cursor);
            self.room = Arc::downgrade(lease);
        }
        self.read_only = read_only;
    }

    pub fn read_only(&self) -> bool {
        self.read_only && self.room.strong_count() > 0
    }

    pub(super) fn require_write(&self) -> Result<(), ChartError> {
        if self.read_only() {
            Err(ChartError::Invalid(
                "Only room editors can change the chart.".into(),
            ))
        } else {
            Ok(())
        }
    }

    pub(super) fn history_floor(&self) -> usize {
        if self.room.strong_count() > 0 {
            self.floor
        } else {
            0
        }
    }

    pub fn take_history_conflict(&mut self) -> bool {
        std::mem::take(&mut self.history_conflict)
    }

    pub(super) fn record_remote(&mut self, patch: PatchDelta) {
        let patch = Arc::new(patch);
        for index in [self.cursor.checked_sub(1), Some(self.cursor)]
            .into_iter()
            .flatten()
        {
            if let Some(entry) = self.history.get_mut(index) {
                entry.add_remote(patch.clone(), &self.document);
            }
        }
        self.state = self.next_state;
        self.next_state += 1;
        self.revision += 1;
    }

    pub(super) fn navigate(&mut self, redo: bool) -> bool {
        self.history_conflict = false;
        if !(if redo {
            self.can_redo()
        } else {
            self.can_undo()
        }) {
            return false;
        }
        let index = if redo { self.cursor } else { self.cursor - 1 };
        if !self.history[index].remote.is_empty() {
            return self.navigate_across_peers(index, redo);
        }
        let entry = &self.history[index];
        entry.delta.apply(&mut self.document, redo);
        self.state = if redo { entry.after } else { entry.before };
        self.cursor = index + usize::from(redo);
        self.revision += 1;
        true
    }

    fn navigate_across_peers(&mut self, index: usize, redo: bool) -> bool {
        let entry = &self.history[index];
        let base = entry.original(&self.document);
        let mut target = base.clone();
        entry.delta.apply(&mut target, redo);
        if matches!(entry.delta, Delta::Join(_)) {
            // Outside the room, crossing this boundary switches entire projects.
            // Keep each side intact, including the saved identity of the old one.
            let (before, after) = if redo {
                (&self.document, &target)
            } else {
                (&target, &self.document)
            };
            let entry = &mut self.history[index];
            self.cursor = index + usize::from(redo);
            let previous = self.state;
            self.state = if redo { entry.after } else { entry.before };
            self.revision += 1;
            if let Some(delta) = patch::between(before, after) {
                entry.delta = Delta::Join(delta);
                entry.remote.clear();
                if redo {
                    entry.before = previous;
                } else {
                    entry.after = previous;
                }
            } else {
                self.history.remove(index);
                self.cursor = index;
            }
            self.document = target;
            return true;
        }
        let result = selective(
            base.as_json(),
            target.as_json(),
            self.document.as_json(),
            "",
        )
        .and_then(|value| {
            patch::prepare_edits(
                &self.document,
                changes(self.document.as_json(), &value),
                false,
            )
            .ok()
            .flatten()
        });
        let changed = result.is_some();
        if let Some(delta) = result {
            let entry = &mut self.history[index];
            entry.remote.clear();
            let previous = self.state;
            self.state = self.next_state;
            self.next_state += 1;
            self.revision += 1;
            if redo {
                delta.apply(&mut self.document, true);
                entry.delta = Delta::Patch(delta);
                entry.before = previous;
                entry.after = self.state;
            } else {
                let mut next = self.document.clone();
                delta.apply(&mut next, true);
                entry.delta = Delta::Patch(
                    patch::between(&next, &self.document)
                        .expect("A validated change has distinct endpoints"),
                );
                self.document = next;
                entry.before = self.state;
                entry.after = previous;
            }
        } else {
            // The whole gesture is superseded. Do not silently undo an older
            // action in the same tap or resurrect a remotely deleted object.
            self.history.remove(index);
            self.history_conflict = true;
        }
        self.cursor = index + usize::from(redo && changed);
        let adjacent = if redo {
            Some(self.cursor)
        } else {
            self.cursor.checked_sub(1)
        };
        if let Some(next) = adjacent.and_then(|i| self.history.get_mut(i))
            && let Some(diff) = patch::between(&target, &self.document)
        {
            next.add_remote(Arc::new(diff), &self.document);
        }
        changed
    }
}

impl Entry {
    fn original(&self, current: &ChartDocument) -> ChartDocument {
        let mut base = current.clone();
        for patch in self.remote.iter().rev() {
            patch.apply(&mut base, false);
        }
        base
    }

    fn add_remote(&mut self, patch: Arc<PatchDelta>, current: &ChartDocument) {
        self.remote.push(patch);
        if self.remote.len() >= 32 {
            self.remote = patch::between(&self.original(current), current)
                .map(Arc::new)
                .into_iter()
                .collect();
        }
    }
}

/// Apply only the local difference (base -> target) to the live chart.
/// Overlapping writes and ambiguous structural changes fail as a unit.
fn selective(base: &Value, target: &Value, live: &Value, key: &str) -> Option<Value> {
    if base == target {
        return Some(live.clone());
    }
    if base == live {
        return Some(target.clone());
    }
    match (base, target, live) {
        (Value::Object(a), Value::Object(b), Value::Object(c)) => {
            let mut out = c.clone();
            let recount = key == "line"
                && a.get("notes") != b.get("notes")
                && a.get("notes") != c.get("notes");
            for k in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
                let (old, wanted, current) = (a.get(k), b.get(k), c.get(k));
                if old == wanted || (recount && k == "numOfNotes") {
                    continue;
                }
                if old == current {
                    if let Some(v) = wanted {
                        out.insert(k.clone(), v.clone());
                    } else {
                        out.shift_remove(k);
                    }
                } else if matches!(k.as_str(), "notes" | "BPMList") || k.ends_with("Events") {
                    // Undo of the first insertion must retain a track that is
                    // now shared, even when it was originally absent or null.
                    let empty = Value::Array(Vec::new());
                    let track = |value: Option<&Value>| value.is_none_or(Value::is_null);
                    let x = if track(old) { &empty } else { old? };
                    let y = if track(wanted) { &empty } else { wanted? };
                    out.insert(k.clone(), selective(x, y, current?, k)?);
                } else if let (Some(x), Some(y), Some(z)) = (old, wanted, current) {
                    out.insert(k.clone(), selective(x, y, z, k)?);
                } else {
                    return None;
                }
            }
            if recount {
                let count = out.get("notes")?.as_array()?.len();
                out.insert("numOfNotes".into(), count.into());
            }
            Some(Value::Object(out))
        }
        (Value::Array(a), Value::Array(b), Value::Array(c)) => {
            let item = if key == "judgeLineList" { "line" } else { "" };
            if a.len() == b.len() && a.len() == c.len() {
                let mut out = c.clone();
                for (i, (x, y)) in a.iter().zip(b).enumerate() {
                    if x == y {
                        continue;
                    }
                    // A permutation cannot be distinguished from positional
                    // field edits without an identity table for this array.
                    if x != &c[i] && (c.contains(x) || a.contains(&c[i])) {
                        return None;
                    }
                    out[i] = selective(x, y, &c[i], item)?;
                }
                return Some(Value::Array(out));
            }
            if key == "judgeLineList" && a.len() != b.len() && a.len() != c.len() {
                return None;
            }
            let (start, end, new_end) = span(a, b);
            let mut out = c.clone();
            let offset = if a.len() == c.len() {
                if c[start..end] != a[start..end] {
                    return None;
                }
                start
            } else {
                let (first, last, other_end) = span(a, c);
                if last <= start {
                    start - last + other_end
                } else if end <= first {
                    start
                } else {
                    return None;
                }
            };
            out.splice(
                offset..offset + end - start,
                b[start..new_end].iter().cloned(),
            );
            Some(Value::Array(out))
        }
        _ => None,
    }
}

fn span(a: &[Value], b: &[Value]) -> (usize, usize, usize) {
    let first = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suffix = a[first..]
        .iter()
        .rev()
        .zip(b[first..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    (first, a.len() - suffix, b.len() - suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Note, NoteId};
    fn editor() -> Editor {
        Editor::new(ChartDocument::empty("Chart", 120.).unwrap())
    }
    fn add(x: f64) -> Command {
        Command::AddNote {
            line: 0,
            note: Note {
                x,
                ..Note::default()
            },
        }
    }
    fn remote(editor: &mut Editor, cmd: Command) {
        let base = editor.collaboration_snapshot();
        let mut other = Editor::new(editor.document().clone());
        other.execute(cmd).unwrap();
        let edit = base
            .prepare(changes(base.root(), other.document().as_json()))
            .unwrap()
            .unwrap();
        assert!(editor.accept_peer_edit(edit));
    }
    fn notes(editor: &Editor) -> Vec<f64> {
        (0..editor.document().note_count())
            .map(|i| editor.document().note(0, i).unwrap().x)
            .collect()
    }

    #[test]
    fn personal_undo_preserves_appends_redo_branch_and_saved_state() {
        let mut e = editor();
        e.execute(add(1.)).unwrap();
        e.execute(add(2.)).unwrap();
        remote(&mut e, add(3.));
        e.mark_saved();
        assert!(e.undo());
        assert_eq!(notes(&e), [1., 3.]);
        assert!(e.is_dirty());
        assert!(e.redo());
        assert!(!e.is_dirty());
        assert!(e.undo());
        remote(&mut e, add(4.));
        assert!(e.undo());
        assert_eq!(notes(&e), [3., 4.]);
        assert!(!e.undo());
        assert!(e.redo());
        assert!(e.redo());
        assert_eq!(notes(&e), [1., 2., 3., 4.]);
        assert!(e.is_dirty());
    }

    #[test]
    fn earlier_deletion_retargets_local_changes_and_conflicts_are_atomic() {
        let mut e = editor();
        remote(&mut e, add(1.));
        e.execute(add(2.)).unwrap();
        remote(&mut e, Command::DeleteNote(NoteId { line: 0, index: 0 }));
        assert!(e.undo());
        assert!(notes(&e).is_empty());
        assert!(e.redo());
        e.execute_batch("Batch", vec![add(4.), Command::RenameChart("Mine".into())])
            .unwrap();
        remote(&mut e, Command::RenameChart("Peer".into()));
        assert!(!e.undo());
        assert!(e.take_history_conflict());
        assert_eq!(notes(&e), [2., 4.]);
        assert!(e.undo());
        assert_eq!(notes(&e), [4.]);
        assert_eq!(e.document().name(), "Peer");
    }

    #[test]
    fn guest_lease_blocks_writes_but_receives_remote_edits() {
        let mut e = editor();
        e.execute(add(1.)).unwrap();
        let lease = Arc::new(());
        e.guest_access(&lease, false);
        assert!(!e.can_undo());
        e.execute(add(2.)).unwrap();
        e.guest_access(&lease, true);
        assert!(!e.undo());
        assert!(e.execute(add(3.)).is_err());
        assert!(e.execute_batch("Edit", vec![add(4.)]).is_err());
        assert!(
            e.apply_patch(e.revision(), "Plugin".into(), vec![])
                .is_err()
        );
        for i in 0..40 {
            remote(&mut e, Command::RenameChart(i.to_string()));
        }
        drop(lease);
        assert!(e.undo());
        assert!(e.undo());
        assert_eq!(e.document().name(), "39");
    }
}

#[cfg(test)]
mod track_tests {
    use super::*;
    use crate::{Beat, BpmChange, Command, EventType, LineEvent, Note};

    fn event(start: i32) -> Command {
        Command::AddEvent {
            line: 0,
            layer: 0,
            kind: EventType::MoveX,
            event: LineEvent {
                start_time: Beat::new(start, 0, 1).unwrap(),
                end_time: Beat::new(start + 1, 0, 1).unwrap(),
                ..Default::default()
            },
        }
    }
    fn tempo(start: i32) -> Command {
        Command::AddBpm(BpmChange {
            start: Beat::new(start, 0, 1).unwrap(),
            bpm: 180.,
        })
    }

    #[test]
    fn undo_batch_keeps_remote_events_tempo_and_sparse_notes() {
        let mut raw = ChartDocument::empty("Chart", 120.)
            .unwrap()
            .as_json()
            .clone();
        raw["judgeLineList"][0]["notes"] = Value::Null;
        raw["judgeLineList"][0]["eventLayers"][0]["moveXEvents"] = Value::Null;
        let mut e = Editor::new(ChartDocument::from_value(raw).unwrap());
        let note = |x| Command::AddNote {
            line: 0,
            note: Note {
                x,
                ..Note::default()
            },
        };
        let mine = || vec![event(4), tempo(4), note(4.)];
        let theirs = || vec![event(2), tempo(6), note(2.)];
        let mut expected = Editor::new(e.document().clone());
        expected.execute_batch("Others", theirs()).unwrap();
        e.execute_batch("Mine", mine()).unwrap();
        let base = e.collaboration_snapshot();
        let mut other = Editor::new(e.document().clone());
        other.execute_batch("Others", theirs()).unwrap();
        let edit = base
            .prepare(changes(base.root(), other.document().as_json()))
            .unwrap()
            .unwrap();
        assert!(e.accept_peer_edit(edit));
        assert!(e.undo());
        assert_eq!(e.document().as_json(), expected.document().as_json());
        assert_eq!(
            e.document().tempo().seconds_at(8.),
            expected.document().tempo().seconds_at(8.)
        );
        assert!(e.redo());
        assert_eq!(e.document().as_json(), other.document().as_json());
    }
}
