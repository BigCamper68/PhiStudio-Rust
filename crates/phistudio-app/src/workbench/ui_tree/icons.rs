//! Toolbar symbols share the editor's live textures. No separate image cache.
use super::*;
use egui::{Atom, Rect, Shape, Stroke, TextureId, pos2, vec2};

pub(super) fn tool_icon(
    tool: Tool,
    skin: Option<&phistudio_prpr::EditorSkin>,
    ink: Color32,
) -> Atom<'_> {
    let width = if matches!(tool, Tool::Place(_)) {
        22.
    } else {
        15.
    };
    Atom::paint(vec2(width, 16.), move |ui, args| {
        let painter = ui.painter_at(args.rect);
        let c = args.rect.center();
        let p = |x, y| c + vec2(x, y);
        let stroke = Stroke::new(1.45, ink);
        match tool {
            Tool::Place(kind) => {
                if let Some(skin) = skin {
                    let s = &skin.normal;
                    let image = match kind {
                        NoteKind::Tap => s.tap,
                        NoteKind::Hold => s.hold,
                        NoteKind::Flick => s.flick,
                        NoteKind::Drag => s.drag,
                    };
                    let [x0, y0, x1, y1] = image.uv;
                    let uv = Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
                    let size = Vec2::from(image.size);
                    let scale = (width / size.x).min(14. / size.y);
                    let bounds = Rect::from_center_size(c, size * scale);
                    painter.image(TextureId::User(image.id), bounds, uv, Color32::WHITE);
                } else {
                    let height = if kind == NoteKind::Hold { 9. } else { 4. };
                    painter.rect_filled(Rect::from_center_size(c, vec2(20., height)), 1., ink);
                }
            }
            Tool::Select => {
                painter.add(Shape::closed_line(
                    vec![p(-5., -6.), p(6., 1.), p(0., 2.), p(-3., 6.)],
                    stroke,
                ));
                painter.line_segment([p(0., 2.), p(4., 7.)], stroke);
            }
            Tool::BoxSelect => {
                for x in [-1., 1.] {
                    for y in [-1., 1.] {
                        painter.add(Shape::line(
                            vec![p(x * 2., y * 6.), p(x * 6., y * 6.), p(x * 6., y * 2.)],
                            stroke,
                        ));
                    }
                }
            }
            Tool::Erase => {
                painter.add(Shape::closed_line(
                    vec![p(-6., 2.), p(2., -6.), p(7., -1.), p(0., 6.), p(-2., 6.)],
                    stroke,
                ));
                painter.line_segment([p(-2., -2.), p(3., 3.)], stroke);
                painter.line_segment([p(0., 6.), p(7., 6.)], stroke);
            }
            Tool::Event => {
                painter.line_segment([p(-6., 0.), p(6., 0.)], stroke);
                painter.line_segment([p(0., -6.), p(0., 6.)], stroke);
            }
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
                painter.line_segment([p(2., -5.), p(2., 5.)], pen);
            }
        }));
    }
    atoms
}
