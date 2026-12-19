use super::*;

impl Editor {
    pub(super) fn record(
        &mut self,
        delta: Delta,
        label: impl Into<std::borrow::Cow<'static, str>>,
    ) {
        let keys = self.keys.record(&delta, &self.document);
        self.record_with_keys(delta, label, keys);
    }
    pub(super) fn record_with_keys(
        &mut self,
        delta: Delta,
        label: impl Into<std::borrow::Cow<'static, str>>,
        keys: Vec<identity::KeyChange>,
    ) {
        self.wake_parked();
        self.history.truncate(self.cursor);
        self.history.push(Entry {
            id: self.next_state,
            remote: Vec::new(),
            keys,
            parked: None,
            forwarded: None,
            delta,
            label: label.into(),
            before: self.state,
            after: self.next_state,
        });
        self.state = self.next_state;
        self.next_state += 1;
        self.cursor += 1;
        self.revision += 1;
        self.last_record_revision = self.revision;
        if self.history.len() > 512 {
            self.history.remove(0);
            self.floor = self.floor.saturating_sub(1);
            self.cursor -= 1;
        }
        self.last_step = Some((self.revision, self.cursor - 1, true));
    }

    pub fn undo(&mut self) -> bool {
        self.navigate(false)
    }

    pub fn redo(&mut self) -> bool {
        self.navigate(true)
    }
}

/// A single row insertion, removal or move. All other rows retain their order.
#[derive(Debug)]
pub struct TrackChange<'a> {
    pub track: crate::tools::Track,
    pub before: Option<(usize, &'a Value)>,
    pub after: Option<(usize, &'a Value)>,
}

impl Editor {
    /// Only expose adjacent, local changes. Consumers must refresh from the
    /// document after a skipped revision, peer rebase or structural edit.
    pub fn track_changes_since(&self, revision: u64) -> Option<Vec<TrackChange<'_>>> {
        let (step, index, forward) = self.last_step?;
        if step != self.revision || revision.checked_add(1) != Some(step) {
            return None;
        }
        // Selection moves and single-command transactions wrap their
        // actual edit in a group. No other operations can affect this step.
        let mut delta = &self.history.get(index)?.delta;
        while let Delta::Group(group) = delta {
            let [only] = group.as_slice() else {
                return None;
            };
            delta = only;
        }
        let mut changes = match delta {
            Delta::Note {
                id, before, after, ..
            } => vec![TrackChange {
                track: crate::tools::Track::Notes(id.line),
                before: before.as_ref().map(|value| (id.index, value)),
                after: after.as_ref().map(|value| (id.index, value)),
            }],
            Delta::Authoring(crate::authoring::AuthoringDelta::Array { edit, .. }) => {
                vec![edit.track_change()?]
            }
            Delta::Tools(tool) => {
                let mut changes = Vec::new();
                for edit in &tool.arrays {
                    edit.append_changes(&mut changes)?;
                }
                changes
            }
            _ => return None,
        };
        if !forward {
            changes.reverse();
            for change in &mut changes {
                std::mem::swap(&mut change.before, &mut change.after);
            }
        }
        Some(changes)
    }
}
