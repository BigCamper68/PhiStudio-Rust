use super::*;
use phistudio_core::{ChartDocument, Command, Note};
#[test]
fn localized_workspaces_and_tool_pages_do_not_leave_canonical_captions() {
    for language in phistudio_core::Language::ALL
        .into_iter()
        .filter(|l| *l != phistudio_core::Language::English)
    {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/locales")
            .join(format!("{}.json", language.code()));
        let catalogue: std::collections::BTreeMap<String, String> =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let mut app = Workbench::new(ChartDocument::empty("Raw chart title", 120.).unwrap(), None);
        app.options.language = language;
        // User-editable content stays verbatim, including default-looking names.
        app.text_composition.spec.name = "Raw text object name".into();
        app.trajectory.name = "Raw trajectory name".into();
        let ctx = egui::Context::default();
        ctx.set_global_style(crate::theme::style());
        ctx.set_fonts(crate::fonts::definitions());
        let mut leftovers = std::collections::BTreeSet::new();
        for stage in 0_usize..15 {
            app.advanced.right_mode = match stage {
                1 => crate::advanced_ui::RightMode::Storyboard,
                2 => crate::advanced_ui::RightMode::Shaders,
                _ => crate::advanced_ui::RightMode::Events,
            };
            app.advanced.history = stage == 4;
            app.tools.show = stage >= 5;
            app.tools.page = [
                Page::Selection,
                Page::Transform,
                Page::Values,
                Page::Notes,
                Page::Events,
                Page::Motion,
                Page::Text,
                Page::Configurations,
                Page::Clipboard,
                Page::Story,
            ][stage.saturating_sub(5).min(9)];
            for _ in 0..3 {
                let out = crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1194., 834.),
                        )),
                        ..Default::default()
                    },
                    |ctx| app.ui(ctx, false),
                );
                for shape in &out.shapes {
                    if let egui::Shape::Text(t) = &shape.shape {
                        let text = &t.galley.job.text;
                        if catalogue
                            .get(text)
                            .is_some_and(|translated| translated != text)
                        {
                            leftovers.insert(text.clone());
                        }
                    }
                }
            }
        }
        assert!(
            leftovers.is_empty(),
            "Untranslated {} UI captions: {leftovers:?}",
            language.code()
        );
    }
}

#[test]
fn mixed_selection_profile_uses_only_objects_matching_the_field() {
    let mut app = Workbench::new(ChartDocument::empty("Profile", 120.).unwrap(), None);
    for _ in 0..2 {
        app.execute(Command::AddNote {
            line: 0,
            note: Note::default(),
        });
    }
    app.set_selection(Selection {
        notes: vec![NoteId { line: 0, index: 0 }, NoteId { line: 0, index: 1 }],
        events: vec![EventId {
            line: 0,
            layer: 0,
            kind: EventType::Alpha,
            index: 0,
        }],
    });
    app.tools.values = [10., 30.];
    app.tools.field = ValueField::X;
    assert_eq!(app.profile_values().unwrap(), vec![10., 30.]);
    app.tools.field = ValueField::EventBoth;
    assert_eq!(app.profile_values().unwrap(), vec![10.]);
}
#[test]
fn range_filters_can_select_a_small_region_of_a_chart_over_the_batch_limit() {
    let mut root = ChartDocument::empty("Large range", 120.)
        .unwrap()
        .as_json()
        .clone();
    root["judgeLineList"][0]["notes"] = serde_json::Value::Array(
        (0..=20_000)
            .map(|i| {
                serde_json::to_value(Note {
                    start_time: Beat::new(i, 0, 1).unwrap(),
                    end_time: Beat::new(i, 0, 1).unwrap(),
                    ..Note::default()
                })
                .unwrap()
            })
            .collect(),
    );
    let mut app = Workbench::new(ChartDocument::from_value(root).unwrap(), None);
    app.tools.selection_range[0] = "19999".into();
    app.tools.selection_range[1] = "20000".into();
    app.select_range();
    assert!(app.error.is_none());
    assert_eq!(app.selection().notes.len(), 2);
    assert_eq!(app.selection().notes[0].index, 19999);
}

