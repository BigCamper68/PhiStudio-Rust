use super::*;

#[test]
fn mixed_delete_is_one_undo_and_restores_counts_source_order_and_extensions() {
    let mut editor = fixture();
    let before = editor.document().as_json().clone();
    let mut selection = notes(&[0, 2, 0]);
    selection.events = events(&[0, 2]).events;
    let edit = tools::delete(editor.document(), &selection).unwrap();
    apply(&mut editor, edit);
    assert_eq!(editor.document().notes(0).len(), 1);
    assert_eq!(
        editor
            .document()
            .event_values(0, 1, EventType::Rotate)
            .unwrap()[0]["startTime"],
        json!([2, 0, 1])
    );
    assert_eq!(
        editor.document().as_json()["judgeLineList"][0]["numOfNotes"],
        1
    );
    assert!(editor.is_dirty());
    assert_eq!(editor.undo_label(), Some("Delete selection"));
    assert!(editor.undo());
    assert_eq!(editor.document().as_json(), &before);
    assert!(!editor.is_dirty());
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert!(editor.undo());
    assert_eq!(editor.document().as_json(), &before);
}

#[test]
fn failed_batch_rolls_back_earlier_tracks_and_preserves_redo_revision_and_saved_state() {
    let mut editor = fixture();
    let edit = tools::transform(editor.document(), &notes(&[1]), Transform::MirrorX(0.)).unwrap();
    apply(&mut editor, edit);
    editor.undo();
    let before = editor.document().as_json().clone();
    let revision = editor.revision();
    let mut selection = notes(&[0]);
    selection.events = events(&[0]).events;
    let edit = tools::transform(
        editor.document(),
        &selection,
        Transform::Shift {
            beats: beat(-2),
            x: 10.,
        },
    )
    .err()
    .unwrap();
    assert!(edit.to_string().contains("before beat zero"));
    let mut selection = notes(&[1]);
    selection.events = events(&[0]).events;
    let edit = tools::transform(
        editor.document(),
        &selection,
        Transform::Shift {
            beats: beat(-2),
            x: 10.,
        },
    )
    .unwrap();
    assert!(edit.apply(&mut editor).is_err()); // event 6..7 would overlap the untouched 4..5
    assert_eq!(editor.document().as_json(), &before);
    assert_eq!(editor.revision(), revision);
    assert!(!editor.is_dirty());
    assert!(!editor.can_undo());
    assert!(editor.can_redo());
}

#[test]
fn generic_command_transaction_also_rolls_back_atomically() {
    let mut editor = fixture();
    let before = editor.document().as_json().clone();
    let result = editor.execute_batch(
        "Test transaction",
        vec![
            Command::AddNote {
                line: 0,
                note: Note::default(),
            },
            Command::DeleteNote(NoteId {
                line: 0,
                index: 999,
            }),
        ],
    );
    assert!(result.is_err());
    assert_eq!(editor.document().as_json(), &before);
    assert_eq!(editor.revision(), 0);
    assert!(!editor.can_undo());
}

#[test]
fn clipboard_paste_keeps_raw_data_timing_and_relative_lines_and_layers() {
    let editor = fixture();
    let mut selection = notes(&[0, 1]);
    selection.events = events(&[0]).events;
    let source = editor.document().as_json().clone();
    let clipboard = ChartClipboard::copy(editor.document(), &selection).unwrap();
    let mut target = Editor::new(ChartDocument::empty("Target", 150.).unwrap());
    target
        .execute(Command::AddLine {
            name: "Target line".into(),
        })
        .unwrap();
    let before = target.document().as_json().clone();
    let edit = clipboard
        .paste(target.document(), 1, 0, beat(10), true)
        .unwrap();
    let pasted = apply(&mut target, edit);
    assert_eq!(pasted.len(), 3);
    let note = target.document().note(1, 0).unwrap();
    assert_eq!(note.start_time, beat(10));
    assert_eq!(note.x, 135.);
    assert_eq!(note.alpha, 500);
    assert_eq!(note.above, 2);
    assert_eq!(note.is_fake, 7);
    let raw = &target.document().as_json()["judgeLineList"][1]["notes"][0];
    assert_eq!(raw["hitsound"], "custom.wav");
    assert_eq!(
        raw["controls"],
        source["judgeLineList"][0]["notes"][0]["controls"]
    );
    let hold = target.document().note(1, 1).unwrap();
    assert_eq!(hold.start_time, beat(12));
    assert_eq!(hold.end_time, beat(13));
    let event = target.document().event(pasted.events[0]).unwrap();
    assert_eq!(event.start_time, beat(15));
    assert_eq!(pasted.events[0].layer, 0);
    assert_eq!(editor.document().as_json(), &source);
    target.undo();
    assert_eq!(target.document().as_json(), &before);
}

