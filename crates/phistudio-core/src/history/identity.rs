//! Object identity is separate from RPE and the connection-local wire indices.
//! Only changed slices are kept by history or sent with a room revision.
use super::Delta;
use crate::{ChartError, EventType, StoryKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) fn fresh() -> u64 {
    static NEXT: std::sync::LazyLock<AtomicU64> =
        std::sync::LazyLock::new(|| AtomicU64::new(RandomState::new().hash_one("PhiStudio room")));
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys(BTreeMap<String, Vec<u64>>);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeyChange {
    path: String,
    start: usize,
    before: Vec<u64>,
    after: Vec<u64>,
}

fn tracks(root: &Value, mut visit: impl FnMut(String, usize)) {
    if let Some(bpm) = root["BPMList"].as_array()
        && !bpm.is_empty()
    {
        visit("/BPMList".into(), bpm.len());
    }
    for (i, line) in root["judgeLineList"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        line_tracks(i, line, &mut visit);
    }
}
fn line_tracks(i: usize, line: &Value, mut visit: impl FnMut(String, usize)) {
    let mut add = |path: String, v: &Value| {
        if let Some(items) = v.as_array()
            && !items.is_empty()
        {
            visit(path, items.len());
        }
    };
    let path = format!("/judgeLineList/{i}");
    add(format!("{path}/notes"), &line["notes"]);
    for (j, layer) in line["eventLayers"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        for kind in EventType::ALL {
            let key = kind.key();
            add(format!("{path}/eventLayers/{j}/{key}"), &layer[key]);
        }
    }
    for kind in StoryKind::ALL {
        let key = kind.key();
        add(format!("{path}/extended/{key}"), &line["extended"][key]);
    }
}

impl Keys {
    pub(super) fn removed(&self, after: &Self) -> usize {
        let remaining: HashSet<_> = after.0.values().flatten().copied().collect();
        self.0
            .values()
            .flatten()
            .filter(|key| !remaining.contains(*key))
            .count()
    }

    pub(super) fn objects<'a>(&'a self, root: &'a Value) -> impl Iterator<Item = (u64, &'a Value)> {
        self.0.iter().flat_map(move |(path, keys)| {
            let values = root
                .pointer(path)
                .and_then(Value::as_array)
                .into_iter()
                .flatten();
            keys.iter().copied().zip(values)
        })
    }

    pub(super) fn new(root: &Value) -> Self {
        let mut keys = Self::default();
        tracks(root, |path, n| {
            keys.0.insert(path, (0..n).map(|_| fresh()).collect());
        });
        keys
    }
    fn put(&mut self, path: String, v: Vec<u64>) {
        if v.is_empty() {
            self.0.remove(&path);
        } else {
            self.0.insert(path, v);
        }
    }

    pub(super) fn diff(&self, to: &Self) -> Vec<KeyChange> {
        let mut out = Vec::new();
        for path in self
            .0
            .keys()
            .chain(to.0.keys().filter(|p| !self.0.contains_key(*p)))
        {
            let a = self.0.get(path).map_or(&[][..], Vec::as_slice);
            let b = to.0.get(path).map_or(&[][..], Vec::as_slice);
            if let Some(change) = KeyChange::between(path, a, b) {
                out.push(change);
            }
        }
        out
    }

    pub(super) fn apply(&mut self, changes: &[KeyChange], forward: bool) -> bool {
        let mut apply = |change: &KeyChange| {
            let (a, b) = if forward {
                (&change.before, &change.after)
            } else {
                (&change.after, &change.before)
            };
            let ids = self.0.entry(change.path.clone()).or_default();
            let Some(end) = change.start.checked_add(a.len()) else {
                return false;
            };
            if ids.get(change.start..end) != Some(a.as_slice()) {
                return false;
            }
            ids.splice(change.start..end, b.iter().copied());
            if ids.is_empty() {
                self.0.remove(&change.path);
            }
            true
        };
        if forward {
            changes.iter().all(apply)
        } else {
            changes.iter().rev().all(&mut apply)
        }
    }
    pub(super) fn validate(&self, root: &Value) -> Result<(), ChartError> {
        let mut count = 0;
        let mut valid = true;
        tracks(root, |path, n| {
            count += 1;
            valid &= self.0.get(&path).is_some_and(|ids| ids.len() == n);
        });
        let mut seen = HashSet::new();
        if !valid || count != self.0.len() || !self.0.values().flatten().all(|id| seen.insert(*id))
        {
            return Err(ChartError::Invalid(
                "Invalid multiplayer object identities".into(),
            ));
        }
        Ok(())
    }

    // Only temporary merge copies carry these pairs. The chart, plugins, and
    // renderer always receive the original unwrapped objects.
    pub(super) fn tagged(&self, root: &Value) -> Value {
        let mut out = root.clone();
        for (path, ids) in &self.0 {
            let values = out
                .pointer_mut(path)
                .and_then(Value::as_array_mut)
                .expect("tracked array");
            debug_assert_eq!(values.len(), ids.len());
            for (value, &id) in values.iter_mut().zip(ids) {
                *value = Value::Array(vec![id.into(), value.take()]);
            }
        }
        out
    }
    pub(super) fn split(mut root: Value) -> Option<(Value, Self)> {
        let mut paths = Vec::new();
        tracks(&root, |path, _| paths.push(path));
        let mut keys = Self::default();
        for path in paths {
            let values = root.pointer_mut(&path)?.as_array_mut()?;
            let mut ids = Vec::with_capacity(values.len());
            for value in values {
                let pair = value.as_array_mut()?;
                if pair.len() != 2 {
                    return None;
                }
                ids.push(pair[0].as_u64()?);
                *value = pair[1].take();
            }
            keys.put(path, ids);
        }
        keys.validate(&root).ok()?;
        Some((root, keys))
    }

    // Used by plain JSON patch callers without a room identity stream. Retain
    // unchanged prefixes/suffixes and invalidate ambiguous replacements.
    pub(super) fn reconcile(&self, before: &Value, after: &Value) -> Self {
        let mut next = Keys::default();
        tracks(after, |path, n| {
            let old = before
                .pointer(&path)
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            let new = after.pointer(&path).unwrap().as_array().unwrap();
            let ids = self.0.get(&path).map_or(&[][..], Vec::as_slice);
            let first = old.iter().zip(new).take_while(|(a, b)| a == b).count();
            let last = old[first..]
                .iter()
                .rev()
                .zip(new[first..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            let mut v = ids[..first].to_vec();
            v.extend((first..n - last).map(|_| fresh()));
            v.extend(&ids[ids.len() - last..]);
            next.put(path, v);
        });
        next
    }

    pub(super) fn record(&mut self, delta: &Delta, doc: &crate::ChartDocument) -> Vec<KeyChange> {
        let mut out = Vec::new();
        if delta.needs_reconcile() {
            let mut old = doc.clone();
            delta.apply(&mut old, false);
            let next = self.reconcile(old.as_json(), doc.as_json());
            out = self.diff(&next);
            *self = next;
        } else {
            self.record_native(delta, &mut out);
        }
        out
    }

    fn edit_track(
        &mut self,
        path: String,
        edit: impl FnOnce(&mut Vec<u64>),
        out: &mut Vec<KeyChange>,
    ) {
        let mut values = self.0.remove(&path).unwrap_or_default();
        let old = values.clone();
        edit(&mut values);
        out.extend(KeyChange::between(&path, &old, &values));
        self.put(path, values);
    }
    fn append_line(&mut self, index: usize, line: &Value, out: &mut Vec<KeyChange>) {
        line_tracks(index, line, |path, n| {
            self.edit_track(path, |ids| ids.extend((0..n).map(|_| fresh())), out);
        });
    }

    fn remap_lines(&mut self, out: &mut Vec<KeyChange>, map: impl Fn(usize) -> Option<usize>) {
        let mut next = Keys::default();
        for (path, ids) in &self.0 {
            if let Some((index, suffix)) = path
                .strip_prefix("/judgeLineList/")
                .and_then(|s| s.split_once('/'))
            {
                if let Some(dest) = map(index.parse().expect("internal line index")) {
                    next.put(format!("/judgeLineList/{dest}/{suffix}"), ids.clone());
                }
            } else {
                next.put(path.clone(), ids.clone());
            }
        }
        out.extend(self.diff(&next));
        *self = next;
    }
    fn record_native(&mut self, delta: &Delta, out: &mut Vec<KeyChange>) {
        use crate::advanced::AdvancedDelta;
        match delta {
            Delta::Line { index, value } => self.append_line(*index, value, out),
            Delta::Lines(lines) => {
                use crate::line_management::{Edit, moved_line_index};
                match &lines.edit {
                    Edit::Append { start, values } => {
                        for (i, line) in values.iter().enumerate() {
                            self.append_line(start + i, line, out);
                        }
                    }
                    Edit::Move { from, to } => {
                        self.remap_lines(out, |i| Some(moved_line_index(i, *from, *to)))
                    }
                    Edit::Delete { index, .. } => self.remap_lines(out, |i| {
                        (i != *index).then(|| if i > *index { i - 1 } else { i })
                    }),
                }
            }
            Delta::Group(group) => {
                for item in group {
                    self.record_native(item, out);
                }
            }
            Delta::Note {
                id, before, after, ..
            } if before.is_none() || after.is_none() => {
                let path = format!("/judgeLineList/{}/notes", id.line);
                let ids = self.0.entry(path.clone()).or_default();
                let (before, after) = if before.is_none() {
                    let new = fresh();
                    ids.insert(id.index, new);
                    (vec![], vec![new])
                } else {
                    (vec![ids.remove(id.index)], vec![])
                };
                if ids.is_empty() {
                    self.0.remove(&path);
                }
                out.push(KeyChange {
                    path,
                    start: id.index,
                    before,
                    after,
                });
            }
            Delta::Authoring(crate::authoring::AuthoringDelta::Array { edit, .. })
            | Delta::Advanced(AdvancedDelta::Story(edit)) => {
                self.edit_track(edit.path_string(), |ids| edit.apply_ids(ids), out);
            }
            Delta::Tools(crate::tools::ToolDelta { arrays, .. })
            | Delta::Advanced(AdvancedDelta::StoryBatch(arrays)) => {
                let preserve = matches!(delta,Delta::Tools(tool) if tool.preserve_ids);
                for edit in arrays {
                    self.edit_track(edit.path_string(), |ids| edit.apply_ids(ids, preserve), out);
                }
            }
            _ => {}
        }
    }
}

impl Delta {
    fn needs_reconcile(&self) -> bool {
        match self {
            Self::Group(group) => group.iter().any(Self::needs_reconcile),
            Self::Patch(_) | Self::Join(_) | Self::SpeedCurve(_) => true,
            _ => false,
        }
    }
}

impl KeyChange {
    fn between(path: &str, a: &[u64], b: &[u64]) -> Option<Self> {
        if a == b {
            return None;
        }
        let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let tail = a[start..]
            .iter()
            .rev()
            .zip(b[start..].iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        Some(Self {
            path: path.to_owned(),
            start,
            before: a[start..a.len() - tail].to_vec(),
            after: b[start..b.len() - tail].to_vec(),
        })
    }
}

impl super::Editor {
    fn room_key(&self, path: String, index: usize) -> Option<u64> {
        self.keys.0.get(&path)?.get(index).copied()
    }

    pub fn note_key(&self, id: crate::NoteId) -> Option<u64> {
        self.room_key(format!("/judgeLineList/{}/notes", id.line), id.index)
    }

    pub fn event_key(&self, id: crate::EventId) -> Option<u64> {
        self.room_key(
            format!(
                "/judgeLineList/{}/eventLayers/{}/{}",
                id.line,
                id.layer,
                id.kind.key()
            ),
            id.index,
        )
    }

    pub fn story_key(&self, id: crate::story_tools::StoryId) -> Option<u64> {
        self.room_key(
            format!("/judgeLineList/{}/extended/{}", id.line, id.kind.key()),
            id.index,
        )
    }
}
