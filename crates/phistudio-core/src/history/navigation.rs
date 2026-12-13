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
        self.local_change = Some((self.revision, self.cursor - 1));
    }

    pub fn undo(&mut self) -> bool {
        self.navigate(false)
    }

    pub fn redo(&mut self) -> bool {
        self.navigate(true)
    }
}