#[test]
fn sparse_multi_track_creation_undo_restores_shared_missing_and_null_parents() {
    for shape in [None, Some(json!(null)), Some(json!([null, null]))] {
        let mut root = ChartDocument::empty("Sparse", 120.)
            .unwrap()
            .as_json()
            .clone();
        if let Some(shape) = shape {
            root["judgeLineList"][0]["eventLayers"] = shape;
        } else {
            root["judgeLineList"][0]
                .as_object_mut()
                .unwrap()
                .shift_remove("eventLayers");
        }
        let mut editor = Editor::new(ChartDocument::from_value(root).unwrap());
        let before = editor.document().as_json().clone();
        let edit = tools::generate_motion(
            editor.document(),
            0,
            3,
            beat(2),
            beat(4),
            Beat::new(0, 1, 3).unwrap(),
            |t| [t * 100., t * 200.],
        )
        .unwrap();
        let selected = apply(&mut editor, edit);
        assert_eq!(selected.events.len(), 12);
        assert_eq!(selected.events[0].layer, 3);
        let after = editor.document().as_json().clone();
        editor.undo();
        assert_eq!(editor.document().as_json(), &before);
        editor.redo();
        assert_eq!(editor.document().as_json(), &after);
    }
}

#[test]
fn batch_values_follow_time_order_and_preserve_custom_note_fields_and_native_ranges() {
    let mut editor = fixture();
    let before = editor.document().as_json().clone();
    let edit = tools::batch_values(
        editor.document(),
        &notes(&[2, 0, 1]),
        ValueField::X,
        ValueMode::Set,
        &[10., 20., 30.],
    )
    .unwrap();
    let selection = apply(&mut editor, edit);
    assert_eq!(selection.notes.len(), 3);
    assert_eq!(
        editor
            .document()
            .notes(0)
            .iter()
            .map(|(_, n)| n.x)
            .collect::<Vec<_>>(),
        vec![10., 20., 30.]
    );
    assert_eq!(
        editor.document().as_json()["judgeLineList"][0]["notes"][0]["hitsound"],
        "custom.wav"
    );
    let edit = tools::batch_values(
        editor.document(),
        &selection,
        ValueField::Alpha,
        ValueMode::Set,
        &[65535.],
    )
    .unwrap();
    apply(&mut editor, edit);
    assert_eq!(editor.document().note(0, 0).unwrap().alpha, u16::MAX);
    assert!(
        tools::batch_values(
            editor.document(),
            &selection,
            ValueField::Alpha,
            ValueMode::Set,
            &[-1.]
        )
        .is_err()
    );
    editor.undo();
    editor.undo();
    assert_eq!(editor.document().as_json(), &before);
}

#[test]
fn transforms_keep_hold_duration_and_quantize_short_holds_to_one_tick() {
    let mut editor = fixture();
    let original = editor.document().as_json().clone();
    let edit = tools::transform(
        editor.document(),
        &notes(&[0, 1]),
        Transform::ScaleTime(Beat::new(0, 1, 2).unwrap()),
    )
    .unwrap();
    let selection = apply(&mut editor, edit);
    let hold = editor.document().note(0, selection.notes[1].index).unwrap();
    assert_eq!(hold.start_time, beat(2));
    assert_eq!(hold.end_time, Beat::new(2, 1, 2).unwrap());
    editor.undo();
    assert_eq!(editor.document().as_json(), &original);
    let edit = tools::transform(
        editor.document(),
        &notes(&[1]),
        Transform::NoteType {
            kind: NoteKind::Hold,
            hold_length: Beat::new(0, 1, 100).unwrap(),
        },
    )
    .unwrap();
    let selection = apply(&mut editor, edit);
    let edit = tools::transform(editor.document(), &selection, Transform::Quantize(4)).unwrap();
    let selection = apply(&mut editor, edit);
    let hold = editor.document().note(0, selection.notes[0].index).unwrap();
    assert_eq!(
        hold.end_time.checked_sub(hold.start_time).unwrap(),
        Beat::new(0, 1, 4).unwrap()
    );
}

