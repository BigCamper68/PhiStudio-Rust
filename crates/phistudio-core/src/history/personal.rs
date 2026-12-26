//! A remote patch advances the document, never the personal cursor. Only the
//! two adjacent local actions need it. Rebase lazily when crossing a boundary,
//! so receiving a note never walks hundreds of historical charts.
use super::identity::{KeyChange, Keys};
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

    // A failed step crosses the cursor without changing the document. Further
    // taps may reach older actions. Re-enter the original side of the boundary
    // before applying a peer change, branching, or returning through it.
    pub(super) fn wake_parked(&mut self) {
        while self
            .history
            .get(self.cursor)
            .is_some_and(|e| e.parked == Some(false))
        {
            self.history[self.cursor].parked = None;
            self.cursor += 1;
        }
        while self.cursor > self.history_floor()
            && self.history[self.cursor - 1].parked == Some(true)
        {
            self.cursor -= 1;
            self.history[self.cursor].parked = None;
        }
    }

    pub(super) fn record_remote(&mut self, patch: PatchDelta, keys: Vec<KeyChange>) {
        self.wake_parked();
        let change = Arc::new(Remote { patch, keys });
        for index in [self.cursor.checked_sub(1), Some(self.cursor)]
            .into_iter()
            .flatten()
        {
            if let Some(entry) = self.history.get_mut(index) {
                entry.add_remote(change.clone(), &self.document, &self.keys);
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
        let index = self.action_index(redo).unwrap();
        if self.cursor != index + usize::from(!redo) {
            self.wake_parked();
        }
        let entry = &self.history[index];
        let changed = if !entry.remote.is_empty() || entry.forwarded.is_some() {
            self.navigate_across_peers(index, redo)
        } else {
            entry.delta.apply(Arc::make_mut(&mut self.document), redo);
            assert!(self.keys.apply(&entry.keys, redo));
            self.state = if redo { entry.after } else { entry.before };
            self.cursor = index + usize::from(redo);
            self.revision += 1;
            self.last_step = Some((self.revision, index, redo));
            true
        };
        if changed {
            self.wake_parked();
        }
        changed
    }

    fn navigate_across_peers(&mut self, index: usize, redo: bool) -> bool {
        let entry = &self.history[index];
        let (base, base_ids) = entry.original(&self.document, &self.keys);
        let mut target = base.clone();
        let mut target_ids = base_ids.clone();
        entry.delta.apply(&mut target, redo);
        assert!(target_ids.apply(&entry.keys, redo));
        if matches!(entry.delta, Delta::Join(_)) {
            let (before, after, old, new) = if redo {
                (self.document.as_ref(), &target, &self.keys, &target_ids)
            } else {
                (&target, self.document.as_ref(), &target_ids, &self.keys)
            };
            let entry = &mut self.history[index];
            self.cursor = index + usize::from(redo);
            let previous = self.state;
            self.state = if redo { entry.after } else { entry.before };
            self.revision += 1;
            entry.delta = Delta::Join(patch::between(before, after).unwrap_or_default());
            entry.keys = old.diff(new);
            entry.remote.clear();
            if redo {
                entry.before = previous;
            } else {
                entry.after = previous;
            }
            self.document = target.into();
            self.keys = target_ids;
            return true;
        }
        let result = selective(
            &base_ids.tagged(base.as_json()),
            &target_ids.tagged(target.as_json()),
            &self.keys.tagged(self.document.as_json()),
            "",
        )
        .and_then(Keys::split)
        .and_then(|(value, ids)| {
            let delta = patch::prepare_edits(
                &self.document,
                changes(self.document.as_json(), &value),
                patch::EditSource::Room,
            )
            .ok()?;
            (delta.is_some() || ids != self.keys).then(|| (delta.unwrap_or_default(), ids))
        });
        // The next action may already have seen an earlier failed attempt. Its
        // basis is then that attempt's live state, not the original target.
        let mut boundary = target.clone();
        let mut boundary_ids = target_ids.clone();
        if let Some(sent) = &entry.forwarded {
            sent.apply(&mut boundary, &mut boundary_ids, true);
        }
        let changed = result.is_some();
        let entry = &mut self.history[index];
        if let Some((delta, ids)) = result {
            entry.remote.clear();
            entry.forwarded = None;
            let previous = self.state;
            self.state = self.next_state;
            self.next_state += 1;
            self.revision += 1;
            if redo {
                delta.apply(Arc::make_mut(&mut self.document), true);
                entry.delta = Delta::Patch(delta);
                entry.keys = self.keys.diff(&ids);
                entry.before = previous;
                entry.after = self.state;
            } else {
                let mut next = self.document.as_ref().clone();
                delta.apply(&mut next, true);
                entry.delta =
                    Delta::Patch(patch::between(&next, &self.document).unwrap_or_default());
                entry.keys = ids.diff(&self.keys);
                self.document = next.into();
                entry.before = self.state;
                entry.after = previous;
            }
            self.keys = ids;
        } else {
            entry.parked = Some(redo);
            entry.forwarded = Some(Box::new(Remote::between(
                &target,
                &target_ids,
                &self.document,
                &self.keys,
            )));
            self.history_conflict = true;
        }
        self.cursor = index + usize::from(redo);
        let mut adjacent = if redo {
            Some(self.cursor)
        } else {
            self.cursor.checked_sub(1)
        };
        if boundary.as_json() != self.document.as_json() || boundary_ids != self.keys {
            let change = Arc::new(Remote::between(
                &boundary,
                &boundary_ids,
                &self.document,
                &self.keys,
            ));
            while let Some(i) = adjacent
                && let Some(next) = self.history.get_mut(i)
            {
                next.add_remote(change.clone(), &self.document, &self.keys);
                // Returning through a suspended action also moves the basis
                // already seen by its neighbour. Pass the update through all
                // such boundaries, otherwise a later retry would send it twice.
                if next.parked != Some(!redo) {
                    break;
                }
                if let Some(sent) = &mut next.forwarded {
                    let mut old = boundary.clone();
                    let mut ids = boundary_ids.clone();
                    sent.apply(&mut old, &mut ids, false);
                    **sent = Remote::between(&old, &ids, &self.document, &self.keys);
                }
                adjacent = if redo { Some(i + 1) } else { i.checked_sub(1) };
            }
        }
        changed
    }
}

#[derive(Debug)]
pub(super) struct Remote {
    patch: PatchDelta,
    keys: Vec<KeyChange>,
}
impl Remote {
    fn between(a: &ChartDocument, old: &Keys, b: &ChartDocument, new: &Keys) -> Self {
        Self {
            patch: patch::between(a, b).unwrap_or_default(),
            keys: old.diff(new),
        }
    }
    fn apply(&self, doc: &mut ChartDocument, keys: &mut Keys, forward: bool) {
        self.patch.apply(doc, forward);
        assert!(keys.apply(&self.keys, forward));
    }
}
impl Entry {
    fn original(&self, current: &ChartDocument, keys: &Keys) -> (ChartDocument, Keys) {
        let mut base = current.clone();
        let mut ids = keys.clone();
        for change in self.remote.iter().rev() {
            change.apply(&mut base, &mut ids, false);
        }
        (base, ids)
    }
    fn add_remote(&mut self, change: Arc<Remote>, current: &ChartDocument, keys: &Keys) {
        self.remote.push(change);
        if self.remote.len() >= 32 {
            let (base, old) = self.original(current, keys);
            self.remote = vec![Arc::new(Remote::between(&base, &old, current, keys))];
        }
    }
}

/// A track in a temporary merge copy consists of [identity, raw value] pairs.
/// A removal requires the same live object and content. Unaffected objects
/// can move or disappear without invalidating the rest of the gesture.
pub(super) fn keyed_track(
    key: &str,
    a: &[Value],
    b: &[Value],
    c: &[Value],
) -> Option<Option<Value>> {
    use std::collections::HashMap;
    if !(matches!(key, "notes" | "BPMList") || key.ends_with("Events")) {
        return None;
    }
    let id = |v: &Value| v.get(0)?.as_u64();
    let index = |arr: &[Value]| {
        arr.iter()
            .enumerate()
            .map(|(i, v)| Some((id(v)?, i)))
            .collect::<Option<HashMap<_, _>>>()
    };
    let original = index(a)?;
    let wanted = index(b)?;
    let current = index(c)?;
    let apply = || {
        let mut updates = HashMap::new();
        for (&k, &i) in &original {
            match wanted.get(&k) {
                None => {
                    if c[*current.get(&k)?] != a[i] {
                        return None;
                    }
                }
                Some(&j) if a[i] != b[j] => {
                    let live = &c[*current.get(&k)?];
                    let raw = selective(&a[i][1], &b[j][1], &live[1], "")?;
                    updates.insert(k, Value::Array(vec![k.into(), raw]));
                }
                _ => {}
            }
        }
        // Place restored runs next to their next surviving neighbour. Never
        // replace an independently inserted duplicate at the same position.
        let mut insertions = HashMap::<usize, Vec<&Value>>::new();
        let mut anchor = c.len();
        for value in b.iter().rev() {
            let k = id(value)?;
            if original.contains_key(&k) {
                if let Some(&j) = current.get(&k) {
                    anchor = j;
                }
            } else {
                if current.contains_key(&k) {
                    return None;
                }
                insertions.entry(anchor).or_default().push(value);
            }
        }
        let mut out = Vec::with_capacity(c.len());
        for i in 0..=c.len() {
            if let Some(values) = insertions.remove(&i) {
                out.extend(values.into_iter().rev().cloned());
            }
            if let Some(v) = c.get(i) {
                let k = id(v)?;
                if !original.contains_key(&k) || wanted.contains_key(&k) {
                    out.push(updates.remove(&k).unwrap_or_else(|| v.clone()));
                }
            }
        }
        if key != "notes" {
            let time = "startTime";
            let mut sorted = out
                .into_iter()
                .map(|v| {
                    let beat = serde_json::from_value::<crate::Beat>(v[1][time].clone()).ok()?;
                    Some((beat, v))
                })
                .collect::<Option<Vec<_>>>()?;
            sorted.sort_by_key(|item| item.0);
            out = sorted.into_iter().map(|(_, v)| v).collect();
        }
        Some(Value::Array(out))
    };
    Some(apply())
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
            if let Some(result) = keyed_track(key, a, b, c) {
                return result;
            }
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

#[cfg(test)]
mod interleaved {
    use super::*;
    use crate::{Command, Note, NoteId};

    fn send(sender: &Editor, receiver: &mut Editor) {
        let from = receiver.collaboration_snapshot();
        let to = sender.collaboration_snapshot();
        let ops = changes(from.root(), to.root());
        let keys = to.key_changes(Some(&from));
        if let Some(edit) = from.prepare_room(ops, &keys, false).unwrap() {
            assert!(receiver.accept_peer_edit(edit));
        }
        assert_eq!(sender.document.as_json(), receiver.document.as_json());
        assert_eq!(sender.keys, receiver.keys);
    }

    #[test]
    fn interleaved_duplicate_edits_keep_history_and_identity_tables_aligned() {
        let mut a = Editor::new(ChartDocument::empty("Chart", 120.).unwrap());
        let mut b = Editor::new(a.document().clone());
        b.install_room_keys(&a.collaboration_snapshot());
        let mut seed = 937_u64;
        for _ in 0..600 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let (local, peer) = if seed >> 63 == 0 {
                (&mut a, &mut b)
            } else {
                (&mut b, &mut a)
            };
            let n = local.document.note_count();
            let id = NoteId {
                line: 0,
                index: (seed >> 32) as usize % n.max(1),
            };
            let note = Note {
                x: ((seed >> 16) % 3) as f64,
                ..Note::default()
            };
            match seed >> 48 & 15 {
                0..=4 => {
                    local.undo();
                }
                5..=8 => {
                    local.redo();
                }
                9..=11 if n > 0 => {
                    local.execute(Command::DeleteNote(id)).unwrap();
                }
                12 if n > 0 => {
                    local.execute(Command::UpdateNote { id, note }).unwrap();
                }
                _ => {
                    local.execute(Command::AddNote { line: 0, note }).unwrap();
                }
            }
            local.keys.validate(local.document.as_json()).unwrap();
            send(local, peer);
        }
    }
}