#[test]
fn event_stride_uses_start_times_for_range_and_box_and_preserves_additive_selection() {
    let mut raw = ChartDocument::empty("Event selection", 120.)
        .unwrap()
        .as_json()
        .clone();
    raw["judgeLineList"][0]["eventLayers"][0]["moveXEvents"] = serde_json::json!([
        {"startTime":[3,0,1],"endTime":[4,0,1],"start":0.,"end":10.},
        {"startTime":[1,0,1],"endTime":[2,0,1],"start":0.,"end":10.},
        {"startTime":[2,0,1],"endTime":[3,0,1],"start":0.,"end":10.}
    ]);
    let mut app = Workbench::new(ChartDocument::from_value(raw).unwrap(), None);
    app.tools.scope = Scope::Events;
    app.tools.filter_track = Some(EventType::MoveX);
    app.tools.selection_range[0] = "1".into();
    app.tools.selection_range[1] = "4".into();
    app.tools.event_selection_step = 2;
    let doc = app.editor.document().as_json().clone();
    let grid = crate::grid_input::geometry(
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 650.)),
        &app,
    );
    let first = egui::pos2(grid.event_rect.left() + 1., grid.y(0.75));
    let last = egui::pos2(
        crate::event_grid::event_rect(
            grid.events(),
            EventType::MoveX,
            &app.editor
                .document()
                .events(0, 0, EventType::MoveX)
                .unwrap()[0]
                .1,
        )
        .right()
            - 1.,
        grid.y(4.25),
    );
    let pointer = |pos, pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    for boxed in [false, true] {
        app.set_selection(Selection::default());
        app.set_tool(Tool::BoxSelect);
        for additive in [false, true] {
            app.tools.additive = additive;
            if boxed {
                crate::grid_input::handle(
                    &mut app,
                    &[
                        pointer(first, true),
                        egui::Event::PointerMoved(last),
                        pointer(last, false),
                    ],
                    grid,
                    grid.full_rect(),
                    |_| true,
                    false,
                );
            } else {
                app.select_range();
            }
            let mut beats: Vec<_> = app
                .selection()
                .events
                .iter()
                .map(|id| {
                    app.editor
                        .document()
                        .event(*id)
                        .unwrap()
                        .start_time
                        .as_f64() as u32
                })
                .collect();
            beats.sort_unstable();
            assert_eq!(beats, if additive { vec![1, 2, 3] } else { vec![1, 3] });
        }
    }
    assert_eq!(app.editor.document().as_json(), &doc);
    assert!(!app.editor.is_dirty());
}

#[test]
fn chain_samples_all_batch_profiles_at_shared_junctions() {
    let mut app = Workbench::new(ChartDocument::empty("Chain", 120.).unwrap(), None);
    app.tools.field = ValueField::ChainEventValues;
    app.tools.values = [150., 0.];
    assert!(app.profile_values().is_err());
    app.tools.selection.events = (0..24)
        .map(|index| EventId {
            line: 0,
            layer: 0,
            kind: EventType::Rotate,
            index,
        })
        .collect();
    let default = app.profile_values().unwrap();
    assert_eq!(default.len(), 25);
    for (i, &v) in default.iter().enumerate() {
        assert_eq!(v, (150. - 6.25 * i as f64) * [1., -1.][i % 2]);
    }
    app.tools.easing = 4;
    assert_ne!(app.profile_values().unwrap()[12], default[12]);
    app.tools.easing = 1;
    app.tools.chain_multiply_sequence = false;
    assert_eq!(app.profile_values().unwrap()[1], 143.75);
    app.tools.chain_multiply_sequence = true;
    app.tools.profile = Profile::Sequence;
    assert_eq!(&app.profile_values().unwrap()[..3], &[1., -1., 1.]);
    app.tools.profile = Profile::Constant;
    assert_eq!(app.profile_values().unwrap(), vec![150.; 25]);
    app.tools.profile = Profile::Sine;
    assert_eq!(app.profile_values().unwrap()[12], 0.);
    app.tools.cycles = 2.;
    assert_eq!(app.profile_values().unwrap()[12], 150.);
    app.tools.profile = Profile::Random;
    let random = app.profile_values().unwrap();
    assert_eq!(random.len(), 25);
    assert_eq!(app.profile_values().unwrap(), random);
    app.tools.seed += 1;
    assert_ne!(app.profile_values().unwrap(), random);
    app.tools.profile = Profile::Ramp;
    app.tools.disturbance = 10.;
    assert_ne!(app.profile_values().unwrap(), default);
    app.tools.disturbance = 0.;
    app.tools.field = ValueField::EventBoth;
    assert_eq!(app.profile_values().unwrap().len(), 24);
    assert!(!app.tools.uses_multipliers());
}

