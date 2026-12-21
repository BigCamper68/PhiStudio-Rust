use super::*;
use phistudio_core::{Command, LineEvent, Note, NoteKind, tools};

fn full(doc: &ChartDocument, modern: bool) -> Chart {
    let source = compatibility::render_source(doc).unwrap();
    let mut fs = assets::ChartAssets::new(None).unwrap();
    pollster::block_on(prpr::parse::parse_rpe(
        &source,
        &mut fs,
        ChartExtra::default(),
        modern,
    ))
    .unwrap()
}

fn fixture() -> Editor {
    let mut root = ChartDocument::empty("Layers", 120.)
        .unwrap()
        .as_json()
        .clone();
    root["META"]["RPEVersion"] = json!(170);
    root["BPMList"] = json!([{"startTime":[4,0,1],"bpm":84.},{"startTime":[0,0,1],"bpm":120.}]);
    let mut other = root["judgeLineList"][0].clone();
    other["eventLayers"][0]["alphaEvents"][0]["endTime"] = json!([24, 0, 1]);
    root["judgeLineList"].as_array_mut().unwrap().push(other);
    Editor::new(ChartDocument::from_value(root).unwrap())
}

#[test]
fn native_layer_edits_match_full_parse_for_linked_insert_undo_and_redo() {
    let mut editor = fixture();
    let mut chart = full(editor.document(), false);
    for step in 0..4 {
        let revision = editor.revision();
        match step {
            0 | 1 => {
                let start = if step == 0 { 7 } else { 2 };
                let event = LineEvent {
                    start_time: Beat::new(start, 0, 1).unwrap(),
                    end_time: Beat::new(start + 2, 0, 1).unwrap(),
                    start: 20.,
                    end: 200.,
                    easing_type: 4,
                    ..Default::default()
                };
                tools::create_event(editor.document(), 0, 2, EventType::MoveX, event, true)
                    .unwrap()
                    .apply_linked(&mut editor)
                    .unwrap();
            }
            2 => assert!(editor.undo()),
            _ => assert!(editor.redo()),
        }
        let doc = editor.document();
        let mut reference = full(doc, false);
        let changes = editor.track_changes_since(revision).unwrap();
        assert_eq!(changes.len(), 2);
        for change in changes {
            let Track::Events(line, _, kind) = change.track else {
                panic!()
            };
            assert_eq!(
                touches_terminal(&change, Beat::new(24, 0, 1).unwrap()),
                Some(false)
            );
            let anim = channel(&mut chart.lines[line], kind);
            anim.set_time(1.5);
            pollster::block_on(edit_channel(
                doc,
                &doc.as_json()["judgeLineList"][line]["eventLayers"],
                kind,
                &[&change],
                anim,
            ))
            .unwrap();
            let expected = channel(&mut reference.lines[line], kind);
            for t in [1.5, 0., 0.9, 1.25, 2., 4.7, 8.] {
                anim.set_time(t);
                expected.set_time(t);
                assert_eq!(anim.now(), expected.now());
            }
        }
    }
    assert!(editor.track_changes_since(0).is_none());
    editor
        .execute(Command::RenameLine {
            line: 0,
            name: "New".into(),
        })
        .unwrap();
    assert!(editor.track_changes_since(editor.revision() - 1).is_none());
}

#[test]
fn projection_preserves_global_clock_hold_heights_and_cross_line_hints() {
    let mut editor = fixture();
    for line in 0..2 {
        editor
            .execute(Command::AddNote {
                line,
                note: Note {
                    kind: NoteKind::Hold,
                    start_time: Beat::new(3, 0, 1).unwrap(),
                    end_time: Beat::new(8, 0, 1).unwrap(),
                    is_fake: line as u8,
                    ..Default::default()
                },
            })
            .unwrap();
    }
    editor
        .execute(Command::AddEvent {
            line: 0,
            layer: 1,
            kind: EventType::Speed,
            event: LineEvent {
                start: 2.,
                end: 8.,
                easing_type: 4,
                bezier: 1,
                bezier_points: [0.2, 0.1, 0.8, 0.6],
                end_time: Beat::new(4, 0, 1).unwrap(),
                ..Default::default()
            },
        })
        .unwrap();
    let doc = editor.document();
    let terminal = speed_curve::clock::NativeClock::new(doc).terminal;
    let change = editor.track_changes_since(editor.revision() - 1).unwrap();
    // Speed Beziers are independent of the visual tween map.
    assert_eq!(touches_terminal(&change[0], terminal), Some(false));
    let mut keys = None;
    VisualBeziers::check(&mut keys, doc, &change).unwrap();
    assert!(keys.is_none());
    for modern in [false, true] {
        let mut chart = full(doc, modern);
        let mut line = pollster::block_on(parse_notes(
            doc,
            0,
            terminal,
            modern,
            &doc.as_json()["judgeLineList"][0]["notes"],
        ))
        .unwrap();
        assert_eq!(line.notes[0].height, chart.lines[0].notes[0].height);
        let hold_end = |l: &JudgeLine| match l.notes[0].kind {
            prpr::core::NoteKind::Hold {
                end_time,
                end_height,
            } => (end_time, end_height),
            _ => panic!(),
        };
        assert_eq!(hold_end(&line), hold_end(&chart.lines[0]));
        for t in [0., 1., 3., 5., 12., 25.] {
            line.height.set_time(t);
            chart.lines[0].height.set_time(t);
            assert_eq!(line.height.now(), chart.lines[0].height.now());
        }
        chart.lines[0] = line;
        refresh_hints(&mut chart);
        assert!(chart.lines.iter().all(|l| l.notes[0].multiple_hint));
        chart.lines[0].notes.clear();
        refresh_hints(&mut chart);
        assert!(!chart.lines[1].notes[0].multiple_hint);
    }
    let revision = editor.revision();
    let end = Beat::new(25, 0, 1).unwrap();
    editor
        .execute(Command::AddNote {
            line: 0,
            note: Note {
                start_time: end,
                end_time: end,
                ..Default::default()
            },
        })
        .unwrap();
    assert_eq!(
        touches_terminal(&editor.track_changes_since(revision).unwrap()[0], terminal),
        Some(true)
    );
}

