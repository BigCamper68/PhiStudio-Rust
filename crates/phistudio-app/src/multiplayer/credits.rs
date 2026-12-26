//! Room-only attribution. The host compares accepted revisions outside the UI thread.
use super::{Workbench, tr};
use phistudio_core::collaboration::Snapshot;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Credit {
    pub(super) created: Option<(String, u64)>,
    changed: (String, u64),
}

type Records = Arc<Mutex<HashMap<u64, Credit>>>;
pub(super) struct Credits {
    records: Records,
    worker: Option<mpsc::SyncSender<(Snapshot, String, u64)>>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Default for Credits {
    fn default() -> Self {
        Self::new(false)
    }
}
impl Credits {
    pub fn new(host: bool) -> Self {
        let records = Records::default();
        let worker = host.then(|| {
            let (tx, rx) = mpsc::sync_channel::<(Snapshot, String, u64)>(4);
            let records = records.clone();
            std::thread::spawn(move || {
                let mut last = None;
                while let Ok((snapshot, author, time)) = rx.recv() {
                    if let Some(old) = last {
                        let edits = snapshot.changed_objects(&old);
                        let mut map = records.lock().unwrap();
                        for (key, new) in edits {
                            let changed = (author.clone(), time);
                            map.entry(key)
                                .and_modify(|c| c.changed = changed.clone())
                                .or_insert_with(|| Credit {
                                    created: new.then(|| changed.clone()),
                                    changed,
                                });
                        }
                    }
                    last = Some(snapshot);
                }
            });
            tx
        });
        Self { records, worker }
    }
    pub fn track(&self, snapshot: Snapshot, author: String) {
        if let Some(tx) = &self.worker {
            let _ = tx.send((snapshot, author, now()));
        }
    }
    pub fn get(&self, key: u64) -> Option<Credit> {
        self.records.lock().unwrap().get(&key).cloned()
    }
    pub fn receive(&self, credit: Option<(u64, Credit)>) {
        let mut records = self.records.lock().unwrap();
        records.clear();
        if let Some((id, c)) = credit
            && c.changed.0.len() <= 64
            && c.created.as_ref().is_none_or(|(name, _)| name.len() <= 64)
        {
            records.insert(id, c);
        }
    }
}

impl Workbench {
    pub(crate) fn object_credit(&self, ui: &mut egui::Ui) {
        if !self.options.presence.authorship {
            return;
        }
        let Some(room) = &self.multiplayer.session else {
            return;
        };
        let keys = self.selected_keys();
        let [key] = keys.as_slice() else { return };
        let Some(credit) = room.credits().get(*key) else {
            return;
        };
        let label = |title: &str, (name, time): (String, u64)| {
            format!(
                "{} · {} · {}",
                tr(title),
                name,
                crate::i18n::format("{0} s", &[now().saturating_sub(time).to_string()])
            )
        };
        if let Some(created) = credit.created {
            ui.small(label("Created by", created));
        }
        ui.small(label("Last edited by", credit.changed));
    }
}