#[test]
fn speed_metadata_and_unselected_order_survive_group_operations_and_exact_undo() {
    let mut root = fixture().document().as_json().clone();
    root["judgeLineList"][0]["eventLayers"][1]["speedEvents"] = json!([{"startTime":[0,0,1],"endTime":[1,0,1],"start":2,"end":4,"easingType":27,"easingLeft":0.2,"bezier":1,"bezierPoints":[0.2,0.3,0.6,0.8],"future":"speed"}]);
    let mut editor = Editor::new(ChartDocument::from_value(root).unwrap());
    let before = editor.document().as_json().clone();
    let selected = Selection {
        notes: vec![],
        events: vec![EventId {
            line: 0,
            layer: 1,
            kind: EventType::Speed,
            index: 0,
        }],
    };
    let edit = tools::transform(
        editor.document(),
        &selected,
        Transform::Shift {
            beats: beat(1),
            x: 0.,
        },
    )
    .unwrap();
    apply(&mut editor, edit);
    let raw = &editor
        .document()
        .event_values(0, 1, EventType::Speed)
        .unwrap()[0];
    assert_eq!(raw["easingType"], 27);
    assert_eq!(raw["bezier"], 1);
    assert_eq!(raw["future"], "speed");
    assert_eq!(
        editor.document().as_json()["judgeLineList"][0]["eventLayers"][1]["rotateEvents"],
        before["judgeLineList"][0]["eventLayers"][1]["rotateEvents"]
    );
    editor.undo();
    assert_eq!(editor.document().as_json(), &before);
}

#[test]
fn exact_duplicates_keep_distinct_extensions_and_restore_source_order() {
    let mut root = fixture().document().as_json().clone();
    let original = root["judgeLineList"][0]["notes"][0].clone();
    root["judgeLineList"][0]["notes"]
        .as_array_mut()
        .unwrap()
        .push(original.clone());
    let mut distinct = original;
    distinct["hitsound"] = json!("different.wav");
    root["judgeLineList"][0]["notes"]
        .as_array_mut()
        .unwrap()
        .push(distinct);
    let mut editor = Editor::new(ChartDocument::from_value(root).unwrap());
    let before = editor.document().as_json().clone();
    let selection = Selection::all(editor.document(), 0, 1, true, false).unwrap();
    let edit = tools::remove_duplicates(editor.document(), &selection).unwrap();
    apply(&mut editor, edit);
    assert_eq!(editor.document().notes(0).len(), 4);
    editor.undo();
    assert_eq!(editor.document().as_json(), &before);
}

#[test]
fn large_generator_is_one_history_entry_and_does_not_copy_full_chart_per_note() {
    let mut editor = fixture();
    let before = editor.document().as_json().clone();
    let mut spec = pattern();
    spec.start = beat(8);
    spec.end = beat(2007);
    spec.step = Beat::ONE;
    let generated = spec.notes(|t| t).unwrap();
    assert_eq!(generated.len(), 2000);
    let edit = tools::generate_notes(editor.document(), 0, generated).unwrap();
    let selected = apply(&mut editor, edit);
    assert_eq!(selected.len(), 2000);
    assert_eq!(editor.document().notes(0).len(), 2003);
    editor.undo();
    assert_eq!(editor.document().as_json(), &before);
    assert!(!editor.can_undo());
}

