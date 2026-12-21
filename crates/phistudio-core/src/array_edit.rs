//! Reversible edits store one changed element and a permutation, not snapshots.
//! Materialized missing/null containers are restored exactly on undo.
use crate::{Beat, ChartError};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug)]
pub(crate) enum Segment {
    Field(&'static str),
    Index(usize),
}
use Segment::*;

#[derive(Debug)]
enum Restore {
    Value {
        path: Vec<Segment>,
        before: Option<Value>,
    },
    Length {
        path: Vec<Segment>,
        length: usize,
    },
}

#[derive(Debug)]
pub(crate) struct ArrayEdit {
    path: Vec<Segment>,
    index: usize,
    before: Option<Value>,
    after: Option<Value>,
    order: Option<Permutation>,
    restore: Vec<Restore>,
    omit_empty: bool,
    pub after_index: usize,
}

fn ensure<'a>(root: &'a mut Value, path: &[Segment]) -> &'a mut Value {
    if path.is_empty() {
        return root;
    }
    let next = match path[0] {
        Field(key) => {
            if root.is_null() {
                *root = Value::Object(Default::default());
            }
            root.as_object_mut()
                .unwrap()
                .entry(key)
                .or_insert(Value::Null)
        }
        Index(index) => {
            if root.is_null() {
                *root = Value::Array(Vec::new());
            }
            let list = root.as_array_mut().unwrap();
            list.resize_with(list.len().max(index + 1), || Value::Null);
            &mut list[index]
        }
    };
    ensure(next, &path[1..])
}
fn set(root: &mut Value, path: &[Segment], value: Option<Value>) {
    let parent = ensure(root, &path[..path.len() - 1]);
    match path[path.len() - 1] {
        Field(key) => {
            let object = parent.as_object_mut().unwrap();
            if let Some(value) = value {
                object.insert(key.into(), value);
            } else {
                object.shift_remove(key);
            }
        }
        Index(index) => parent.as_array_mut().unwrap()[index] = value.unwrap_or(Value::Null),
    }
}
fn permute(values: &mut Vec<Value>, order: &[usize]) {
    let mut source = std::mem::take(values);
    *values = order.iter().map(|&i| source[i].take()).collect();
}

fn prepare_track<'a>(
    root: &'a Value,
    path: &[Segment],
) -> Result<(&'a [Value], Vec<Restore>), ChartError> {
    let bad = || ChartError::Invalid("Invalid event/BPM container".into());
    let mut restore = Vec::new();
    let mut current = Some(root);
    for (i, key) in path.iter().enumerate() {
        let Some(value) = current else {
            break;
        };
        if value.is_null() {
            restore.push(Restore::Value {
                path: path[..i].to_vec(),
                before: Some(Value::Null),
            });
            current = None;
            break;
        }
        current = match key {
            Field(key) => {
                let object = value.as_object().ok_or_else(bad)?;
                if !object.contains_key(*key) {
                    restore.push(Restore::Value {
                        path: path[..=i].to_vec(),
                        before: None,
                    });
                }
                object.get(*key)
            }
            Index(index) => {
                let list = value.as_array().ok_or_else(bad)?;
                if *index >= list.len() {
                    restore.push(Restore::Length {
                        path: path[..i].to_vec(),
                        length: list.len(),
                    });
                }
                list.get(*index)
            }
        };
    }
    let values = match current {
        Some(Value::Array(list)) => list.as_slice(),
        Some(Value::Null) => {
            restore.push(Restore::Value {
                path: path.to_vec(),
                before: Some(Value::Null),
            });
            &[]
        }
        None => &[],
        _ => return Err(bad()),
    };
    Ok((values, restore))
}

fn restore_track(root: &mut Value, changes: &[Restore]) {
    for restore in changes.iter().rev() {
        match restore {
            Restore::Value { path, before } => set(root, path, before.clone()),
            Restore::Length { path, length } => {
                ensure(root, path).as_array_mut().unwrap().truncate(*length)
            }
        }
    }
}

