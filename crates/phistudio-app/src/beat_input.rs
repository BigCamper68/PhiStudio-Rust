//! Playhead shortcut for absolute beat positions only. Scroll panels defer their pointer click
//! until release, so track the original touch independently of that click.
use egui::{Context, Event, Id, PointerButton, Pos2, Response, TouchId, TouchPhase, Ui};

const HOLD_SECONDS: f64 = 0.5;

#[derive(Clone, Copy)]
struct Press {
    origin: Pos2,
    touch: Option<TouchId>,
    start: f64,
    owner: Option<Id>,
    fired: bool,
    released: bool,
}

fn key() -> Id {
    Id::unique("beat-field-press")
}

pub(crate) fn begin_frame(ctx: &Context, canceled: bool) {
    let mut press = ctx.data_mut(|d| d.get_temp::<Press>(key()));
    ctx.input(|input| {
        if canceled || !input.raw.focused || input.multi_touch().is_some() {
            press = None;
            return;
        }
        if press.is_some_and(|p| p.released || p.owner.is_none()) {
            press = None;
        }
        let touch_frame = input
            .events
            .iter()
            .any(|e| matches!(e, Event::Touch { .. }));
        for event in &input.events {
            let (touch, phase, pos) = match *event {
                Event::Touch { id, phase, pos, .. } => (Some(id), phase, pos),
                _ if touch_frame || press.is_some_and(|p| p.touch.is_some()) => continue,
                Event::PointerButton {
                    button: PointerButton::Primary,
                    pressed,
                    pos,
                    ..
                } => (
                    None,
                    if pressed {
                        TouchPhase::Start
                    } else {
                        TouchPhase::End
                    },
                    pos,
                ),
                Event::PointerMoved(pos) => (None, TouchPhase::Move, pos),
                Event::PointerGone if !press.is_some_and(|p| p.released) => {
                    press = None;
                    continue;
                }
                _ => continue,
            };
            if phase == TouchPhase::Start {
                press = Some(Press {
                    origin: pos,
                    touch,
                    start: input.time,
                    owner: None,
                    fired: false,
                    released: false,
                });
            } else if let Some(p) = &mut press {
                if p.touch != touch || phase == TouchPhase::Cancel || p.origin.distance(pos) > 8. {
                    press = None;
                } else if phase == TouchPhase::End {
                    p.released = true;
                }
            }
        }
    });
    ctx.data_mut(|d| {
        if let Some(press) = press {
            d.insert_temp(key(), press);
        } else {
            d.remove::<Press>(key());
        }
    });
}

fn held(ui: &Ui, response: &Response) -> bool {
    let Some(mut press) = ui.data_mut(|d| d.get_temp::<Press>(key())) else {
        return false;
    };
    if !response.enabled()
        || press.owner.is_some_and(|id| id != response.id)
        || !response
            .rect
            .intersect(ui.clip_rect())
            .contains(press.origin)
        || ui.ctx().layer_id_at(press.origin) != Some(response.layer_id)
    {
        return false;
    }
    press.owner = Some(response.id);
    let elapsed = ui.input(|input| input.time) - press.start;
    let fire = !press.fired && elapsed >= HOLD_SECONDS;
    press.fired |= fire;
    ui.data_mut(|d| d.insert_temp(key(), press));
    if press.fired {
        // Also discard the deferred panel tap on the release frame.
        response.surrender_focus();
    } else if !press.released {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(
                (HOLD_SECONDS - elapsed).max(0.),
            ));
    }
    if fire {
        ui.ctx().request_repaint();
    }
    fire
}

pub(crate) fn position(ui: &Ui, response: &Response, beat: f64) -> Option<f64> {
    (held(ui, response) && beat.is_finite()).then(|| (beat * 10.).round() / 10.)
}

pub(crate) fn fill(ui: &Ui, response: &Response, text: &mut String, beat: f64) -> bool {
    if let Some(position) = position(ui, response, beat) {
        *text = position.to_string();
        return true;
    }
    false
}

