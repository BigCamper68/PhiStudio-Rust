//! prpr ends all height animations one second after the last timed row.
//! Speed events themselves do not contribute to that global clock.
use phistudio_core::{Beat, ChartDocument, EventType, TrackChanges};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct End {
    beat: Beat,
    bezier: bool,
}
fn end(rows: &Value) -> End {
    let mut end = End {
        beat: Beat::ZERO,
        bezier: false,
    };
    for row in rows.as_array().into_iter().flatten() {
        if let Ok(beat) = Beat::deserialize(&row["endTime"]) {
            end.beat = end.beat.max(beat);
        }
        end.bezier |= row["bezier"].as_u64().is_some_and(|v| v != 0);
    }
    end
}
fn track(line: &Value, kind: EventType) -> End {
    let mut result = End {
        beat: Beat::ZERO,
        bezier: false,
    };
    for layer in line["eventLayers"].as_array().into_iter().flatten() {
        let row = end(&layer[kind.key()]);
        if kind != EventType::Speed {
            result.beat = result.beat.max(row.beat);
        }
        result.bezier |= row.bezier;
    }
    result
}

fn story(line: &Value) -> End {
    use phistudio_core::StoryKind;
    let mut result = End {
        beat: Beat::ZERO,
        bezier: false,
    };
    for kind in StoryKind::ALL {
        let row = end(&line["extended"][kind.key()]);
        if matches!(
            kind,
            StoryKind::ScaleX | StoryKind::ScaleY | StoryKind::Text
        ) {
            result.beat = result.beat.max(row.beat);
        }
        result.bezier |= row.bezier;
    }
    result
}

#[derive(Clone)]
pub(crate) struct TrackEnds {
    events: BTreeMap<(usize, EventType), End>,
    notes: Vec<Beat>,
    extended: Vec<End>,
    pub last: Beat,
    seconds: f64,
}

impl TrackEnds {
    pub fn new(doc: &ChartDocument) -> Self {
        let mut ends = Self {
            events: BTreeMap::new(),
            notes: vec![],
            extended: vec![],
            last: Beat::ZERO,
            seconds: 1.,
        };
        for i in 0..doc.line_count() {
            let line = &doc.as_json()["judgeLineList"][i];
            ends.notes.push(end(&line["notes"]).beat);
            for kind in EventType::ALL {
                ends.events.insert((i, kind), track(line, kind));
            }
            ends.extended.push(story(line));
        }
        ends.refresh(doc);
        ends
    }
    fn refresh(&mut self, doc: &ChartDocument) {
        self.last = self
            .events
            .values()
            .map(|e| e.beat)
            .chain(self.notes.iter().copied())
            .chain(self.extended.iter().map(|e| e.beat))
            .max()
            .unwrap_or(Beat::ZERO);
        self.seconds = doc.tempo().seconds_at(self.last.as_f64()).max(0.) + 1.;
    }

    pub fn updated(&self, doc: &ChartDocument, changes: &TrackChanges) -> Option<Self> {
        let mut next = self.clone();
        let lines = &doc.as_json()["judgeLineList"];
        for &i in &changes.lines {
            let new = story(&lines[i]);
            let old = next.extended.get_mut(i)?;
            if old.bezier || new.bezier {
                return None;
            }
            *old = new;
        }
        for &i in &changes.notes {
            *next.notes.get_mut(i)? = end(&lines[i]["notes"]).beat;
        }
        for (&i, kinds) in &changes.events {
            for &kind in kinds {
                let old = next.events.get_mut(&(i, kind))?;
                let new = track(&lines[i], kind);
                // prpr shares quantized Bezier keys across tracks. Changing the first
                // occurrence can affect other lines, so rebuild the whole map.
                if old.bezier || new.bezier {
                    return None;
                }
                *old = new;
            }
        }
        next.refresh(doc);
        Some(next)
    }
    pub fn speed_bezier(&self, i: usize) -> bool {
        self.events[&(i, EventType::Speed)].bezier
    }
}
#[cfg(test)]
pub(crate) fn native_horizon(document: &ChartDocument) -> f64 {
    TrackEnds::new(document).seconds
}
impl crate::Preview {
    pub fn speed_curve_horizon(&self) -> f64 {
        self.track_ends.seconds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phistudio_core::{Command, Editor, Note, StoryEvent, StoryKind};
    #[test]
    fn horizon_tracks_the_next_longest_row_after_removal_and_undo() {
        let mut editor = Editor::new(ChartDocument::empty("Horizon", 120.).unwrap());
        let mut ends = TrackEnds::new(editor.document());
        let at = Beat::new(12, 0, 1).unwrap();
        let last = Beat::new(20, 0, 1).unwrap();
        editor
            .execute(Command::AddNote {
                line: 0,
                note: Note {
                    start_time: at,
                    end_time: at,
                    ..Default::default()
                },
            })
            .unwrap();
        for (i, want) in [at, last, at, last].into_iter().enumerate() {
            match i {
                1 => assert!(
                    editor
                        .execute(Command::EditStoryboard {
                            line: 0,
                            kind: StoryKind::ScaleY,
                            index: None,
                            event: Some(StoryEvent::new(StoryKind::ScaleY, Beat::ZERO, last))
                        })
                        .unwrap()
                ),
                2 => assert!(editor.undo()),
                3 => assert!(editor.redo()),
                _ => {}
            }
            let changes = editor.track_changes_since(i as u64).unwrap();
            ends = ends.updated(editor.document(), &changes).unwrap();
            assert_eq!(ends.last, want);
            assert_eq!(ends.seconds, native_horizon(editor.document()));
        }
    }
}
