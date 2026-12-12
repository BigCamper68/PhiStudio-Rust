//! Revision-bound snapshots for peer editing. No session IDs enter the chart.
mod operations;
use super::{ChartDocument, ChartError, Delta, Editor};
use crate::patch::{PatchDelta, prepare_edits};
pub use operations::{Objects, Operation};
use phistudio_sdk::{MAX_PATCH_OPERATIONS, PatchOperation as Op};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct TrackChange {
    pub path: String,
    pub previous: Option<usize>,
    pub index: usize,
    pub value: Option<Value>,
}

#[derive(Clone)]
struct NoteChange {
    id: super::NoteId,
    insert: bool,
    value: Option<Value>,
    count: Value,
}

#[derive(Clone)]
pub struct Snapshot {
    note: Option<NoteChange>,
    track: Option<TrackChange>,
    identity: Arc<()>,
    revision: u64,
    document: Arc<ChartDocument>,
}

pub struct Prepared {
    source: Snapshot,
    delta: PatchDelta,
}

impl Editor {
    pub fn collaboration_snapshot(&self) -> Snapshot {
        let last = self.history[..self.cursor]
            .last()
            .filter(|_| self.last_record_revision == self.revision)
            .map(|entry| &entry.delta);
        let note = match last {
            Some(Delta::Note {
                id,
                before,
                after,
                notes_shape: super::NotesShape::Array,
                count_after,
                ..
            }) => Some(NoteChange {
                id: *id,
                insert: before.is_none(),
                value: after.clone(),
                count: count_after.clone(),
            }),
            _ => None,
        };
        let track = match last {
            Some(Delta::Authoring(crate::authoring::AuthoringDelta::Array { edit, .. })) => {
                edit.peer_change()
            }
            _ => None,
        };
        Snapshot {
            track,
            note,
            identity: self.identity.clone(),
            revision: self.revision,
            document: Arc::new(self.document.clone()),
        }
    }

    /// Opening a chart in a standalone editor is a local project switch.
    /// Its undo boundary is inaccessible until the guest leaves the room.
    pub fn join_chart(&mut self, edit: Prepared) -> bool {
        if self.revision != edit.source.revision
            || !Arc::ptr_eq(&self.identity, &edit.source.identity)
        {
            return false;
        }
        edit.delta.apply(&mut self.document, true);
        self.record(Delta::Join(edit.delta), "Join room");
        true
    }

    pub fn accept_peer_edit(&mut self, edit: Prepared) -> bool {
        if self.revision != edit.source.revision
            || !Arc::ptr_eq(&self.identity, &edit.source.identity)
        {
            return false;
        }
        edit.delta.apply(&mut self.document, true);
        self.record_remote(edit.delta);
        true
    }
}

impl Snapshot {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn document(&self) -> &ChartDocument {
        &self.document
    }
    pub fn root(&self) -> &Value {
        self.document.as_json()
    }

    pub fn prepare(&self, edits: Vec<Op>) -> Result<Option<Prepared>, ChartError> {
        // Peers send the exact authored fields, including count changes. Recomputing
        // counts during replay would diverge on undo of an imported sparse line.
        Ok(
            prepare_edits(&self.document, edits, false)?.map(|delta| Prepared {
                source: self.clone(),
                delta,
            }),
        )
    }

    pub fn updated(&self, edits: Vec<Op>) -> Result<Self, ChartError> {
        let Some(edit) = self.prepare(edits)? else {
            return Ok(self.clone());
        };
        Ok(edit.result())
    }
}

impl Prepared {
    fn result(&self) -> Snapshot {
        let mut document = (*self.source.document).clone();
        self.delta.apply(&mut document, true);
        Snapshot {
            note: None,
            track: None,
            document: Arc::new(document),
            revision: self.source.revision + 1,
            identity: Arc::new(()),
        }
    }
}

pub fn changes(before: &Value, after: &Value) -> Vec<Op> {
    let mut ops = Vec::new();
    diff(before, after, "", 0, &mut ops);
    if ops.len() > MAX_PATCH_OPERATIONS {
        vec![Op::Replace {
            path: String::new(),
            value: after.clone(),
        }]
    } else {
        ops
    }
}

