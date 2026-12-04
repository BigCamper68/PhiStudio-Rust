use super::*;
use crate::workbench::Tool;
use egui::{
    Context, Event, Modifiers, PointerButton, RawInput, TouchDeviceId, TouchId, TouchPhase,
};
use phistudio_core::{ChartDocument, NoteKind};

struct Workspace {
    app: Workbench,
    context: Context,
    line: PlacementLine,
}

impl Workspace {
    fn new() -> Self {
        let context = Context::default();
        context.set_fonts(crate::fonts::definitions());
        let app = Workbench::new(
            ChartDocument::empty("Direct placement", 120.).unwrap(),
            None,
        );
        Self {
            app,
            context,
            line: PlacementLine {
                id: 0,
                center: [0.5, 0.5],
                rotation: 28.,
                mirrored: false,
                half_width: 1.5,
                alpha: 1.,
            },
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        let app = &mut self.app;
        if app.preview.placement.enabled {
            app.preview.placement.lines = vec![self.line];
            app.preview.placement.clock = Some((
                (app.session, app.editor.revision(), app.line),
                PlacementFlow::default(),
            ));
        }
        let _ = self.context.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 550.))),
                events,
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        );
    }

    fn point(&self, x: f64, beat: f64, above: bool) -> Pos2 {
        let rect = self.app.preview.rect;
        let plane = Plane::new(self.line, rect);
        let seconds = self.app.editor.document().tempo().seconds_at(beat);
        let y = seconds as f32 * (120. / 450.) * plane.distance_scale;
        plane.screen(pos2(x as f32 * plane.x_scale, if above { -y } else { y }))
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
        self.app.open_direct_placement();
        assert!(!self.app.preview.placement.enabled);
        self.app.preview.in_workspace = true;
        self.app.advanced.right_mode = RightMode::Shaders;
        self.app.open_direct_placement();
        self.frame(vec![]);
        let point = self.app.preview.rect.center();
        self.gesture(point, point);
        assert!(!self.app.preview.placement.choosing);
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
    scene.app.timeline.tool = Tool::Select;
    scene.gesture(point, point);
    assert!(scene.app.selected.is_some());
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
        force: 0.,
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
