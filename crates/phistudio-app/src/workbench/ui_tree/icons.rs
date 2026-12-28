//! Toolbar symbols share the editor's live textures. No separate image cache.
use super::*;
use egui::{Atom, Rect, Shape, Stroke, TextureId, pos2, vec2};

pub(super) fn note_icon(kind: NoteKind, skin: &phistudio_prpr::EditorSkin) -> Atom<'static> {
    let image = match kind {
        NoteKind::Tap => skin.normal.tap,
        NoteKind::Hold => skin.normal.hold,
        NoteKind::Flick => skin.normal.flick,
        NoteKind::Drag => skin.normal.drag,
    };
    Atom::paint(vec2(24., 16.), move |ui, args| {
        let [x0, y0, x1, y1] = image.uv;
        let uv = Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        let size = Vec2::from(image.size);
        let scale = (22. / size.x).min(14. / size.y);
        let mut scaled = size * scale;
        if kind == NoteKind::Hold {
            // Shorten the long axis without cropping the head or tail.
            if scaled.x > scaled.y {
                scaled.x *= 0.85;
            } else {
                scaled.y *= 0.85;
            }
        }
        let bounds = Rect::from_center_size(args.rect.center(), scaled);
        ui.painter_at(args.rect)
            .image(TextureId::User(image.id), bounds, uv, Color32::WHITE);
    })
}

pub(super) fn tool_icon(erase: bool, ink: Color32) -> Atom<'static> {
    Atom::paint(vec2(15., 16.), move |ui, args| {
        let painter = ui.painter_at(args.rect);
        let c = args.rect.center();
        let p = |x, y| c + vec2(x, y);
        let stroke = Stroke::new(1.45, ink);
        if !erase {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    painter.add(Shape::line(
                        vec![p(x * 2., y * 6.), p(x * 6., y * 6.), p(x * 6., y * 2.)],
                        stroke,
                    ));
                }
            }
        } else {
            painter.add(Shape::closed_line(
                vec![p(-6., 2.), p(2., -6.), p(7., -1.), p(0., 6.), p(-2., 6.)],
                stroke,
            ));
            painter.line_segment([p(-2., -2.), p(3., 3.)], stroke);
            painter.line_segment([p(0., 6.), p(7., 6.)], stroke);
        }
    })
}

pub(in crate::workbench) fn menu_title(
    label: String,
    folder: bool,
    wide: bool,
) -> egui::Atoms<'static> {
    let mut atoms = egui::Atoms::new(label);
    if wide {
        atoms.push_left(Atom::paint(Vec2::splat(16.), move |ui, args| {
            let c = args.rect.center();
            let p = |x, y| c + vec2(x, y);
            let pen = Stroke::new(1.4, caption());
            let painter = ui.painter();
            if folder {
                painter.add(Shape::closed_line(
                    vec![
                        p(-7., -5.),
                        p(-2., -5.),
                        p(0., -3.),
                        p(7., -3.),
                        p(7., 6.),
                        p(-7., 6.),
                    ],
                    pen,
                ));
                painter.line_segment([p(-7., -1.), p(7., -1.)], pen);
            } else {
                painter.rect_stroke(
                    Rect::from_min_max(p(-7., -5.), p(7., 5.)),
                    1.,
                    pen,
                    egui::StrokeKind::Inside,
                );
                painter.line_segment([p(2., -4.), p(2., 4.)], pen);
            }
        }));
    }
    atoms
}