#[test]
fn appended_ids_follow_native_order_and_defer_ambiguous_notes_to_the_line_map() {
    let mut editor = fixture();
    let mut chart = full(editor.document(), false);
    let mut ids = Vec::new();
    for (index, beat) in [5, 1, 3, 1].into_iter().enumerate() {
        let start = Beat::new(beat, 0, 1).unwrap();
        editor
            .execute(Command::AddNote {
                line: 0,
                note: Note {
                    start_time: start,
                    end_time: start,
                    ..Default::default()
                },
            })
            .unwrap();
        let doc = editor.document();
        let mut partial = pollster::block_on(parse_notes(
            doc,
            0,
            speed_curve::clock::NativeClock::new(doc).terminal,
            false,
            &json!([doc.as_json()["judgeLineList"][0]["notes"][index]]),
        ))
        .unwrap();
        let key = picking::native_key(&partial.notes[0]);
        let line = &mut chart.lines[0];
        line.notes.append(&mut partial.notes);
        line.cache = prpr::core::JudgeLineCache::new(&mut line.notes);
        let change =
            picking::inserted_source(doc, 0, line, &mut chart.bpm_list.borrow_mut(), index, key);
        if index == 3 {
            assert!(change.is_none());
            break;
        }
        let (position, id, end) = change.unwrap();
        assert_eq!(end, start.as_f64());
        ids.insert(position, Some(id));
        let reference = full(doc, false);
        assert_eq!(ids, picking::source_map(doc, &reference).0);
    }
}

#[test]
fn inserting_between_source_rows_preserves_order_and_retimes_cross_line_hints() {
    let mut editor = fixture();
    for (line, beat) in [(0, 3), (0, 4), (0, 1), (0, 2), (1, 3)] {
        let start = Beat::new(beat, 0, 1).unwrap();
        editor
            .execute(Command::AddNote {
                line,
                note: Note {
                    start_time: start,
                    end_time: start,
                    ..Default::default()
                },
            })
            .unwrap();
    }
    let doc = editor.document();
    let mut chart = full(doc, false);
    let mut ids = picking::source_map(doc, &chart).0;
    let line = &mut chart.lines[0];
    let removed = ids
        .iter()
        .position(|id| id.is_some_and(|id| id.line == 0 && id.index == 1))
        .unwrap();
    ids.remove(removed);
    line.notes.remove(removed);
    notes::restore_order(&mut line.notes, &ids[..3], 1);
    let times: Vec<_> = line.notes.iter().map(|note| note.time).collect();
    assert_eq!(times, [1.5, 0.5, 1.]);
    line.notes[0].time = times[1];
    notes::update_hints(&mut chart, Some(times[0]), Some(times[1]));
    let hints = |chart: &Chart| {
        chart
            .lines
            .iter()
            .flat_map(|l| l.notes.iter().map(|n| n.multiple_hint))
            .collect::<Vec<_>>()
    };
    let actual = hints(&chart);
    assert_eq!(actual, [true, true, false, false]);
    refresh_hints(&mut chart);
    assert_eq!(actual, hints(&chart));
}

#[test]
fn deleting_a_visual_bezier_requires_consistent_native_keys_across_lines() {
    let mut root = fixture().document().as_json().clone();
    let row = &mut root["judgeLineList"][1]["eventLayers"][0]["alphaEvents"][0];
    row["bezier"] = json!(1);
    row["bezierPoints"] = json!([0.2, 0.3, 0.7, 0.9]);
    let mut removed = row.clone();
    let doc = ChartDocument::from_value(root).unwrap();
    let check = |row: &Value| {
        let change = TrackChange {
            track: tools::Track::Events(0, 0, EventType::MoveX),
            before: Some((0, row)),
            after: None,
        };
        VisualBeziers::check(&mut None, &doc, &[change])
    };
    assert!(check(&removed).is_some());
    removed["bezierPoints"][0] = json!(0.201);
    assert!(check(&removed).is_none());
}

