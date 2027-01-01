use super::*;
#[test]
fn a_batched_touch_opens_a_number_on_the_next_frame_and_keeps_a_caret() {
    let ctx = egui::Context::default();
    ctx.set_global_style(crate::theme::style());
    let mut gate = ImeGate::default();
    let mut focus = None;
    let mut value = 123.0;
    let mut rect = egui::Rect::NOTHING;
    let raw = |events| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(400., 300.),
        )),
        events,
        ..Default::default()
    };
    let show = |ctx: &egui::Context, value: &mut f64, rect: &mut egui::Rect| {
        ctx.root_ui(|root| {
            egui::CentralPanel::default_margins().show(root, |ui| {
                *rect = ui.add(egui::DragValue::new(value)).rect;
            })
        });
    };
    for _ in 0..2 {
        let _ = crate::gui::run_headless(ctx.clone(), raw(vec![]), |ctx| {
            show(ctx, &mut value, &mut rect)
        });
    }
    let pos = rect.center();
    let events = vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerGone,
    ];
    let out = crate::gui::run_headless(ctx.clone(), raw(events), |ctx| {
        show(ctx, &mut value, &mut rect)
    });
    collapse_focus_selection(&ctx, true, &mut focus);
    assert_eq!(
        gate.update(out.platform_output.ime.is_some(), true, false),
        None
    );
    let out = crate::gui::run_headless(ctx.clone(), raw(vec![]), |ctx| {
        show(ctx, &mut value, &mut rect)
    });
    collapse_focus_selection(&ctx, true, &mut focus);
    assert_eq!(
        gate.update(out.platform_output.ime.is_some(), false, false),
        Some(true)
    );
    let id = ctx.memory(|m| m.focused()).unwrap();
    let range = egui::TextEdit::load_state(&ctx, id)
        .unwrap()
        .cursor
        .char_range()
        .unwrap();
    assert_eq!(
        range.primary, range.secondary,
        "Opening a field must not select its contents"
    );
    assert_eq!(range.primary.index.0, 3);
    gate.update(false, false, true);
    assert_eq!(
        gate.update(true, false, false),
        None,
        "Restored focus must not open IME"
    );
}
#[test]
fn ime_resize_keeps_the_focused_editor_open_and_button_focus_does_not_request_ime() {
    let ctx = egui::Context::default();
    let mut value = "Text".to_owned();
    let show = |ctx: &egui::Context, value: &mut String| {
        ctx.root_ui(|root| {
            egui::CentralPanel::default_margins().show(root, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(220.);
                    ui.text_edit_singleline(value).request_focus();
                });
            })
        });
    };
    for _ in 0..3 {
        let _ = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(500., 400.),
                )),
                ..Default::default()
            },
            |ctx| show(ctx, &mut value),
        );
    }
    let out = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(500., 150.),
            )),
            ..Default::default()
        },
        |ctx| show(ctx, &mut value),
    );
    assert!(keyboard_text_ready(
        &ctx,
        out.platform_output.ime.is_some(),
        true
    ));
    let mut gate = ImeGate {
        visible: true,
        ..Default::default()
    };
    assert_eq!(
        gate.update(keyboard_text_ready(&ctx, false, true), false, false),
        None
    );
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique("ordinary-button")));
    assert!(!keyboard_text_ready(&ctx, true, true));
    assert_eq!(
        gate.update(keyboard_text_ready(&ctx, true, true), true, false),
        Some(false)
    );
}

#[test]
fn handle_settings_numeric_tap_requests_keyboard() {
    for batched in [true, false] {
        let ctx = egui::Context::default();
        ctx.set_global_style(crate::theme::style());
        let mut app = crate::workbench::Workbench::new(
            phistudio_core::ChartDocument::empty("IME", 120.).unwrap(),
            None,
        );
        app.tools.axes.open = true;
        app.options.handles.general.idle = 17.;
        let mut touch = crate::touch::TouchRouter::default();
        let mut gate = ImeGate::default();
        let mut focus = None;
        let mut frame = |events, height| {
            let out = run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(440., height),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| app.ui(ctx, false),
            );
            let tap = ctx.input(|i| i.pointer.any_click());
            collapse_focus_selection(&ctx, tap || gate.pending > 0, &mut focus);
            let text = keyboard_text_ready(&ctx, out.platform_output.ime.is_some(), gate.visible);
            gate.update(text, tap, false);
            (out, gate.visible)
        };
        for _ in 0..4 {
            frame(vec![], 720.);
        }
        let (output, _) = frame(vec![], 720.);
        let at = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text.parse::<f32>() == Ok(17.) => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        let mut events = touch
            .event_with_context(&ctx, egui::TouchPhase::Start, 1, at, 0.2)
            .0;
        if !batched {
            frame(std::mem::take(&mut events), 720.);
        }
        events.extend(
            touch
                .event_with_context(&ctx, egui::TouchPhase::End, 1, at, 0.3)
                .0,
        );
        frame(events, 720.);
        assert!(
            frame(touch.frame_start(), 720.).1,
            "keyboard did not open, batched={batched}"
        );
        for _ in 0..5 {
            assert!(frame(vec![], 300.).1, "lost focus on resize");
        }
        let focused = ctx.memory(|m| m.focused()).unwrap();
        let response = ctx.read_response(focused).unwrap();
        assert!(
            response.interact_rect.contains(response.rect.center()),
            "field hidden by keyboard"
        );
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut edits = vec![key(egui::Key::Backspace); 10];
        edits.push(egui::Event::Text("9".into()));
        frame(edits, 300.);
        frame(vec![key(egui::Key::Enter)], 300.);
        assert_eq!(app.options.handles.general.idle, 9.);
    }
}