#[test]
fn generator_hold_fills_positions_to_tenths_but_leaves_the_step_alone() {
    let mut app = Workbench::new(ChartDocument::empty("Generator", 120.).unwrap(), None);
    app.tools.page = Page::Notes;
    app.tools.start = "13.2".into();
    app.tools.end = "29.8".into();
    app.tools.step = "0.375".into();
    app.transport.beat = 17.56;
    let ctx = egui::Context::default();
    let mut router = crate::touch::TouchRouter::default();
    let mut frame = |time, events| {
        crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                crate::beat_input::begin_frame(ctx, false);
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins().show(root, |ui| app.tools_content(ui))
                });
            },
        )
    };
    for (i, label) in ["0.375", "13.2", "29.8"].iter().enumerate() {
        let t = i as f64;
        let output = frame(t, vec![]);
        let point = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(text) if text.galley.job.text == *label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"));
        frame(
            t + 0.1,
            router
                .event_with_context(&ctx, egui::TouchPhase::Start, 1, point, t + 0.1)
                .0,
        );
        frame(t + 0.7, vec![]);
        frame(
            t + 0.8,
            router
                .event_with_context(&ctx, egui::TouchPhase::End, 1, point, t + 0.8)
                .0,
        );
    }
    assert_eq!(app.tools.step, "0.375");
    assert_eq!(app.tools.start, "17.6");
    assert_eq!(app.tools.end, "17.6");
}

#[test]
fn explicit_story_selection_never_targets_the_ordinary_grid() {
    let mut app = Workbench::new(ChartDocument::empty("Grid", 120.).unwrap(), None);
    app.select_all_stories(false);
    assert!(crate::story_grid::active(&app));
    assert_eq!(app.selected_object_count(), 0);
    app.delete_selected();
    assert!(!app.editor.is_dirty());
}

#[test]
fn story_range_must_not_delete_hidden_line_events() {
    use phistudio_core::{StoryEvent, StoryKind};
    let mut app = Workbench::new(ChartDocument::empty("Range", 120.).unwrap(), None);
    let at = |i| Beat::new(i, 0, 1).unwrap();
    app.execute(Command::AddEvent {
        line: 0,
        layer: 0,
        kind: EventType::MoveX,
        event: LineEvent {
            start_time: at(3),
            end_time: at(4),
            end: 100.,
            ..Default::default()
        },
    });
    app.execute(Command::EditStoryboard {
        line: 0,
        kind: StoryKind::ScaleX,
        index: None,
        event: Some(StoryEvent::new(StoryKind::ScaleX, at(3), at(4))),
    });
    assert!(app.error.is_none());
    let original = app.editor.document().as_json().clone();
    app.open_storyboard();
    app.select_scope_now(Scope::Events, false);
    assert_eq!(app.story_selection().len(), 1);
    app.tools.page = Page::Selection;
    app.tools.selection_range[0] = "3".into();
    app.tools.selection_range[1] = "4".into();
    app.select_range();
    let selected = (app.selection().events.len(), app.story_selection().len());
    let counts = |app: &Workbench| {
        (
            app.editor
                .document()
                .events(0, 0, EventType::MoveX)
                .unwrap()
                .len(),
            app.editor
                .document()
                .story_events(0, StoryKind::ScaleX)
                .unwrap()
                .len(),
        )
    };
    assert_eq!(selected, (0, 1));
    let before = counts(&app);
    app.delete_selected();
    let after = counts(&app);
    app.history_step(false);
    assert_eq!(app.editor.document().as_json(), &original);
    assert_eq!(after, (before.0, 0));
}

