//! Single-document host for the experimental web editor. All I/O runs on the
//! command worker. The renderer only receives immutable document snapshots.
mod events;
mod meridian;
use anyhow::{Context, Result, ensure};
use phistudio_core::{
    Beat, ChartDocument, Command, Editor, Note, NoteId, NoteKind, load_chart, save_chart,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Message {
    revision: u64,
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Action {
    State,
    Demo,
    Dense,
    Meridian,
    Event(events::Change),
    Mirror {
        line: usize,
        indices: Vec<usize>,
    },
    Erase {
        line: usize,
        indices: Vec<usize>,
    },
    Blank {
        title: String,
        bpm: f64,
    },
    Import,
    Open {
        key: String,
    },
    Save,
    Export,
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
    Edit {
        line: usize,
        index: usize,
        beat: Option<f64>,
        grid: Option<i32>,
        x: Option<f64>,
        kind: Option<NoteKind>,
        above: Option<u8>,
        anchor_end: Option<bool>,
        length: Option<f64>,
    },
    Delete {
        line: usize,
        index: usize,
    },
}

pub struct Session {
    root: PathBuf,
    pub editor: Editor,
    pub revision: u64,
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
        Ok(Self {
            root: root.into(),
            editor: Editor::new(meridian::chart()?),
            revision: 0,
        })
    }

    fn replace(&mut self, chart: ChartDocument) -> Result<()> {
        ensure!(
            (1..=128).contains(&chart.line_count()) && chart.note_count() <= 20000,
            "Alpha supports 1–128 lines and up to 20,000 notes"
        );
        events::check(&chart)?;
        self.editor = Editor::new(chart);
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
        save_chart(self.editor.document(), &path)?;
        self.editor.mark_saved();
        Ok(())
    }

    pub fn request(&mut self, raw: &str) -> Result<Value> {
        let msg: Message = serde_json::from_str(raw)?;
        ensure!(
            matches!(msg.action, Action::State) || msg.revision == self.revision,
            "The chart changed. Refresh before editing."
        );
        let mut selected = None;
        let mut event = None;
        let old = self.editor.revision();
        let previous = self.revision;
        match msg.action {
            Action::State => {}
            Action::Blank { title, bpm } => {
                ensure!(
                    !title.trim().is_empty() && title.len() <= 180 && (1.0..=1000.).contains(&bpm),
                    "Check the name and BPM"
                );
                self.replace(ChartDocument::empty(title.trim(), bpm)?)?;
            }
            Action::Meridian => self.replace(meridian::chart()?)?,
            Action::Event(change) => event = change.apply(&mut self.editor)?,
            Action::Mirror { line, mut indices } => {
                indices.sort_unstable();
                indices.dedup();
                let mut commands = Vec::with_capacity(indices.len());
                for index in indices {
                    let mut note = self.editor.document().note(line, index)?;
                    note.x = -note.x;
                    commands.push(Command::UpdateNote {
                        id: NoteId { line, index },
                        note,
                    });
                }
                self.editor.execute_batch("Mirror notes", commands)?;
            }
            Action::Erase { line, mut indices } => {
                indices.sort_unstable();
                indices.dedup();
                let commands = indices
                    .into_iter()
                    .rev()
                    .map(|index| Command::DeleteNote(NoteId { line, index }))
                    .collect();
                self.editor.execute_batch("Erase notes", commands)?;
            }
            Action::Demo => self.replace(demo()?)?,
            Action::Dense => self.replace(super::web_probe::dense_chart()?.0)?,
            Action::Import => self.replace(load_chart(&self.root.join("incoming.json"))?)?,
            Action::Open { key } => {
                ensure!(self.library()?.contains(&key), "Unknown project");
                self.replace(load_chart(&self.root.join(key))?)?;
            }
            Action::Save => self.save_copy()?,
            Action::Export => save_chart(self.editor.document(), &self.root.join("outgoing.json"))?,
            Action::Undo => {
                self.editor.undo();
            }
            Action::Redo => {
                self.editor.redo();
            }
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
                    start_time.checked_add(snapped(length.unwrap_or(1.), grid)?)?
                } else {
                    start_time
                };
                let note = Note {
                    start_time,
                    end_time,
                    kind,
                    x: check_x(x)?,
                    ..Note::default()
                };
                self.editor.execute(Command::AddNote { line, note })?;
                selected = self
                    .editor
                    .document()
                    .iter_notes(line)
                    .last()
                    .map(|(i, _)| i);
            }
            Action::Edit {
                line,
                index,
                beat,
                grid,
                x,
                kind,
                above,
                anchor_end,
                length,
            } => {
                let mut note = self.editor.document().note(line, index)?;
                if let Some(x) = x {
                    note.x = check_x(x)?;
                }
                if let Some(side) = above {
                    ensure!(matches!(side, 1 | 2), "Invalid side");
                    note.above = side;
                }
                if anchor_end == Some(true) {
                    // Preserve the original rational endpoint even when the snap grid changes.
                    ensure!(
                        note.kind == NoteKind::Hold && length.is_none() && kind.is_none(),
                        "Expected a hold"
                    );
                    let start = snapped(beat.context("Missing start beat")?, grid.unwrap_or(192))?;
                    ensure!(start < note.end_time, "Hold must have a positive length");
                    note.start_time = start;
                } else if beat.is_some() || kind.is_some() || length.is_some() {
                    let duration = if let Some(len) = length {
                        let value = snapped(len, grid.unwrap_or(192))?;
                        ensure!(value > Beat::ZERO, "Hold must have a positive length");
                        value
                    } else if note.kind == NoteKind::Hold {
                        note.end_time.checked_sub(note.start_time)?
                    } else {
                        Beat::ONE
                    };
                    if let Some(beat) = beat {
                        note.start_time = snapped(beat, grid.unwrap_or(192))?;
                    }
                    if let Some(kind) = kind {
                        note.kind = kind;
                    }
                    note.end_time = if note.kind == NoteKind::Hold {
                        note.start_time.checked_add(duration)?
                    } else {
                        note.start_time
                    };
                }
                self.editor.execute(Command::UpdateNote {
                    id: NoteId { line, index },
                    note,
                })?;
                selected = Some(index);
            }
        }
        if self.revision == previous && old != self.editor.revision() {
            self.revision += 1;
        }
        self.state(selected, event)
    }

    fn state(&self, selected: Option<usize>, event: Option<(usize, usize)>) -> Result<Value> {
        let doc = self.editor.document();
        let tempo: Vec<_> = doc
            .tempo()
            .changes()
            .map(|key| {
                let beat = key.start.as_f64();
                [beat, doc.tempo().seconds_at(beat), key.bpm]
            })
            .collect();
        let mut lines = Vec::with_capacity(doc.line_count());
        for line in 0..doc.line_count() {
            let notes: Vec<_> = doc
                .iter_notes(line)
                .map(|(index, n)| {
                    json!({
                        "id": index, "kind": n.kind, "x": n.x, "above": n.above,
                        "beat": n.start_time.as_f64(), "end": n.end_time.as_f64()
                    })
                })
                .collect();
            let name = &doc.as_json()["judgeLineList"][line]["Name"];
            lines.push(json!({"name": name, "notes": notes, "layers":events::layers(doc,line)?}));
        }
        Ok(json!({
            "title": doc.name(), "tempo": tempo, "lines": lines, "revision": self.revision,
            "dirty": self.editor.is_dirty(), "undo": self.editor.can_undo(),
            "redo": self.editor.can_redo(), "selected": selected,"event":event,
            "library": self.library().context("Read projects")?
        }))
    }
}
