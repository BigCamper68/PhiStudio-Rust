//! A connection keeps its own ordered object table. Both ends allocate the
//! same IDs when applying the same ordered batch. No IDs enter RPE data.
use super::{Snapshot, changes};
use crate::ChartError;
use phistudio_sdk::PatchOperation as Op;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Operation {
    InsertNote {
        line: usize,
        before: Option<u64>,
        value: Value,
    },
    SetNote {
        id: u64,
        value: Value,
    },
    DeleteNote {
        id: u64,
    },
    Track {
        path: String,
        id: Option<u64>,
        index: usize,
        value: Option<Value>,
    },
    Field(Op),
}

#[derive(Default, Clone)]
pub struct Objects {
    next: u64,
    lines: Vec<Vec<u64>>,
    tracks: std::collections::BTreeMap<String, Vec<u64>>,
}

fn invalid() -> ChartError {
    ChartError::Invalid("Stale multiplayer object".into())
}

fn note_path(path: &str) -> Option<(usize, usize)> {
    let mut parts = path.strip_prefix("/judgeLineList/")?.split('/');
    let line = parts.next()?.parse().ok()?;
    if parts.next()? != "notes" {
        return None;
    }
    let index = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((line, index))
}

impl Objects {
    pub fn reset(&mut self, snapshot: &Snapshot) {
        self.lines.clear();
        self.tracks.clear();
        self.add_track("/BPMList".into(), &snapshot.root()["BPMList"]);
        for (i, line) in snapshot.root()["judgeLineList"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            for (j, layer) in line["eventLayers"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
            {
                for kind in crate::EventType::ALL {
                    let key = kind.key();
                    self.add_track(
                        format!("/judgeLineList/{i}/eventLayers/{j}/{key}"),
                        &layer[key],
                    );
                }
            }
        }
        for line in snapshot.root()["judgeLineList"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let count = line["notes"].as_array().map_or(0, Vec::len);
            self.lines.push(
                (0..count)
                    .map(|_| {
                        self.next += 1;
                        self.next
                    })
                    .collect(),
            );
        }
    }

    fn add_track(&mut self, path: String, value: &Value) {
        if let Some(items) = value.as_array() {
            self.tracks.insert(
                path,
                (0..items.len())
                    .map(|_| {
                        self.next += 1;
                        self.next
                    })
                    .collect(),
            );
        }
    }

    fn locate(&self, id: u64) -> Result<(usize, usize), ChartError> {
        self.lines
            .iter()
            .enumerate()
            .find_map(|(line, notes)| notes.iter().position(|v| *v == id).map(|i| (line, i)))
            .ok_or_else(invalid)
    }

    pub fn encode(&self, from: &Snapshot, to: &Snapshot) -> Vec<Operation> {
        if to.revision == from.revision + 1
            && std::sync::Arc::ptr_eq(&from.identity, &to.identity)
            && let Some(change) = &to.track
            && let Some(ids) = self.tracks.get(&change.path)
            && to.root().pointer(&change.path).is_some_and(Value::is_array)
        {
            let id = change.previous.and_then(|i| ids.get(i).copied());
            if id.is_some() == change.previous.is_some() {
                return vec![Operation::Track {
                    path: change.path.clone(),
                    id,
                    index: change.index,
                    value: change.value.clone(),
                }];
            }
        }
        // Native note edits need no chart traversal. Other commands use the
        // exact sparse fallback, including unknown extension properties.
        if to.revision == from.revision + 1
            && std::sync::Arc::ptr_eq(&from.identity, &to.identity)
            && let Some(hint) = &to.note
            && let Some(line) = self.lines.get(hint.id.line)
        {
            let i = hint.id.index;
            let id = line.get(i).copied();
            let op = match (hint.insert, id, hint.value.clone()) {
                (true, _, Some(value)) => Some(Operation::InsertNote {
                    line: hint.id.line,
                    before: id,
                    value,
                }),
                (false, Some(id), Some(value)) => Some(Operation::SetNote { id, value }),
                (false, Some(id), None) => Some(Operation::DeleteNote { id }),
                _ => None,
            };
            if let Some(op) = op {
                return vec![
                    op,
                    Operation::Field(Op::Add {
                        path: format!("/judgeLineList/{}/numOfNotes", hint.id.line),
                        value: hint.count.clone(),
                    }),
                ];
            }
        }
        let patches = changes(from.root(), to.root());
        // Convert a single changed note (including tool and inspector edits)
        // to an object operation when the array shape is unchanged.
        if patches.len() == 1
            && let Op::Replace { path, .. } = &patches[0]
            && let Some((line, i)) =
                note_path(&path.split('/').take(5).collect::<Vec<_>>().join("/"))
            && let Some(&id) = self.lines.get(line).and_then(|l| l.get(i))
        {
            return vec![Operation::SetNote {
                id,
                value: to.root()["judgeLineList"][line]["notes"][i].clone(),
            }];
        }
        patches.into_iter().map(Operation::Field).collect()
    }

    pub fn decode(&mut self, ops: Vec<Operation>) -> Result<(Vec<Op>, bool), ChartError> {
        if ops.len() > phistudio_sdk::MAX_PATCH_OPERATIONS {
            return Err(invalid());
        }
        let mut rebuild = false;
        let mut result = Vec::with_capacity(ops.len());
        for op in ops {
            if let Operation::Track {
                path,
                id,
                index,
                value,
            } = op
            {
                let track = self.tracks.get_mut(&path).ok_or_else(invalid)?;
                let assigned = if let Some(id) = id {
                    let i = track.iter().position(|v| *v == id).ok_or_else(invalid)?;
                    track.remove(i);
                    result.push(Op::Remove {
                        path: format!("{path}/{i}"),
                    });
                    id
                } else {
                    self.next += 1;
                    self.next
                };
                if let Some(value) = value {
                    if index > track.len() {
                        return Err(invalid());
                    }
                    track.insert(index, assigned);
                    result.push(Op::Add {
                        path: format!("{path}/{index}"),
                        value,
                    });
                }
                continue;
            }
            result.push(match op {
                Operation::Track { .. } => unreachable!(),
                Operation::InsertNote {
                    line,
                    before,
                    value,
                } => {
                    let notes = self.lines.get_mut(line).ok_or_else(invalid)?;
                    let index = match before {
                        Some(id) => notes.iter().position(|v| *v == id).ok_or_else(invalid)?,
                        None => notes.len(),
                    };
                    self.next += 1;
                    notes.insert(index, self.next);
                    Op::Add {
                        path: format!("/judgeLineList/{line}/notes/{index}"),
                        value,
                    }
                }
                Operation::SetNote { id, value } => {
                    let (l, i) = self.locate(id)?;
                    Op::Replace {
                        path: format!("/judgeLineList/{l}/notes/{i}"),
                        value,
                    }
                }
                Operation::DeleteNote { id } => {
                    let (l, i) = self.locate(id)?;
                    self.lines[l].remove(i);
                    Op::Remove {
                        path: format!("/judgeLineList/{l}/notes/{i}"),
                    }
                }
                Operation::Field(op) => {
                    match &op {
                        Op::Add { path, .. } | Op::Remove { path } | Op::Replace { path, .. } => {
                            if path.is_empty()
                                || path.starts_with("/BPMList")
                                || path.contains("/eventLayers")
                                || (path.starts_with("/judgeLineList")
                                    && (path.split('/').count() <= 3
                                        || path.ends_with("/notes")
                                        || note_path(path).is_some()))
                            {
                                rebuild = true;
                            }
                        }
                        _ => return Err(invalid()),
                    }
                    op
                }
            });
        }
        Ok((result, rebuild))
    }

    /// Retarget a pending note update after an earlier note was deleted.
    pub fn retarget(
        &self,
        old: &Self,
        base: &Snapshot,
        local: &Snapshot,
        remote: &Snapshot,
    ) -> Option<Value> {
        let edits = old.encode(base, local);
        let Operation::SetNote { id, value } = edits.first()? else {
            return None;
        };
        let (l, i) = old.locate(*id).ok()?;
        let (line, index) = self.locate(*id).ok()?;
        let mut merged = remote.root().clone();
        let target = &mut merged["judgeLineList"][line]["notes"][index];
        if *target != base.root()["judgeLineList"][l]["notes"][i] {
            return None;
        }
        *target = value.clone();
        Some(merged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Beat, BpmChange, ChartDocument, Command, Editor, Note, NoteId};
    #[test]
    fn stable_note_identity_survives_an_earlier_deletion() {
        let mut host = Editor::new(ChartDocument::empty("Chart", 120.).unwrap());
        for x in [1., 2.] {
            host.execute(Command::AddNote {
                line: 0,
                note: Note {
                    x,
                    ..Default::default()
                },
            })
            .unwrap();
        }
        let mut guest = Editor::new(host.document().clone());
        let base = host.collaboration_snapshot();
        let mut objects = Objects::default();
        objects.reset(&base);
        let old = objects.clone();
        let local = guest.collaboration_snapshot();
        guest
            .execute(Command::UpdateNote {
                id: NoteId { line: 0, index: 1 },
                note: Note {
                    x: 99.,
                    ..Default::default()
                },
            })
            .unwrap();
        host.execute(Command::DeleteNote(NoteId { line: 0, index: 0 }))
            .unwrap();
        let remote = host.collaboration_snapshot();
        let batch = objects.encode(&base, &remote);
        assert!(matches!(batch[0], Operation::DeleteNote { .. }));
        let (patch, reset) = objects.decode(batch).unwrap();
        assert!(!reset);
        assert_eq!(base.updated(patch).unwrap().root(), remote.root());
        let merged = objects
            .retarget(&old, &local, &guest.collaboration_snapshot(), &remote)
            .unwrap();
        assert_eq!(merged["judgeLineList"][0]["notes"][0]["positionX"], 99.);
    }

    #[test]
    fn ordered_bpm_changes_replay_by_id() {
        let mut editor = Editor::new(ChartDocument::empty("Chart", 120.).unwrap());
        let mut base = editor.collaboration_snapshot();
        let mut objects = Objects::default();
        objects.reset(&base);
        let bpm = |beat| BpmChange {
            start: Beat::new(beat, 0, 1).unwrap(),
            bpm: 200.,
        };
        for command in [
            Command::AddBpm(bpm(10)),
            Command::AddBpm(bpm(20)),
            Command::UpdateBpm {
                index: 2,
                change: bpm(3),
            },
            Command::DeleteBpm(1),
        ] {
            editor.execute(command).unwrap();
            let next = editor.collaboration_snapshot();
            let batch = objects.encode(&base, &next);
            assert!(matches!(batch.as_slice(), [Operation::Track { .. }]));
            let (patch, rebuild) = objects.decode(batch).unwrap();
            assert!(!rebuild);
            assert_eq!(base.updated(patch).unwrap().root(), next.root());
            base = next;
        }
    }
}
