use super::*;
use phistudio_core::{Beat, EventId, EventType, LineEvent, NoteId};
fn pair() -> (Workbench, Workbench) {
    let (mut h, inv) = room();
    let mut g = join("guest", &inv);
    until(&mut [&mut h, &mut g], |a| {
        a.iter().all(|w| w.multiplayer.peers.len() == 1)
    });
    (h, g)
}
fn sync(h: &mut Workbench, g: &mut Workbench) {
    until(&mut [h, g], |a| {
        a[0].editor.document().as_json() == a[1].editor.document().as_json()
            && a[1].multiplayer.synced == Some(a[1].editor.revision())
    });
}
fn note(x: f64) -> Command {
    Command::AddNote {
        line: 0,
        note: Note {
            x,
            ..Note::default()
        },
    }
}
const ID: NoteId = NoteId { line: 0, index: 0 };
fn setup() -> (Workbench, Workbench) {
    let (mut h, mut g) = pair();
    h.execute(note(12.));
    sync(&mut h, &mut g);
    g.execute(Command::DeleteNote(ID));
    sync(&mut h, &mut g);
    assert_eq!(h.editor.document().note_count(), 0);
    (h, g)
}
#[test]
fn deleter_cycle() {
    let (mut h, mut g) = setup();
    for redo in [false, true, false] {
        g.history_step_now(redo);
        sync(&mut h, &mut g);
        assert_eq!(h.editor.document().note_count(), usize::from(!redo));
    }
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 0);
}
#[test]
fn author_undo_while_missing() {
    let (mut h, mut g) = setup();
    h.history_step_now(false);
    assert!(h.error.is_some());
    assert_eq!(h.editor.document().note_count(), 0);
    assert!(!h.editor.can_redo());
    g.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(h.editor.document().note_count(), 1);
    assert!(h.editor.can_undo());
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 0);
    h.history_step_now(true);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 1);
}
#[test]
fn replace_by_identical() {
    let (mut h, mut g) = setup();
    g.execute(note(12.));
    sync(&mut h, &mut g);
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert!(h.error.is_some());
    assert_eq!(g.editor.document().note_count(), 1);
}
#[test]
fn replace_by_different() {
    let (mut h, mut g) = setup();
    g.execute(note(120.));
    sync(&mut h, &mut g);
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note(0, 0).unwrap().x, 120.);
}
#[test]
fn redo_after_edit() {
    let (mut h, mut g) = setup();
    g.history_step_now(false);
    sync(&mut h, &mut g);
    h.execute(Command::UpdateNote {
        id: ID,
        note: Note {
            x: 130.,
            ..Default::default()
        },
    });
    sync(&mut h, &mut g);
    g.history_step_now(true);
    sync(&mut h, &mut g);
    assert!(g.error.is_some());
    assert_eq!(h.editor.document().note(0, 0).unwrap().x, 130.);
}
#[test]
fn undo_deletion_after_independent_note() {
    let (mut h, mut g) = setup();
    h.execute(note(33.));
    sync(&mut h, &mut g);
    g.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(h.editor.document().note_count(), 2);
    g.history_step_now(true);
    sync(&mut h, &mut g);
    assert_eq!(h.editor.document().note_count(), 1);
    assert_eq!(h.editor.document().note(0, 0).unwrap().x, 33.);
}
#[test]
fn event_cycle() {
    let (mut h, mut g) = pair();
    let kind = EventType::MoveX;
    let count = |app: &Workbench| app.editor.document().events(0, 0, kind).unwrap().len();
    let n = count(&h);
    g.execute(Command::AddEvent {
        line: 0,
        layer: 0,
        kind,
        event: LineEvent {
            start_time: Beat::new(4, 0, 1).unwrap(),
            end_time: Beat::new(5, 0, 1).unwrap(),
            ..Default::default()
        },
    });
    sync(&mut h, &mut g);
    assert_eq!(count(&h), n + 1);
    h.execute(Command::DeleteEvent(EventId {
        line: 0,
        layer: 0,
        kind,
        index: n,
    }));
    sync(&mut h, &mut g);
    assert_eq!(count(&g), n);
    for redo in [false, true] {
        h.history_step_now(redo);
        sync(&mut h, &mut g);
        assert_eq!(count(&g), n + usize::from(!redo));
    }
}