type Permutation = (Vec<usize>, Vec<usize>);

/// Keep source order at equal beats. Already ordered tracks need no history maps.
fn track_order<'a>(
    rows: impl Iterator<Item = &'a Value>,
) -> Result<Option<Permutation>, ChartError> {
    let keys = rows
        .map(|row| Beat::deserialize(&row["startTime"]))
        .collect::<Result<Vec<_>, _>>()?;
    if keys.is_sorted() {
        return Ok(None);
    }
    let mut order: Vec<_> = (0..keys.len()).collect();
    order.sort_by_key(|&i| keys[i]);
    let mut inverse = vec![0; order.len()];
    for (new, &old) in order.iter().enumerate() {
        inverse[old] = new;
    }
    Ok(Some((order, inverse)))
}

impl ArrayEdit {
    pub fn prepare(
        root: &Value,
        path: Vec<Segment>,
        index: usize,
        replacing: bool,
        after: Option<Value>,
        sort: bool,
        omit_empty: bool,
    ) -> Result<Self, ChartError> {
        let (values, restore) = prepare_track(root, &path)?;
        let bad = || ChartError::Invalid("Invalid event/BPM container".into());
        let before = if replacing {
            Some(values.get(index).ok_or_else(bad)?.clone())
        } else {
            if index > values.len() {
                return Err(bad());
            }
            None
        };
        let mut edit = Self {
            path,
            index,
            before,
            after,
            order: None,
            restore,
            omit_empty,
            after_index: index,
        };
        if sort {
            let mut items: Vec<&Value> = values.iter().collect();
            match (&edit.before, &edit.after) {
                (None, Some(value)) => items.insert(index, value),
                (Some(_), Some(value)) => items[index] = value,
                (Some(_), None) => {
                    items.remove(index);
                }
                _ => return Err(bad()),
            }
            edit.order = track_order(items.into_iter())?;
            if edit.after.is_some()
                && let Some((_, inverse)) = &edit.order
            {
                edit.after_index = inverse[index];
            }
        }
        Ok(edit)
    }
    pub fn apply(&self, root: &mut Value, forward: bool) {
        let value = ensure(root, &self.path);
        if value.is_null() {
            *value = Value::Array(Vec::new());
        }
        let values = value.as_array_mut().unwrap();
        if !forward && let Some((_, inverse)) = &self.order {
            permute(values, inverse);
        }
        let (before, after) = if forward {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        };
        match (before, after) {
            (None, Some(v)) => values.insert(self.index, v.clone()),
            (Some(_), Some(v)) => values[self.index] = v.clone(),
            (Some(_), None) => {
                values.remove(self.index);
            }
            _ => unreachable!(),
        }
        if forward && let Some((order, _)) = &self.order {
            permute(values, order);
        }
        if forward && self.omit_empty && values.is_empty() {
            set(root, &self.path, None);
        }
        if !forward {
            restore_track(root, &self.restore);
        }
    }
}

/// One track transaction: changed values plus one final permutation. Work and
/// memory are linear in the track size, rather than sorting once per insertion.
#[derive(Debug)]
pub(crate) struct ArrayBatch {
    path: Vec<Segment>,
    removed: Vec<(usize, Value)>,
    added: Vec<Value>,
    order: Option<Permutation>,
    restore: Vec<Restore>,
    omit_empty: bool,
    pub added_indices: Vec<usize>,
}
impl ArrayBatch {
    // Source rows and collaboration IDs must compact in exactly the same order.
    fn remove_rows<T>(&self, values: &mut Vec<T>) {
        match self.removed.as_slice() {
            [] => return,
            [(index, _)] => {
                values.remove(*index);
                return;
            }
            _ => {}
        }
        let mut removed = self.removed.iter().peekable();
        let mut i = 0;
        values.retain(|_| {
            let keep = removed.next_if(|(index, _)| *index == i).is_none();
            i += 1;
            keep
        });
    }

