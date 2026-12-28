//! Single-document host for the experimental web editor. All I/O runs on the
//! command worker. The renderer only receives immutable document snapshots.
mod chart;
mod events;
mod meridian;
mod notes;
mod preferences;
mod projects;
pub use projects::Snapshot;
mod selection;
use anyhow::{Context, Result, ensure};
use phistudio_core::{
    Beat, ChartDocument, Command, Editor, Note, NoteId, NoteKind, decode_chart, save_chart,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    incremental: bool,
    view: Option<projects::View>,
    revision: u64,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Action {
    State,
    Configure {
        preferences: Box<preferences::Preferences>,
        active: usize,
    },
    Discard,
    Audio {
        name: String,
    },
    Image {
        name: String,
    },
    Attach,
    Demo,
    Dense,
    Meridian,
    Event(events::Change),
    Tool(selection::Request),
    Manage {
        line: usize,
        grid: i32,
        edit: chart::Edit,
    },
    Blank {
        #[serde(default)]
        media: bool,
        title: String,
        bpm: f64,
    },
    Import,
    Archive {
        name: Option<String>,
    },
    Browse {
        key: String,
    },
    Activate(projects::Origin),
    Pack,
    Open {
        key: String,
    },
    Save,
    Export,
    History {
        cursor: usize,
    },
    Undo,
    Redo,
    Add {
        line: usize,
        beat: f64,
        x: f64,
        kind: NoteKind,
        length: Option<f64>,
        grid: i32,
    },
    Edit(notes::Change),
    Delete {
        line: usize,
        index: usize,
    },
}

pub struct Session {
    pub preferences: preferences::Preferences,
    pub active: usize,
    inputs: projects::Inputs,
    restored: Option<projects::View>,
    checkpoint_warning: Option<String>,
    root: PathBuf,
    project: projects::Project,
    generation: u64,
    packages: Vec<Value>,
    pub editor: Editor,
    pub revision: u64,
    clipboard: selection::Clipboard,
    line_history: std::collections::BTreeMap<u64, (usize, usize)>,
}

pub fn demo() -> Result<ChartDocument> {
    Ok(ChartDocument::parse(include_str!(
        "../../../../assets/charts/phistudio-demo.rpe.json"
    ))?)
}

fn snapped(value: f64, division: i32) -> Result<Beat> {
    ensure!(
        (0.0..=1_000_000.).contains(&value) && (1..=192).contains(&division),
        "Invalid beat"
    );
    Ok(Beat::from_grid(value, division)?)
}

fn check_x(x: f64) -> Result<f64> {
    ensure!(
        x.is_finite() && x.abs() <= 10000.,
        "Invalid horizontal position"
    );
    Ok(x)
}

impl Session {
    pub fn new(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        #[cfg(target_os = "android")]
        {
            let temp = root.join("staging");
            std::fs::create_dir_all(&temp)?;
            tempfile::env::override_temp_dir(&temp)
                .map_err(|_| anyhow::anyhow!("Cannot set private temporary directory"))?;
        }
        for file in ["new.audio", "new.image"] {
            let _ = std::fs::remove_file(root.join(file));
        }
        let mut session = Self {
            preferences: preferences::Preferences::load(root),
            active: 0,
            inputs: Default::default(),
            restored: None,
            checkpoint_warning: None,
            project: Default::default(),
            generation: 0,
            packages: projects::packages(root)?,
            root: root.into(),
            editor: Editor::new(meridian::chart()?),
            revision: 0,
            clipboard: selection::Clipboard::default(),
            line_history: Default::default(),
        };
        if let Err(e) = session.restore() {
            session.checkpoint_warning = Some(format!("Recovery unavailable: {e}"));
        }
        Ok(session)
    }

    fn validate(chart: &ChartDocument) -> Result<()> {
        ensure!(
            (1..=128).contains(&chart.line_count()) && chart.note_count() <= 20000,
            "Alpha supports 1–128 lines and up to 20,000 notes"
        );
        events::check(chart)
    }

    fn replace(&mut self, chart: ChartDocument) -> Result<()> {
        Self::validate(&chart)?;
        self.restored = None;
        self.project = Default::default();
        self.generation += 1;
        self.editor = Editor::new(chart);
        self.line_history.clear();
        self.revision += 1;
        Ok(())
    }

    fn library(&self) -> Result<Vec<String>> {
        let mut keys = Vec::new();
        for entry in std::fs::read_dir(&self.root)? {
            let entry = entry?;
            let key = entry.file_name().to_string_lossy().into_owned();
            if key.starts_with("chart-") && key.ends_with(".json") && entry.file_type()?.is_file() {
                keys.push(key);
            }
        }
        keys.sort_unstable_by(|a, b| b.cmp(a));
        Ok(keys)
    }

    fn save_copy(&mut self) -> Result<()> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let name: String = self
            .editor
            .document()
            .name()
            .chars()
            .take(48)
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let path = self.root.join(format!("chart-{now}-{name}.json"));
        ensure!(!path.exists(), "Try saving again");
        let origin = path.with_extension("origin");
        ensure!(!origin.exists(), "Try saving again");
        if let Some(source) = &self.project.origin {
            std::fs::write(&origin, serde_json::to_vec(source)?)?;
        }
        if let Err(e) = save_chart(self.editor.document(), &path) {
            let _ = std::fs::remove_file(origin);
            return Err(e.into());
        }
        self.editor.mark_saved();
        Ok(())
    }

    fn navigate(&mut self, cursor: usize) -> Result<Option<usize>> {
        ensure!(
            cursor <= self.editor.history_rows().len(),
            "Invalid history position"
        );
        let mut focus = None;
        while self.editor.history_cursor() != cursor {
            let redo = self.editor.history_cursor() < cursor;
            let anchor = self
                .editor
                .action_id(redo)
                .and_then(|id| self.line_history.get(&id));
            let changed = if redo {
                self.editor.redo()
            } else {
                self.editor.undo()
            };
            ensure!(changed, "History action is no longer available");
            if let Some((before, after)) = anchor {
                focus = Some(if redo { *after } else { *before });
            }
        }
        Ok(focus)
    }

    pub fn request(&mut self, raw: &str) -> Result<Value> {
        let msg: Message = serde_json::from_str(raw)?;
        if let Action::Configure {
            preferences,
            active,
        } = msg.action
        {
            let next = preferences.normalized();
            if next != self.preferences {
                next.save(&self.root)?;
                self.preferences = next;
            }
            self.active = active.min(self.editor.document().line_count() - 1);
            return Ok(json!({"configured":true}));
        }
        ensure!(
            matches!(msg.action, Action::State) || msg.revision == self.revision,
            "The chart changed. Refresh before editing."
        );
        let mut selected = None;
        let mut event = None;
        let mut group = None;
        let mut focus = None;
        let old = self.editor.revision();
        let previous = self.revision;
        let incremental = msg.incremental && !matches!(msg.action, Action::State);
        let generation = self.generation;
        let initial = matches!(msg.action, Action::State);
        let saved = matches!(msg.action, Action::Save);
        let discard = matches!(msg.action, Action::Discard);
        match msg.action {
            Action::State => {}
            Action::Configure { .. } => unreachable!(),
            Action::Discard => {
                phistudio_core::clear_recovery(&self.root)?;
                self.replace(meridian::chart()?)?;
            }
            Action::Audio { name } => return self.stage(true, name),
            Action::Image { name } => return self.stage(false, name),
            Action::Attach => self.create_with_media(None)?,
            Action::Blank { title, bpm, media } => {
                ensure!(
                    !title.trim().is_empty() && title.len() <= 180 && (1.0..=1000.).contains(&bpm),
                    "Check the name and BPM"
                );
                let chart = ChartDocument::empty_with_line_defaults(
                    title.trim(),
                    bpm,
                    &self.preferences.editor.line,
                )?;
                if media {
                    self.create_with_media(Some(chart))?;
                } else {
                    self.replace(chart)?;
                }
            }
            Action::Meridian => self.replace(meridian::chart()?)?,
            Action::Event(change) => event = change.apply(&mut self.editor)?,
            Action::Manage { line, grid, edit } => {
                let target =
                    edit.apply(&mut self.editor, line, grid, &self.preferences.editor.line)?;
                if old != self.editor.revision()
                    && let Some(id) = self.editor.action_id(false)
                {
                    self.line_history.insert(id, (line, target));
                    if self.line_history.len() > 512 {
                        self.line_history.pop_first();
                    }
                }
                focus = Some(target);
            }
            Action::Tool(request) => {
                group = Some(selection::project(
                    &request.apply(&mut self.editor, &mut self.clipboard)?,
                ));
            }
            Action::Demo => self.replace(demo()?)?,
            Action::Dense => self.replace(super::web_probe::dense_chart()?.0)?,
            Action::Import => self.replace(
                decode_chart(&std::fs::read_to_string(self.root.join("incoming.json"))?)?.document,
            )?,
            Action::Archive { name } => {
                return Ok(json!({"picker":self.browse(None,name)?,"packages":self.packages}));
            }
            Action::Browse { key } => {
                return Ok(json!({"picker":self.browse(Some(key),None)?,"packages":self.packages}));
            }
            Action::Activate(origin) => self.activate(origin)?,
            Action::Pack => self.export_zip()?,
            Action::Open { key } => {
                ensure!(self.library()?.contains(&key), "Unknown project");
                self.reopen(&self.root.join(key))?;
            }
            Action::Save => self.save_copy()?,
            Action::Export => save_chart(self.editor.document(), &self.root.join("outgoing.json"))?,
            Action::Undo => {
                if self.editor.can_undo() {
                    focus = self.navigate(self.editor.history_cursor() - 1)?;
                }
            }
            Action::Redo => {
                if self.editor.can_redo() {
                    focus = self.navigate(self.editor.history_cursor() + 1)?;
                }
            }
            Action::History { cursor } => focus = self.navigate(cursor)?,
            Action::Delete { line, index } => {
                self.editor
                    .execute(Command::DeleteNote(NoteId { line, index }))?;
            }
            Action::Add {
                line,
                beat,
                x,
                kind,
                length,
                grid,
            } => {
                ensure!(
                    self.editor.document().note_count() < 20000,
                    "Alpha note limit reached"
                );
                let start_time = snapped(beat, grid)?;
                let end_time = if kind == NoteKind::Hold {
                    let duration = snapped(length.unwrap_or(1.), grid)?;
                    ensure!(duration > Beat::ZERO, "Hold must have a positive length");
                    start_time.checked_add(duration)?
                } else {
                    start_time
                };
                let mut note = Note {
                    start_time,
                    end_time,
                    kind,
                    x: check_x(x)?,
                    ..Note::default()
                };
                self.preferences
                    .editor
                    .note
                    .apply_style(&mut note, phistudio_core::NoteCreationPolicy::Regular);
                self.editor.execute(Command::AddNote { line, note })?;
                selected = self.editor.document().as_json()["judgeLineList"][line]["notes"]
                    .as_array()
                    .and_then(|a| a.len().checked_sub(1));
            }
            Action::Edit(change) => selected = Some(change.apply(&mut self.editor)?),
        }
        if self.revision == previous && old != self.editor.revision() {
            self.revision += 1;
        }
        if !discard && (saved || self.revision != previous) {
            let mut view = msg.view.unwrap_or_default();
            if let Some(target) = focus {
                view.line = target;
            }
            self.restored = None;
            self.checkpoint_warning = self
                .checkpoint(view)
                .err()
                .map(|e| format!("Could not update recovery: {e}"));
        }
        let delta = if incremental && generation == self.generation {
            self.delta(old, previous)?
        } else {
            None
        };
        let mut state = self.state(selected, event, group, focus, delta)?;
        if initial {
            state["preferences"] = serde_json::to_value(&self.preferences)?;
        }
        Ok(state)
    }

    /// Keep adjacent note responses proportional to the edit. The original
    /// IDs are array indices, so the client also renumbers the shifted tail.
    fn delta(&self, old: u64, base: u64) -> Result<Option<Value>> {
        use phistudio_core::tools::Track;
        if old == self.editor.revision() {
            return Ok(Some(json!({"base":base})));
        }
        let Some(changes) = self.editor.track_changes_since(old) else {
            return Ok(None);
        };
        let [change] = changes.as_slice() else {
            return Ok(None);
        };
        let doc = self.editor.document();
        Ok(Some(match change.track {
            Track::Notes(line) => {
                let note = if let Some((id, _)) = change.after {
                    Some(notes::project(id, &doc.note(line, id)?))
                } else {
                    None
                };
                json!({"base":base,"line":line,"remove":change.before.map(|(i,_)|i),"note":note})
            }
            // Timing edits may reorder an entire track or create new layers.
            Track::Events(line, _, _) => {
                json!({"base":base,"line":line,"layers":events::layers(doc,line)?})
            }
        }))
    }

    fn state(
        &self,
        selected: Option<usize>,
        event: Option<(usize, usize)>,
        group: Option<Value>,
        focus: Option<usize>,
        delta: Option<Value>,
    ) -> Result<Value> {
        let doc = self.editor.document();
        let tempo: Vec<_> = doc
            .tempo()
            .changes()
            .map(|key| {
                let beat = key.start.as_f64();
                [beat, doc.tempo().seconds_at(beat), key.bpm]
            })
            .collect();
        let mut response = json!({
            "restored":self.restored, "checkpointWarning":self.checkpoint_warning,
            "inputs":self.inputs, "packages":self.packages,"origin":self.project.origin, "generation":self.generation,
            "media":{"music":self.project.options.music,"image":self.project.options.illustration,"offset":self.project.options.music_offset_seconds(doc)},
            "chart":chart::project(&self.editor,&self.project.options),"focus":focus,"title": self.project.options.display_field(doc,"name"), "tempo": tempo, "revision": self.revision,
            "dirty": self.editor.is_dirty(), "undo": self.editor.can_undo(),
            "redo": self.editor.can_redo(), "selected": selected,"event":event,
            "group":group,"clipboard":self.clipboard.summary(),
            "library": self.library().context("Read projects")?
        });
        if let Some(delta) = delta {
            response["delta"] = delta;
        } else {
            let mut lines = Vec::with_capacity(doc.line_count());
            for line in 0..doc.line_count() {
                let notes = doc
                    .iter_notes(line)
                    .map(|(index, n)| notes::project(index, &n))
                    .collect();
                let mut row = json!({"name":doc.as_json()["judgeLineList"][line]["Name"],"properties":doc.line_properties(line).ok(),"layers":events::layers(doc,line)?});
                row["notes"] = Value::Array(notes);
                lines.push(row);
            }
            response["lines"] = Value::Array(lines);
        }
        Ok(response)
    }
}
