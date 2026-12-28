//! Structural chart edits. References, unknown fields and history are owned by the core.
use super::{events, snapped};
use anyhow::{Result, ensure};
use phistudio_core::{
    BpmChange, ChartMetadata, Command, Editor, EventType, GroupAction, LineProperties,
    ProjectOptions,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(tag = "name", rename_all = "camelCase")]
pub(super) enum Edit {
    AddLine {
        title: String,
    },
    AddLines {
        count: usize,
    },
    DuplicateLine,
    DeleteLine,
    MoveLine {
        to: usize,
    },
    Properties {
        properties: LineProperties,
    },
    Metadata {
        metadata: ChartMetadata,
    },
    Bpm {
        index: Option<usize>,
        beat: f64,
        bpm: f64,
    },
    DeleteBpm {
        index: usize,
    },
    AddGroup {
        title: String,
    },
    RenameGroup {
        index: usize,
        title: String,
    },
    DeleteGroup {
        index: usize,
    },
    MoveGroup {
        index: usize,
        to: usize,
    },
    AssignGroup {
        group: usize,
        lines: Vec<usize>,
    },
}

impl Edit {
    pub fn apply(
        self,
        editor: &mut Editor,
        line: usize,
        grid: i32,
        defaults: &phistudio_core::LineCreationDefaults,
    ) -> Result<usize> {
        let doc = editor.document();
        let size = doc.line_count();
        ensure!(line < size, "Unknown judge line");
        let mut focus = line;
        let capacity = |count: usize, extra: usize| -> Result<()> {
            ensure!(
                count > 0 && count <= 128 - size,
                "Alpha supports up to 128 lines"
            );
            ensure!(
                events::count(doc)?.saturating_add(extra) <= events::LIMIT,
                "Alpha event limit reached"
            );
            Ok(())
        };
        use Edit::*;
        let command = match self {
            AddLine { title } => {
                capacity(1, EventType::ALL.len())?;
                ensure!(!title.trim().is_empty(), "Use a line name");
                focus = size;
                Command::AddLine { name: title }
            }
            AddLines { count } => {
                capacity(count, count.saturating_mul(EventType::ALL.len()))?;
                focus = size;
                Command::AddLines { count }
            }
            DuplicateLine => {
                let mut extra = 0;
                for layer in 0..doc.event_layer_count(line).min(4) {
                    for kind in EventType::ALL {
                        extra += doc.event_values(line, layer, kind)?.len();
                    }
                }
                capacity(1, extra)?;
                ensure!(
                    doc.note_count() + doc.iter_notes(line).count() <= 20000,
                    "Alpha note limit reached"
                );
                focus = size;
                Command::DuplicateLine(line)
            }
            DeleteLine => {
                ensure!(size > 1, "Keep one judge line");
                focus = line.min(size - 2);
                Command::DeleteLine(line)
            }
            MoveLine { to } => {
                focus = to;
                Command::MoveLine { from: line, to }
            }
            Properties { properties } => Command::EditLine {
                index: line,
                properties,
            },
            Metadata { metadata } => Command::EditMetadata(metadata),
            Bpm { index, beat, bpm } => {
                // Editing just BPM must not quantize an imported off-grid time.
                let start = match index.and_then(|i| doc.bpm_changes().get(i).copied()) {
                    Some((_, old)) if old.start.as_f64() == beat => old.start,
                    _ => snapped(beat, grid)?,
                };
                let change = BpmChange { start, bpm };
                match index {
                    Some(index) => Command::UpdateBpm { index, change },
                    None => Command::AddBpm(change),
                }
            }
            DeleteBpm { index } => Command::DeleteBpm(index),
            AddGroup { title } => Command::EditGroups(GroupAction::Add(title)),
            RenameGroup { index, title } => {
                Command::EditGroups(GroupAction::Rename { index, name: title })
            }
            DeleteGroup { index } => Command::EditGroups(GroupAction::Delete(index)),
            MoveGroup { index, to } => Command::EditGroups(GroupAction::Move { from: index, to }),
            AssignGroup { group, lines } => {
                Command::EditGroups(GroupAction::Assign { lines, group })
            }
        };
        editor.execute_with_line_defaults(command, defaults)?;
        Ok(focus)
    }
}

pub(super) fn project(editor: &Editor, options: &ProjectOptions) -> Value {
    let doc = editor.document();
    let mut keys = doc.bpm_changes();
    keys.sort_by_key(|(_, change)| change.start);
    json!({
        "metadata":ChartMetadata::read(doc,options),
        "groups":doc.group_names().ok(),
        "keys":keys.into_iter().map(|(index,c)|json!({"index":index,"beat":c.start.as_f64(),"bpm":c.bpm})).collect::<Vec<_>>(),
        "undo":editor.undo_label(),"history":editor.history_rows(),"cursor":editor.history_cursor(),
    })
}
