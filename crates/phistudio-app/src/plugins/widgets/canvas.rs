use super::super::{drawing, images::Textures};
use egui::{Event, Pos2, TouchPhase, Ui};
use phistudio_sdk::{CanvasEvent, CanvasFrame, CanvasTransform, DrawLayer, InputPhase, Viewport};
use std::collections::BTreeSet;

#[derive(Default, Clone)]
struct State {
    pointers: BTreeSet<u64>,
    next: f64,
    last: Option<FrameScope>,
    rect: Option<egui::Rect>,
    focused: bool,
}

// A hidden tab, a new document or Android cancellation ends all existing contacts.
#[derive(Clone, Copy, Default)]
struct FrameScope {
    number: u64,
    document: phistudio_sdk::DocumentVersion,
    canceled: bool,
}
fn scope_key() -> egui::Id {
    egui::Id::unique("canvas-frame-scope")
}
pub(crate) fn begin_frame(
    ctx: &egui::Context,
    document: phistudio_sdk::DocumentVersion,
    canceled: bool,
) {
    ctx.data_mut(|d| {
        let frame = d.get_temp_mut_or_default::<FrameScope>(scope_key());
        frame.number = frame.number.wrapping_add(1);
        frame.canceled = canceled;
        frame.document = document;
    });
}

