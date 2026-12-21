//! Splice source edits into a line that prpr has sorted for drawing.
use super::*;
use phistudio_core::NoteId;

impl Preview {
    // A stroke over a chord can remove several rows in a single transaction.
    // Validate the source mapping first, then compact the two orders together.
    pub(super) fn erase_notes(
        &mut self,
        doc: &ChartDocument,
        changes: &[TrackChange<'_>],
    ) -> Option<PreviewEdit> {
        let Track::Notes(line) = changes.first()?.track else {
            return None;
        };
        let offset: usize = self.chart.lines[..line].iter().map(|l| l.notes.len()).sum();
        let notes = &self.chart.lines[line].notes;
        let len = notes.len();
        let sources = self.picking.sources.get(offset..offset + len)?;
        let mut removed = vec![false; len];
        let mut recompute_end = false;
        for change in changes {
            let (index, row) = change.before?;
            *removed.get_mut(index)? = true;
            if let Some(last) = self.note_ends[line] {
                let note = phistudio_core::Note::deserialize(row).ok()?;
                recompute_end |= note.end_time.as_f64().max(note.start_time.as_f64()) == last;
            }
        }
        let mut keys = std::collections::HashSet::new();
        let mut times = Vec::new();
        for (id, note) in sources.iter().zip(notes) {
            let id = id.as_ref()?;
            if id.line != line {
                return None;
            }
            if *removed.get(id.index)? {
                keys.insert(picking::native_key(note));
                times.push(note.time);
            }
        }
        // A rounded key shared with a survivor needs the native FIFO mapping.
        if times.len() != changes.len()
            || notes
                .iter()
                .filter(|n| keys.contains(&picking::native_key(n)))
                .count()
                != times.len()
        {
            return None;
        }
        self.set_hitsound_lines(None);
        let mut ids = std::mem::take(&mut self.picking.sources);
        let target = &mut self.chart.lines[line];
        compact_notes(&mut target.notes, &mut ids, offset, &removed);
        self.picking.replace_sources(ids);
        target.cache = prpr::core::JudgeLineCache::new(&mut target.notes);
        if recompute_end {
            self.note_ends[line] = doc
                .iter_notes(line)
                .map(|(_, n)| n.end_time.as_f64().max(n.start_time.as_f64()))
                .reduce(f64::max);
        }
        if let [a, b] = times.as_slice() {
            update_hints(&mut self.chart, Some(*a), Some(*b));
        } else {
            refresh_hints(&mut self.chart);
        }
        self.judge = Judge::new(&self.chart);
        self.sound_schedule.ready = false;
        self.update_track_length();
        Some(PreviewEdit::Notes)
    }

    pub(super) async fn edit_note(
        &mut self,
        doc: &ChartDocument,
        modern: bool,
        change: &TrackChange<'_>,
    ) -> Option<PreviewEdit> {
        let Track::Notes(line) = change.track else {
            return None;
        };
        let offset: usize = self.chart.lines[..line].iter().map(|l| l.notes.len()).sum();
        let notes = &self.chart.lines[line].notes;
        let len = notes.len();
        let sources = self.picking.sources.get(offset..offset + len)?;
        if sources.iter().any(Option::is_none) {
            return None;
        }
        let removed = if let Some((index, _)) = change.before {
            let pos = sources
                .iter()
                .position(|id| *id == Some(NoteId { line, index }))?;
            // A rounded picking key may describe several different holds. Only
            // the full line parser can disambiguate their source identities.
            let key = picking::native_key(&notes[pos]);
            if notes
                .iter()
                .enumerate()
                .any(|(i, n)| i != pos && picking::native_key(n) == key)
            {
                return None;
            }
            Some((pos, index))
        } else {
            None
        };
        let inserted = if let Some((index, row)) = change.after {
            if index > len - usize::from(removed.is_some()) {
                return None;
            }
            let mut parsed =
                parse_notes(doc, line, self.clock.terminal, modern, &json!([row])).await?;
            Some((index, parsed.notes.pop()?))
        } else {
            None
        };
        // Finish all fallible parsing before touching playback state.
        self.set_hitsound_lines(None);
        let mut ids = std::mem::take(&mut self.picking.sources);
        let target = &mut self.chart.lines[line];
        let old = removed.map(|(pos, index)| {
            ids.remove(offset + pos);
            let note = target.notes.remove(pos);
            (index, note)
        });
        let remaining = target.notes.len();
        let rows = &mut ids[offset..offset + remaining];
        let added = inserted
            .as_ref()
            .map(|(index, n)| (*index, n.time, n.fake, picking::native_key(n)));
        let same_time = old
            .as_ref()
            .zip(added)
            .is_some_and(|((_, n), (_, time, _, _))| n.time == time);
        let same_ids = old
            .as_ref()
            .zip(added)
            .is_some_and(|((before, _), (after, ..))| *before == after);
        if !same_ids {
            for id in rows.iter_mut().flatten() {
                if removed.is_some_and(|(_, index)| id.index > index) {
                    id.index -= 1;
                }
                if added.is_some_and(|(index, ..)| id.index >= index) {
                    id.index += 1;
                }
            }
        }
        if let Some((index, mut note)) = inserted {
            if same_time && let Some((_, previous)) = &old {
                note.multiple_hint = previous.multiple_hint;
            }
            if index != remaining {
                restore_order(&mut target.notes, rows, index);
            }
            target.notes.insert(index, note);
        }
        target.cache = prpr::core::JudgeLineCache::new(&mut target.notes);
        let mut unchanged_order = false;
        let mut mapped = true;
        if let Some((index, _, fake, key)) = added {
            let mut bpm = self.chart.bpm_list.borrow_mut();
            if let Some((position, id, end)) =
                picking::inserted_source(doc, line, target, &mut bpm, index, key)
            {
                unchanged_order = same_time
                    && removed.is_some_and(|(pos, _)| pos == position)
                    && old.as_ref().is_some_and(|(_, n)| n.fake == fake);
                ids.insert(offset + position, Some(id));
                self.note_ends[line] = Some(self.note_ends[line].map_or(end, |last| last.max(end)));
            } else {
                let mut sources = Vec::with_capacity(target.notes.len());
                self.note_ends[line] =
                    picking::line_sources(doc, line, target, &mut bpm, &mut sources);
                ids.splice(offset..offset + remaining, sources);
                mapped = false;
            }
        }
        if mapped
            && let Some((_, before)) = change.before
            && let Some(last) = self.note_ends[line]
            && phistudio_core::Note::deserialize(before)
                .is_ok_and(|n| n.end_time.as_f64().max(n.start_time.as_f64()) == last)
            && !change.after.is_some_and(|(_, next)| {
                before["endTime"] == next["endTime"] && before["startTime"] == next["startTime"]
            })
        {
            self.note_ends[line] = doc
                .iter_notes(line)
                .map(|(_, n)| n.end_time.as_f64().max(n.start_time.as_f64()))
                .reduce(f64::max);
        }
        self.picking.replace_sources(ids);
        if !same_time {
            update_hints(
                &mut self.chart,
                old.map(|(_, n)| n.time),
                added.map(|(_, t, ..)| t),
            );
        }
        if !unchanged_order {
            self.judge = Judge::new(&self.chart);
        }
        self.sound_schedule.ready = false;
        self.update_track_length();
        Some(if mapped && same_ids && same_time {
            PreviewEdit::NoteProperties
        } else {
            PreviewEdit::Notes
        })
    }
}

// Source IDs follow render order, while the deletion mask uses chart order.
// The caller has validated every ID before changing the live Preview.
fn compact_notes<T>(
    notes: &mut Vec<T>,
    ids: &mut Vec<Option<NoteId>>,
    offset: usize,
    removed: &[bool],
) {
    let mut shift = 0;
    let shifts: Vec<_> = removed
        .iter()
        .map(|&deleted| {
            shift += usize::from(deleted);
            shift
        })
        .collect();
    let end = offset + notes.len();
    let mut read = offset;
    let mut write = offset;
    notes.retain(|_| {
        let mut id = ids[read].expect("validated note source");
        read += 1;
        if removed[id.index] {
            return false;
        }
        id.index -= shifts[id.index];
        ids[write] = Some(id);
        write += 1;
        true
    });
    ids.drain(write..end);
}

#[cfg(test)]
#[test]
fn compact_unsorted_sources_preserves_neighbor_lines_and_render_order() {
    let row = |index| Some(NoteId { line: 1, index });
    let neighbor = Some(NoteId { line: 2, index: 0 });
    let mut ids = vec![None, row(3), row(1), row(4), row(0), row(2), neighbor];
    let mut notes = vec!['d', 'b', 'e', 'a', 'c'];
    compact_notes(&mut notes, &mut ids, 1, &[true, false, false, true, false]);
    assert_eq!(notes, ['b', 'e', 'c']);
    assert_eq!(ids, [None, row(0), row(2), row(1), neighbor]);
    compact_notes(&mut notes, &mut ids, 1, &[true; 3]);
    assert!(notes.is_empty());
    assert_eq!(ids, [None, neighbor]);
}

// Recreate the input order for stable sort ties. IDs already include the gap
// for the new note. Keep the old picking map in render order for the splice.
pub(super) fn restore_order(notes: &mut [prpr::core::Note], rows: &[Option<NoteId>], gap: usize) {
    let mut order: Vec<_> = rows
        .iter()
        .flatten()
        .map(|id| id.index - usize::from(id.index > gap))
        .collect();
    for i in 0..order.len() {
        while order[i] != i {
            let dest = order[i];
            notes.swap(i, dest);
            order.swap(i, dest);
        }
    }
}

// Only groups at the old and new onset can have gained or lost a member.
pub(super) fn update_hints(chart: &mut Chart, old: Option<f64>, new: Option<f64>) {
    let mut first: [Option<&mut bool>; 2] = [None, None];
    for note in chart.lines.iter_mut().flat_map(|line| &mut line.notes) {
        let group = if Some(note.time) == old {
            0
        } else if Some(note.time) == new {
            1
        } else {
            continue;
        };
        if let Some(prev) = first[group].as_mut() {
            **prev = true;
            note.multiple_hint = true;
        } else {
            note.multiple_hint = false;
            first[group] = Some(&mut note.multiple_hint);
        }
    }
}