#[test]
fn horizontal_scaling_preserves_raw_extensions_timing_and_sparse_containers() {
    let mut editor = fixture();
    let before = editor.document().as_json().clone();
    let selected = notes(&[0, 1, 2]);
    let edit = tools::transform(
        editor.document(),
        &selected,
        Transform::ScaleX {
            anchor: 135.,
            factor: -2.,
        },
    )
    .unwrap();
    apply(&mut editor, edit);
    let rows = editor.document().notes(0);
    assert_eq!(
        rows.iter().map(|(_, n)| n.x).collect::<Vec<_>>(),
        vec![675., 135., -135.]
    );
    let mut changed = editor.document().as_json().clone();
    assert_eq!(changed["judgeLineList"][0]["numOfNotes"], 3);
    changed["judgeLineList"][0]["numOfNotes"] = before["judgeLineList"][0]["numOfNotes"].clone();
    for (a, b) in changed["judgeLineList"][0]["notes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(before["judgeLineList"][0]["notes"].as_array().unwrap())
    {
        a["positionX"] = b["positionX"].clone();
    }
    assert_eq!(changed, before);
    editor.undo();
    assert_eq!(*editor.document().as_json(), before);
    assert!(
        tools::transform(
            editor.document(),
            &selected,
            Transform::ScaleX {
                anchor: 0.,
                factor: f64::NAN
            }
        )
        .is_err()
    );
    assert!(editor.can_redo());
}

#[test]
fn arrange_and_batch_use_source_order_for_ties_without_reordering_the_chart() {
    let mut root = fixture().document().as_json().clone();
    let rows = &mut root["judgeLineList"][0]["notes"];
    rows[2]["startTime"] = json!([1, 0, 2]);
    rows[2]["endTime"] = json!([1, 0, 2]);
    rows[2]["extension"] = json!({"future":[null,"keep"]});
    let mut editor = Editor::new(ChartDocument::from_value(root.clone()).unwrap());
    let selected = notes(&[2, 1, 0, 2]);
    for edit in [
        tools::transform(
            editor.document(),
            &selected,
            Transform::ArrangeX {
                from: -10.,
                to: 10.,
            },
        )
        .unwrap(),
        tools::batch_values(
            editor.document(),
            &selected,
            ValueField::X,
            ValueMode::Set,
            &[-10., 0., 10.],
        )
        .unwrap(),
    ] {
        apply(&mut editor, edit);
        let after = editor.document().as_json().clone();
        let rows = &after["judgeLineList"][0]["notes"];
        assert_eq!(
            [0, 1, 2].map(|i| rows[i]["positionX"].as_f64().unwrap()),
            [-10., 10., 0.]
        );
        assert_eq!(rows[2]["extension"], json!({"future":[null,"keep"]}));
        assert!(editor.undo());
        assert_eq!(editor.document().as_json(), &root);
        assert!(editor.redo());
        assert_eq!(editor.document().as_json(), &after);
        assert!(editor.undo());
    }
}

#[test]
fn chain_shares_junctions_in_beat_order_and_undo_restores_constant_events() {
    let values: Vec<_> = (0..=24)
        .map(|i| (150. - 6.25 * i as f64) * [1., -1.][i % 2])
        .collect();
    let mut before = fixture().document().as_json().clone();
    before["judgeLineList"][0]["eventLayers"][1]["rotateEvents"] = serde_json::Value::Array(
        (0..24)
            .rev()
            .map(|i| {
                json!({
                    "startTime": [i, 0, 1], "endTime": [i + 1, 0, 1],
                    "start": 10., "end": 10., "phiStudioConstant": true,
                    "easingType": 3, "custom": "keep"
                })
            })
            .collect(),
    );
    let mut editor = Editor::new(ChartDocument::from_value(before.clone()).unwrap());
    let mut selected = events(&(0..24).collect::<Vec<_>>());
    selected.notes = notes(&[0]).notes;
    let chain = |values: &[f64]| {
        tools::batch_values(
            editor.document(),
            &selected,
            ValueField::ChainEventValues,
            ValueMode::Set,
            values,
        )
    };
    assert!(chain(&values[..24]).is_err());
    let edit = chain(&values).unwrap();
    let result = apply(&mut editor, edit);
    assert_eq!(result.events.len(), 24);
    assert_eq!(result.notes.len(), 1);
    let mut events = result
        .events
        .iter()
        .map(|&id| editor.document().event(id).unwrap())
        .collect::<Vec<_>>();
    events.sort_by_key(|e| e.start_time);
    for (i, e) in events.iter().enumerate() {
        assert_eq!((e.start, e.end), (values[i], values[i + 1]));
        assert!(!e.constant);
        assert_eq!(e.start_time, beat(i as i32));
        assert_eq!(e.end_time, beat(i as i32 + 1));
        assert_eq!(e.easing_type, 3);
    }
    let after = editor.document().as_json().clone();
    assert_eq!(
        after["judgeLineList"][0]["eventLayers"][1]["rotateEvents"][1]["custom"],
        "keep"
    );
    editor.undo();
    assert_eq!(editor.document().as_json(), &before);
    editor.redo();
    assert_eq!(editor.document().as_json(), &after);
}

#[test]
fn chain_applies_each_mode_once_to_the_shared_end_of_the_previous_event() {
    for (mode, expected) in [
        (ValueMode::Set, [2., 3., 4.]),
        (ValueMode::Add, [22., 23., 44.]),
        (ValueMode::Multiply, [40., 60., 160.]),
        (ValueMode::Min, [2., 3., 4.]),
        (ValueMode::Max, [20., 20., 40.]),
    ] {
        let mut editor = fixture();
        let edit = tools::batch_values(
            editor.document(),
            &events(&[1, 2]),
            ValueField::ChainEventValues,
            mode,
            &[2., 3., 4.],
        )
        .unwrap();
        let result = apply(&mut editor, edit);
        let mut rows = result
            .events
            .iter()
            .map(|&id| editor.document().event(id).unwrap())
            .collect::<Vec<_>>();
        rows.sort_by_key(|e| e.start_time);
        assert_eq!(rows[0].end, rows[1].start);
        assert_eq!([rows[0].start, rows[0].end, rows[1].end], expected);
    }
}

#[test]
fn handles_move_multiple_lines_and_layers_in_one_history_step() {
    let mut root = fixture().document().as_json().clone();
    root["judgeLineList"].as_array_mut().unwrap().extend([
        json!({"notes":[],"eventLayers":[]}),
        json!({"notes":[],"eventLayers":[]}),
    ]);
    let mut editor = Editor::new(ChartDocument::from_value(root).unwrap());
    let original = editor.document().as_json().clone();
    let mut group = events(&[1, 2]);
    group.notes = notes(&[1]).notes;
    let change = tools::BatchChange::Move {
        lines: 1,
        beats: beat(1),
    };
    let edit = tools::apply_batch(editor.document(), &group, &change).unwrap();
    let mut moved = apply(&mut editor, edit);
    assert!(moved.events.iter().all(|id| id.layer == 1 && id.line == 1));
    assert_eq!(editor.document().note(1, 0).unwrap().start_time, beat(4));
    moved.notes = notes(&[0]).notes;
    let edit = tools::apply_batch(editor.document(), &moved, &change).unwrap();
    let result = apply(&mut editor, edit);
    assert_eq!(result.notes[0].line, 1);
    assert!(result.events.iter().all(|id| id.layer == 1 && id.line == 2));
    assert!(tools::apply_batch(editor.document(), &result, &change).is_err());
    assert!(editor.undo());
    assert!(editor.undo());
    assert_eq!(editor.document().as_json(), &original);
}

#[test]
fn handles_resize_and_scale_values_preserving_extensions() {
    for change in [
        tools::BatchChange::Resize {
            start: true,
            delta: beat(3),
            tick: Beat::new(0, 1, 4).unwrap(),
        },
        tools::BatchChange::Resize {
            start: false,
            delta: beat(-3),
            tick: Beat::new(0, 1, 4).unwrap(),
        },
        tools::BatchChange::Values {
            factor: -2.,
            axes: [((0, 1, EventType::Rotate), 10.)].into(),
        },
    ] {
        let mut editor = fixture();
        let original = editor.document().as_json().clone();
        let selected = events(&[0, 1, 2]);
        let edit = tools::apply_batch(editor.document(), &selected, &change).unwrap();
        let result = apply(&mut editor, edit);
        assert_eq!(result.events.len(), 3);
        for id in result.events {
            let e = editor.document().event(id).unwrap();
            let raw = &editor
                .document()
                .event_values(0, 1, EventType::Rotate)
                .unwrap()[id.index];
            assert_eq!(raw["custom"], "keep");
            match change {
                tools::BatchChange::Resize { start, .. } => {
                    assert_eq!(
                        e.end_time.checked_sub(e.start_time).unwrap(),
                        Beat::new(0, 1, 4).unwrap()
                    );
                    assert_eq!(
                        if start {
                            e.end_time.as_f64() - 1.
                        } else {
                            e.start_time.as_f64()
                        },
                        e.start / 10.
                    );
                }
                _ => assert_eq!(e.start, 30. - 20. * e.start_time.as_f64()),
            }
        }
        assert!(editor.undo());
        assert_eq!(editor.document().as_json(), &original);
    }
}

#[test]
fn mirror_motion_and_notes_in_one_edit_preserves_other_tracks_and_undo() {
    let mut raw = fixture().document().as_json().clone();
    let mut selection = notes(&[0]);
    for kind in EventType::ALL {
        raw["judgeLineList"][0]["eventLayers"][1][kind.key()] = json!([{
            "startTime":[1,0,1], "endTime":[3,0,1], "start":12., "end":34.,
            "easingType":6, "easingLeft":0.2, "easingRight":0.7, "future":[42]
        }]);
        selection.events.push(EventId {
            line: 0,
            layer: 1,
            kind,
            index: 0,
        });
    }
    let mut editor = Editor::new(ChartDocument::from_value(raw.clone()).unwrap());
    let mirror = tools::Mirror {
        x: Some(5.),
        y: Some(-10.),
        rotation: true,
        flip_side: true,
    };
    let edit = tools::transform(editor.document(), &selection, Transform::Mirror(mirror)).unwrap();
    let selected = apply(&mut editor, edit);
    assert_eq!(selected.len(), 6);
    let index = selected.notes[0].index;
    let note = editor.document().note(0, index).unwrap();
    assert_eq!((note.x, note.above), (145., 1));
    let after = editor.document().as_json().clone();
    let line = &after["judgeLineList"][0];
    assert_eq!(line["notes"][index]["controls"]["future"], json!([1, 2, 3]));
    for (kind, ends) in [
        (EventType::MoveX, [-2., -24.]),
        (EventType::MoveY, [-32., -54.]),
        (EventType::Rotate, [-12., -34.]),
        (EventType::Alpha, [12., 34.]),
        (EventType::Speed, [12., 34.]),
    ] {
        let mut expected = raw["judgeLineList"][0]["eventLayers"][1][kind.key()][0].clone();
        expected["start"] = json!(ends[0]);
        expected["end"] = json!(ends[1]);
        assert_eq!(line["eventLayers"][1][kind.key()][0], expected);
    }
    assert!(editor.undo());
    assert_eq!(editor.document().as_json(), &raw);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.document().as_json(), &after);
}

