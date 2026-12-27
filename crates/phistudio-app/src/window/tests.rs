use super::*;
use egui::{Align2, ScrollArea, TextEdit, pos2, vec2};

fn draw(ctx: &Context, viewport: Vec2, restored: bool, anchored: bool) -> Rect {
    let mut rect = Rect::NOTHING;
    let _ = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, viewport)),
            ..Default::default()
        },
        |ctx| {
            let contents = |ui: &mut Ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::vertical()
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        let mut value = "Keyboard input".to_owned();
                        ui.add(
                            TextEdit::singleline(&mut value)
                                .id(Id::unique("editor"))
                                .desired_width(120.),
                        );
                        for _ in 0..40 {
                            ui.label("Window content");
                        }
                    });
            };
            if restored {
                let mut window = Window::new("Window", Id::unique("window"))
                    .default_pos([320., 160.])
                    .default_size([400., 360.])
                    .resize(|r| r.max_size([viewport.x - 48., (viewport.y - 100.).max(100.)]));
                if anchored {
                    window = window.anchor(Align2::CENTER_CENTER, Vec2::ZERO);
                }
                rect = window.show(ctx, contents).unwrap().response.rect;
            } else {
                let mut window = egui::Window::new("Window")
                    .id(Id::unique("window"))
                    .default_pos([320., 160.])
                    .default_size([400., 360.])
                    .resize(|r| r.max_size([viewport.x - 48., (viewport.y - 100.).max(100.)]));
                if anchored {
                    window = window.anchor(Align2::CENTER_CENTER, Vec2::ZERO);
                }
                rect = window.show(ctx, contents).unwrap().response.rect;
            }
        },
    );
    rect
}

#[test]
fn windows_recover_pre_keyboard_size_and_position_after_animated_insets() {
    let mut vanilla_loses_size = false;
    for (viewport, keyboard_height) in [(vec2(873., 393.), 180.), (vec2(1194., 834.), 348.)] {
        for anchored in [false, true] {
            for restored in [false, true] {
                let ctx = Context::default();
                ctx.set_global_style(crate::theme::style());
                let mut original = Rect::NOTHING;
                for _ in 0..5 {
                    original = draw(&ctx, viewport, restored, anchored);
                }
                ctx.memory_mut(|m| m.request_focus(Id::unique("editor")));
                for fraction in [0.25, 0.5, 0.75, 1., 1., 1.] {
                    draw(
                        &ctx,
                        viewport - vec2(0., keyboard_height * fraction),
                        restored,
                        anchored,
                    );
                }
                let mut returned = Rect::NOTHING;
                for fraction in [0.75, 0.5, 0.25, 0., 0., 0.] {
                    returned = draw(
                        &ctx,
                        viewport - vec2(0., keyboard_height * fraction),
                        restored,
                        anchored,
                    );
                }
                if restored {
                    assert!(
                        (returned.size() - original.size()).length() <= 1.,
                        "Size: {viewport:?}/{anchored}: {original:?} -> {returned:?}"
                    );
                    assert!(
                        (returned.min - original.min).length() <= 1.,
                        "Position: {original:?} -> {returned:?}"
                    );
                } else {
                    // The same real egui window without the safeguard loses its size.
                    vanilla_loses_size |= returned.height() < original.height() - 20.;
                }
            }
        }
    }
    assert!(
        vanilla_loses_size,
        "The regression fixture must expose the original egui shrink"
    );
}

#[test]
fn rotation_during_keyboard_input_keeps_new_windows_inside_the_new_viewport() {
    let ctx = Context::default();
    let landscape = vec2(1194., 834.);
    for _ in 0..4 {
        draw(&ctx, landscape, true, false);
    }
    ctx.memory_mut(|m| m.request_focus(Id::unique("editor")));
    draw(&ctx, vec2(1194., 486.), true, false);
    let portrait = vec2(834., 1194.);
    let mut rect = Rect::NOTHING;
    for _ in 0..4 {
        rect = draw(&ctx, portrait, true, false);
    }
    assert!(
        Rect::from_min_size(pos2(0., 0.), portrait)
            .expand(1.)
            .contains_rect(rect)
    );
}

