//! Toolbar symbols share the editor's live textures. No separate image cache.
use super::*;
use egui::{Atom, Rect, Shape, Stroke, TextureId, pos2, vec2};

pub(super) fn note_button(
    ui: &mut Ui,
    kind: NoteKind,
    skin: &phistudio_prpr::EditorSkin,
    selected: bool,
    caption: &str,
) -> egui::Response {
    let image = match kind {
        NoteKind::Tap => skin.normal.tap,
        NoteKind::Hold => skin.normal.hold,
        NoteKind::Flick => skin.normal.flick,
        NoteKind::Drag => skin.normal.drag,
    };
    // Give the texture the same slot as the localized text. The button
    // supplies identical padding and hit bounds in both display modes.
    let caption_size = egui::WidgetText::from(caption)
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Button,
        )
        .size();
    let slot = Atom::custom(egui::IdSalt::new("note-texture"), caption_size);
    let response = ui.add(egui::Button::selectable(selected, slot));
    let inner = response.rect.shrink2(vec2(2., 4.));
    let size = Vec2::from(image.size);
    let mut scaled = size * (inner.width() / size.x).min(inner.height() / size.y);
    if kind == NoteKind::Hold {
        // Preserve both ends of the texture, including on horizontal skins.
        let length = if size.x > size.y {
            &mut scaled.x
        } else {
            &mut scaled.y
        };
        *length *= 0.85 * 0.75;
    }
    let [x0, y0, x1, y1] = image.uv;
    ui.painter_at(inner).image(
        TextureId::User(image.id),
        Rect::from_center_size(inner.center(), scaled),
        Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)),
        Color32::WHITE,
    );
    response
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
