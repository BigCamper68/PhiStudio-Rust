//! Transient grid coordinates and stable object selections. Never record gestures in history.
use super::Workbench;
use crate::{
    advanced_ui::RightMode,
    grid_input::{Gesture, Grid, Intent},
};
use egui::{Rect, Stroke, Ui, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Cursor {
    line: usize,
    surface: u8,
    x: f64,
    beat: f64,
    touch: bool,
    alpha: f32,
    preview: Option<[f64; 4]>,
    selection_box: bool,
}

impl Cursor {
    pub fn approach(mut self, previous: Option<Self>, dt: f32) -> Self {
        if let Some(last) = previous
            && last.surface == self.surface
            && last.line == self.line
            && last.touch == self.touch
            && (last.beat - self.beat).abs() < 10.
        {
            let weight = (-f64::from(dt) * 32.).exp();
            self.x += (last.x - self.x) * weight;
            self.beat += (last.beat - self.beat) * weight;
        }
        self
    }
    pub fn valid(self) -> bool {
        self.preview.is_none_or(|a| a.iter().all(|n| n.abs() < 1e8))
            && self.line < 1_000_000
            && self.surface <= 6
            && self.x.abs() <= 1e7
            && self.beat.abs() <= 1e9
            && (0.0..=1.).contains(&self.alpha)
    }
}

// A marker can move through the divider, but not through a neighbouring
// line column or into the surrounding editor controls.
fn marker_bounds(grid: Grid, pane: Grid, right: bool) -> Rect {
    if right {
        let mut visible = pane.event_rect.intersect(grid.event_rect);
        if visible.is_positive() && visible.left() == grid.event_rect.left() {
            visible.min.x = grid.rect.right();
        }
        visible
    } else {
        let mut visible = pane.rect.intersect(grid.rect);
        if visible.is_positive() && visible.right() == grid.rect.right() {
            visible.max.x = grid.event_rect.left();
        }
        visible
    }
}

impl Workbench {
    pub(super) fn selected_keys(&self) -> Vec<u64> {
        let selection = self.selection();
        let stories = self.story_selection();
        let mut keys: Vec<_> = selection
            .notes
            .iter()
            .filter_map(|id| self.editor.note_key(*id))
            .chain(
                selection
                    .events
                    .iter()
                    .filter_map(|id| self.editor.event_key(*id)),
            )
            .chain(stories.iter().filter_map(|id| self.editor.story_key(*id)))
            .take(512)
            .collect();
        keys.sort_unstable();
        keys
    }

    pub(crate) fn peer_color(&self, key: impl FnOnce() -> Option<u64>) -> Option<egui::Color32> {
        let opt = &self.options.presence;
        if !opt.selections
            || !opt.enabled
            || self.multiplayer.peers.is_empty()
            || (opt.hide_playing && self.transport.playing)
        {
            return None;
        }
        let key = key()?;
        self.multiplayer
            .peers
            .iter()
            .find(|peer| {
                !self.multiplayer.presence.hidden.contains(&peer.id)
                    && peer.selection.binary_search(&key).is_ok()
            })
            .map(super::Peer::color)
    }

    // Existing notes are painted by the draft overlay for the duration of a
    // move or resize. A newly drawn Hold has no source key to hide.
    pub(crate) fn peer_moved_notes(&self, line: usize) -> Vec<u64> {
        let opt = &self.options.presence;
        if !self.multiplayer.active()
            || !opt.enabled
            || !opt.previews
            || (opt.hide_playing && self.transport.playing)
        {
            return Vec::new();
        }
        self.multiplayer
            .peers
            .iter()
            .filter(|peer| !self.multiplayer.presence.hidden.contains(&peer.id))
            .filter_map(|peer| match peer.draft.as_ref()? {
                super::draft::Draft::Note {
                    line: source, key, ..
                } if *source == line => *key,
                _ => None,
            })
            .collect()
    }

    fn surface(&self, right: bool) -> u8 {
        match (self.advanced.right_mode, right) {
            (RightMode::Shaders, _) => 3 + u8::from(right),
            (RightMode::NoiseFields, _) => 5 + u8::from(right),
            (_, false) => 0,
            (RightMode::Events, true) => 1,
            (RightMode::Storyboard, true) => 2,
        }
    }

    pub(super) fn share_grid_cursor(&self) -> bool {
        self.options.presence.share_cursor
            && !self.modal_open()
            && (!self.transport.playing || self.timeline.input.is_scrubbing())
    }

    fn capture_cursor(&self, ui: &Ui, grid: Grid) -> Option<Cursor> {
        let (pos, touch, multi) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.any_touches()
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Touch { .. }))
                    || (i.pointer.interact_pos().is_none()
                        && self.multiplayer.cursor.is_some_and(|(_, c)| c.touch))
                    || cfg!(any(target_os = "android", target_os = "ios")),
                i.multi_touch().is_some(),
            )
        });
        if multi
            || (!touch
                && matches!(
                    self.timeline.drag,
                    Some(Gesture::Tap {
                        intent: Intent::Seek | Intent::Pan,
                        ..
                    })
                ))
        {
            return None;
        }
        if touch && !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            let (time, mut last) = self.multiplayer.cursor?;
            last.preview = None;
            last.alpha = (1.5 - time.elapsed().as_secs_f32()).clamp(0., 1.);
            return (last.alpha > 0.).then_some(last);
        }
        self.point_cursor(ui, grid, pos?, touch, true)
    }

    fn point_cursor(
        &self,
        ui: &Ui,
        grid: Grid,
        pos: egui::Pos2,
        touch: bool,
        gesture: bool,
    ) -> Option<Cursor> {
        // Dedicated gestures store only the edited surface. Project both
        // corners through the initiating pane of the complete timeline.
        let selection = self.timeline.drag.as_ref().and_then(Gesture::box_points);
        let frozen = if !gesture {
            None
        } else if let Some((origin, _)) = selection {
            Some((grid, grid.event_rect.contains(origin)))
        } else {
            match &self.timeline.drag {
                Some(
                    Gesture::Create { grid, .. }
                    | Gesture::Resize { grid, .. }
                    | Gesture::Move { grid, .. },
                ) => Some((*grid, false)),
                _ => None,
            }
        };
        let (line, pane, right, pos) = if let Some((pane, right)) = frozen {
            // Keep unbounded coordinates for Box and Hold previews.
            (self.line, pane, right, pos)
        } else {
            // Only a gesture owned by the grid can continue over other UI.
            let captured = touch && self.timeline.input.is_scrubbing();
            if !captured
                && (self.chat_button(grid).contains(pos)
                    || ui.ctx().layer_id_at(pos) != Some(ui.layer_id()))
            {
                return None;
            }
            let right = grid.event_rect.distance_sq_to_pos(pos) < grid.rect.distance_sq_to_pos(pos);
            let (line, pane, visible) = self
                .line_panels(grid, right)
                .into_iter()
                .filter_map(|(line, pane)| {
                    let visible = marker_bounds(grid, pane, right);
                    (visible.is_positive() && (captured || visible.contains(pos)))
                        .then_some((line, pane, visible))
                })
                .min_by(|a, b| {
                    a.2.distance_sq_to_pos(pos)
                        .total_cmp(&b.2.distance_sq_to_pos(pos))
                })?;
            let mut point = visible.clamp(pos);
            // Vertical scrolling uses the full finger displacement, even over
            // the toolbar. Clamping Y would move the shared beat with the viewport.
            if captured
                && gesture
                && matches!(self.timeline.drag, Some(Gesture::Tap { .. }))
                && self.timeline.navigation_axis == Some(false)
            {
                point.y = pos.y;
            }
            (line, pane, right, point)
        };
        let surface = self.surface(right);
        let rect = if right { pane.event_rect } else { pane.rect };
        let project_x = |x: f32| {
            if surface == 0 {
                pane.camera_x + pane.x_delta(x - rect.center().x)
            } else {
                f64::from((x - rect.left()) / rect.width())
            }
        };
        let preview = selection
            .filter(|_| gesture && self.options.presence.share_selection)
            .map(|(origin, current)| {
                [
                    project_x(origin.x),
                    pane.raw_beat(origin.y),
                    project_x(current.x),
                    pane.raw_beat(current.y),
                ]
            });
        // Bound only the touch marker, never the draft or selection corners.
        let point = if touch && frozen.is_some() {
            let clip = if selection.is_some() {
                grid.full_rect()
            } else {
                marker_bounds(grid, pane, right)
            };
            if !clip.is_positive() {
                return None;
            }
            clip.clamp(pos)
        } else {
            pos
        };
        let cursor = Cursor {
            selection_box: selection.is_some(),
            preview,
            line,
            surface,
            x: project_x(point.x),
            beat: grid.raw_beat(point.y),
            touch,
            alpha: 1.,
        };
        cursor.valid().then_some(cursor)
    }

    pub(crate) fn grid_cursors(&mut self, ui: &Ui, grid: Grid, canceled: bool) {
        if !self.multiplayer.active() {
            return;
        }
        let share = self.share_grid_cursor();
        self.multiplayer.touches = if share {
            self.timeline
                .input
                .pinch_points()
                .filter_map(|pos| self.point_cursor(ui, grid, pos, true, false))
                .collect()
        } else {
            vec![]
        };
        let held = ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
        let next = if !share || canceled || !self.multiplayer.touches.is_empty() {
            None
        } else {
            self.capture_cursor(ui, grid)
        };
        self.multiplayer.cursor = next.map(|c| {
            let time = if c.touch && !held {
                self.multiplayer
                    .cursor
                    .map(|v| v.0)
                    .unwrap_or_else(Instant::now)
            } else {
                Instant::now()
            };
            (time, c)
        });
        let opt = &self.options.presence;
        if !opt.enabled || (opt.hide_playing && self.transport.playing) {
            return;
        }
        for peer in &self.multiplayer.peers {
            if self.multiplayer.presence.hidden.contains(&peer.id) {
                continue;
            }
            if opt.previews
                && let Some(draft) = &peer.draft
            {
                let color = peer
                    .color()
                    .linear_multiply(f32::from(opt.cursor_opacity.min(100)) / 100.);
                draft.paint(self, ui, grid, color);
            }
            for (index, c) in self
                .multiplayer
                .presence
                .cursor(peer)
                .into_iter()
                .chain(peer.touches.iter().copied())
                .enumerate()
            {
                if !(if c.touch { opt.touches } else { opt.cursors }) {
                    continue;
                }
                let right = matches!(c.surface, 1 | 2 | 4 | 6);
                if c.surface != self.surface(right) {
                    continue;
                }
                let Some((_, pane)) = self
                    .line_panels(grid, right)
                    .into_iter()
                    .find(|(l, _)| *l == c.line || self.advanced.right_mode.dedicated())
                else {
                    continue;
                };
                let rect = if right { pane.event_rect } else { pane.rect };
                let clip = if c.selection_box {
                    grid.full_rect()
                } else {
                    marker_bounds(grid, pane, right)
                };
                let project = |x: f64, beat: f64| {
                    let x = if c.surface == 0 {
                        pane.x(x)
                    } else {
                        rect.left() + x as f32 * rect.width()
                    };
                    pos2(x, pane.y(beat))
                };
                let pos = project(c.x, c.beat);
                let p = ui.painter_at(grid.full_rect());
                let color = peer
                    .color()
                    .linear_multiply(c.alpha * f32::from(opt.cursor_opacity.min(100)) / 100.);
                if opt.previews
                    && c.selection_box
                    && let Some([x1, b1, x2, b2]) = c.preview
                {
                    let r = Rect::from_two_pos(project(x1, b1), project(x2, b2));
                    crate::timeline::selection_box(&p, r, color);
                }
                // A different viewport must never turn a distant beat into
                // a touch on its own edge.
                if !clip.is_positive() || !clip.contains(pos) {
                    continue;
                }
                if c.touch {
                    p.circle_filled(pos, 8., color.linear_multiply(0.35));
                    p.circle_stroke(pos, 8., Stroke::new(2_f32, color));
                } else {
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            pos,
                            pos + vec2(4., 15.),
                            pos + vec2(8., 9.),
                            pos + vec2(15., 7.),
                        ],
                        color,
                        Stroke::NONE,
                    ));
                }
                if opt.names && index == 0 {
                    p.text(
                        pos + vec2(12., 10.),
                        egui::Align2::LEFT_TOP,
                        &peer.name,
                        egui::FontId::proportional(12.),
                        color,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{grid_input::geometry, touch::TouchRouter};
    use egui::{Context, Event, RawInput, TouchPhase};
    #[test]
    fn touch_and_mouse_share_chart_coordinates_and_pinch_shows_each_finger() {
        let (mut host, _) = super::super::tests::room();
        host.multiplayer.open = false;
        let ctx = Context::default();
        let area = Rect::from_min_size(pos2(0., 0.), vec2(680., 340.));
        let grid = geometry(area, &host);
        let point = grid.rect.center();
        let mut frame = |events: Vec<Event>, cancel| {
            let _ = crate::gui::run_headless(
                ctx.clone(),
                RawInput {
                    screen_rect: Some(area),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default_margins().show(root, |ui| {
                            let events = ui.input(|i| i.events.clone());
                            crate::grid_input::handle(
                                &mut host,
                                &events,
                                grid,
                                area,
                                |_| true,
                                cancel,
                            );
                            host.grid_cursors(ui, grid, cancel);
                            host.chat_overlay(ui, grid);
                        })
                    });
                },
            );
            host.peer()
        };
        frame(vec![], false);
        let mouse = frame(vec![Event::PointerMoved(point)], false)
            .cursor
            .unwrap();
        assert!(!mouse.touch);
        assert!((mouse.beat - grid.raw_beat(point.y)).abs() < 0.001);
        let mut router = TouchRouter::default();
        let (start, cancel) = router.event(TouchPhase::Start, 1, point);
        let finger = frame(start, cancel).cursor.unwrap();
        assert!(finger.touch);
        assert_eq!(finger.x, mouse.x);
        let (pinch, cancel) = router.event(TouchPhase::Start, 2, point + vec2(50., 0.));
        let peer = frame(pinch, cancel);
        assert!(peer.cursor.is_none());
        assert_eq!(peer.touches.len(), 2);
        assert!(peer.touches.iter().all(|c| c.touch));
        assert_ne!(peer.touches[0].x, peer.touches[1].x);
        let (events, cancel) = router.event(TouchPhase::Move, 2, point - vec2(0., 500.));
        let peer = frame(events, cancel);
        assert_eq!(peer.touches.len(), 2);
        assert!((grid.y(peer.touches[1].beat) - grid.rect.top()).abs() < 0.01);
        let third = point + vec2(0., 40.);
        let (events, cancel) = router.event(TouchPhase::Start, 3, third);
        assert_eq!(frame(events, cancel).touches.len(), 3);
        let (events, cancel) = router.event(TouchPhase::End, 3, third);
        assert_eq!(frame(events, cancel).touches.len(), 2);
    }

    #[test]
    fn scrub_touch_tracks_the_chart_past_both_edges_until_canceled() {
        let (mut host, _) = super::super::tests::room();
        host.multiplayer.open = false;
        host.transport.playing = true;
        host.transport.beat = 50.;
        let ctx = Context::default();
        let area = Rect::from_min_size(pos2(0., 0.), vec2(680., 340.));
        let grid = geometry(area, &host);
        let mut router = TouchRouter::default();
        let mut frame = |app: &mut Workbench, phase, point| {
            let (events, cancel) = router.event(phase, 1, point);
            let _ = crate::gui::run_headless(
                ctx.clone(),
                RawInput {
                    screen_rect: Some(area),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default_margins().show(root, |ui| {
                            let events = ui.input(|i| i.events.clone());
                            crate::grid_input::handle(
                                app,
                                &events,
                                geometry(area, app),
                                area,
                                |_| true,
                                cancel,
                            );
                            app.grid_cursors(ui, geometry(area, app), cancel);
                        })
                    });
                },
            );
            app.peer()
        };
        let start = grid.rect.left_center() - vec2(12., 0.);
        let outside = grid.rect.left_bottom() + vec2(-60., 120.);
        let first = frame(&mut host, TouchPhase::Start, start);
        assert!(first.cursor.unwrap().touch);
        let peer = frame(&mut host, TouchPhase::Move, outside);
        let finger = peer.cursor.unwrap();
        assert!(peer.beat > first.beat);
        let current = geometry(area, &host);
        let anchor = first.cursor.unwrap().beat;
        assert!((finger.beat - anchor).abs() < 0.001);
        assert!((current.y(finger.beat) - outside.y).abs() < 0.01);
        assert!((current.x(finger.x) - current.rect.left()).abs() < 0.01);
        for y in [
            outside.y + 60.,
            grid.rect.top() - 70.,
            grid.rect.top() - 100.,
        ] {
            let moved = frame(&mut host, TouchPhase::Move, pos2(start.x, y));
            assert!((moved.cursor.unwrap().beat - anchor).abs() < 0.001);
        }
        let back = frame(&mut host, TouchPhase::Move, grid.rect.center());
        assert!((current.x(back.cursor.unwrap().x) - current.rect.center().x).abs() < 0.01);
        assert!(
            frame(&mut host, TouchPhase::Cancel, outside)
                .cursor
                .is_none()
        );
        assert!(
            frame(&mut host, TouchPhase::Start, outside)
                .cursor
                .is_none()
        );

        // Reproject on another device with a different scroll position.
        host.transport.playing = false;
        host.multiplayer.peers = vec![peer];
        let mut receiver = grid;
        for offset in [-100., 100., 0.] {
            receiver.beat = finger.beat + offset;
            let output = crate::gui::run_headless(
                ctx.clone(),
                RawInput {
                    screen_rect: Some(area),
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default_margins()
                            .show(root, |ui| host.grid_cursors(ui, receiver, false))
                    });
                },
            );
            let ring = output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Circle(c) if c.radius == 8. => Some(c.center),
                _ => None,
            });
            if offset == 0. {
                let expected = pos2(receiver.x(finger.x), receiver.y(finger.beat));
                assert!(ring.unwrap().distance(expected) < 0.01);
            } else {
                assert!(ring.is_none());
            }
        }
    }

    #[test]
    fn box_and_hold_previews_survive_dragging_outside_the_grid() {
        use phistudio_core::{Beat, NoteKind};
        let mut host = Workbench::new(
            phistudio_core::ChartDocument::empty("Host", 120.).unwrap(),
            None,
        );
        let ctx = Context::default();
        let area = Rect::from_min_size(pos2(0., 0.), vec2(680., 340.));
        let grid = geometry(area, &host);
        let outside = area.right_top() + vec2(35., -20.);
        let _ = crate::gui::run_headless(ctx.clone(), RawInput::default(), |ctx| {
            ctx.root_ui(|root| egui::CentralPanel::default_margins().show(root, |ui| {
                host.timeline.drag = Some(Gesture::Box {
                    origin: grid.rect.center(),
                    current: outside,
                    grid,
                    additive: false,
                });
                let c = host.point_cursor(ui, grid, outside, true, true).unwrap();
                assert!(c.selection_box && c.preview.is_some());
                assert_eq!(c.surface, 0);
                host.timeline.drag = Some(Gesture::Create {
                    start: Beat::ZERO,
                    end: Beat::new(4, 0, 1).unwrap(),
                    x: 10.,
                    kind: NoteKind::Hold,
                    above: None,
                    grid,
                });
                let c = host.point_cursor(ui, grid, outside, true, true).unwrap();
                assert!(!c.selection_box);
                let draft = super::super::draft::Draft::capture(&host).unwrap();
                assert!(matches!(draft, super::super::draft::Draft::Note {note, ..}
                    if note.kind == NoteKind::Hold && note.x == 10. && note.end_time.as_f64() == 4.));
            }));
        });
    }

    #[test]
    fn peers_see_touch_mouse_and_box_across_the_divider() {
        let (mut host, _) = super::super::tests::room();
        host.multiplayer.open = false;
        host.timeline.tool = crate::workbench::Tool::BoxSelect;
        let ctx = Context::default();
        let area = Rect::from_min_size(pos2(0., 0.), vec2(680., 340.));
        for mode in [
            RightMode::Events,
            RightMode::Storyboard,
            RightMode::Shaders,
            RightMode::NoiseFields,
        ] {
            host.advanced.right_mode = mode;
            let grid = geometry(area, &host);
            let seam = grid.rect.right_center() + vec2(6., 0.);
            let origin = seam - vec2(90., 40.);
            let end = seam + vec2(45., 55.);
            for _ in 0..2 {
                let output = crate::gui::run_headless(
                    ctx.clone(),
                    RawInput {
                        screen_rect: Some(area),
                        ..Default::default()
                    },
                    |ctx| {
                        ctx.root_ui(|root| {
                            egui::CentralPanel::default_margins().show(root, |ui| {
                                host.timeline.cancel_gesture();
                                let mut peer = host.peer();
                                let Some(mouse) = host.point_cursor(ui, grid, seam, false, false)
                                else {
                                    return;
                                };
                                peer.cursor = Some(mouse);
                                let finger =
                                    host.point_cursor(ui, grid, seam, true, false).unwrap();
                                let events = [
                                    Event::PointerButton {
                                        pos: origin,
                                        button: egui::PointerButton::Primary,
                                        pressed: true,
                                        modifiers: egui::Modifiers::NONE,
                                    },
                                    Event::PointerMoved(end),
                                ];
                                crate::grid_input::handle(
                                    &mut host,
                                    &events,
                                    grid,
                                    area,
                                    |_| true,
                                    false,
                                );
                                let drag = host.point_cursor(ui, grid, end, true, true).unwrap();
                                assert!(drag.selection_box && drag.preview.is_some());
                                peer.touches = vec![finger, drag];
                                host.multiplayer.peers = vec![peer];
                                host.grid_cursors(ui, grid, false);
                            })
                        });
                    },
                );
                if host.multiplayer.peers.is_empty() {
                    continue;
                }
                let shapes = || {
                    output
                        .shapes
                        .iter()
                        .filter(|s| s.clip_rect.contains_rect(grid.full_rect()))
                };
                for pos in [seam, end] {
                    assert!(shapes().any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.center.distance(pos) < 0.1)));
                }
                assert!(shapes().any(
                    |s| matches!(&s.shape, egui::Shape::Path(p) if p.points[0].distance(seam) < 0.1)
                ));
                assert!(shapes().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect.min.distance(origin) < 0.1 && r.rect.max.distance(end) < 0.1)));
            }
            assert!(!host.multiplayer.peers.is_empty());
            host.multiplayer.peers.clear();
        }
    }
}