#[test]
fn vertical_paste_preserves_x_and_clipboard_and_rejects_invalid_center() {
    let mut raw = fixture().document().as_json().clone();
    raw["judgeLineList"][0]["eventLayers"][1]["moveYEvents"] = json!([{
        "startTime":[1,0,1],"endTime":[3,0,1],"start":-3.,"end":10.,"easingType":4
    }]);
    let mut editor = Editor::new(ChartDocument::from_value(raw.clone()).unwrap());
    let mut selection = notes(&[0]);
    selection.events = events(&[1]).events;
    selection.events.push(EventId {
        line: 0,
        layer: 1,
        kind: EventType::MoveY,
        index: 0,
    });
    let clipboard =
        phistudio_core::objects::ObjectClipboard::copy(editor.document(), &selection, &[]).unwrap();
    let mut options = tools::Mirror {
        y: Some(f64::NAN),
        rotation: true,
        ..Default::default()
    };
    assert!(
        clipboard
            .paste(editor.document(), 0, 0, beat(8), options)
            .is_err()
    );
    assert_eq!(editor.document().as_json(), &raw);
    options.y = Some(0.);
    for (mirror, x, y, rotation) in [
        (options, -135., [3., -10.], -20.),
        (true.into(), 135., [-3., 10.], 20.),
    ] {
        let edit = clipboard
            .paste(editor.document(), 0, 0, beat(8), mirror)
            .unwrap();
        let selected = edit.apply(&mut editor).unwrap().unwrap().normal;
        let note = editor.document().note(0, selected.notes[0].index).unwrap();
        assert_eq!((note.x, note.above, note.start_time), (x, 2, beat(8)));
        assert_eq!(selected.events.len(), 2);
        for id in selected.events {
            let event = editor.document().event(id).unwrap();
            assert_eq!(id.layer, 0);
            if id.kind == EventType::MoveY {
                assert_eq!([event.start, event.end], y);
                assert_eq!(event.easing_type, 4);
            } else {
                assert_eq!(event.start_time, beat(9));
                assert_eq!(event.start, rotation);
            }
        }
        assert!(editor.undo());
        assert_eq!(editor.document().as_json(), &raw);
    }
}