    fn restore_rows(&self, values: &mut Vec<Value>) {
        let Some((first, _)) = self.removed.first() else {
            return;
        };
        if self.removed.len() == 1 {
            values.insert(*first, self.removed[0].1.clone());
            return;
        }
        // Expand backwards so unread survivors are never overwritten.
        let mut source = values.len();
        values.resize(source + self.removed.len(), Value::Null);
        let mut removed = self.removed.iter().rev().peekable();
        for dest in (*first..values.len()).rev() {
            if let Some((_, row)) = removed.next_if(|(i, _)| *i == dest) {
                values[dest] = row.clone();
            } else {
                source -= 1;
                values[dest] = values[source].take();
            }
        }
    }

    pub fn prepare(
        root: &Value,
        path: Vec<Segment>,
        remove: &[usize],
        added: Vec<Value>,
        sort: bool,
        omit_empty: bool,
    ) -> Result<Self, ChartError> {
        let (mut edit, values) = Self::layout(root, path, remove, added, sort, omit_empty)?;
        for (index, row) in &mut edit.removed {
            *row = values[*index].clone();
        }
        Ok(edit)
    }

    // Tool transactions own the document. Once all fallible work for the
    // track is complete, transfer the removed rows directly into history.
    pub fn prepare_apply(
        root: &mut Value,
        path: Vec<Segment>,
        remove: &[usize],
        added: Vec<Value>,
        sort: bool,
        omit_empty: bool,
    ) -> Result<Self, ChartError> {
        let (mut edit, _) = Self::layout(root, path, remove, added, sort, omit_empty)?;
        if !edit.removed.is_empty() {
            let values = ensure(root, &edit.path).as_array_mut().unwrap();
            for (index, row) in &mut edit.removed {
                *row = values[*index].take();
            }
        }
        edit.apply(root, true);
        Ok(edit)
    }

    fn layout<'a>(
        root: &'a Value,
        path: Vec<Segment>,
        remove: &[usize],
        added: Vec<Value>,
        sort: bool,
        omit_empty: bool,
    ) -> Result<(Self, &'a [Value]), ChartError> {
        let bad = || ChartError::Invalid("Invalid batch track or selection".into());
        if remove.is_empty() && added.is_empty() {
            return Err(bad());
        }
        let (values, restore) = prepare_track(root, &path)?;
        let mut indices = remove.to_vec();
        indices.sort_unstable();
        indices.dedup();
        if indices.last().is_some_and(|&index| index >= values.len()) {
            return Err(bad());
        }
        let old_length = values.len() - indices.len();
        let order = if sort {
            let mut next = indices.iter().peekable();
            let kept = values.iter().enumerate().filter_map(|(i, value)| {
                next.next_if(|&&index| index == i)
                    .is_none()
                    .then_some(value)
            });
            track_order(kept.chain(&added))?
        } else {
            None
        };
        let added_indices = (old_length..old_length + added.len())
            .map(|i| order.as_ref().map_or(i, |(_, inverse)| inverse[i]))
            .collect();
        Ok((
            Self {
                path,
                removed: indices.into_iter().map(|i| (i, Value::Null)).collect(),
                added,
                order,
                restore,
                omit_empty,
                added_indices,
            },
            values,
        ))
    }
    pub fn apply(&self, root: &mut Value, forward: bool) {
        let value = ensure(root, &self.path);
        if value.is_null() {
            *value = Value::Array(Vec::new());
        }
        let values = value.as_array_mut().unwrap();
        if forward {
            self.remove_rows(values);
            values.extend(self.added.iter().cloned());
            if let Some((order, _)) = &self.order {
                permute(values, order);
            }
            if self.omit_empty && values.is_empty() {
                set(root, &self.path, None);
            }
        } else {
            if let Some((_, inverse)) = &self.order {
                permute(values, inverse);
            }
            values.truncate(values.len() - self.added.len());
            self.restore_rows(values);
            restore_track(root, &self.restore);
        }
    }
}

