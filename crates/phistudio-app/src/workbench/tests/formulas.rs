use super::*;
use egui::{Context, Event, Key, Modifiers, RawInput, Rect, pos2, vec2};
fn key(key: Key) -> Event {
    Event::Key {
        physical_key: None,
        key,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}
#[test]
fn note_property_formula_uses_the_existing_sparse_undo_and_redo() {
    use crate::workbench::Workbench;
    use phistudio_core::{ChartDocument, Command, Note, NoteId};
    let mut app = Workbench::new(ChartDocument::empty("Expressions", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    app.select(Some(NoteId { line: 0, index: 0 }));
    app.editor.mark_saved();
    let before = app.editor.document().as_json().clone();
    let ctx = Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    ctx.set_global_style(crate::theme::style());
    let render = |app: &mut Workbench, events| {
        crate::gui::run_headless(
            ctx.clone(),
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(450., 1000.))),
                ..Default::default()
            },
            |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins().show(root, |ui| app.properties(ui))
                });
            },
        )
    };
    let output = render(&mut app, vec![]);
    // Position X and Y offset both display zero. Match the row by its text
    // bounds so different label and numeric font metrics do not affect the click.
    let text_rects = |value: &'static str| {
        output.shapes.iter().filter_map(move |s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == value => {
                Some(Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
    };
    let label = text_rects("Position X").next().expect("Position X label");
    let field = text_rects("0")
        .find(|r| r.left() >= label.right() && r.y_range().intersects(label.y_range()))
        .expect("Position X value")
        .center();
    for pressed in [true, false] {
        render(
            &mut app,
            vec![
                Event::PointerMoved(field),
                Event::PointerButton {
                    pos: field,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    render(&mut app, vec![]);
    let id = ctx.memory(|m| m.focused()).unwrap();
    let mut state = egui::TextEdit::load_state(&ctx, id).unwrap();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(100),
        )));
    state.store(&ctx, id);
    render(&mut app, vec![Event::Text("675/2".into())]);
    assert_eq!(
        app.editor.document().as_json(),
        &before,
        "Typing must not edit the chart"
    );
    render(&mut app, vec![key(Key::Enter)]);
    assert_eq!(app.editor.document().note(0, 0).unwrap().x, 337.5);
    let after = app.editor.document().as_json().clone();
    app.editor.undo();
    assert_eq!(app.editor.document().as_json(), &before);
    app.editor.redo();
    assert_eq!(app.editor.document().as_json(), &after);
}
