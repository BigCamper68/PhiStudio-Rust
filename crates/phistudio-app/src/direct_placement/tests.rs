use super::*;
use crate::workbench::Tool;
use egui::{
    Context, Event, Modifiers, PointerButton, RawInput, TouchDeviceId, TouchId, TouchPhase,
};
use phistudio_core::{ChartDocument, NoteKind};

struct Workspace {
    app: Workbench,
    context: Context,
    size: Vec2,
    router: crate::touch::TouchRouter,
    line: PlacementLine,
    overlaps: Vec<PlacementLine>,
}

impl Workspace {
    fn new() -> Self {
        Self::with_bpm(120.)
    }

    fn with_bpm(bpm: f64) -> Self {
        let context = Context::default();
        context.set_fonts(crate::fonts::definitions());
        let app = Workbench::new(ChartDocument::empty("Direct placement", bpm).unwrap(), None);
        Self {
            app,
            context,
            size: vec2(1000., 550.),
            router: Default::default(),
            line: PlacementLine {
                id: 0,
                center: [0.5, 0.5],
                rotation: 28.,
                mirrored: false,
                half_width: 1.5,
                alpha: 1.,
            },
            overlaps: Vec::new(),
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.draw(events, false)
    }

    fn draw(&mut self, events: Vec<Event>, canceled: bool) -> egui::FullOutput {
        let app = &mut self.app;
        if app.preview.placement.enabled {
            app.preview.placement.lines = vec![self.line];
            app.preview
                .placement
                .lines
                .extend_from_slice(&self.overlaps);
            app.preview.placement.clock = Some((
                (app.session, app.editor.revision(), app.line),
                PlacementFlow::default(),
            ));
        }
        crate::gui::run_headless(
            self.context.clone(),
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            },
            |ctx| app.ui(ctx, canceled),
        )
    }

    fn point(&self, x: f64, beat: f64, above: bool) -> Pos2 {
        let rect = self.app.preview.rect;
        let plane = Plane::new(self.line, rect);
        let grid = plane.grid(&self.app, rect);
        plane.screen(pos2(grid.x(x), self.app.note_grid_y(grid, beat, above)))
    }

    fn gesture(&mut self, start: Pos2, end: Pos2) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(start), button(start, true)]);
        self.frame(vec![Event::PointerMoved(end), button(end, false)]);
        self.frame(vec![]);
    }

    fn open(&mut self) {
        self.choose_line();
        let point = self.app.preview.rect.center();
        self.gesture(point, point);
        assert!(self.app.preview.placement.editing());
    }

    fn choose_line(&mut self) {
        self.app.open_direct_placement();
        assert!(!self.app.preview.placement.enabled);
        self.app.preview.in_workspace = true;
        self.app.advanced.right_mode = RightMode::Shaders;
        self.app.open_direct_placement();
        self.frame(vec![]);
        assert!(self.app.preview.placement.choosing_line());
    }

    fn touch(&mut self, id: u64, phase: TouchPhase, point: Pos2) {
        let time = self.context.input(|input| input.time) + 0.02;
        let (events, canceled) =
            self.router
                .event_with_context(&self.context, phase, id, point, time);
        self.draw(events, canceled);
    }

    fn pinch(&mut self, center: Pos2) {
        let left = center - vec2(20., 0.);
        let right = center + vec2(20., 0.);
        let outer = center + vec2(60., 0.);
        self.touch(1, TouchPhase::Start, left);
        self.touch(2, TouchPhase::Start, right);
        self.touch(2, TouchPhase::Move, outer);
        self.touch(1, TouchPhase::End, left);
        self.touch(2, TouchPhase::End, outer);
    }
}

