use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub notes: Vec<NoteId>,
    pub events: Vec<EventId>,
}

impl Selection {
    /// Keep the first candidate and every `step`-th candidate thereafter, across lines.
    pub fn thin_notes(&mut self, doc: &ChartDocument, step: usize, already_selected: &[NoteId]) {
        thin(&mut self.notes, step, already_selected, |id| {
            doc.note(id.line, id.index).ok().map(|note| note.start_time)
        });
    }

    /// Keep the first candidate and every `step`-th candidate in start-time order.
    pub fn thin_events(&mut self, doc: &ChartDocument, step: usize, already_selected: &[EventId]) {
        thin(&mut self.events, step, already_selected, |id| {
            doc.event(id).ok().map(|event| event.start_time)
        });
    }

    pub fn len(&self) -> usize {
        self.notes.len() + self.events.len()
    }
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.events.is_empty()
    }
    pub fn normalized(mut self) -> Self {
        self.notes.sort_unstable();
        self.notes.dedup();
        self.events.sort_unstable();
        self.events.dedup();
        self
    }
    pub fn checked(&self, doc: &ChartDocument) -> Result<Self, ChartError> {
        let result = self.clone().normalized();
        if result.len() > MAX_OBJECTS {
            return Err(invalid("Select at most 20,000 objects per operation"));
        }
        for id in &result.notes {
            doc.note(id.line, id.index)?;
        }
        for id in &result.events {
            doc.event(*id)?;
        }
        Ok(result)
    }
    pub fn all(
        doc: &ChartDocument,
        line: usize,
        layer: usize,
        notes: bool,
        events: bool,
    ) -> Result<Self, ChartError> {
        let mut selected = Self::default();
        if notes {
            selected.notes = doc
                .iter_notes(line)
                .map(|(index, _)| NoteId { line, index })
                .collect();
        }
        if events {
            for kind in EventType::ALL {
                selected
                    .events
                    .extend(
                        doc.events(line, layer, kind)?
                            .into_iter()
                            .map(|(index, _)| EventId {
                                line,
                                layer,
                                kind,
                                index,
                            }),
                    );
            }
        }
        selected.checked(doc)
    }
}

pub(crate) fn thin<Id: Copy + Ord>(
    ids: &mut Vec<Id>,
    step: usize,
    already_selected: &[Id],
    start_time: impl Fn(Id) -> Option<Beat>,
) {
    if step <= 1 {
        return;
    }
    let excluded: std::collections::BTreeSet<_> = already_selected.iter().copied().collect();
    ids.sort_unstable();
    ids.dedup();
    let mut timed: Vec<_> = ids
        .iter()
        .copied()
        .filter(|id| !excluded.contains(id))
        .filter_map(|id| start_time(id).map(|start| (start, id)))
        .collect();
    timed.sort_unstable();
    *ids = timed.into_iter().step_by(step).map(|(_, id)| id).collect();
}
