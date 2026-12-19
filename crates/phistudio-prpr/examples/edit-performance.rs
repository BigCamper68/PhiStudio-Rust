//! Compare a live edit to a full refresh on an extracted RPE JSON file.
//! Run with a graphics context and pass the chart path followed by optional
//! `--modern`. Requires line 0, a free Alpha slot at beats 1–2 on layer 3,
//! and a chart whose global end beat is at least 2. Add `--edits` to also
//! edit, move, remove, undo and redo the first existing note on that line.
use anyhow::{Context, Result, ensure};
use macroquad::prelude::*;
use phistudio_core::{
    Beat, ChartDocument, Command, Editor, EventType, LineEvent, Note, NoteId, ProjectOptions,
};
use phistudio_prpr::Preview;
use std::time::Instant;

fn main() {
    macroquad::Window::from_config(
        Conf {
            window_title: "Edit performance".into(),
            ..Default::default()
        },
        async {
            if let Err(e) = run().await {
                eprintln!("{e:#}");
                std::process::exit(1);
            }
            std::process::exit(0);
        },
    );
}

async fn run() -> Result<()> {
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let input = std::env::args()
        .nth(1)
        .context("Expected an RPE JSON path")?;
    let doc = ChartDocument::parse(&std::fs::read_to_string(&input)?)?;
    println!(
        "{input} {} notes {} events",
        doc.note_count(),
        doc.event_count()
    );
    let mut editor = Editor::new(doc);
    let options = ProjectOptions {
        use_rpe_170_speed: std::env::args().skip(2).any(|s| s == "--modern"),
        ..Default::default()
    };
    let mut preview = Preview::new(editor.document(), None, &options).await?;
    preview.set_editor_options(&Default::default(), 0)?;
    preview.set_playback(1., false, true)?;
    preview.render(1., preview.target_viewport());
    next_frame().await;
    enum Step {
        Edit(Box<Command>),
        Undo,
        Redo,
    }
    let edit = |command| Step::Edit(Box::new(command));
    let mut steps = vec![
        (
            "note",
            edit(Command::AddNote {
                line: 0,
                note: Note {
                    start_time: Beat::ONE,
                    end_time: Beat::ONE,
                    ..Default::default()
                },
            }),
        ),
        (
            "event",
            edit(Command::AddEvent {
                line: 0,
                layer: 3,
                kind: EventType::Alpha,
                event: LineEvent {
                    start_time: Beat::ONE,
                    end_time: Beat::new(2, 0, 1)?,
                    end: 40.,
                    ..Default::default()
                },
            }),
        ),
    ];
    if std::env::args().skip(2).any(|s| s == "--edits") {
        let id = NoteId { line: 0, index: 0 };
        let mut note = editor.document().note(0, 0)?;
        note.size += 0.1;
        steps.push((
            "value",
            edit(Command::UpdateNote {
                id,
                note: note.clone(),
            }),
        ));
        note.x += 1.;
        steps.push((
            "move",
            edit(Command::UpdateNote {
                id,
                note: note.clone(),
            }),
        ));
        let tick = Beat::new(0, 1, 4)?;
        note.start_time = note.start_time.checked_add(tick)?;
        note.end_time = note.end_time.checked_add(tick)?;
        steps.extend([
            ("retime", edit(Command::UpdateNote { id, note })),
            ("delete", edit(Command::DeleteNote(id))),
            ("undo", Step::Undo),
            ("redo", Step::Redo),
        ]);
    }
    let mut hints = phistudio_prpr::NoteHighlights::default();
    for (label, step) in steps {
        let t = Instant::now();
        ensure!(match step {
            Step::Edit(cmd) => editor.execute(*cmd)?,
            Step::Undo => editor.undo(),
            Step::Redo => editor.redo(),
        });
        let edit = t.elapsed();
        let t = Instant::now();
        let result = preview
            .try_apply_edit(&editor, editor.revision() - 1, &options)
            .await
            .context("full refresh needed")?;
        let update = t.elapsed();
        let t = Instant::now();
        preview.update_highlights(&mut hints);
        preview.set_editor_options(&Default::default(), 0)?;
        let misc = t.elapsed();
        let t = Instant::now();
        preview.set_playback(1., false, false)?;
        preview.render(1., preview.target_viewport());
        let render = t.elapsed();
        let highlights = preview.highlighted_notes();
        for line in 0..editor.document().line_count() {
            for (index, _) in editor.document().iter_notes(line) {
                let id = NoteId { line, index };
                ensure!(
                    hints.contains(&id) == highlights.contains(&id),
                    "incorrect grid highlight"
                );
            }
        }
        println!(
            "{label} {result:?} edit={edit:?} update={update:?} misc={misc:?} render={render:?} highlights={}",
            highlights.len()
        );
        let image = preview.snapshot();
        let last = preview.last_note_beat();
        let t = Instant::now();
        preview
            .replace_chart(editor.document(), None, &options)
            .await?;
        let full = t.elapsed();
        ensure!(last == preview.last_note_beat(), "different last note beat");
        preview.set_editor_options(&Default::default(), 0)?;
        preview.set_playback(1., false, false)?;
        preview.render(1., preview.target_viewport());
        ensure!(
            highlights == preview.highlighted_notes(),
            "different highlights"
        );
        ensure!(image.bytes == preview.snapshot().bytes, "different pixels");
        println!("matched full parse in {full:?}");
        next_frame().await;
    }
    Ok(())
}
