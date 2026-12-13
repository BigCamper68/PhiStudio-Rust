//! Time editor transactions and native Preview synchronization without vsync.
use phistudio_core::{
    Beat, ChartDocument, Command, Editor, EventId, EventType, LineEvent, Note, NoteId,
    ProjectOptions, StoryEvent, StoryKind,
};
use phistudio_prpr::Preview;
use serde_json::json;
use std::time::Instant;

fn main() {
    macroquad::Window::new("Edit performance", async {
        if let Err(error) = run().await {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        std::process::exit(0);
    });
}

async fn run() -> anyhow::Result<()> {
    let mut root = ChartDocument::empty("Edit performance", 120.)?
        .as_json()
        .clone();
    let mut line = root["judgeLineList"][0].take();
    let rows = (0..1000)
        .map(|i| json!({"startTime":[i,0,1],"endTime":[i+1,0,1],"start":0,"end":10,"easingType":1}))
        .collect::<Vec<_>>();
    line["eventLayers"][0]["moveXEvents"] = rows.into();
    line["notes"] = (0..45)
        .map(|i| {
            let mut note = json!(Note::default());
            note["startTime"] = json!([i, 0, 1]);
            note["endTime"] = json!([i, 0, 1]);
            note
        })
        .collect::<Vec<_>>()
        .into();
    root["judgeLineList"] = vec![line; 40].into();
    let mut editor = Editor::new(ChartDocument::from_value(root)?);
    let options = ProjectOptions::default();
    println!(
        "{} events, {} notes",
        editor.document().event_count(),
        editor.document().note_count()
    );
    let mut preview = Preview::new(editor.document(), None, &options).await?;
    let mut reference = Preview::new(editor.document(), None, &options).await?;
    let id = EventId {
        line: 1,
        layer: 0,
        kind: EventType::MoveX,
        index: 5,
    };
    let mut event = editor.document().event(id)?;
    event.end = 100.;
    let note = NoteId { line: 0, index: 0 };
    let mut properties = editor.document().line_properties(2)?;
    properties.father = 1;
    properties.rotate_with_father = true;
    let speed_id = EventId {
        kind: EventType::Speed,
        index: 0,
        ..id
    };
    let mut speed = editor.document().event(speed_id)?;
    speed.end = 6.;
    for (name, cmd) in [
        (
            "insert note",
            Command::AddNote {
                line: 0,
                note: Note::default(),
            },
        ),
        ("edit event", Command::UpdateEvent { id, event }),
        ("delete note", Command::DeleteNote(note)),
        ("delete event", Command::DeleteEvent(id)),
        (
            "insert event",
            Command::AddEvent {
                line: 1,
                layer: 0,
                kind: id.kind,
                event: LineEvent {
                    start_time: Beat::new(5, 0, 1)?,
                    end_time: Beat::new(6, 0, 1)?,
                    end: 30.,
                    ..Default::default()
                },
            },
        ),
        (
            "edit note",
            Command::UpdateNote {
                id: note,
                note: Note {
                    x: 100.,
                    start_time: Beat::new(2, 1, 2)?,
                    end_time: Beat::new(2, 1, 2)?,
                    ..Default::default()
                },
            },
        ),
        (
            "change speed",
            Command::UpdateEvent {
                id: speed_id,
                event: speed,
            },
        ),
        (
            "change parent",
            Command::EditLine {
                index: 2,
                properties,
            },
        ),
        (
            "insert storyboard",
            Command::EditStoryboard {
                line: 1,
                kind: StoryKind::ScaleX,
                index: None,
                event: Some(StoryEvent {
                    end: json!(1.5),
                    ..StoryEvent::default()
                }),
            },
        ),
        (
            "extend chart",
            Command::AddNote {
                line: 2,
                note: Note {
                    start_time: Beat::new(1100, 0, 1)?,
                    end_time: Beat::new(1100, 0, 1)?,
                    ..Default::default()
                },
            },
        ),
    ] {
        let start = Instant::now();
        anyhow::ensure!(editor.execute(cmd)?);
        let edited = Instant::now();
        preview
            .sync_editor(&editor, Some(editor.revision() - 1), None, &options)
            .await?;
        let highlights = preview.highlighted_notes();
        let full = Instant::now();
        reference
            .replace_chart(editor.document(), None, &options)
            .await?;
        anyhow::ensure!(highlights == reference.highlighted_notes());
        println!(
            "{name}: edit {:?}, incremental {:?}, full {:?}",
            edited - start,
            full - edited,
            full.elapsed()
        );
        compare(&mut preview, &mut reference)?;
    }
    for redo in [false, false, false, true, true, true] {
        anyhow::ensure!(if redo { editor.redo() } else { editor.undo() });
        preview
            .sync_editor(&editor, Some(editor.revision() - 1), None, &options)
            .await?;
        reference
            .replace_chart(editor.document(), None, &options)
            .await?;
        compare(&mut preview, &mut reference)?;
    }
    println!("Native samples and history agree");
    Ok(())
}

fn compare(a: &mut Preview, b: &mut Preview) -> anyhow::Result<()> {
    anyhow::ensure!(
        a.highlighted_notes() == b.highlighted_notes()
            && a.speed_curve_horizon() == b.speed_curve_horizon()
            && a.note_count() == b.note_count()
    );
    let times = [0., 0.75, 2.75, 4., 501.];
    for line in 0..3 {
        anyhow::ensure!(a.sample_line_trace(line, &times)? == b.sample_line_trace(line, &times)?);
        for index in [0, 4, 30] {
            let id = NoteId { line, index };
            anyhow::ensure!(
                a.sample_note_trace(id, None, &times)? == b.sample_note_trace(id, None, &times)?
            );
        }
    }
    Ok(())
}
