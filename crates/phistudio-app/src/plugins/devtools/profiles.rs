//! Personal layouts live outside project files. A write publishes one validated snapshot.
use super::*;
use std::{
    io::{Read, Write},
    path::Path,
    sync::mpsc,
};
const LIMIT: usize = 4 * 1024 * 1024;
type Profiles = BTreeMap<String, UiPatch>;
#[derive(Default)]
pub(super) struct Store {
    root: Option<PathBuf>,
    entries: Profiles,
    pending: Option<mpsc::Receiver<Result<Profiles, String>>>,
    name: String,
    blocked: bool,
    confirm: Option<String>,
}
fn valid_name(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 96 && !s.chars().any(char::is_control)
}
fn update(root: &Path, entries: Option<Profiles>) -> Result<Profiles, String> {
    let file = root.join("ui-profiles.json");
    match file.symlink_metadata() {
        Ok(m) if !m.is_file() || m.is_symlink() => return Err("Invalid UI profile file".into()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
        _ => {}
    }
    let writing = entries.is_some();
    let data = if let Some(d) = entries {
        d
    } else {
        let mut bytes = Vec::new();
        match std::fs::File::open(&file) {
            Ok(f) => {
                f.take(LIMIT as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Profiles::new()),
            Err(e) => return Err(e.to_string()),
        }
        if bytes.len() > LIMIT {
            return Err("UI profiles exceed 4 MiB".into());
        }
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?
    };
    if data.len() > 64 || !data.keys().all(|k| valid_name(k)) {
        return Err("Invalid UI profiles or too many profiles".into());
    }
    for p in data.values() {
        p.validate()?;
    }
    if writing {
        let bytes = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT {
            return Err("UI profiles exceed 4 MiB".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(|e| e.to_string())?;
        tmp.write_all(&bytes)
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        tmp.persist(file).map_err(|e| e.to_string())?;
    }
    Ok(data)
}

impl Store {
    fn submit(&mut self, data: Option<Profiles>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.confirm = None;
        std::thread::spawn(move || {
            let _ = tx.send(update(&root, data));
        });
    }
    fn poll(&mut self) -> Result<(), String> {
        let Some(rx) = &self.pending else {
            return Ok(());
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
            Err(_) => Err("Profile worker stopped".into()),
        };
        self.pending = None;
        self.entries = result?;
        self.blocked = false;
        Ok(())
    }
}
impl DevTools {
    pub(crate) fn profile_root(&mut self, root: Option<&Path>) {
        if self.profiles.root.is_none()
            && let Some(root) = root
        {
            self.profiles.root = Some(root.into());
            self.profiles.blocked = true;
            self.profiles.submit(None);
        }
    }
    pub(super) fn profile_ui(&mut self, ui: &mut egui::Ui, c: &mut tree::Composition) {
        if let Err(e) = self.profiles.poll() {
            self.error = e;
        }
        let store = &mut self.profiles;
        if store.pending.is_some() {
            ui.spinner();
            return;
        }
        if store.root.is_none() {
            ui.label(tr("Storage unavailable"));
            return;
        }
        if store.blocked {
            if rows::row(ui, "Retry").clicked() {
                store.submit(None);
            }
            return;
        }
        let mut next = None;
        if rows::row(
            ui,
            if c.original {
                "Return to layout"
            } else {
                "Preview original"
            },
        )
        .clicked()
        {
            c.original = !c.original;
            c.refresh_layout();
        }
        if rows::row(ui, "Reset").clicked() {
            next = Some(UiPatch::default());
        }
        ui.add(
            egui::TextEdit::singleline(&mut store.name)
                .hint_text(tr("Name"))
                .desired_width(ui.available_width()),
        );
        let key = store.name.trim().to_owned();
        if rows::enabled_row(
            ui,
            if store.entries.contains_key(&key) {
                "Overwrite"
            } else {
                "Save profile"
            },
            valid_name(&key),
        )
        .clicked()
        {
            let mut data = store.entries.clone();
            data.insert(key, c.draft.clone());
            store.submit(Some(data));
            return;
        }
        let [import, export] = rows::pair(ui, ("Import JSON", true), ("Export", true));
        if import.clicked() || export.clicked() {
            self.tab = 1;
            self.json = if import.clicked() {
                " ".into()
            } else {
                serde_json::to_string_pretty(&c.draft).unwrap_or_default()
            };
        }
        ui.separator();
        let mut delete = None;
        for (name, p) in &store.entries {
            ui.push_id(name, |ui| {
                if p == &c.draft {
                    ui.colored_label(theme::accent(), name);
                } else {
                    ui.label(name);
                }
                let confirm = store.confirm.as_ref() == Some(name);
                let [apply, remove] = rows::pair(
                    ui,
                    ("Apply", true),
                    (if confirm { "Confirm delete" } else { "Delete" }, true),
                );
                if apply.clicked() {
                    next = Some(p.clone());
                    store.name = name.clone();
                    store.confirm = None;
                }
                if remove.clicked() {
                    if confirm {
                        delete = Some(name.clone());
                    } else {
                        store.confirm = Some(name.clone());
                    }
                }
            });
        }
        if let Some(name) = delete {
            let mut data = store.entries.clone();
            data.remove(&name);
            store.submit(Some(data));
        }
        if let Some(patch) = next {
            self.apply(c, patch);
            self.select(String::new());
        }
    }
}

#[test]
fn profiles_survive_restart_and_failed_writes() {
    let root = tempfile::tempdir().unwrap();
    let mut profiles = Profiles::new();
    profiles.insert("Wide".into(), UiPatch::default());
    update(root.path(), Some(profiles.clone())).unwrap();
    assert_eq!(update(root.path(), None).unwrap(), profiles);
    let mut broken = profiles.clone();
    broken.insert(String::new(), UiPatch::default());
    assert!(update(root.path(), Some(broken)).is_err());
    assert_eq!(update(root.path(), None).unwrap(), profiles);
}
