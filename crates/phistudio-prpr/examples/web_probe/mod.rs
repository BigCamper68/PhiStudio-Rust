//! Shared stress fixture. One minute at 150 BPM, four staggered lines.
use anyhow::Result;
use phistudio_core::{Beat, ChartDocument, Note, NoteKind};

pub fn dense_chart() -> Result<(ChartDocument, Vec<i32>)> {
    let mut root = ChartDocument::empty("PhiStudio • Density", 150.)?
        .as_json()
        .clone();
    let mut lines = Vec::new();
    for (lane, kind) in [
        NoteKind::Tap,
        NoteKind::Drag,
        NoteKind::Flick,
        NoteKind::Hold,
    ]
    .into_iter()
    .enumerate()
    {
        let mut line = root["judgeLineList"][0].clone();
        let movement = &mut line["eventLayers"][0]["moveYEvents"][0];
        let y = -135 + lane as i32 * 90;
        movement["start"] = y.into();
        movement["end"] = y.into();
        let mut notes = Vec::with_capacity(600);
        for index in 0..600 {
            // One sixteenth of a beat is 25 ms at 150 BPM.
            let step = index * 4 + lane as i32;
            let start_time = Beat::new(0, step, 16)?;
            let end_time = if kind == NoteKind::Hold {
                Beat::new(0, step + 3, 16)?
            } else {
                start_time
            };
            let column = ((index * 5 + lane as i32 * 3) % 13) - 6;
            notes.push(serde_json::to_value(Note {
                kind,
                start_time,
                end_time,
                x: f64::from(column * 82),
                size: 0.48,
                ..Note::default()
            })?);
        }
        line["numOfNotes"] = notes.len().into();
        line["notes"] = notes.into();
        lines.push(line);
    }
    root["judgeLineList"] = lines.into();
    let chart = ChartDocument::from_value(root)?;
    // Send a compact, sorted projection once. The low two bits select the lane.
    let mut timeline = Vec::with_capacity(chart.note_count());
    for line in 0..chart.line_count() {
        for (_, note) in chart.iter_notes(line) {
            let ms = (note.start_time.as_f64() * 400.).round() as i32;
            timeline.push((ms << 2) | line as i32);
        }
    }
    timeline.sort_unstable();
    Ok((chart, timeline))
}