#[test]
fn sparse_event_batches_match_full_keyframes_on_move_erase_and_history() {
    use phistudio_core::EventId;
    let mut root = fixture().document().as_json().clone();
    let kind = EventType::MoveX;
    let events: Vec<_> = (0..160)
        .map(|i| {
            json!({
                "startTime":[i*4,0,1], "endTime":[i*4+1,0,1], "start":i, "end":i+1, "easingType":3
            })
        })
        .collect();
    root["judgeLineList"][0]["eventLayers"][0][kind.key()] = events.into();
    let mut editor = Editor::new(ChartDocument::from_value(root).unwrap());
    let selection = tools::Selection {
        notes: vec![],
        events: (0..160)
            .step_by(2)
            .map(|index| EventId {
                line: 0,
                layer: 0,
                kind,
                index,
            })
            .collect(),
    };
    let mut chart = full(editor.document(), false);
    for step in 0..7 {
        let revision = editor.revision();
        match step {
            0 => {
                tools::transform(
                    editor.document(),
                    &selection,
                    tools::Transform::Shift {
                        beats: Beat::new(5, 0, 1).unwrap(),
                        x: 0.,
                    },
                )
                .unwrap()
                .apply(&mut editor)
                .unwrap()
                .unwrap();
            }
            4 => assert!(editor.erase_objects(&selection, vec![]).unwrap()),
            1 | 3 | 5 => assert!(editor.undo()),
            _ => assert!(editor.redo()),
        }
        let changes = editor.track_changes_since(revision).unwrap();
        let doc = editor.document();
        let anim = channel(&mut chart.lines[0], kind);
        pollster::block_on(edit_channel(
            doc,
            &doc.as_json()["judgeLineList"][0]["eventLayers"],
            kind,
            &changes.iter().collect::<Vec<_>>(),
            anim,
        ))
        .unwrap();
        let mut reference = full(doc, false);
        let expected = channel(&mut reference.lines[0], kind);
        assert_eq!(anim.keyframes.len(), expected.keyframes.len());
        for (a, b) in anim.keyframes.iter().zip(&expected.keyframes) {
            assert_eq!((a.time, a.value), (b.time, b.value));
        }
        for t in [133., 0., 4.25, 8., 27., 401.5] {
            anim.set_time(t);
            expected.set_time(t);
            assert_eq!(anim.now(), expected.now());
        }
    }
}

#[test]
fn terminal_note_edits_follow_visual_changes_and_undo_across_lines() {
    use crate::speed_curve::clock::NativeClock;
    let mut editor = fixture();
    let mut clock = NativeClock::new(editor.document());
    let last = Beat::new(44, 0, 1).unwrap();
    for step in 0..6 {
        let revision = editor.revision();
        match step {
            0 => assert!(
                editor
                    .execute(Command::AddNote {
                        line: 0,
                        note: Note {
                            start_time: last,
                            end_time: last,
                            ..Default::default()
                        }
                    })
                    .unwrap()
            ),
            1 => assert!(
                editor
                    .execute(Command::AddEvent {
                        line: 1,
                        layer: 1,
                        kind: EventType::Alpha,
                        event: LineEvent {
                            start_time: Beat::new(25, 0, 1).unwrap(),
                            end_time: Beat::new(32, 0, 1).unwrap(),
                            ..Default::default()
                        }
                    })
                    .unwrap()
            ),
            2 => assert!(
                editor
                    .execute(Command::DeleteNote(phistudio_core::NoteId {
                        line: 0,
                        index: 0
                    }))
                    .unwrap()
            ),
            3 | 4 => assert!(editor.undo()),
            _ => assert!(editor.redo()),
        }
        let changes = editor.track_changes_since(revision).unwrap();
        let change = &changes[0];
        let visual = matches!(change.track, Track::Events(..));
        let check = touches_terminal(change, clock.terminal).unwrap();
        let doc = editor.document();
        clock = clock.after_edit(doc, visual, check);
        assert_eq!(clock.terminal, NativeClock::new(doc).terminal);
        if step == 2 {
            assert_eq!(clock.terminal, Beat::new(32, 0, 1).unwrap());
        }
        for modern in [false, true] {
            let input = doc.as_json()["judgeLineList"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| (speed_layers(line, clock.terminal).unwrap(), &line["notes"]))
                .collect();
            let projected = pollster::block_on(parse_lines(doc, input, modern)).unwrap();
            let reference = full(doc, modern);
            assert_eq!(projected.len(), reference.lines.len());
            for (mut line, mut expected) in projected.into_iter().zip(reference.lines) {
                for t in [0., 1., 15., 30., 80., 3.] {
                    line.height.set_time(t);
                    expected.height.set_time(t);
                    assert_eq!(line.height.now(), expected.height.now());
                }
            }
        }
    }
}
