//! Passive chart overlays. Only the two edge buttons claim grid input.
use super::{Peer, Workbench};
use crate::{
    grid_input::Grid,
    theme::{self, rows},
};
use egui::{Color32, Context, FontId, Painter, Rect, Stroke, Ui, pos2, vec2};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Presence {
    motion: BTreeMap<u64, Motion>,
    hidden: BTreeSet<u64>,
    follow: Option<(u64, Position)>,
}

struct Motion {
    line: usize,
    activity: u64,
    last_active: f64,
    target: f64,
    shown: f64,
    fade: f32,
}

#[derive(PartialEq)]
struct Position {
    line: usize,
    beat: f64,
    zoom: f32,
    camera: f64,
}

impl Peer {
    pub(super) fn color(&self) -> Color32 {
        match self.color_slot {
            0 => Color32::from_rgb(103, 206, 255),
            1 => Color32::from_rgb(255, 172, 87),
            2 => Color32::from_rgb(98, 226, 168),
            3 => Color32::from_rgb(239, 131, 197),
            4 => Color32::from_rgb(184, 155, 255),
            _ => Color32::from_rgb(239, 222, 105),
        }
    }
}

impl Workbench {
    fn position(&self) -> Position {
        Position {
            line: self.line,
            beat: self.transport.beat,
            zoom: self.timeline.zoom,
            camera: self.timeline.camera_x,
        }
    }

