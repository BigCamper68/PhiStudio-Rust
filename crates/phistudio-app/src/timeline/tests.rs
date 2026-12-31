use super::*;
use phistudio_prpr::{SkinStyle, SkinTexture};
pub(crate) fn style() -> SkinStyle {
    let texture = SkinTexture {
        id: 77,
        size: [100., 20.],
        uv: [0.1, 0.2, 0.6, 0.8],
    };
    SkinStyle {
        width_scale: 1.,
        tap: texture,
        hold: texture,
        flick: texture,
        drag: texture,
        hold_keep_head: false,
        hold_compact: false,
        head: [0., 0., 1., 0.1],
        body: [0., 0.1, 1., 0.9],
        tail: [0., 0.9, 1., 1.],
        body_texture: None,
        body_atlas: None,
    }
}
fn grid() -> Grid {
    Grid {
        rect: Rect::from_min_max(pos2(0., 0.), pos2(800., 600.)),
        event_rect: Rect::NOTHING,
        beat: 0.,
        zoom: 96.,
        division: 4,
        lanes: 11,
        snap_x_enabled: false,
        scroll_speed: 1.,
        note_width: 46.,
        camera_x: 0.,
        placement: None,
    }
}

#[test]
fn note_size_changes_texture_width_without_changing_height_or_hold_tiling() {
    let ctx = egui::Context::default();
    let mut skin = style();
    skin.body_texture = Some(skin.hold);
    let grid = grid();
    let output = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(grid.rect),
            ..Default::default()
        },
        |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            for kind in [
                NoteKind::Tap,
                NoteKind::Hold,
                NoteKind::Flick,
                NoteKind::Drag,
            ] {
                let mut note = Note {
                    kind,
                    start_time: phistudio_core::Beat::from_grid(1., 1).unwrap(),
                    end_time: phistudio_core::Beat::from_grid(2., 1).unwrap(),
                    ..Note::default()
                };
                let mut batch = NoteBatch::new(&painter);
                let normal = notes::draw_texture(&mut batch, &grid, &note, &skin, false);
                batch.flush();
                for size in [0.2, 3.] {
                    note.size = size;
                    let bounds = notes::draw_texture(&mut batch, &grid, &note, &skin, false);
                    assert!((bounds.width() - normal.width() * size as f32).abs() < 0.0001);
                    assert_eq!(
                        [bounds.top(), bounds.bottom()],
                        [normal.top(), normal.bottom()]
                    );
                    batch.flush();
                }
            }
        },
    );
    assert_eq!(output.shapes.len(), 12);
    for shapes in output.shapes.as_chunks::<3>().0 {
        let uvs = |shape: &Shape| match shape {
            Shape::Mesh(mesh) => mesh
                .vertices
                .iter()
                .map(|vertex| vertex.uv)
                .collect::<Vec<_>>(),
            _ => panic!("Expected a note mesh"),
        };
        assert_eq!(uvs(&shapes[0].shape), uvs(&shapes[1].shape));
        assert_eq!(uvs(&shapes[0].shape), uvs(&shapes[2].shape));
    }
}
#[test]
fn dense_mixed_notes_form_one_ordered_mesh_and_split_safely_for_mobile() {
    let ctx = egui::Context::default();
    let skin = style();
    let grid = grid();
    let out = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(grid.rect),
            ..Default::default()
        },
        |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            let mut batch = NoteBatch::new(&p);
            for i in 0..19000 {
                let start = phistudio_core::Beat::new(1, 0, 1).unwrap();
                let note = Note {
                    kind: [
                        NoteKind::Tap,
                        NoteKind::Drag,
                        NoteKind::Flick,
                        NoteKind::Hold,
                    ][i % 4],
                    start_time: start,
                    end_time: start.checked_add(start).unwrap(),
                    x: (i % 100) as f64,
                    ..Note::default()
                };
                draw_note(&mut batch, &grid, &note, false, false, Some(&skin));
            }
            batch.flush();
        },
    );
    assert_eq!(out.shapes.len(), 1);
    let egui::Shape::Mesh(mesh) = &out.shapes[0].shape else {
        panic!("Expected a note mesh")
    };
    assert_eq!(mesh.texture_id, egui::TextureId::User(77));
    assert_eq!(mesh.vertices.len(), 19000 * 6);
    // Input notes remain in paint order, rather than being sorted by type/texture.
    assert_eq!(mesh.vertices[0].pos.x, grid.x(0.) - 23.);
    assert_eq!(mesh.vertices[4].pos.x, grid.x(1.) - 23.);
    assert_eq!(mesh.vertices[0].uv, pos2(0.1, 0.2));
    assert_eq!(mesh.vertices[3].uv, pos2(0.6, 0.8));
    let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
    assert_eq!(primitives.len(), 1);
    let egui::epaint::Primitive::Mesh(mesh) = primitives.into_iter().next().unwrap().primitive
    else {
        panic!()
    };
    let chunks = mesh.split_to_u16();
    assert!(chunks.len() >= 2);
    assert!(chunks.iter().all(|m| m.is_valid()));
    assert_eq!(
        chunks.iter().map(|m| m.indices.len()).sum::<usize>(),
        19000 * 9
    );
}
#[test]
fn overlays_flush_images_without_changing_overlap_order() {
    let ctx = egui::Context::default();
    let skin = style();
    let grid = grid();
    let out = crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(grid.rect),
            ..Default::default()
        },
        |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            let mut batch = NoteBatch::new(&p);
            let note = Note {
                start_time: phistudio_core::Beat::new(1, 0, 1).unwrap(),
                ..Note::default()
            };
            draw_note(&mut batch, &grid, &note, true, false, Some(&skin));
            draw_note(&mut batch, &grid, &note, false, false, Some(&skin));
            batch.flush();
        },
    );
    let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
    let textures: Vec<_> = primitives
        .iter()
        .filter_map(|p| match &p.primitive {
            egui::epaint::Primitive::Mesh(m) => Some(m.texture_id),
            _ => None,
        })
        .collect();
    assert_eq!(
        textures,
        vec![
            egui::TextureId::User(77),
            egui::TextureId::default(),
            egui::TextureId::User(77)
        ]
    );
}
#[test]
fn repeating_hold_geometry_is_bounded_by_viewport_with_native_fallback() {
    let body = Rect::from_min_max(pos2(10., -10000.), pos2(40., 100.));
    let clip = Rect::from_min_max(pos2(0., 0.), pos2(100., 100.));
    assert_eq!(repeat_span(body, clip, 10.), Some(1000..1010));
    assert!(repeat_span(body, clip, 0.001).is_none());
    assert_eq!(
        repeat_span(body, clip.translate(vec2(100., 0.)), 10.),
        Some(0..0)
    );
    assert!(repeat_span(body, clip, f32::NAN).is_none());
}
#[test]
fn draft_moved_from_outside_viewport_is_painted_without_editing_the_chart() {
    use phistudio_core::{Beat, ChartDocument, Command, tools::Selection};
    let ctx = egui::Context::default();
    let mut app = Workbench::new(ChartDocument::empty("Draft", 120.).unwrap(), None);
    app.execute(Command::AddNote {
        line: 0,
        note: Note {
            start_time: Beat::new(1000, 0, 1).unwrap(),
            end_time: Beat::new(1000, 0, 1).unwrap(),
            ..Note::default()
        },
    });
    app.skin = Some(phistudio_prpr::EditorSkin {
        name: "Fixture".into(),
        author: String::new(),
        normal: style(),
        highlighted: style(),
        grid: None,
    });
    let render = |app: &mut Workbench| {
        crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000., 700.))),
                ..Default::default()
            },
            |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins()
                        .show(root, |ui| show(app, ui, false, false))
                });
            },
        )
    };
    let first = render(&mut app);
    assert!(
        !first
            .shapes
            .iter()
            .any(|s| matches!(&s.shape,Shape::Mesh(m) if m.texture_id==egui::TextureId::User(77)))
    );
    let grid = grid_input::geometry(app.timeline.area, &app);
    let selection = Selection {
        notes: vec![NoteId { line: 0, index: 0 }],
        events: vec![],
    };
    app.timeline.drag = Some(Gesture::SelectionMove {
        handle: false,
        horizontal: None,
        selection,
        stories: vec![],
        origin: pos2(0., 0.),
        grid,
        beats: Beat::new(-998, 0, 1).unwrap(),
        x: 0.,
        earliest: Beat::new(1000, 0, 1).unwrap(),
        x_range: [0., 0.],
        note_surface: true,
        moved: true,
    });
    let before = app.editor.document().as_json().clone();
    let revision = app.editor.revision();
    let draft = render(&mut app);
    assert!(
        draft
            .shapes
            .iter()
            .any(|s| matches!(&s.shape,Shape::Mesh(m) if m.texture_id==egui::TextureId::User(77)))
    );
    assert_eq!(app.editor.revision(), revision);
    assert_eq!(app.editor.document().as_json(), &before);
    app.timeline.drag = None;
    assert!(
        !render(&mut app)
            .shapes
            .iter()
            .any(|s| matches!(&s.shape,Shape::Mesh(m) if m.texture_id==egui::TextureId::User(77)))
    );
}

#[test]
fn beat_labels_fit_the_ruler_and_playhead_at_mobile_scales() {
    for scale in [1., 1.5, 2.5, 3.] {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(scale);
        let _ = crate::gui::run_headless(ctx.clone(), Default::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            let left = 64.;
            for beat in [-1000., 999., 1000., 9999., 10000., 99999.] {
                let tick = beat_label(&painter, left + 38., 80., beat);
                assert!(tick.left() > left && tick.right() < left + 38., "{tick:?}");
                let active = current_beat_label(&painter, left, 120., beat);
                assert!(
                    active.left() > left + 1. && active.right() < left + 43.,
                    "{active:?}"
                );
            }
        });
    }
}