/// Only expose moves where the rest of the track keeps its relative order.
/// Full reorderings and newly materialized containers use the general patch.
impl ArrayEdit {
    fn preserves_other_rows(&self) -> bool {
        self.order
            .as_ref()
            .is_none_or(|(order, _)| order.iter().filter(|&&i| i != self.index).is_sorted())
    }
    pub(crate) fn peer_change(&self) -> Option<crate::collaboration::TrackChange> {
        if !self.restore.is_empty() || !self.preserves_other_rows() {
            return None;
        }
        Some(crate::collaboration::TrackChange {
            path: self.path_string(),
            previous: self.before.as_ref().map(|_| self.index),
            index: self.after_index,
            value: self.after.clone(),
        })
    }
}

fn path_string(path: &[Segment]) -> String {
    let mut out = String::new();
    for part in path {
        out.push('/');
        match part {
            Field(key) => out.push_str(key),
            Index(i) => out.push_str(&i.to_string()),
        }
    }
    out
}

impl ArrayEdit {
    pub(crate) fn path_string(&self) -> String {
        path_string(&self.path)
    }
    pub(crate) fn apply_ids(&self, ids: &mut Vec<u64>) {
        if self.before.is_none() {
            ids.insert(self.index, crate::history::identity::fresh());
        } else if self.after.is_none() {
            ids.remove(self.index);
        }
        if let Some((order, _)) = &self.order {
            *ids = order.iter().map(|&i| ids[i]).collect();
        }
    }
}
impl ArrayBatch {
    pub(crate) fn path_string(&self) -> String {
        path_string(&self.path)
    }
    pub(crate) fn apply_ids(&self, ids: &mut Vec<u64>, preserve: bool) {
        let added = if preserve && self.removed.len() == self.added.len() {
            self.removed
                .iter()
                .map(|(i, _)| ids[*i])
                .collect::<Vec<_>>()
        } else {
            (0..self.added.len())
                .map(|_| crate::history::identity::fresh())
                .collect()
        };
        self.remove_rows(ids);
        ids.extend(added);
        if let Some((order, _)) = &self.order {
            *ids = order.iter().map(|&i| ids[i]).collect();
        }
    }
}

fn track(path: &[Segment]) -> Option<crate::tools::Track> {
    use crate::tools::Track;
    match path {
        [Field("judgeLineList"), Index(line), Field("notes")] => Some(Track::Notes(*line)),
        [
            Field("judgeLineList"),
            Index(line),
            Field("eventLayers"),
            Index(layer),
            Field(key),
        ] => {
            let kind = crate::EventType::ALL
                .into_iter()
                .find(|kind| kind.key() == *key)?;
            Some(Track::Events(*line, *layer, kind))
        }
        _ => None,
    }
}

impl ArrayEdit {
    pub(crate) fn track_change(&self) -> Option<crate::TrackChange<'_>> {
        if !self.preserves_other_rows() {
            return None;
        }
        Some(crate::TrackChange {
            track: track(&self.path)?,
            before: self.before.as_ref().map(|value| (self.index, value)),
            after: self.after.as_ref().map(|value| (self.after_index, value)),
        })
    }
}

