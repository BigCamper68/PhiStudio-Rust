//! Editable reproduction of the workspace study's example passage.
use anyhow::Result;
use phistudio_core::{Beat, ChartDocument, LineEvent, Note, NoteKind};
use serde_json::json;

pub(super) fn chart() -> Result<ChartDocument> {
    let mut root = ChartDocument::empty("Meridian", 140.)?.as_json().clone();
    let line = &mut root["judgeLineList"][0];
    line["Name"] = json!("Melody");
    let mut notes = Vec::new();
    use NoteKind::*;
    for (beat, x, kind) in [
        (41., 310., Drag),
        (41.5, 310., Drag),
        (42., -257., Tap),
        (42., 391., Hold),
        (42.5, -243., Drag),
        (43., -230., Drag),
        (43.5, -216., Flick),
        (44., -189., Tap),
        (44.5, -149., Drag),
        (45., -108., Drag),
        (45.5, -68., Drag),
        (46., -14., Tap),
        (46., -419., Hold),
        (46.5, 41., Drag),
        (47., 95., Drag),
        (47.5, 149., Flick),
        (48., 203., Tap),
        (48.5, 432., Drag),
    ] {
        let start_time = Beat::from_grid(beat, 4)?;
        let end_time = if kind == Hold {
            Beat::from_grid(beat + 1.5, 4)?
        } else {
            start_time
        };
        notes.push(Note {
            start_time,
            end_time,
            kind,
            x,
            ..Note::default()
        });
    }
    line["numOfNotes"] = json!(notes.len());
    line["notes"] = json!(notes);
    let layer = &mut line["eventLayers"][0];
    for (key, events) in [
        (
            "moveXEvents",
            vec![
                (0., 40., 0., 0.),
                (40., 42., 0., -160.),
                (42., 46., -160., 0.),
                (46., 49., 0., 115.),
            ],
        ),
        (
            "moveYEvents",
            vec![
                (0., 40., 0., 0.),
                (40., 44., 0., -210.),
                (44., 49., -210., 100.),
            ],
        ),
        (
            "rotateEvents",
            vec![(0., 44., 0., 0.), (44., 46., 0., 30.), (46., 49., 30., 0.)],
        ),
        (
            "alphaEvents",
            vec![
                (0., 41., 255., 255.),
                (41., 47.5, 255., 255.),
                (47.5, 49., 255., 150.),
            ],
        ),
        (
            "speedEvents",
            vec![(0., 43.5, 1.5, 1.5), (43.5, 49., 2., 2.)],
        ),
    ] {
        let mut track = Vec::new();
        for (a, b, start, end) in events {
            track.push(LineEvent {
                start_time: Beat::from_grid(a, 4)?,
                end_time: Beat::from_grid(b, 4)?,
                start,
                end,
                easing_type: if start == end { 1 } else { 7 },
                ..LineEvent::default()
            });
        }
        layer[key] = json!(track);
    }
    ChartDocument::from_value(root).map_err(Into::into)
}