    pub(super) fn update_presence(&mut self, ctx: &Context) {
        let options = &self.options.presence;
        let peers = &self.multiplayer.peers;
        let state = &mut self.multiplayer.presence;
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt));
        state
            .motion
            .retain(|id, _| peers.iter().any(|p| p.id == *id));
        for p in peers {
            let m = state.motion.entry(p.id).or_insert(Motion {
                line: p.line,
                activity: p.activity,
                last_active: now,
                target: p.beat,
                shown: p.beat,
                fade: 1.,
            });
            if p.activity != m.activity || p.line != m.line || p.beat != m.target || p.playing {
                m.last_active = now;
            }
            if options.smooth && p.line == m.line && (p.beat - m.shown).abs() < 12. {
                m.shown += (p.beat - m.shown) * (1. - (-f64::from(dt) * 16.).exp());
                if (p.beat - m.shown).abs() < 0.001 {
                    m.shown = p.beat;
                } else if options.enabled {
                    ctx.request_repaint();
                }
            } else {
                m.shown = p.beat;
            }
            m.line = p.line;
            m.activity = p.activity;
            m.target = p.beat;
            m.fade = if options.idle_seconds == 0 {
                1.
            } else {
                ((m.last_active + f64::from(options.idle_seconds) - now) * 2.).clamp(0., 1.) as f32
            };
        }
        let Some((id, last)) = state.follow.take() else {
            return;
        };
        let Some(p) = peers.iter().find(|p| p.id == id) else {
            return;
        };
        let beat = state.motion[&id].shown;
        if self.position() != last
            || self.transport.playing
            || self.is_scrubbing()
            || self.timeline.drag.is_some()
            || p.line >= self.editor.document().line_count()
        {
            return;
        }
        if !self.modal_open() && !ctx.input(|i| i.pointer.any_down()) {
            self.visit(p.line, beat);
        }
        self.multiplayer.presence.follow = Some((id, self.position()));
    }

    fn visit(&mut self, line: usize, beat: f64) {
        self.transport.playing = false;
        self.transport.beat = beat.max(0.);
        if self.line != line {
            self.line = line;
            self.select(None);
            self.line_draft = None;
            self.unlink_invalid_xy();
        }
        if self.multi_line.enabled {
            let events = self.multi_line.events;
            let index = self
                .multi_line
                .lines
                .iter()
                .position(|l| *l == line)
                .unwrap_or_else(|| {
                    self.multi_line.lines.push(line);
                    self.multi_line.lines.len() - 1
                });
            if let Some(grid) = self.multi_line.base
                && !self
                    .line_panels(grid, events)
                    .iter()
                    .any(|(l, _)| *l == line)
            {
                let w = self.multi_line.widths[usize::from(events)];
                let w = if w > 0. {
                    w.clamp(80., 2400.)
                } else if events {
                    grid.event_rect.width().max(80.)
                } else {
                    grid.rect.width().max(80.)
                };
                self.multi_line.offsets[usize::from(events)] = index as f32 * (w + 8.);
            }
        }
    }

    fn jump_to_peer(&mut self, p: &Peer, follow: bool) {
        if p.line >= self.editor.document().line_count() {
            return;
        }
        self.timeline.cancel_gesture();
        self.visit(p.line, p.beat);
        self.multiplayer.presence.follow = follow.then(|| (p.id, self.position()));
        self.multiplayer.open = false;
    }

    pub(super) fn peer_navigation(&mut self, ui: &mut Ui, p: &Peer) {
        let following = self
            .multiplayer
            .presence
            .follow
            .as_ref()
            .is_some_and(|(id, _)| *id == p.id);
        let valid = p.line < self.editor.document().line_count();
        let [jump, follow] = rows::pair(
            ui,
            ("Go to participant", valid),
            (
                if following {
                    "Stop following"
                } else {
                    "Follow"
                },
                following || valid,
            ),
        );
        if jump.clicked() {
            self.jump_to_peer(p, false);
        }
        if follow.clicked() {
            if following {
                self.multiplayer.presence.follow = None;
            } else {
                self.jump_to_peer(p, true);
            }
        }
        let hidden = &mut self.multiplayer.presence.hidden;
        if self.options.presence.enabled {
            let mut show = !hidden.contains(&p.id);
            if ui
                .checkbox(&mut show, crate::i18n::tr("Show on timeline"))
                .changed()
            {
                if show {
                    hidden.remove(&p.id);
                } else {
                    hidden.insert(p.id);
                }
            }
        }
    }

    fn markers(&self) -> impl Iterator<Item = (&Peer, &Motion)> {
        let options = &self.options.presence;
        let state = &self.multiplayer.presence;
        self.multiplayer.peers.iter().filter_map(move |p| {
            let m = state.motion.get(&p.id)?;
            (options.enabled
                && !(options.hide_playing && self.transport.playing)
                && self.multiplayer.retries == 0
                && !state.hidden.contains(&p.id)
                && p.line < self.editor.document().line_count()
                && m.fade > 0.
                && (options.other_lines || p.line == self.line))
                .then_some((p, m))
        })
    }

    pub(crate) fn paint_seek_peers(&self, painter: &Painter, track: Rect, max: f64) {
        if !self.options.presence.seek_bar {
            return;
        }
        let mut placed = Vec::<f32>::new();
        for (p, m) in self.markers() {
            let x = track.left() + (m.shown / max).clamp(0., 1.) as f32 * track.width();
            let nearby = placed.iter().filter(|v| (**v - x).abs() < 6.).count();
            placed.push(x);
            let y = track.center().y + if nearby % 2 == 0 { -9. } else { 9. };
            let offset = (nearby / 2) as f32 * 6.;
            let x = if x < track.center().x {
                x + offset
            } else {
                x - offset
            };
            painter.circle_filled(pos2(x, y), 3., p.color().linear_multiply(m.fade));
        }
    }

    pub(crate) fn paint_peer_lines(&self, painter: &Painter, grid: Grid) {
        let opt = &self.options.presence;
        if !opt.enabled || !opt.lines || self.multiplayer.peers.is_empty() {
            return;
        }
        let notes = self.line_panels(grid, false);
        let events = self.line_panels(grid, true);
        let mut labels = Vec::<Rect>::new();
        for (p, m) in self.markers() {
            let y = grid.y(m.shown);
            if y < grid.rect.top() || y > grid.rect.bottom() {
                continue;
            }
            let color = p.color().linear_multiply(m.fade);
            let mut label = None;
            for (panels, is_event) in [(&notes, false), (&events, true)] {
                if let Some((_, pane)) = panels.iter().find(|(line, _)| *line == p.line) {
                    let rect = if is_event {
                        pane.event_rect.intersect(grid.event_rect)
                    } else {
                        pane.rect.intersect(grid.rect)
                    };
                    painter.line_segment(
                        [pos2(rect.left(), y), pos2(rect.right(), y)],
                        Stroke::new(
                            1.25_f32,
                            color.linear_multiply(f32::from(opt.opacity) / 100.),
                        ),
                    );
                    label.get_or_insert(rect);
                }
            }
            if label.is_none() {
                painter.line_segment(
                    [pos2(grid.rect.left() - 10., y), pos2(grid.rect.left(), y)],
                    Stroke::new(2_f32, color.linear_multiply(f32::from(opt.opacity) / 100.)),
                );
            }
            if !opt.names {
                continue;
            }
            let mut bounds = label.unwrap_or(grid.rect);
            // The local beat badge extends into the first column.
            bounds.min.x = bounds.min.x.max(grid.rect.left() + 8.);
            let name = p.name.chars().take(12).collect::<String>();
            let title = if label.is_some() {
                name
            } else {
                format!("L{} · {name}", p.line)
            };
            let galley = painter.layout_no_wrap(title, FontId::proportional(11.), color);
            let width = (galley.size().x + if p.playing { 18. } else { 8. }).min(bounds.width());
            if width < 18. || bounds.height() < 16. {
                continue;
            }
            let mut rect = Rect::from_min_size(
                pos2(bounds.left(), (y - 16.).max(bounds.top())),
                vec2(width, 16.),
            );
            for _ in 0..labels.len() {
                if !labels.iter().any(|r| r.intersects(rect)) {
                    break;
                }
                let step = if y > bounds.center().y { -17. } else { 17. };
                rect = rect.translate(vec2(0., step));
            }
            if rect.top() < bounds.top() || rect.bottom() > bounds.bottom() {
                continue;
            }
            labels.push(rect);
            painter.rect_filled(rect, 3., theme::base().linear_multiply(0.88 * m.fade));
            if p.playing {
                let a = rect.left_center() + vec2(4., 0.);
                painter.add(egui::Shape::convex_polygon(
                    vec![a - vec2(0., 4.), a + vec2(6., 0.), a + vec2(0., 4.)],
                    color,
                    Stroke::NONE,
                ));
            }
            painter.with_clip_rect(rect).galley(
                rect.min + vec2(if p.playing { 14. } else { 4. }, 1.),
                galley,
            );
        }
    }

    pub(crate) fn peer_edges(&mut self, ui: &mut Ui, grid: Grid, canceled: bool) -> Vec<Edge> {
        let opt = &self.options.presence;
        if !opt.offscreen
            || !opt.enabled
            || grid.rect.height() < 72.
            || grid.rect.width() < 55.
            || self.modal_open()
        {
            return vec![];
        }
        let mut edges = Vec::new();
        let mut jump = None;
        for above in [true, false] {
            let mut group = self
                .markers()
                .filter(|(_, m)| {
                    let y = grid.y(m.shown);
                    if above {
                        y < grid.rect.top()
                    } else {
                        y > grid.rect.bottom()
                    }
                })
                .collect::<Vec<_>>();
            group.sort_by(|(_, a), (_, b)| {
                (a.shown - grid.beat)
                    .abs()
                    .total_cmp(&(b.shown - grid.beat).abs())
            });
            let Some(&(p, m)) = group.first() else {
                continue;
            };
            let name = if opt.names {
                p.name.chars().take(8).collect::<String>()
            } else {
                String::new()
            };
            let count = if group.len() > 1 {
                format!(" +{}", group.len() - 1)
            } else {
                String::new()
            };
            let text = format!(
                "{} {:.1}{count} {name}",
                if above { "↑" } else { "↓" },
                p.beat
            );
            let text_width = ui
                .painter()
                .layout_no_wrap(text.clone(), FontId::proportional(12.), p.color())
                .size()
                .x;
            let width = (grid.rect.width() - 6.).min((text_width + 18.).clamp(72., 144.));
            let rect = Rect::from_min_size(
                pos2(
                    grid.rect.right() - width - 3.,
                    if above {
                        grid.rect.top() + 2.
                    } else {
                        grid.rect.bottom() - 32.
                    },
                ),
                vec2(width, 32.),
            );
            let response = ui.interact(
                rect,
                ui.id().with(("peer-edge", above, p.id)),
                egui::Sense::click(),
            );
            if !canceled && response.clicked() {
                jump = Some(p.clone());
            }
            edges.push(Edge {
                above,
                rect,
                text,
                color: p.color().linear_multiply(m.fade),
            });
        }
        if let Some(p) = jump {
            self.jump_to_peer(&p, false);
        }
        edges
    }
}