fn diff(a: &Value, b: &Value, path: &str, depth: usize, out: &mut Vec<Op>) {
    if out.len() > MAX_PATCH_OPERATIONS || a == b {
        return;
    }
    let child = |key: &str| format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"));
    match (a, b) {
        (Value::Object(a), Value::Object(b)) if depth < 64 => {
            for key in a.keys().filter(|k| !b.contains_key(*k)) {
                out.push(Op::Remove { path: child(key) });
            }
            for (key, value) in b {
                if let Some(old) = a.get(key) {
                    diff(old, value, &child(key), depth + 1, out);
                } else {
                    out.push(Op::Add {
                        path: child(key),
                        value: value.clone(),
                    });
                }
            }
        }
        (Value::Array(a), Value::Array(b)) if depth < 64 => {
            let start = a.iter().zip(b).take_while(|(l, r)| l == r).count();
            let suffix = a[start..]
                .iter()
                .rev()
                .zip(b[start..].iter().rev())
                .take_while(|(l, r)| l == r)
                .count();
            let left = a.len() - suffix;
            let right = b.len() - suffix;
            for i in start..left.min(right) {
                diff(&a[i], &b[i], &format!("{path}/{i}"), depth + 1, out);
            }
            for i in (right..left).rev() {
                out.push(Op::Remove {
                    path: format!("{path}/{i}"),
                });
            }
            for (i, value) in b.iter().enumerate().take(right).skip(left) {
                out.push(Op::Add {
                    path: format!("{path}/{i}"),
                    value: value.clone(),
                });
            }
        }
        _ => out.push(Op::Replace {
            path: path.to_owned(),
            value: b.clone(),
        }),
    }
}

/// Merge a guest's pending changes onto the host's ordered stream. Stop at
/// ambiguous index shifts instead of applying an edit to another object.
pub fn merge(base: &Value, local: &Value, host: &Value) -> Result<Value, ChartError> {
    merge_at(base, local, host, "")
}