#[test]
fn rotated_workspace_places_taps_and_reverse_holds_on_opposite_sides() {
    let mut scene = Workspace::new();
    scene.open();
    scene.app.options.snap_x = false;
    scene.app.options.new_note_defaults.above = 0;
    scene.app.timeline.tool = Tool::Place(NoteKind::Tap);
    let at = scene.point(200., 4., true);
    scene.gesture(at, at);
    let (_, tap) = scene.app.editor.document().iter_notes(0).next().unwrap();
    assert!((tap.x - 200.).abs() < 0.001);
    assert_eq!(tap.start_time.as_f64(), 4.);
    assert_eq!(tap.above, 1);
    scene.app.timeline.tool = Tool::Place(NoteKind::Hold);
    scene.gesture(scene.point(-200., 6., false), scene.point(-200., 3., false));
    let hold = scene
        .app
        .editor
        .document()
        .iter_notes(0)
        .map(|(_, note)| note)
        .find(|note| note.kind == NoteKind::Hold)
        .unwrap();
    assert_eq!([hold.start_time.as_f64(), hold.end_time.as_f64()], [3., 6.]);
    assert!((hold.x + 200.).abs() < 0.001);
    assert_eq!(hold.above, 0);
    assert!(scene.app.editor.undo());
    assert_eq!(scene.app.editor.document().note_count(), 1);
    scene.app.back();
    assert!(!scene.app.preview.placement.enabled);
    assert!(scene.app.preview.in_workspace);
    assert!(scene.app.advanced.right_mode == RightMode::Shaders);
}

#[test]
fn workspace_reuses_preview_selection_note_drag_and_erase() {
    let mut scene = Workspace::new();
    scene.open();
    scene.app.options.snap_x = false;
    scene.app.timeline.tool = Tool::Place(NoteKind::Flick);
    let point = scene.point(200., 4., true);
    scene.gesture(point, point);
    scene.app.select(None);
    scene.app.panel_back();
    scene.app.timeline.tool = Tool::Select;
    scene.gesture(point, point);
    assert!(scene.app.selected.is_some());
    assert_eq!(
        scene.app.windows.dock.current(),
        Some(crate::workbench::Panel::Properties)
    );
    let final_point = scene.point(400., 6., true);
    scene.gesture(point, final_point);
    let (_, note) = scene.app.editor.document().iter_notes(0).next().unwrap();
    assert_eq!(note.start_time.as_f64(), 6.);
    assert!((note.x - 400.).abs() < 0.001);
    scene.app.timeline.tool = Tool::Erase;
    scene.gesture(final_point, final_point);
    assert_eq!(scene.app.editor.document().note_count(), 0);
    assert!(scene.app.editor.undo());
    assert_eq!(scene.app.editor.document().note_count(), 1);
}