pub(crate) struct Edge {
    above: bool,
    pub rect: Rect,
    text: String,
    color: Color32,
}
impl Edge {
    pub fn paint(&self, ui: &Ui) {
        // Preserve the full touch target while keeping the lower pill
        // inside the 24-point margin below the local playhead.
        let mut rect = self.rect.shrink2(vec2(0., 4.));
        if !self.above {
            rect.min.y = self.rect.bottom() - 22.;
            rect.max.y = self.rect.bottom() - 2.;
        }
        ui.painter()
            .rect_filled(rect, 5., theme::panel().linear_multiply(0.95));
        ui.painter()
            .rect_stroke(rect, 5., Stroke::new(1_f32, self.color));
        let galley = rows::single_line(
            ui,
            &self.text,
            rect.width() - 8.,
            FontId::proportional(12.),
            self.color,
        );
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phistudio_core::{ChartDocument, Command};
    fn app() -> Workbench {
        let mut app = Workbench::new(ChartDocument::empty("Chart", 120.).unwrap(), None);
        app.execute(Command::AddLine {
            name: "Second".into(),
        });
        let mut peer = app.peer();
        peer.name = "Guest".into();
        peer.line = 1;
        peer.beat = 24.;
        app.multiplayer.peers.push(peer);
        app.options.presence.smooth = false;
        app
    }

    #[test]
    fn follow_changes_line_and_beat_then_yields_to_manual_navigation() {
        let mut app = app();
        let ctx = Context::default();
        let peer = app.multiplayer.peers[0].clone();
        app.multi_line.enabled = true;
        app.multi_line.lines = vec![0];
        app.jump_to_peer(&peer, true);
        assert_eq!(app.multi_line.lines, vec![0, 1]);
        assert_eq!((app.line, app.transport.beat), (1, 24.));
        app.multiplayer.peers[0].beat = 31.;
        app.multiplayer.peers[0].line = 0;
        app.update_presence(&ctx);
        assert_eq!((app.line, app.transport.beat), (0, 31.));
        app.transport.beat = 16.;
        app.update_presence(&ctx);
        assert!(app.multiplayer.presence.follow.is_none());
        assert_eq!(app.transport.beat, 16.);
        app.jump_to_peer(&peer, false);
        app.update_presence(&ctx);
        assert_eq!(app.transport.beat, 24.);
    }

    #[test]
    fn visibility_and_inactivity_only_filter_overlays() {
        let mut app = app();
        let ctx = Context::default();
        let frame = |app: &mut Workbench, time: f64| {
            let _ = ctx.run(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| app.update_presence(ctx),
            );
            app.markers().count()
        };
        assert_eq!(frame(&mut app, 1.), 1);
        assert_eq!(frame(&mut app, 32.), 0);
        app.multiplayer.peers[0].activity += 1;
        assert_eq!(frame(&mut app, 33.), 1);
        app.options.presence.other_lines = false;
        assert_eq!(frame(&mut app, 34.), 0);
        app.options.presence.other_lines = true;
        app.options.presence.hide_playing = true;
        app.transport.playing = true;
        assert_eq!(frame(&mut app, 35.), 0);
        app.transport.playing = false;
        app.options.presence.enabled = false;
        assert_eq!(frame(&mut app, 36.), 0);
        assert_eq!(app.multiplayer.peers.len(), 1);
    }

    #[test]
    fn grouped_edge_tap_jumps_to_nearest_without_placing_a_note() {
        let mut app = app();
        let mut second = app.multiplayer.peers[0].clone();
        second.id = 2;
        second.beat = 80.;
        app.multiplayer.peers.push(second);
        let ctx = Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(640., 320.));
        let mut tap = None;
        for pressed in [None, Some(true), Some(false)] {
            let events = if let Some(pressed) = pressed {
                let pos = tap.unwrap();
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]
            } else {
                vec![]
            };
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.update_presence(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        crate::timeline::show(&mut app, ui, false, false);
                        let grid = app.multi_line.base.unwrap();
                        tap = Some(pos2(grid.rect.right() - 40., grid.rect.top() + 16.));
                    });
                },
            );
        }
        assert_eq!((app.line, app.transport.beat), (1, 24.));
        assert_eq!(app.editor.document().note_count(), 0);
    }
}