#[test]
fn title_bar_close_accepts_taps_around_the_icon_only() {
    for (offset, should_close) in [
        (Vec2::ZERO, true),
        (vec2(-13., 0.), true),
        (vec2(13., 0.), true),
        (vec2(0., 13.), true),
        (vec2(0., -13.), true),
        (vec2(-26., 0.), false),
    ] {
        let ctx = Context::default();
        ctx.set_global_style(crate::theme::style());
        let mut open = true;
        let mut frame = |events| {
            let mut rect = Rect::NOTHING;
            let _ = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(873., 393.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    rect = Window::new("Grid", Id::unique("grid"))
                        .open(&mut open)
                        .default_pos([30., 20.])
                        .show(ctx, |ui| ui.set_min_size(vec2(300., 160.)))
                        .unwrap()
                        .response
                        .rect;
                },
            );
            rect
        };
        for _ in 0..3 {
            frame(vec![]);
        }
        let pos = frame(vec![]).right_top() + vec2(-22., 22.) + offset;
        let mut router = crate::touch::TouchRouter::default();
        for phase in [egui::TouchPhase::Start, egui::TouchPhase::End] {
            let time = ctx.input(|i| i.time) + 0.02;
            let (events, canceled) = router.event_with_context(&ctx, phase, 1, pos, time);
            assert!(!canceled);
            frame(events);
        }
        assert_eq!(!open, should_close, "offset {offset:?}");
    }
}

#[test]
fn right_hand_title_controls_preserve_geometry_and_hide_only_the_body() {
    for viewport in [vec2(320., 590.), vec2(873., 393.)] {
        let ctx = Context::default();
        ctx.set_global_style(crate::theme::style());
        let title = "A very long floating window title that cannot fit on a narrow phone";
        let mut open = true;
        let mut frame = |events| {
            let mut bounds = Rect::NOTHING;
            let mut body = false;
            let output = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, viewport)),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    let result = Window::new(title, Id::unique("title-control-test"))
                        .open(&mut open)
                        .default_pos([24., 36.])
                        .default_size([214., 170.])
                        .show(ctx, |ui| {
                            body = true;
                            ui.set_min_size(ui.available_size());
                        })
                        .unwrap();
                    assert_eq!(body, result.inner.is_some());
                    bounds = result.response.rect;
                },
            );
            // egui measures new window layers invisibly for the first frame.
            if bounds.width() == 0.
                || !output
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(_)))
            {
                return (bounds, body);
            }
            let caption = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == title => Some(s.clip_rect),
                    _ => None,
                })
                .unwrap();
            assert!(
                caption.right() <= bounds.right() - 112.,
                "{caption:?} {bounds:?} body {body}"
            );
            assert!((caption.left() - bounds.left() - 6.).abs() < 1.);
            (bounds, body)
        };
        for _ in 0..3 {
            frame(vec![]);
        }
        let (normal, _) = frame(vec![]);
        let mut router = crate::touch::TouchRouter::default();
        let mut tap = |rect: Rect, x: f32| {
            let pos = rect.right_top() + vec2(-x, 22.);
            for phase in [egui::TouchPhase::Start, egui::TouchPhase::End] {
                let time = ctx.input(|i| i.time) + 0.02;
                let (events, canceled) = router.event_with_context(&ctx, phase, 1, pos, time);
                assert!(!canceled);
                frame(events);
            }
            frame(vec![]);
            frame(vec![])
        };
        let (small, body) = tap(normal, 96.);
        assert!(!body && small.height() <= 45.);
        assert_eq!(small.width(), normal.width());
        assert_eq!(tap(small, 96.), (normal, true));
        let (full, body) = tap(normal, 59.);
        assert!(body && (full.size() - viewport + Vec2::splat(6.)).length() < 1.);
        let (small, body) = tap(full, 96.);
        assert!(!body && small.height() <= 45.);
        assert_eq!(tap(small, 96.), (full, true));
        assert_eq!(tap(full, 59.), (normal, true));
        assert!(open);
    }
}