#[test]
fn canceled_touch_discards_hold_in_workspace() {
    let mut scene = Workspace::new();
    scene.open();
    scene.app.timeline.tool = Tool::Place(NoteKind::Hold);
    let start = scene.point(100., 2., true);
    let end = scene.point(100., 6., true);
    let touch = |pos, phase| Event::Touch {
        device_id: TouchDeviceId(0),
        id: TouchId(1),
        phase,
        pos,
        force: None,
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    scene.frame(vec![touch(start, TouchPhase::Start), button(start, true)]);
    scene.frame(vec![touch(end, TouchPhase::Move), Event::PointerMoved(end)]);
    assert!(matches!(
        scene.app.timeline.drag,
        Some(grid_input::Gesture::Create { .. })
    ));
    scene.frame(vec![touch(end, TouchPhase::Cancel), button(end, false)]);
    assert!(scene.app.timeline.drag.is_none());
    assert_eq!(scene.app.editor.document().note_count(), 0);
    scene.gesture(start, end);
    assert_eq!(scene.app.editor.document().note_count(), 1);
}

#[test]
fn pinch_changes_scrub_sensitivity_and_preserves_projected_beats() {
    let mut scene = Workspace::new();
    scene.choose_line();
    let center = scene.app.preview.rect.center();
    let lower = center + vec2(0., 64.);
    scene.touch(1, TouchPhase::Start, center);
    scene.touch(1, TouchPhase::Move, lower);
    assert!(scene.app.transport.beat > 0.);
    scene.touch(1, TouchPhase::End, center);
    assert!(scene.app.transport.beat.abs() < 1e-5);
    assert!(scene.app.preview.placement.choosing_line());

    let before = scene.app.timeline.zoom;
    scene.pinch(center);
    assert!((scene.app.timeline.zoom - before * 2.).abs() < 0.01);
    assert!(scene.app.preview.placement.choosing_line());
    assert!(!scene.app.is_scrubbing());

    scene.app.timeline.zoom = before;
    scene.touch(1, TouchPhase::Start, center);
    scene.touch(1, TouchPhase::End, center);
    assert!(scene.app.preview.placement.editing());
    scene.frame(vec![]);
    let projected = scene.point(0., 2., true);
    scene.app.timeline.tool = Tool::Place(NoteKind::Hold);
    scene.pinch(projected);
    assert!((scene.app.timeline.zoom - before * 2.).abs() < 0.01);
    assert_eq!(scene.point(0., 2., true), projected);
    assert!(!scene.app.is_scrubbing());
    let plane = Plane::new(scene.line, scene.app.preview.rect);
    let end = plane.screen(pos2(0., 48.));
    scene.app.timeline.tool = Tool::Place(NoteKind::Tap);
    scene.gesture(center, end);
    let scrub_zoomed = scene.app.transport.beat;
    assert!(scrub_zoomed > 0.);
    scene.app.transport.beat = 0.;
    scene.app.timeline.zoom = before;
    scene.gesture(center, end);
    assert!((scene.app.transport.beat - 2. * scrub_zoomed).abs() < 1e-5);
    assert_eq!(scene.app.editor.document().note_count(), 0);
}

fn beat_labels(rect: Rect, output: egui::FullOutput) -> Vec<(String, Rect)> {
    output
        .shapes
        .into_iter()
        .filter_map(|shape| match shape.shape {
            egui::Shape::Text(text)
                if shape.clip_rect == rect && text.galley.job.text.parse::<i64>().is_ok() =>
            {
                Some((
                    text.galley.job.text.clone(),
                    Rect::from_min_size(text.pos, text.galley.size()),
                ))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn dense_beat_labels_are_inside_preview_and_independent_of_minor_grid() {
    let mut scene = Workspace::with_bpm(480.);
    scene.open();
    scene.app.timeline.division = 16;
    scene.app.options.beat_labels = true;
    let rect = scene.app.preview.rect;
    scene.app.options.minor_grid = true;
    let ticks = beat_labels(rect, scene.frame(vec![]));
    scene.app.options.minor_grid = false;
    assert_eq!(ticks, beat_labels(rect, scene.frame(vec![])));
    assert!(ticks.len() > 5);
    let plane = Plane::new(scene.line, rect);
    let grid = plane.grid(&scene.app, rect);
    for (index, (beat, bounds)) in ticks.iter().enumerate() {
        assert!(rect.expand(0.001).contains(bounds.center()));
        let stroke = scene.app.note_grid_y(grid, beat.parse().unwrap(), false);
        assert!((plane.local(bounds.center()).y.abs() - stroke).abs() < 0.001);
        assert!(
            ticks[..index]
                .iter()
                .all(|(other_beat, other)| other_beat == beat
                    || !other.intersect(rect).intersects(bounds.intersect(rect)))
        );
    }
}

#[test]
fn mirrored_beat_labels_appear_and_leave_at_the_viewport_edges() {
    for rotation in [0., 90., -90.] {
        let mut scene = Workspace::new();
        scene.line.rotation = rotation;
        scene.open();
        scene.app.options.beat_labels = true;
        let rect = scene.app.preview.rect;
        let plane = Plane::new(scene.line, rect);
        let edge = if rotation == 0. {
            rect.height()
        } else {
            rect.width()
        } * 0.5;
        let per_beat = scene.point(0., 1., true).distance(rect.center());
        let threshold = f64::from(edge / per_beat);
        let target = threshold.ceil() + 1.;
        let label = target.to_string();
        for (inset, expected) in [(-0.02, 0), (0.02, 2), (-0.02, 0)] {
            scene.app.transport.beat = target - threshold + inset;
            let edge_labels: Vec<_> = beat_labels(rect, scene.frame(vec![]))
                .into_iter()
                .filter_map(|(beat, bounds)| (beat == label).then_some(bounds))
                .collect();
            assert_eq!(
                edge_labels.len(),
                expected,
                "rotation {rotation}, inset {inset}"
            );
            if let [above, below] = edge_labels.as_slice() {
                let above = plane.local(above.center()).y;
                let below = plane.local(below.center()).y;
                let stroke = scene
                    .app
                    .note_grid_y(plane.grid(&scene.app, rect), target, false);
                assert!((above + stroke).abs() < 0.001 && (below - stroke).abs() < 0.001);
                assert!((edge - stroke).abs() < 1.);
            }
        }
    }
}

#[test]
fn minor_grid_lines_reach_the_judgment_line_on_both_sides() {
    let mut scene = Workspace::new();
    scene.open();
    scene.app.timeline.division = 2;
    scene.app.options.minor_grid = true;
    scene.app.options.snap_x = false;
    let rect = scene.app.preview.rect;
    let plane = Plane::new(scene.line, rect);
    for beat in [2.4, 2.49, 2.5, 2.51] {
        scene.app.transport.beat = beat;
        let frame = scene.frame(vec![]);
        let y = plane.local(scene.point(0., 2.5, false)).y;
        assert!(y.abs() < 5.);
        let strokes = frame.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::LineSegment { points, stroke }
                if shape.clip_rect == rect && stroke.width < 1. =>
            {
                let [a, b] = points.map(|p| plane.local(p));
                ((a.y - b.y).abs() < 0.001 && (a.x - b.x).abs() > 10.).then_some(a.y)
            }
            _ => None,
        });
        for target in [-y, y] {
            assert_eq!(
                strokes.clone().any(|at| (at - target).abs() < 0.001),
                beat <= 2.5,
                "beat {beat}, target {target}"
            );
        }
    }
}

#[test]
fn projected_holds_follow_preview_head_and_end_times() {
    let mut scene = Workspace::new();
    scene.open();
    let style = crate::timeline::tests::style();
    scene.app.skin = Some(phistudio_prpr::EditorSkin {
        name: "Fixture".into(),
        author: String::new(),
        normal: style.clone(),
        highlighted: style.clone(),
        grid: None,
    });
    scene.app.options.preview_double_hint = false;
    for above in [0, 1] {
        scene.app.execute(phistudio_core::Command::AddNote {
            line: 0,
            note: phistudio_core::Note {
                kind: NoteKind::Hold,
                start_time: Beat::new(2, 0, 1).unwrap(),
                end_time: Beat::new(4, 0, 1).unwrap(),
                above,
                ..Default::default()
            },
        });
    }
    let rect = scene.app.preview.rect;
    let plane = Plane::new(scene.line, rect);
    for (beat, keep_head, quads) in [
        (1.99, false, 3),
        (2., false, 2),
        (3., false, 2),
        (3., true, 3),
        (4., true, 0),
        (1.99, false, 3),
    ] {
        scene.app.skin.as_mut().unwrap().normal.hold_keep_head = keep_head;
        scene.app.transport.beat = beat;
        let frame = scene.frame(vec![]);
        let mut sides = Vec::new();
        for shape in frame.shapes {
            if shape.clip_rect == rect
                && let egui::Shape::Mesh(mesh) = shape.shape
                && mesh.texture_id == egui::TextureId::User(style.hold.id)
            {
                assert_eq!(mesh.vertices.len(), quads * 4, "beat {beat}");
                let mut ys = mesh.vertices.iter().map(|v| plane.local(v.pos).y);
                let side = ys.clone().sum::<f32>().signum();
                sides.push(side);
                if quads == 2 {
                    assert!(ys.all(|y| y * side >= -0.001));
                    assert!(
                        mesh.vertices
                            .iter()
                            .any(|v| plane.local(v.pos).y.abs() < 0.001)
                    );
                }
            }
        }
        if quads == 0 {
            assert!(sides.is_empty());
        } else {
            assert_eq!(sides, [-1., 1.]);
        }
    }
}

#[test]
fn approaching_beat_labels_remain_on_their_strokes_until_the_note_disappears() {
    let hit = Beat::new(12, 0, 1).unwrap();
    for rotation in [0., 28., 90., -90.] {
        let mut scene = Workspace::new();
        scene.line.rotation = rotation;
        scene.open();
        scene.app.execute(phistudio_core::Command::AddNote {
            line: 0,
            note: phistudio_core::Note {
                start_time: hit,
                end_time: hit,
                ..Default::default()
            },
        });
        scene.app.options.beat_labels = true;
        let rect = scene.app.preview.rect;
        let plane = Plane::new(scene.line, rect);
        for beats_until_hit in [1.75, 0.9, 0.35, 0.1, 0.001, 0., -0.001] {
            scene.app.transport.beat = hit.as_f64() - beats_until_hit;
            let frame = scene.frame(vec![]);
            let note_visible = frame.shapes.iter().any(|shape| {
                shape.clip_rect == rect && matches!(&shape.shape, egui::Shape::Path(path) if path.fill == crate::theme::tap())
            });
            assert_eq!(note_visible, beats_until_hit >= 0.);
            let labels: Vec<_> = beat_labels(rect, frame)
                .into_iter()
                .filter_map(|(beat, bounds)| (beat == "12").then_some(bounds))
                .collect();
            assert_eq!(
                labels.len(),
                if note_visible { 2 } else { 0 },
                "rotation {rotation}, {beats_until_hit} beats until hit"
            );
            if let [above, below] = labels.as_slice() {
                let stroke = scene
                    .app
                    .note_grid_y(plane.grid(&scene.app, rect), 12., false);
                assert!((plane.local(above.center()).y + stroke).abs() < 0.001);
                assert!((plane.local(below.center()).y - stroke).abs() < 0.001);
                if beats_until_hit == 0. {
                    assert_eq!(above.center(), below.center());
                }
            }
        }
    }
}

#[test]
fn overlapping_chooser_identifies_scrollable_results_and_scrolls_by_touch() {
    let mut scene = Workspace::new();
    scene.choose_line();
    scene
        .overlaps
        .extend((1..16).map(|id| PlacementLine { id, ..scene.line }));
    let center = scene.app.preview.rect.center();
    scene.gesture(center, center);
    let visible_labels = |output: egui::FullOutput| {
        output
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) => {
                    let center = text.pos + text.galley.size() * 0.5;
                    shape
                        .clip_rect
                        .contains(center)
                        .then(|| (text.galley.job.text.clone(), center))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let labels = visible_labels(scene.frame(vec![]));
    assert!(
        labels
            .iter()
            .any(|(label, _)| label == "Matching lines (16)")
    );
    assert!(labels.iter().any(|(label, _)| label == "Exit to editor"));
    let last_visible_line = |labels: &[(String, Pos2)]| {
        labels
            .iter()
            .filter_map(|(label, point)| {
                let (line, _) = label.strip_prefix('L')?.split_once(" · ")?;
                Some((line.parse::<usize>().ok()?, *point))
            })
            .max_by_key(|(id, _)| *id)
            .unwrap()
    };
    let (last_before, _) = last_visible_line(&labels);
    let (_, point) = labels
        .iter()
        .find(|(label, _)| label == "L0 · 100%")
        .unwrap();
    let zone =
        crate::scroll::at(&scene.context, *point).expect("Line choices should own touch scrolling");
    let point = zone.rect.center();
    let finish = point - vec2(0., 72.);
    scene.touch(1, TouchPhase::Start, point);
    scene.touch(1, TouchPhase::Move, finish);
    scene.touch(1, TouchPhase::End, finish);
    let scroll = crate::scroll::Position::load(&scene.context, zone.id).unwrap();
    assert!(scroll.offset.y >= 70., "Offset was {}", scroll.offset.y);
    let after = visible_labels(scene.frame(vec![]));
    assert_eq!(scene.app.preview.placement.choices.len(), 16);
    assert!(!after.iter().any(|(label, _)| label == "L0 · 100%"));
    assert!(last_visible_line(&after).0 > last_before);
}

#[test]
fn box_selection_reveals_selection_in_workspace() {
    let mut scene = Workspace::new();
    scene.open();
    scene.app.timeline.tool = Tool::Place(NoteKind::Tap);
    for x in [-150., 150.] {
        let point = scene.point(x, 3., true);
        scene.gesture(point, point);
    }
    scene.app.select(None);
    scene.app.panel_back();
    scene.app.timeline.tool = Tool::BoxSelect;
    scene.gesture(scene.point(-300., 2., true), scene.point(300., 4., true));
    assert_eq!(scene.app.selection().notes.len(), 2);
    assert_eq!(
        scene.app.windows.dock.current(),
        Some(crate::workbench::Panel::Properties)
    );
    let out = scene.frame(vec![]);
    assert!(
        out.shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "Selection"))
    );
}

#[test]
fn placement_actions_reach_the_sidebar_edge_above_the_hint() {
    let mut scene = Workspace::new();
    scene.choose_line();
    let row = |out: &egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == label => {
                    Some(t.pos + vec2(0., t.galley.size().y * 0.5))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"))
    };
    let out = scene.frame(vec![]);
    let placement = row(&out, "Direct note placement");
    let current = row(&out, "Current line");
    assert!(placement.y < current.y && current.y < row(&out, "Choose a judge line in Preview").y);
    let edge = scene.context.viewport_rect().right() - 32.;
    let point = pos2(edge, current.y);
    scene.gesture(point, point);
    assert!(scene.app.preview.placement.editing());
    let out = scene.frame(vec![]);
    let choose = row(&out, "Choose a judge line");
    assert!((choose.x - placement.x).abs() <= 2.);
    let point = pos2(edge, choose.y);
    scene.gesture(point, point);
    assert!(scene.app.preview.placement.choosing_line());
    let point = pos2(edge, placement.y);
    scene.gesture(point, point);
    assert!(!scene.app.preview.placement.enabled);
}

#[test]
fn matching_lines_show_whole_rows_and_own_their_scrollbar() {
    for (height, count, rows) in [(294., 2, 2), (262., 300, 2), (294., 16, 2), (550., 16, 3)] {
        let mut scene = Workspace::new();
        scene.size = vec2(650., height);
        scene.choose_line();
        scene
            .overlaps
            .extend((1..count).map(|id| PlacementLine { id, ..scene.line }));
        let center = scene.app.preview.rect.center();
        scene.gesture(center, center);
        for _ in 0..3 {
            scene.frame(vec![]);
        }
        let output = scene.frame(vec![]);
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(t) = &shape.shape
                    && t.galley.job.text.ends_with(" · 100%")
                {
                    let center = t.pos + t.galley.size() * 0.5;
                    if shape.clip_rect.contains(center) {
                        let row = Rect::from_center_size(center, vec2(1., 32.));
                        assert!(
                            shape.clip_rect.expand(0.5).contains_rect(row),
                            "{row:?} clipped by {:?}",
                            shape.clip_rect
                        );
                        return Some(center);
                    }
                }
                None
            })
            .collect();
        assert_eq!(labels.len(), rows, "{height}, {count}, {labels:?}");
        if count == rows {
            continue;
        }
        let zone = crate::scroll::at(&scene.context, labels[0]).unwrap();
        assert_eq!(zone.rect.height(), rows as f32 * 37. - 5.);
        let start = zone.rect.right_top() + vec2(6., 5.);
        let end = zone.rect.right_bottom() + vec2(6., -5.);
        assert!(crate::scroll::at(&scene.context, start).is_none());
        scene.touch(1, TouchPhase::Start, start);
        scene.touch(1, TouchPhase::Move, end);
        let offset = |scene: &Workspace| {
            crate::scroll::Position::load(&scene.context, zone.id)
                .unwrap()
                .offset
                .y
        };
        assert!(offset(&scene) > 0.);
        scene.touch(1, TouchPhase::Move, start);
        scene.touch(1, TouchPhase::End, start);
        assert_eq!(offset(&scene), 0.);
        assert_eq!(scene.app.preview.placement.choices.len(), count);
        scene.gesture(labels[0], labels[0]);
        assert!(scene.app.preview.placement.editing());
    }
}
