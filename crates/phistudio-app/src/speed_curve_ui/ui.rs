use super::*;
use crate::{
    i18n::{format, tr},
    theme,
};
use phistudio_core::Command;
impl Workbench {
    pub(crate) fn speed_curve_window(&mut self, ctx: &egui::Context) {
        let blocked = self.modal_open_except_speed_curve()
            || self.show_projects
            || self.preview.fullscreen
            || self.playtest.active();
        let id = self.speed_curve_note();
        let mut state = std::mem::take(&mut self.speed_curve);
        if !state.open {
            let _ = state.poll();
            self.speed_curve = state;
            return;
        }
        state.input_canceled |= ctx.input(|i| {
            !i.raw.focused
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Touch {
                            phase: egui::TouchPhase::Cancel,
                            ..
                        }
                    )
                })
        });
        if blocked
            || ctx.input(|i| {
                !i.raw.focused
                    || i.events.iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::Touch {
                                phase: egui::TouchPhase::Cancel,
                                ..
                            }
                        )
                    })
            })
        {
            state.navigation = Default::default();
            state.context = None;
        }
        if state.input_canceled || blocked {
            state.cancel();
        }
        if let Some(id) = id {
            let target = Target {
                session: self.session,
                revision: self.editor.revision(),
                id,
                modern: self
                    .project_options
                    .rpe_speed_enabled(self.editor.document()),
            };
            let horizon = state
                .native_clock
                .filter(|c| c.0 == target.session && c.1 == target.revision)
                .map(|c| c.2);
            if state.clock_required && horizon.is_none() {
                if !state.clock_waiting {
                    state.cancel();
                    state.serial = state.serial.wrapping_add(1);
                    state.queued = None;
                    state.source = None;
                    state.profile = None;
                    state.error = None;
                }
                state.clock_waiting = true;
            } else if state.target != Some(target) || state.clock_waiting {
                state.clock_waiting = false;
                let different = state
                    .target
                    .is_none_or(|old| old.id != id || old.session != target.session);
                state.cancel();
                state.serial = state.serial.wrapping_add(1);
                state.queued = None;
                state.target = Some(target);
                state.profile = None;
                match SpeedCurveSource::capture(self.editor.document(), id) {
                    Ok(mut source) => {
                        source.native_horizon = horizon;
                        state.navigation_limit = horizon
                            .map(|s| self.editor.document().tempo().beat_at(s) - 1. / 1920.)
                            .unwrap_or(1_000_000.)
                            .max(0.05);
                        if different
                            || state
                                .source
                                .as_ref()
                                .is_some_and(|old| old.note.start_time != source.note.start_time)
                        {
                            state.selected = None;
                            state.range = source
                                .recipe(state.layer)
                                .map(|r| r.range)
                                .unwrap_or_else(|| {
                                    let hit = source.note.start_time.as_f64();
                                    [
                                        Beat::from_grid((hit - 8.).max(0.), 1920)
                                            .unwrap_or(Beat::ZERO),
                                        Beat::from_grid((hit + 2.).max(1.), 1920)
                                            .unwrap_or(Beat::ONE),
                                    ]
                                });
                            if let Some(horizon) = source.native_horizon {
                                let end = self.editor.document().tempo().beat_at(horizon);
                                if let Ok(end) = Beat::from_grid(end, 192_000)
                                    .and_then(|b| b.checked_sub(Beat::new(0, 1, 1920)?))
                                    && end > state.range[0]
                                {
                                    state.range[1] = state.range[1].min(end);
                                }
                            }
                            expand_nonlinear_range(&source, state.layer, &mut state.range);
                            state.play_range = state.range;
                            state.context = None;
                            state.navigation = Default::default();
                            state.range_text = state.range.map(|b| b.to_string());
                            state.fit_view = true;
                        }
                        state.source = Some(Arc::new(source));
                        state.load();
                    }
                    Err(error) => {
                        state.source = None;
                        state.error = Some(error.to_string());
                    }
                }
            }
        } else {
            state.cancel();
            if state.target.is_some() {
                state.serial = state.serial.wrapping_add(1);
                state.queued = None;
            }
            state.target = None;
            state.source = None;
            state.profile = None;
        }
        let apply = state.poll();
        let mut open = true;
        let mut history = None;
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if escape && !blocked {
            if state.dismiss_context() || state.drag.is_some() || ctx.egui_wants_keyboard_input() {
                state.cancel();
            } else {
                open = false;
            }
        }
        let screen = ctx.viewport_rect();
        let size = (screen.size() - egui::vec2(24., 36.))
            .clamp(egui::vec2(180., 180.), egui::vec2(960., 680.));
        crate::i18n::window("Note speed curve")
            .open(&mut open)
            .default_size(size)
            .default_pos(egui::pos2(
                screen.center().x - size.x * 0.5,
                screen.top() + ((screen.height() - size.y) * 0.5).min(44.),
            ))
            .resize(|r| {
                r.min_size(egui::vec2(320., 194.).min(size))
                    .max_size((screen.size() - egui::vec2(12., 16.)).max(size))
            })
            .show(ctx, |ui| {
                ui.take_available_height();
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                if blocked || apply.is_some() {
                    ui.disable()
                }
                let Some(id) = id else {
                    ui.label(tr("Select exactly one note to edit its speed curve."));
                    return;
                };
                let layout = Layout::new(ui);
                history = self.curve_toolbar(ui, &mut state, layout != Layout::Popup);
                let error_height = state.error.as_ref().map_or(0., |error| {
                    ui.fonts_mut(|fonts| {
                        fonts
                            .layout(
                                tr(error),
                                egui::TextStyle::Body.resolve(ui.style()),
                                crate::theme::flick(),
                                ui.available_width(),
                            )
                            .size()
                            .y
                            + 8.
                    })
                });
                let height = (ui.available_height() - error_height).max(88.);
                let inline = !state.inspector_hidden && layout != Layout::Popup;
                let width = ui.available_width();
                let gap = ui.spacing().item_spacing;
                let (canvas_width, canvas_height) = match layout {
                    Layout::Side if inline => (
                        width - (width * 0.30).round().clamp(240., 306.) - gap.x,
                        height,
                    ),
                    Layout::Below if inline => (width, (height * 0.48).max(height - 360.)),
                    _ => (width, height),
                };
                let size = egui::vec2(canvas_width, canvas_height);
                if inline && layout == Layout::Side {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(canvas_width, height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| self.curve_canvas(ui, &mut state, id, size),
                        );
                        ui.vertical(|ui| {
                            inspector::docked(ui, &mut state, self.transport.beat, height)
                        });
                    });
                } else {
                    ui.allocate_ui(egui::vec2(width, canvas_height), |ui| {
                        self.curve_canvas(ui, &mut state, id, size)
                    });
                    if inline {
                        inspector::docked(
                            ui,
                            &mut state,
                            self.transport.beat,
                            height - canvas_height - gap.y,
                        );
                    }
                }
                if let Some(error) = &state.error {
                    ui.colored_label(crate::theme::flick(), tr(error));
                }
                if state.worker.is_some() || state.queued.is_some() {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(16));
                }
            });
        if let Some(anchor) = state.context {
            let mut context_open = true;
            crate::i18n::window("Curve actions")
                .id(egui::Id::unique("speed-curve-context"))
                .open(&mut context_open)
                .resizable(false)
                .default_pos(anchor)
                .default_width((screen.width() - 32.).min(336.))
                .show(ctx, |ui| {
                    if blocked || apply.is_some() {
                        ui.disable()
                    }
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    inspector::show(
                        ui,
                        &mut state,
                        self.transport.beat,
                        (screen.height() - 96.).clamp(90., 520.),
                    );
                });
            if !context_open {
                state.context = None;
            }
        }
        if !ctx.egui_wants_keyboard_input() && !blocked && !state.commit_pending {
            if ctx
                .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z))
            {
                state.cancel();
                history = Some(ctx.input(|i| i.modifiers.shift));
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                self.toggle_curve_playback(&state);
            }
            if ctx
                .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::S))
            {
                self.save_action();
            }
            if ctx
                .input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            {
                state.delete_selected();
            }
        }
        if !open {
            state.close();
        }
        self.speed_curve = state;
        if let Some(edit) = apply
            && self.speed_curve.open
            && self.session == self.speed_curve.target.map_or(u64::MAX, |t| t.session)
        {
            let revision = self.editor.revision();
            self.execute(Command::EditSpeedCurve(edit));
            if self.editor.revision() != revision {
                // The draft is now the committed curve. Do not roll its selected beat
                // back to the old point at the same index while loading the revision.
                self.speed_curve.preview = None;
            } else {
                self.speed_curve.cancel();
            }
        }
        if let Some(redo) = history {
            self.history_step(redo);
        }
    }
    fn curve_canvas(&mut self, ui: &mut egui::Ui, state: &mut State, id: NoteId, size: egui::Vec2) {
        ui.set_width(size.x);
        let status = size.y >= 166.;
        let status_height = if size.x < 455. { 36. } else { 20. };
        let plot_height = size.y
            - if status {
                status_height + ui.spacing().item_spacing.y
            } else {
                0.
            };
        if state.profile.is_some() {
            let selected = state.selected;
            if graph::canvas(
                ui,
                state,
                self.timeline.division,
                &mut self.transport.beat,
                plot_height,
            ) {
                self.transport.playing = false;
            }
            if state.selected.is_some() && state.selected != selected {
                state.view_settings = false;
            }
        } else {
            ui.allocate_ui_with_layout(
                egui::vec2(size.x, plot_height),
                egui::Layout::centered_and_justified(egui::Direction::TopDown),
                |ui| {
                    if state.worker.is_some() || state.clock_waiting {
                        ui.spinner().on_hover_text(tr("Loading speed curve…"));
                    }
                },
            );
        }
        if status {
            note_status(ui, id, status_height);
        }
    }
}
impl State {
    pub(super) fn delete_selected(&mut self) {
        let Some(index) = self
            .selected
            .filter(|i| self.points.get(*i).is_some_and(|p| !p.fixed))
        else {
            return;
        };
        self.points.remove(index);
        if index > 0 {
            self.points[index - 1].easing = Some(1);
        }
        self.selected = None;
        self.drag = None;
        self.request_fit(true);
    }
}
#[derive(PartialEq)]
enum Layout {
    Side,
    Below,
    Popup,
}

