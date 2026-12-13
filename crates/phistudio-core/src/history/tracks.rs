//! Describe one adjacent local revision for incremental readers. Unknown or
//! nonlocal changes must invalidate the entire projection.
use super::{Delta, Editor, EventType};
use crate::advanced::AdvancedDelta;
use crate::{array_edit::Segment, authoring::AuthoringDelta, note_extras::ExtraDelta};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug)]
pub struct TrackChanges {
    /// Line headers, control curves and extended Storyboard tracks.
    pub lines: BTreeSet<usize>,
    pub notes: BTreeSet<usize>,
    pub events: BTreeMap<usize, BTreeSet<EventType>>,
}

impl Editor {
    pub fn track_changes_since(&self, revision: u64) -> Option<TrackChanges> {
        let (current, index) = self.local_change?;
        if current != self.revision || revision.checked_add(1)? != current {
            return None;
        }
        let mut changes = TrackChanges::default();
        changes.collect(&self.history.get(index)?.delta)?;
        Some(changes)
    }
}

impl TrackChanges {
    fn array(&mut self, path: &[Segment]) -> Option<()> {
        use Segment::{Field, Index};
        match path {
            [
                Field("judgeLineList"),
                Index(line),
                Field("extended"),
                Field(_),
            ] => {
                self.lines.insert(*line);
            }
            [Field("judgeLineList"), Index(line), Field("notes")] => {
                self.notes.insert(*line);
            }
            [
                Field("judgeLineList"),
                Index(line),
                Field("eventLayers"),
                Index(_),
                Field(key),
            ] => {
                let kind = EventType::ALL.into_iter().find(|k| k.key() == *key)?;
                self.events.entry(*line).or_default().insert(kind);
            }
            _ => return None,
        }
        Some(())
    }

    fn collect(&mut self, delta: &Delta) -> Option<()> {
        match delta {
            Delta::Note { id, .. } => {
                self.notes.insert(id.line);
            }
            Delta::Extras(ExtraDelta::Sounds(fields)) => {
                self.notes.extend(fields.iter().map(|(id, _)| id.line));
            }
            Delta::Authoring(AuthoringDelta::Array {
                edit, tempo: None, ..
            }) => self.array(&edit.path)?,
            Delta::Advanced(AdvancedDelta::Story(edit)) => self.array(&edit.path)?,
            Delta::Advanced(AdvancedDelta::StoryBatch(edits)) => {
                for edit in edits {
                    self.array(&edit.path)?;
                }
            }
            Delta::Authoring(AuthoringDelta::Properties { line, fields }) => {
                // These fields can change the number and order of native visual lines.
                if fields
                    .iter()
                    .any(|f| matches!(f.key.as_str(), "anchor" | "zOrder" | "attachUI" | "Texture"))
                {
                    return None;
                }
                self.lines.insert(*line);
            }
            Delta::LineName { index: line, .. }
            | Delta::Extras(ExtraDelta::Control { line, .. }) => {
                self.lines.insert(*line);
            }
            Delta::Tools(tool) => {
                for edit in &tool.arrays {
                    self.array(&edit.path)?;
                }
            }
            Delta::Group(group) => {
                for item in group {
                    self.collect(item)?;
                }
            }
            Delta::Noise(crate::noise_fields::Delta::Array {
                version: Some(_), ..
            }) => return None,
            Delta::Shader(_) | Delta::Noise(_) => {}
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChartDocument, Command, LineEvent, Note, tools};

    #[test]
    fn adjacent_transactions_follow_undo_redo_and_reject_missed_or_structural_revisions() {
        let mut editor = Editor::new(ChartDocument::empty("Tracks", 120.).unwrap());
        let add = Command::AddNote {
            line: 0,
            note: Note::default(),
        };
        editor
            .execute_batch(
                "Mixed edit",
                vec![
                    add.clone(),
                    Command::AddEvent {
                        line: 0,
                        layer: 1,
                        kind: EventType::MoveY,
                        event: LineEvent::default(),
                    },
                ],
            )
            .unwrap();
        for revision in 0..3 {
            match revision {
                1 => assert!(editor.undo()),
                2 => assert!(editor.redo()),
                _ => {}
            }
            let changes = editor.track_changes_since(revision).unwrap();
            assert_eq!(changes.notes, BTreeSet::from([0]));
            assert_eq!(changes.events[&0], BTreeSet::from([EventType::MoveY]));
        }
        assert!(editor.track_changes_since(1).is_none());
        let selection = tools::Selection {
            notes: vec![crate::NoteId { line: 0, index: 0 }],
            events: vec![],
        };
        tools::delete(editor.document(), &selection)
            .unwrap()
            .apply(&mut editor)
            .unwrap();
        assert_eq!(
            editor.track_changes_since(3).unwrap().notes,
            BTreeSet::from([0])
        );
        editor
            .execute(Command::AddLine {
                name: "Second".into(),
            })
            .unwrap();
        assert!(editor.track_changes_since(4).is_none());
        assert!(editor.undo());
        assert!(editor.track_changes_since(5).is_none());
        editor.execute(add).unwrap();
        assert!(editor.track_changes_since(6).is_some());
    }
}