pub(crate) fn edit(ui: &mut Ui, text: &mut String, beat: f64) {
    sized(ui, text, beat, ui.spacing().text_edit_width);
}

pub(crate) fn sized(ui: &mut Ui, text: &mut String, beat: f64, width: f32) {
    let response = ui.add(egui::TextEdit::singleline(text).desired_width(width));
    fill(ui, &response, text, beat);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{scroll::TouchScroll as _, touch::TouchRouter};

    #[test]
    fn phone_hold_fills_once_and_suppresses_deferred_tap() {
        for scroll in [false, true] {
            let ctx = Context::default();
            let mut router = TouchRouter::default();
            let mut value = "4".to_owned();
            let mut frame = |time: f64, events: Vec<Event>, cursor: f64| {
                let mut pos = Pos2::ZERO;
                let _ = crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        time: Some(time),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        crate::scroll::begin_frame(ctx);
                        begin_frame(ctx, false);
                        ctx.root_ui(|root| {
                            egui::CentralPanel::default_margins().show(root, |ui| {
                                egui::ScrollArea::vertical().max_height(120.).touch_show_y(
                                    ui,
                                    |ui| {
                                        let response = ui.text_edit_singleline(&mut value);
                                        pos = response.rect.center();
                                        fill(ui, &response, &mut value, cursor);
                                        if scroll {
                                            ui.add_space(400.);
                                        }
                                    },
                                );
                            })
                        });
                    },
                );
                (pos, value.clone())
            };
            let (pos, _) = frame(0., vec![], 0.);
            let mut touch = |phase, time| router.event_with_context(&ctx, phase, 1, pos, time).0;
            frame(0.1, touch(TouchPhase::Start, 0.1), 0.);
            assert_eq!(frame(0.4, vec![], 5.).1, "4");
            assert_eq!(frame(0.7, vec![], 17.559).1, "17.6");
            assert_eq!(frame(0.9, touch(TouchPhase::End, 0.9), 18.).1, "17.6");
            assert!(!ctx.egui_wants_keyboard_input());
            frame(1., touch(TouchPhase::Start, 1.), 2.);
            assert_eq!(frame(1.1, touch(TouchPhase::End, 1.1), 2.).1, "17.6");
            assert!(ctx.egui_wants_keyboard_input());
        }
    }

    #[test]
    fn canceled_moved_and_disabled_presses_leave_the_field_untouched() {
        for case in ["cancel", "move", "second", "disabled"] {
            let ctx = Context::default();
            let mut router = TouchRouter::default();
            let mut value = "1:2/3".to_owned();
            let mut point = Pos2::ZERO;
            for step in 0..4 {
                let (events, canceled) = match (step, case) {
                    (1, _) => router.event_with_context(&ctx, TouchPhase::Start, 1, point, 0.1),
                    (2, "move") => router.event_with_context(
                        &ctx,
                        TouchPhase::Move,
                        1,
                        point + egui::vec2(0., 10.),
                        0.2,
                    ),
                    (2, "second") => {
                        router.event_with_context(&ctx, TouchPhase::Start, 2, point, 0.2)
                    }
                    (2, "cancel") => {
                        router.event_with_context(&ctx, TouchPhase::Cancel, 1, point, 0.2)
                    }
                    _ => (vec![], false),
                };
                let _ = crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        time: Some([0., 0.1, 0.2, 1.][step]),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        begin_frame(ctx, canceled);
                        ctx.root_ui(|root| {
                            egui::CentralPanel::default_margins().show(root, |ui| {
                                let r = ui.add_enabled(
                                    case != "disabled",
                                    egui::TextEdit::singleline(&mut value),
                                );
                                point = r.rect.center();
                                fill(ui, &r, &mut value, 17.6);
                            })
                        });
                    },
                );
            }
            assert_eq!(value, "1:2/3", "{case}");
        }
    }
}