pub(in crate::plugins) fn show(
    ui: &mut Ui,
    name: &str,
    height: f32,
    fps: u8,
    transform: CanvasTransform,
    layers: &[DrawLayer],
    images: &Textures,
) -> Option<serde_json::Value> {
    let id = ui.make_persistent_id(("interactive-canvas", name));
    let size = egui::vec2(ui.available_width().max(1.), height);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let response = ui.interact(rect, id, egui::Sense::click_and_drag());
    let visible = rect.intersect(ui.clip_rect());
    let viewport = Viewport {
        size: size.into(),
        timeline: None,
    };
    if visible.is_positive() {
        ui.painter().rect_filled(rect, 3., crate::theme::base());
        drawing::paint_transformed(ui.painter(), rect, &viewport, layers, images, transform);
        if ui.is_enabled() {
            crate::scroll::reserve(ui, visible)
        }
    }
    let mut state = ui.data_mut(|d| d.get_temp::<State>(id)).unwrap_or_default();
    let (time, active) = ui.input(|i| (i.time, i.raw.focused));
    let scope = ui
        .data_mut(|d| d.get_temp::<FrameScope>(scope_key()))
        .unwrap_or_default();
    let interrupted = state.last.is_some_and(|last| {
        last.document != scope.document || scope.number.wrapping_sub(last.number) > 1
    });
    state.last = Some(scope);
    let enabled = ui.is_enabled() && visible.is_positive() && active && !scope.canceled;
    let changed = interrupted || state.rect != Some(rect);
    let mut events = vec![];
    if (changed || !enabled) && !state.pointers.is_empty() {
        events.push(CanvasEvent::Cancel);
        state.pointers.clear();
    }
    let had_focus = response.has_focus() && !interrupted;
    if (!enabled || interrupted) && response.has_focus() {
        response.surrender_focus()
    }
    if enabled {
        let raw = ui.input(|i| i.events.clone());
        let touch = raw.iter().any(|e| matches!(e, Event::Touch { .. }));
        let local = |pos: Pos2| -> [f32; 2] {
            ((pos - rect.min - egui::Vec2::from(transform.offset)) / transform.scale).into()
        };
        for event in raw {
            let pointer = match event {
                Event::Touch {
                    id,
                    phase,
                    pos,
                    force,
                    ..
                } => Some((
                    id.0,
                    match phase {
                        TouchPhase::Start => InputPhase::Begin,
                        TouchPhase::Move => InputPhase::Update,
                        TouchPhase::End => InputPhase::End,
                        TouchPhase::Cancel => InputPhase::Cancel,
                    },
                    pos,
                    force.unwrap_or_default(),
                )),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    ..
                } if !touch => Some((
                    u64::MAX,
                    if pressed {
                        InputPhase::Begin
                    } else {
                        InputPhase::End
                    },
                    pos,
                    1.,
                )),
                Event::PointerMoved(pos) if !touch => Some((u64::MAX, InputPhase::Update, pos, 1.)),
                Event::PointerGone if !touch && state.pointers.remove(&u64::MAX) => {
                    events.push(CanvasEvent::Cancel);
                    None
                }
                Event::MouseWheel { delta, .. } if response.hovered() => {
                    events.push(CanvasEvent::Scroll {
                        delta: delta.into(),
                    });
                    None
                }
                Event::Key {
                    key,
                    modifiers,
                    pressed,
                    ..
                } if had_focus => {
                    if key == egui::Key::Escape {
                        response.surrender_focus();
                    }
                    events.push(CanvasEvent::Key {
                        key: format!("{key:?}"),
                        pressed,
                        shift: modifiers.shift,
                        command: modifiers.command,
                        alt: modifiers.alt,
                    });
                    None
                }
                Event::Text(text) if had_focus && text.len() <= 4096 => {
                    events.push(CanvasEvent::Text { text });
                    None
                }
                _ => None,
            };
            if let Some((id, phase, pos, pressure)) = pointer {
                if phase == InputPhase::Begin
                    && visible.contains(pos)
                    && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
                    && state.pointers.len() < 16
                {
                    state.pointers.insert(id);
                    response.request_focus();
                }
                if state.pointers.contains(&id) {
                    events.push(CanvasEvent::Pointer {
                        id,
                        phase,
                        position: local(pos),
                        pressure,
                    });
                    if matches!(phase, InputPhase::End | InputPhase::Cancel) {
                        state.pointers.remove(&id);
                    }
                }
            }
            if events.len() >= 256 {
                events = vec![CanvasEvent::Cancel];
                state.pointers.clear();
                break;
            }
        }
    }
    let focused = enabled && response.has_focus();
    let tick = enabled && fps > 0 && time >= state.next;
    if tick {
        state.next = time + 1. / f64::from(fps)
    }
    if enabled && fps > 0 {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(
                (state.next - time).clamp(0., 1.),
            ));
    }
    let send = (enabled && (changed || tick)) || state.focused != focused || !events.is_empty();
    let commit = state.pointers.is_empty()
        && events.iter().any(|e| {
            matches!(
                e,
                CanvasEvent::Pointer {
                    phase: InputPhase::End,
                    ..
                } | CanvasEvent::Key { pressed: true, .. }
            )
        })
        && !events.iter().any(|e| {
            matches!(
                e,
                CanvasEvent::Cancel
                    | CanvasEvent::Pointer {
                        phase: InputPhase::Cancel,
                        ..
                    }
            )
        });
    state.focused = focused;
    state.rect = enabled.then_some(rect);

    ui.data_mut(|d| d.insert_temp(id, state));
    send.then(|| {
        let canvas = CanvasFrame {
            time,
            size: size.into(),
            focused,
            events,
        };
        serde_json::json!({"canvas":canvas,"commit":commit})
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput, TouchDeviceId, TouchId};
    #[test]
    fn canvas_captures_two_contacts_without_synthetic_mouse_and_cancels_on_blur() {
        let ctx = Context::default();
        let frame = |events, focus| {
            let mut out = None;
            let _ = crate::gui::run_headless(
                ctx.clone(),
                RawInput {
                    events,
                    focused: focus,
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default_margins().show(root, |ui| {
                            out = show(
                                ui,
                                "pad",
                                160.,
                                0,
                                CanvasTransform::default(),
                                &[],
                                &Textures::new(),
                            );
                        })
                    });
                },
            );
            out
        };
        let touch = |id, phase| Event::Touch {
            device_id: TouchDeviceId(2),
            id: TouchId(id),
            phase,
            pos: egui::pos2(45., 45.),
            force: Some(0.5),
        };
        frame(vec![], true);
        let start = frame(
            vec![
                touch(1, TouchPhase::Start),
                touch(2, TouchPhase::Start),
                Event::PointerMoved(egui::pos2(45., 45.)),
            ],
            true,
        )
        .unwrap();
        assert_eq!(start["canvas"]["events"].as_array().unwrap().len(), 2);
        assert_eq!(start["commit"], false);
        let release = frame(vec![touch(1, TouchPhase::End)], true).unwrap();
        assert_eq!(release["commit"], false);
        let blur = frame(vec![], false).unwrap();
        assert_eq!(blur["canvas"]["events"][0]["kind"], "cancel");
        assert_eq!(blur["commit"], false);
        frame(vec![], true);
        let tap = frame(
            vec![touch(2, TouchPhase::Start), touch(2, TouchPhase::End)],
            true,
        )
        .unwrap();
        assert_eq!(tap["commit"], true);
    }
}