fn merge_at(base: &Value, local: &Value, host: &Value, key: &str) -> Result<Value, ChartError> {
    let conflict =
        || ChartError::Invalid("Concurrent edits conflict. Local changes kept offline.".into());
    if local == base {
        return Ok(host.clone());
    }
    if host == base || local == host {
        return Ok(local.clone());
    }
    match (base, local, host) {
        (Value::Object(b), Value::Object(l), Value::Object(h)) => {
            // Moving a line can leave the line count unchanged. A change to
            // identity or parent alongside another edit is ambiguous by index.
            if key == "line"
                && ["Name", "father"]
                    .iter()
                    .any(|k| b.get(*k) != l.get(*k) || b.get(*k) != h.get(*k))
            {
                return Err(conflict());
            }
            let mut merged = h.clone();
            for k in b.keys().chain(l.keys().filter(|k| !b.contains_key(*k))) {
                let (old, ours, theirs) = (b.get(k), l.get(k), h.get(k));
                if ours == old || ours == theirs {
                    continue;
                }
                if theirs == old {
                    if let Some(v) = ours {
                        merged.insert(k.clone(), v.clone());
                    } else {
                        merged.shift_remove(k);
                    }
                } else if key == "line" && k == "numOfNotes" {
                    continue;
                } else if let (Some(b), Some(l), Some(h)) = (old, ours, theirs) {
                    merged.insert(k.clone(), merge_at(b, l, h, k)?);
                } else {
                    return Err(conflict());
                }
            }
            if key == "line"
                && b.get("notes") != h.get("notes")
                && b.get("notes") != l.get("notes")
                && let Some(notes) = merged.get("notes").and_then(Value::as_array)
            {
                merged.insert("numOfNotes".into(), notes.len().into());
            }
            Ok(Value::Object(merged))
        }
        (Value::Array(b), Value::Array(l), Value::Array(h)) => {
            if key == "notes" && l.starts_with(b) && h.starts_with(b) {
                let mut notes = h.clone();
                notes.extend_from_slice(&l[b.len()..]);
                return Ok(Value::Array(notes));
            }
            if b.len() != l.len() || b.len() != h.len() {
                return Err(conflict());
            }
            let item = match key {
                "judgeLineList" => "line",
                "eventLayers" => "layer",
                "notes" => "note",
                _ => return Err(conflict()),
            };
            let mut result = Vec::with_capacity(b.len());
            for ((before, ours), theirs) in b.iter().zip(l).zip(h) {
                if item == "note" && before != ours && before != theirs && ours != theirs {
                    return Err(conflict());
                }
                result.push(merge_at(before, ours, theirs, item)?);
            }
            Ok(Value::Array(result))
        }
        _ => Err(conflict()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use serde_json::json;

    #[test]
    fn exact_replay_is_atomic_remote_and_bound_to_one_revision_and_editor() {
        let mut editor = Editor::new(ChartDocument::empty("Chart", 120.).unwrap());
        let base = editor.collaboration_snapshot();
        let mut changed = base.root().clone();
        changed["BPMList"][0]["bpm"] = json!(180.);
        changed["judgeLineList"][0]["notes"] = json!([{"type":1,"foo":"bar"}]);
        changed["judgeLineList"][0]
            .as_object_mut()
            .unwrap()
            .shift_remove("numOfNotes");
        changed["a/b~c"] = json!([1, 2, 3]);
        let prepare = || {
            base.prepare(changes(base.root(), &changed))
                .unwrap()
                .unwrap()
        };
        let mut other = Editor::new(editor.document().clone());
        assert!(!other.accept_peer_edit(prepare()));
        let stale = prepare();
        assert!(editor.accept_peer_edit(prepare()));
        assert_eq!(editor.document().as_json(), &changed);
        assert!(editor.is_dirty());
        assert!(!editor.undo());
        assert!(editor.history_rows().is_empty());
        assert!(!editor.accept_peer_edit(stale));
        assert!(!editor.redo());
        let current = editor.collaboration_snapshot();
        let mut final_value = changed.clone();
        final_value["a/b~c"] = json!([1, 3]);
        assert_eq!(
            current
                .updated(changes(&changed, &final_value))
                .unwrap()
                .root(),
            &final_value
        );
        assert!(
            current
                .prepare(vec![Op::Remove {
                    path: "/BPMList".into()
                }])
                .is_err()
        );
        assert!(
            editor
                .execute(Command::RenameChart("Another".into()))
                .unwrap()
        );
    }

    #[test]
    fn rebase_independent_lines_and_reject_deletion_against_edits() {
        let base = json!({"judgeLineList":[{"Name":"First"},{"Name":"Last"}]});
        let mut ours = base.clone();
        let mut theirs = base.clone();
        ours["judgeLineList"][0]["Name"] = json!("A");
        theirs["judgeLineList"][1]["Name"] = json!("B");
        assert_eq!(
            merge(&base, &ours, &theirs).unwrap(),
            json!({"judgeLineList":[{"Name":"A"},{"Name":"B"}]})
        );
        let mut reordered = base.clone();
        reordered["judgeLineList"].as_array_mut().unwrap().reverse();
        let mut note_edit = base.clone();
        note_edit["judgeLineList"][0]["notes"] = json!([{}]);
        assert!(merge(&base, &note_edit, &reordered).is_err());
        theirs["judgeLineList"].as_array_mut().unwrap().remove(0);
        assert!(merge(&base, &ours, &theirs).is_err());
    }
}

/// Guest recovery is useful only for the exact local copy saved alongside it.
/// The invitation secret never enters the workspace.
#[derive(Clone)]
pub struct RoomCheckpoint {
    pub room: [u8; 32],
    pub base: Snapshot,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredCheckpoint {
    room: [u8; 32],
    chart: std::path::PathBuf,
    local: [u8; 32],
    base: Value,
}

fn fingerprint(document: &ChartDocument) -> Result<[u8; 32], ChartError> {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    serde_json::to_writer(&mut hash, &document.serialization_value())?;
    Ok(hash.finalize().into())
}

impl RoomCheckpoint {
    pub fn save(
        &self,
        root: &std::path::Path,
        chart: &std::path::Path,
        doc: &ChartDocument,
    ) -> Result<(), ChartError> {
        crate::storage::write_json(
            &root.join("room-checkpoint.json"),
            &StoredCheckpoint {
                room: self.room,
                chart: chart.to_owned(),
                local: fingerprint(doc)?,
                base: self.base.root().clone(),
            },
        )
    }

    pub fn restore(
        root: &std::path::Path,
        chart: &std::path::Path,
        doc: &ChartDocument,
        room: [u8; 32],
    ) -> Result<Snapshot, ChartError> {
        use std::io::Read;
        let path = root.join("room-checkpoint.json");
        let invalid = || ChartError::Invalid("No matching room checkpoint".into());
        if !path.is_file() || path.is_symlink() {
            return Err(invalid());
        }
        let stored: StoredCheckpoint = crate::json_io::read(
            std::fs::File::open(path)?.take(ChartDocument::MAX_JSON_BYTES as u64 + 65536),
        )?;
        if stored.room != room || stored.chart != chart || stored.local != fingerprint(doc)? {
            return Err(invalid());
        }
        Ok(Editor::new(ChartDocument::from_edit_value(stored.base)?).collaboration_snapshot())
    }
}