#[test]
fn event_range_ignores_note_x_bounds() {
    let mut app = Workbench::new(ChartDocument::empty("Range", 120.).unwrap(), None);
    app.tools.scope = Scope::Events;
    app.tools.x_range = [300., -300.];
    app.select_range();
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn empty_undo_preserves_selection() {
    let mut app = Workbench::new(ChartDocument::empty("History", 120.).unwrap(), None);
    app.select_scope_now(Scope::Events, false);
    assert!(!app.editor.can_undo());
    let selected = app.selection().len();
    assert!(selected > 0);
    app.configured_tool_key(egui::Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(app.selection().len(), selected);
}

#[test]
fn below_filter_covers_both_editor_encodings() {
    let mut app = Workbench::new(ChartDocument::empty("Below", 120.).unwrap(), None);
    for (i, above) in [0, 1, 2].into_iter().enumerate() {
        let beat = Beat::new(i as i32, 0, 1).unwrap();
        app.execute(Command::AddNote {
            line: 0,
            note: Note {
                start_time: beat,
                end_time: beat,
                above,
                ..Default::default()
            },
        });
        assert!(app.error.is_none());
    }
    app.tools.scope = Scope::Notes;
    app.tools.filter_side = Some(2);
    app.select_range();
    let found = app
        .selection()
        .notes
        .iter()
        .map(|n| app.editor.document().note(n.line, n.index).unwrap().above)
        .collect::<Vec<_>>();
    assert_eq!(found, vec![0, 2]);
}

#[test]
fn mirrored_note_twice_keeps_side_encoding() {
    let mut app = Workbench::new(ChartDocument::empty("Two flips", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note {
            above: 0,
            ..Default::default()
        },
    });
    app.select(Some(NoteId { line: 0, index: 0 }));
    let flip = Transform::Mirror(tools::Mirror {
        flip_side: true,
        ..Default::default()
    });
    app.transform_selection(flip.clone());
    assert_eq!(app.editor.document().note(0, 0).unwrap().above, 1);
    app.transform_selection(flip);
    assert_eq!(app.editor.document().note(0, 0).unwrap().above, 0);
}

#[test]
fn tap_generation_does_not_depend_on_hidden_hold_length() {
    let mut app = Workbench::new(ChartDocument::empty("Generator", 120.).unwrap(), None);
    app.tools.note_kind = NoteKind::Hold;
    app.tools.hold_length.clear();
    app.tools.note_kind = NoteKind::Tap;
    let result = app.generated_notes();
    assert!(result.is_ok(), "{:?}", result.err());
}

#[test]
fn constant_batch_does_not_require_a_sequence() {
    let mut app = Workbench::new(ChartDocument::empty("Batch", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    app.select(Some(NoteId { line: 0, index: 0 }));
    app.tools.profile = Profile::Constant;
    app.tools.sequence.clear();
    assert!(!app.tools.uses_multipliers());
    assert_eq!(app.profile_values().unwrap(), vec![app.tools.values[0]]);
}

#[test]
fn inactive_cycles_do_not_break_line_generation() {
    let mut app = Workbench::new(ChartDocument::empty("Cycles", 120.).unwrap(), None);
    app.tools.pattern = tools::Pattern::Line;
    app.tools.generator_cycles = 0.;
    let result = app.generated_notes();
    assert!(result.is_ok(), "{:?}", result.err());
}

#[test]
fn preview_prefix_retains_the_full_ramp_and_seeded_junctions() {
    let mut app = Workbench::new(ChartDocument::empty("Preview", 120.).unwrap(), None);
    assert!(app.profile_samples(6).is_err());
    app.tools.selection.notes = (0..20_000).map(|index| NoteId { line: 0, index }).collect();
    app.tools.disturbance = 5.;
    for profile in [
        Profile::Sequence,
        Profile::Sine,
        Profile::Ramp,
        Profile::Random,
        Profile::Constant,
    ] {
        app.tools.profile = profile;
        for multiply in [true, false] {
            app.tools.multiply_sequence = multiply;
            assert_eq!(
                app.profile_samples(6).unwrap(),
                app.profile_values().unwrap()[..6]
            );
        }
    }
    app.tools.selection_range[0].clear();
    app.tools.convert_length.clear();
    app.tools.cycles = 0.;
    app.tools.pattern = tools::Pattern::Sine;
    assert!(app.generated_notes().is_ok());
    app.tools.generator_cycles = 0.;
    assert!(app.generated_notes().is_err());
    assert!(ToolsState::hold_duration(NoteKind::Hold, "").is_err());
    assert!(ToolsState::hold_duration(NoteKind::Tap, "").is_ok());
}

#[test]
fn duplicate_four_beats_placement() {
    let mut app = Workbench::new(ChartDocument::empty("Spacing", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note {
            kind: NoteKind::Hold,
            end_time: Beat::new(4, 0, 1).unwrap(),
            ..Default::default()
        },
    });
    app.select(Some(NoteId { line: 0, index: 0 }));
    app.duplicate_selection();
    let copied = app.editor.document().note(0, 1).unwrap();
    assert_eq!(copied.start_time, Beat::new(8, 0, 1).unwrap());
}

#[test]
fn preview_honors_play_pause_binding() {
    let mut app = Workbench::new(ChartDocument::empty("Preview", 120.).unwrap(), None);
    app.open_expanded_preview(true);
    app.options.shortcuts.insert("Space".into(), "Alt+P".into());
    let ctx = egui::Context::default();
    let emit = |key, modifiers| egui::Event::Key {
        key,
        modifiers,
        pressed: true,
        physical_key: None,
        repeat: false,
    };
    let mut states = vec![];
    for e in [
        emit(egui::Key::P, egui::Modifiers::ALT),
        emit(egui::Key::Space, egui::Modifiers::NONE),
    ] {
        app.transport.playing = false;
        let _ = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                events: vec![e],
                ..Default::default()
            },
            |ctx| app.expanded_preview_shortcuts(ctx),
        );
        states.push(app.transport.playing);
    }
    assert_eq!(states, vec![true, false]);
}