impl Layout {
    fn new(ui: &egui::Ui) -> Self {
        if ui.available_width() >= 680. && ui.available_height() >= 220. {
            Self::Side
        } else if ui.available_height() >= 425. {
            Self::Below
        } else {
            Self::Popup
        }
    }
}

fn note_status(ui: &mut egui::Ui, id: NoteId, height: f32) {
    let title = format(
        "Line {0} · Note {1}",
        &[(id.line + 1).to_string(), (id.index + 1).to_string()],
    );
    let notice = tr("Speed events belong to the judge line and affect all its notes.");
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let at = rect.min + egui::vec2(0., 10.);
    let label = painter.text(
        at,
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(12.),
        theme::accent(),
    );
    let start = if height > 20. {
        at + egui::vec2(0., 16.)
    } else {
        at + egui::vec2(label.width() + 10., 0.)
    };
    let galley = theme::rows::single_line(
        ui,
        &notice,
        (rect.right() - start.x).max(1.),
        egui::FontId::proportional(11.),
        theme::caption(),
    );
    painter.galley(
        start - egui::vec2(0., galley.size().y * 0.5),
        galley,
        theme::caption(),
    );
    response.on_hover_text(notice);
}

// Do not truncate an imported nonlinear event merely to establish the initial view.
pub(super) fn expand_nonlinear_range(
    source: &SpeedCurveSource,
    layer: usize,
    range: &mut [Beat; 2],
) {
    let Some(events) = source.layers.get(layer) else {
        return;
    };
    for raw in events {
        if raw["bezier"].as_u64().unwrap_or(0) == 0 && raw["easingType"].as_i64().unwrap_or(1) <= 1
        {
            continue;
        }
        let Ok(event) = phistudio_core::LineEvent::read(phistudio_core::EventType::Speed, raw)
        else {
            continue;
        };
        if event.start == event.end {
            continue;
        }
        if event.start_time < range[0] && event.end_time > range[0] {
            range[0] = event.start_time.max(Beat::ZERO);
        }
        if event.start_time < range[1] && event.end_time > range[1] {
            range[1] = event.end_time;
        }
    }
}