impl ArrayBatch {
    pub(crate) fn append_changes<'a>(
        &'a self,
        changes: &mut Vec<crate::TrackChange<'a>>,
    ) -> Option<()> {
        let track = track(&self.path)?;
        // Added rows are appended before the final stable permutation.
        if self.order.as_ref().is_some_and(|(order, _)| {
            !order
                .iter()
                .filter(|&&i| i < order.len() - self.added.len())
                .is_sorted()
        }) {
            return None;
        }
        if self.removed.len() > 1 || self.added.len() > 1 {
            // Removing in descending source order and inserting in ascending
            // destination order makes every index valid in either direction.
            changes.extend(
                self.removed
                    .iter()
                    .rev()
                    .map(|(i, value)| crate::TrackChange {
                        track,
                        before: Some((*i, value)),
                        after: None,
                    }),
            );
            let first = changes.len();
            changes.extend(
                self.added_indices
                    .iter()
                    .zip(&self.added)
                    .map(|(&i, value)| crate::TrackChange {
                        track,
                        before: None,
                        after: Some((i, value)),
                    }),
            );
            if self.order.is_some() {
                changes[first..].sort_unstable_by_key(|c| c.after.unwrap().0);
            }
            return Some(());
        }
        changes.push(crate::TrackChange {
            track,
            before: self.removed.first().map(|(i, value)| (*i, value)),
            after: self
                .added
                .first()
                .map(|value| (self.added_indices[0], value)),
        });
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    #[ignore = "manual batch timing"]
    fn batch_performance() {
        let mut root = json!({"rows": (0..20_000).collect::<Vec<_>>()});
        let remove: Vec<_> = (0..20_000).step_by(2).collect();
        let start = std::time::Instant::now();
        for _ in 0..10 {
            let edit =
                ArrayBatch::prepare(&root, vec![Field("rows")], &remove, vec![], false, false)
                    .unwrap();
            edit.apply(&mut root, true);
            std::hint::black_box(&root);
            edit.apply(&mut root, false);
        }
        eprintln!("PERF batch 10 delete/undo pairs: {:?}", start.elapsed());
        assert_eq!(root["rows"], json!((0..20_000).collect::<Vec<_>>()));
    }
    #[test]
    fn batches_match_naive_splices_and_stable_sort_for_every_removal_subset() {
        let row = |id: usize| json!({"startTime":[id%3,0,1],"foreign":{"id":id}});
        let original: Vec<_> = (0..7).map(row).collect();
        for mask in 0..128 {
            let removed: Vec<_> = (0..7).rev().filter(|i| mask & (1 << i) != 0).collect();
            for count in 0..=3 {
                if mask == 0 && count == 0 {
                    continue;
                }
                for sort in [false, true] {
                    let before = json!({"rows":original});
                    let mut root = before.clone();
                    let added: Vec<_> = (7..7 + count).map(row).collect();
                    let edit = ArrayBatch::prepare(
                        &root,
                        vec![Field("rows")],
                        &removed,
                        added.clone(),
                        sort,
                        true,
                    )
                    .unwrap();
                    let mut expected = original.clone();
                    for &index in &removed {
                        expected.remove(index);
                    }
                    expected.extend(added.iter().cloned());
                    if sort {
                        expected.sort_by_key(|r| r["startTime"][0].as_u64());
                    }
                    for (&index, row) in edit.added_indices.iter().zip(&added) {
                        assert_eq!(&expected[index], row);
                    }
                    let after = if expected.is_empty() {
                        json!({})
                    } else {
                        json!({"rows":expected})
                    };
                    let transferred = ArrayBatch::prepare_apply(
                        &mut root,
                        vec![Field("rows")],
                        &removed,
                        added,
                        sort,
                        true,
                    )
                    .unwrap();
                    assert_eq!(root, after);
                    transferred.apply(&mut root, false);
                    assert_eq!(root, before);
                    for _ in 0..2 {
                        edit.apply(&mut root, true);
                        assert_eq!(root, after);
                        edit.apply(&mut root, false);
                        assert_eq!(root, before);
                    }
                }
            }
        }
    }

    #[test]
    fn batch_undo_restores_missing_null_and_short_containers() {
        for mut root in [
            json!({}),
            json!({"layers":null}),
            json!({"layers":[{},null]}),
            json!({"layers":[{},{"rows":null}]}),
        ] {
            let before = root.clone();
            let edit = ArrayBatch::prepare(
                &root,
                vec![Field("layers"), Index(1), Field("rows")],
                &[],
                vec![json!({"startTime":[0,0,1]})],
                true,
                true,
            )
            .unwrap();
            edit.apply(&mut root, true);
            assert_eq!(root["layers"][1]["rows"][0]["startTime"], json!([0, 0, 1]));
            edit.apply(&mut root, false);
            assert_eq!(root, before);
        }
    }
}