#[test]
fn same_frame_replacement_syncs_even_when_json_is_unchanged() {
    let (mut h, mut g) = pair();
    h.execute(note(12.));
    sync(&mut h, &mut g);
    let revision = h.editor.revision();
    g.execute(Command::DeleteNote(ID));
    g.execute(note(12.));
    sync(&mut h, &mut g);
    assert!(h.editor.revision() > revision);
    h.history_step_now(false);
    assert!(h.editor.history_waiting(0));
    assert_eq!(h.editor.document().note_count(), 1);
    // Two coalesced Undos return the original, again with identical JSON.
    g.history_step_now(false);
    g.history_step_now(false);
    sync(&mut h, &mut g);
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 0);
}

#[test]
fn duplicate_notes_survive_earlier_deletions_and_repeated_history_navigation() {
    let (mut h, mut g) = pair();
    h.execute(note(12.));
    sync(&mut h, &mut g);
    g.execute(note(12.));
    sync(&mut h, &mut g);
    g.execute(Command::DeleteNote(ID));
    sync(&mut h, &mut g);
    h.history_step_now(false);
    assert!(h.editor.history_waiting(0));
    g.history_step_now(false);
    sync(&mut h, &mut g);
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 1);
    g.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(h.editor.document().note_count(), 0);
}

#[test]
fn identical_event_replacement_from_host_cannot_be_undone_by_guest() {
    let (mut h, mut g) = pair();
    let kind = EventType::MoveX;
    let count = |app: &Workbench| app.editor.document().events(0, 0, kind).unwrap().len();
    let index = count(&h);
    let event = Command::AddEvent {
        line: 0,
        layer: 0,
        kind,
        event: LineEvent {
            start_time: Beat::new(4, 0, 1).unwrap(),
            end_time: Beat::new(5, 0, 1).unwrap(),
            ..Default::default()
        },
    };
    g.execute(event.clone());
    sync(&mut h, &mut g);
    let rev = g.editor.revision();
    h.execute(Command::DeleteEvent(EventId {
        line: 0,
        layer: 0,
        kind,
        index,
    }));
    h.execute(event);
    until(&mut [&mut h, &mut g], |a| a[1].editor.revision() > rev);
    g.history_step_now(false);
    assert!(g.editor.history_waiting(0));
    assert_eq!(count(&g), index + 1);
    let rev = g.editor.revision();
    h.history_step_now(false);
    h.history_step_now(false);
    until(&mut [&mut h, &mut g], |a| a[1].editor.revision() > rev);
    g.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(count(&h), index);
}

#[test]
fn waiting_batch_is_atomic_and_older_undo_stays_available() {
    let (mut h, mut g) = pair();
    h.execute(note(1.));
    h.editor
        .execute_batch("Pair", vec![note(2.), note(3.)])
        .unwrap();
    sync(&mut h, &mut g);
    g.execute(Command::DeleteNote(NoteId { line: 0, index: 1 }));
    sync(&mut h, &mut g);
    h.history_step_now(false);
    assert!(h.editor.history_waiting(1));
    assert_eq!(h.editor.document().note_count(), 2);
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note(0, 0).unwrap().x, 3.);
    g.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(h.editor.document().note_count(), 2);
    h.history_step_now(true);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 3);
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 1);
    assert_eq!(g.editor.document().note(0, 0).unwrap().x, 1.);
    h.history_step_now(false);
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 0);
}

#[test]
fn rejected_bulk_removal_can_return_to_room_without_disconnect() {
    let (mut h, mut g) = pair();
    h.options.presence.deletion_limit = 1;
    h.execute(note(0.));
    sync(&mut h, &mut g);
    g.execute(Command::DeleteNote(ID));
    until(&mut [&mut h, &mut g], |a| {
        !a[0].multiplayer.reviews.is_empty()
    });
    assert_eq!(h.editor.document().note_count(), 1);
    h.multiplayer
        .reviews
        .pop_front()
        .unwrap()
        .2
        .send(false)
        .unwrap();
    until(&mut [&mut h, &mut g], |a| {
        a[1].multiplayer.conflict.is_some()
    });
    g.multiplayer
        .conflict
        .take()
        .unwrap()
        .send(g.editor.revision())
        .unwrap();
    sync(&mut h, &mut g);
    assert_eq!(g.editor.document().note_count(), 1);
}
