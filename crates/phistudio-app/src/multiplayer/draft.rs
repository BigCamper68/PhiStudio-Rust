//! Ephemeral previews carry chart coordinates, never a document edit or shader source.
use super::Workbench;
use crate::{
    advanced_ui::RightMode,
    event_grid::EventGesture,
    grid_input::{Gesture, Grid},
    timeline::{self, NoteBatch},
};
use egui::{Color32, Ui};
use phistudio_core::{Beat, EventId, EventType, LineEvent, Note, StoryEvent, StoryKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Interval {
    pub lane: f64,
    pub range: [Beat; 2],
    // Animation columns only have meaning for the corresponding effect or field.
    pub parent: Option<usize>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) enum Draft {
    Note {
        line: usize,
        note: Note,
        key: Option<u64>,
        highlighted: bool,
    },
    Event {
        line: usize,
        layer: usize,
        kind: EventType,
        range: [Beat; 2],
        values: [f64; 2],
    },
    Story {
        line: usize,
        kind: StoryKind,
        range: [Beat; 2],
    },
    Shader(Interval),
    Noise(Interval),
}

impl Draft {
    pub fn capture(app: &Workbench) -> Option<Self> {
        let draft = match app.timeline.drag.as_ref()? {
            Gesture::Create { .. } => Self::Note {
                line: app.line,
                note: timeline::creation_note(app)?,
                key: None,
                highlighted: false,
            },
            Gesture::Move {
                current,
                id,
                moved: true,
                ..
            }
            | Gesture::Resize {
                current,
                id,
                moved: true,
                ..
            } => Self::Note {
                line: id.line,
                note: current.clone(),
                key: app.editor.note_key(*id),
                highlighted: app.note_highlights.contains(id),
            },
            Gesture::Event(EventGesture::Create {
                line, kind, event, ..
            }) => Self::Event {
                line: *line,
                layer: app.events.layer,
                kind: *kind,
                range: [event.start_time, event.end_time],
                values: [event.start, event.end],
            },
            Gesture::Story(d) if d.id.is_none() => Self::Story {
                line: d.line,
                kind: d.kind,
                range: [d.event.start_time, d.event.end_time],
            },
            Gesture::Shader(d) => Self::Shader(d.creation(app)?),
            Gesture::Noise(d) => Self::Noise(d.creation(app)?),
            _ => return None,
        };
        draft.valid().then_some(draft)
    }

    pub fn valid(&self) -> bool {
        let valid_range =
            |[a, b]: [Beat; 2]| a <= b && a.as_f64().abs() < 1e8 && b.as_f64().abs() < 1e8;
        match self {
            Self::Note { line, note, .. } => {
                *line < 1_000_000
                    && note.validate().is_ok()
                    && note.x.abs() < 1e7
                    && note.size.abs() < 1e5
                    && valid_range([note.start_time, note.end_time])
            }
            Self::Event {
                line,
                layer,
                values,
                range,
                ..
            } => {
                *line < 1_000_000
                    && *layer < 4
                    && valid_range(*range)
                    && values.iter().all(|v| v.abs() < 1e12)
            }
            Self::Story { line, kind, range } => {
                *line < 1_000_000 && StoryKind::EDITABLE.contains(kind) && valid_range(*range)
            }
            Self::Shader(i) | Self::Noise(i) => {
                i.lane.abs() < 1e7
                    && valid_range(i.range)
                    && i.parent
                        .is_none_or(|id| id < 1_000_000 && i.lane >= 0. && i.lane.fract() == 0.)
            }
        }
    }

    pub fn paint(&self, app: &Workbench, ui: &Ui, grid: Grid, color: Color32) {
        let mode = app.advanced.right_mode;
        let (line, right) = match self {
            Self::Note { line, .. } if !mode.dedicated() => (*line, false),
            Self::Event { line, layer, .. }
                if mode == RightMode::Events && *layer == app.events.layer =>
            {
                (*line, true)
            }
            Self::Story { line, .. } if mode == RightMode::Storyboard => (*line, true),
            Self::Shader(i) if mode == RightMode::Shaders => {
                crate::shader_ui::grid::paint_creation(app, ui, grid, i, color);
                return;
            }
            Self::Noise(i) if mode == RightMode::NoiseFields => {
                crate::noise_ui::grid::paint_creation(app, ui, grid, i, color);
                return;
            }
            _ => return,
        };
        let Some((_, pane)) = app
            .line_panels(grid, right)
            .into_iter()
            .find(|(id, _)| *id == line)
        else {
            return;
        };
        let (pane, viewport) = if right {
            (pane.events(), grid.event_rect)
        } else {
            (pane, grid.rect)
        };
        let p = ui.painter_at(pane.rect.intersect(viewport));
        match self {
            Self::Note {
                note, highlighted, ..
            } => {
                let skin = app.skin.as_ref().map(|s| {
                    if *highlighted && app.options.preview_double_hint {
                        s.grid.as_ref().map_or(&s.highlighted, |g| &g.highlighted)
                    } else {
                        s.grid.as_ref().map_or(&s.normal, |g| &g.normal)
                    }
                });
                let mut batch = NoteBatch::new(&p);
                timeline::draw_with_outline(&mut batch, &pane, note, Some(color), true, skin);
                batch.flush();
            }
            Self::Event {
                kind,
                layer,
                range,
                values,
                ..
            } => {
                let event = LineEvent {
                    start_time: range[0],
                    end_time: range[1],
                    start: values[0],
                    end: values[1],
                    ..Default::default()
                };
                crate::event_grid::draw(
                    &p,
                    pane,
                    EventId {
                        line,
                        layer: *layer,
                        kind: *kind,
                        index: usize::MAX,
                    },
                    &event,
                    Some(color),
                    true,
                );
            }
            Self::Story { kind, range, .. } => {
                let event = StoryEvent::new(*kind, range[0], range[1]);
                let rect = crate::story_grid::rect(pane, *kind, &event);
                crate::story_grid::paint_block(&p, p.clip_rect(), rect, &event, true, color, |p| {
                    crate::story_grid::paint_curve(p, rect, &event, color, None)
                });
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{grid_input, workbench::Tool};
    use egui::{Context, Rect, Shape, pos2, vec2};
    use phistudio_core::{ChartDocument, NoteId, NoteKind};

    fn canvas(mode: RightMode) -> (Workbench, Grid) {
        let mut app = Workbench::new(ChartDocument::empty("Grid", 120.).unwrap(), None);
        app.advanced.right_mode = mode;
        app.set_tool(Tool::Event);
        let grid = grid_input::geometry(Rect::from_min_size(pos2(0., 0.), vec2(900., 720.)), &app);
        (app, grid)
    }

    fn draw(app: &Workbench, grid: Grid, draft: &Draft) -> Vec<Rect> {
        let ctx = Context::default();
        let data = serde_json::to_vec(draft).unwrap();
        let received: Draft = serde_json::from_slice(&data).unwrap();
        assert!(received.valid());
        let output = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(grid.full_rect().expand(60.)),
                ..Default::default()
            },
            |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins()
                        .show(root, |ui| received.paint(app, ui, grid, Color32::RED))
                });
            },
        );
        output
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                Shape::Rect(r) if r.stroke.width > 0. => Some(r.rect),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_remote_drag_replaces_only_the_moved_note_until_release() {
        let (mut app, _) = super::super::tests::room();
        app.multiplayer.open = false;
        app.skin = None;
        let note = Note {
            kind: NoteKind::Hold,
            start_time: Beat::ONE,
            end_time: Beat::new(2, 0, 1).unwrap(),
            ..Default::default()
        };
        app.execute(phistudio_core::Command::AddNote {
            line: 0,
            note: note.clone(),
        });
        let id = NoteId { line: 0, index: 0 };
        let mut peer = app.peer();
        peer.draft = Some(Draft::Note {
            line: 0,
            note: Note { x: 360., ..note },
            key: Some(app.editor.note_key(id).unwrap()),
            highlighted: false,
        });
        app.multiplayer.peers = vec![peer];
        let ctx = Context::default();
        let heads = |app: &mut Workbench| {
            let output = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(900., 720.))),
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default_margins()
                            .show(root, |ui| timeline::show(app, ui, false, false))
                    });
                },
            );
            let grid = grid_input::geometry(app.timeline.area, app);
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Rect(r)
                        if r.rect.size() == vec2(38., 9.)
                            && (r.rect.center().y - grid.y(1.)).abs() < 0.01 =>
                    {
                        Some(
                            grid.x_delta(r.rect.center().x - grid.rect.center().x)
                                .round() as i32,
                        )
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let revision = app.editor.revision();
        assert_eq!(heads(&mut app), [360]);
        app.options.presence.selections = false;
        assert_eq!(heads(&mut app), [360]);
        app.options.presence.previews = false;
        assert_eq!(heads(&mut app), [0]);
        app.options.presence.previews = true;
        app.multiplayer.peers[0].draft = None;
        assert_eq!(heads(&mut app), [0]);
        assert_eq!(app.editor.revision(), revision);
    }

    #[test]
    fn moving_notes_keep_size_kind_and_local_outline() {
        let (mut app, grid) = canvas(RightMode::Events);
        for kind in [
            NoteKind::Tap,
            NoteKind::Drag,
            NoteKind::Flick,
            NoteKind::Hold,
        ] {
            let note = Note {
                kind,
                size: 1.75,
                start_time: Beat::ONE,
                end_time: if kind == NoteKind::Hold {
                    Beat::new(2, 0, 1).unwrap()
                } else {
                    Beat::ONE
                },
                ..Default::default()
            };
            app.timeline.drag = Some(Gesture::Move {
                id: NoteId { line: 0, index: 0 },
                original: note.clone(),
                current: note.clone(),
                origin: grid.rect.center(),
                grid,
                moved: true,
            });
            let captured = Draft::capture(&app).unwrap();
            let remote = draw(&app, grid, &captured);
            let ctx = Context::default();
            let output = crate::gui::run_headless(ctx.clone(), Default::default(), |ctx| {
                let p = ctx.debug_painter();
                let mut batch = NoteBatch::new(&p);
                timeline::draw_note(&mut batch, &grid, &note, true, false, None);
                batch.flush();
            });
            let expected = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Rect(r) if r.stroke.width > 0. => Some(r.rect),
                    _ => None,
                })
                .unwrap();
            assert_eq!(remote, [expected]);
        }
    }

    #[test]
    fn every_line_and_story_column_projects_into_the_receivers_grid() {
        for (mode, n) in [
            (RightMode::Events, EventType::ALL.len()),
            (RightMode::Storyboard, StoryKind::EDITABLE.len()),
        ] {
            let (mut app, grid) = canvas(mode);
            for index in 0..n {
                let x = grid.event_rect.left()
                    + (index as f32 + 0.5) * grid.event_rect.width() / n as f32;
                let origin = pos2(x, grid.y(1.));
                app.timeline.drag = Some(if mode == RightMode::Events {
                    crate::event_grid::begin(&mut app, grid.events(), origin)
                } else {
                    crate::story_grid::begin(&mut app, grid.events(), origin, false)
                });
                let captured = Draft::capture(&app).unwrap();
                let receiver = Grid { zoom: 50., ..grid };
                let r = draw(&app, receiver, &captured);
                assert_eq!(r.len(), 1);
                assert!((r[0].center().x - x).abs() < 0.01);
                assert!((r[0].bottom() - receiver.y(1.)).abs() < 0.01);
                app.timeline.cancel_gesture();
                assert!(Draft::capture(&app).is_none());
            }
        }
    }

    #[test]
    fn dedicated_effects_fields_and_keys_have_visible_intervals() {
        for mode in [RightMode::Shaders, RightMode::NoiseFields] {
            let (mut app, grid) = canvas(mode);
            for keys in [false, true] {
                let surface = if keys { grid.event_rect } else { grid.rect };
                let start = pos2(surface.left() + 10., grid.y(1.));
                let end = pos2(start.x, grid.y(3.));
                let mut gesture = if mode == RightMode::Shaders {
                    crate::shader_ui::grid::begin_dual(&mut app, grid, start, false)
                } else {
                    crate::noise_ui::grid::begin_dual(&mut app, grid, start, false)
                }
                .unwrap();
                match &mut gesture {
                    Gesture::Shader(d) => crate::shader_ui::grid::update(&mut app, d, end),
                    Gesture::Noise(d) => crate::noise_ui::grid::update(&mut app, d, end),
                    _ => panic!("expected a creation gesture"),
                }
                app.timeline.drag = Some(gesture);
                let draft = Draft::capture(&app).unwrap();
                let rects = draw(&app, grid, &draft);
                assert_eq!(rects.len(), 1);
                assert!(surface.contains(rects[0].center()));
                assert!((rects[0].top() - end.y).abs() < 0.01);
                assert!((rects[0].bottom() - start.y).abs() < 0.01);
                if !keys {
                    match app.timeline.drag.take().unwrap() {
                        Gesture::Shader(d) => {
                            crate::shader_ui::grid::finish(&mut app, *d);
                            app.refresh_shaders();
                            app.select_shader(0);
                        }
                        Gesture::Noise(d) => {
                            crate::noise_ui::grid::finish(&mut app, *d);
                            app.refresh_noise();
                        }
                        _ => unreachable!(),
                    }
                    app.set_tool(Tool::Event);
                }
            }
        }
    }
}
