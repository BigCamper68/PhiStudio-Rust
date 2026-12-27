//! Pan and pinch affect the clipped image only. Raw touch IDs survive
//! cancellation of egui's synthetic pointer when a second finger lands.
use super::*;
use crate::touch::pinch_pair;
use egui::{Event, Pos2, TouchPhase, Vec2};
use std::collections::BTreeMap;

pub(super) struct ImageView {
    scale: f32,
    offset: Vec2,
    fingers: BTreeMap<u64, Pos2>,
}

impl Default for ImageView {
    fn default() -> Self {
        Self {
            scale: 1.,
            offset: Vec2::ZERO,
            fingers: BTreeMap::new(),
        }
    }
}

impl ImageView {
    fn transform(&mut self, area: Rect, from: Pos2, to: Pos2, factor: f32) {
        let scale = (self.scale * factor).clamp(1., 12.);
        // Keep the point between the fingers under their moving midpoint.
        self.offset =
            to - area.center() + (area.center() + self.offset - from) * (scale / self.scale);
        self.scale = scale;
    }

    fn touch(&mut self, id: u64, phase: TouchPhase, pos: Pos2, area: Rect) {
        match phase {
            TouchPhase::Start => {
                self.fingers.insert(id, pos);
            }
            TouchPhase::Move | TouchPhase::End => {
                let old_pair = pinch_pair(&self.fingers);
                let Some(point) = self.fingers.get_mut(&id) else {
                    return;
                };
                let delta = pos - *point;
                *point = pos;
                if self.fingers.len() == 1 {
                    self.offset += delta;
                } else if self.fingers.len() == 2
                    && let (Some((a, before)), Some((b, after))) =
                        (old_pair, pinch_pair(&self.fingers))
                {
                    self.transform(area, a, b, after / before);
                }
                if phase == TouchPhase::End {
                    self.fingers.remove(&id);
                }
            }
            TouchPhase::Cancel => self.fingers.clear(),
        }
    }

    fn bounds(&mut self, area: Rect, image: Vec2) -> Rect {
        let fit = (area.width() / image.x).min(area.height() / image.y);
        let size = image * (fit * self.scale);
        let limit = ((size - area.size()) * 0.5).max(Vec2::ZERO);
        self.offset = self.offset.clamp(-limit, limit);
        Rect::from_center_size(area.center() + self.offset, size)
    }

    pub(super) fn show(&mut self, ui: &Ui, response: &egui::Response, texture: &TextureHandle) {
        let area = response.rect.shrink(3.);
        let clip = response.rect.intersect(ui.clip_rect());
        let enabled = ui.is_enabled() && ui.input(|i| i.raw.focused);
        if !enabled {
            self.fingers.clear();
        } else {
            let events = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|event| match event {
                        Event::Touch { id, phase, pos, .. } => Some((id.0, *phase, *pos)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            });
            let touch = !events.is_empty() || !self.fingers.is_empty();
            for (id, phase, pos) in events {
                if phase != TouchPhase::Start
                    || (clip.contains(pos) && ui.ctx().layer_id_at(pos) == Some(ui.layer_id()))
                {
                    self.touch(id, phase, pos, area);
                }
            }
            if !touch {
                self.offset += response.drag_delta();
                if response.hovered()
                    && let Some(anchor) = response.hover_pos()
                {
                    let zoom = ui.input(|i| i.zoom_delta());
                    let factor = if zoom != 1. {
                        zoom
                    } else {
                        ui.input(|i| (i.smooth_scroll_delta().y * 0.004).exp())
                    };
                    if factor != 1. {
                        self.transform(area, anchor, anchor, factor);
                    }
                }
            }
            if response.double_clicked() && self.fingers.is_empty() {
                self.scale = 1.;
                self.offset = Vec2::ZERO;
            }
        }
        let target = self.bounds(area, texture.resolution_vec2());
        ui.painter_at(area).image(
            texture.id(),
            target,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::*;

    #[test]
    fn pinch_then_pan_keeps_the_viewport_and_scroll_position_fixed() {
        let mut screen = super::super::tests::Surface::default();
        let mut view = ImageView::default();
        let mut draw = |touch| {
            let rect = screen.draw(touch, |ui| {
                let texture = ui.ctx().load_texture(
                    "image",
                    egui::ColorImage::filled([200, 100], Color32::WHITE),
                    Default::default(),
                );
                let (area, response) =
                    ui.allocate_exact_size(vec2(206., 106.), egui::Sense::click_and_drag());
                view.show(ui, &response, &texture);
                area
            });
            (rect, view.scale, view.offset, view.fingers.len())
        };
        draw(None);
        draw(None);
        let area = draw(None).0;
        let p = |x, y| area.center() + vec2(x, y);
        draw(Some((Start, 1, p(-25., 0.))));
        draw(Some((Start, 2, p(25., 0.))));
        draw(Some((Move, 1, p(-50., 0.))));
        draw(Some((Move, 2, p(50., 0.))));
        assert_eq!(draw(Some((End, 2, p(50., 0.)))), (area, 2., Vec2::ZERO, 1));
        assert_eq!(
            draw(Some((Move, 1, p(-20., -35.)))),
            (area, 2., vec2(30., -35.), 1)
        );
        assert_eq!(
            draw(Some((End, 1, p(100., -80.)))),
            (area, 2., vec2(100., -50.), 0)
        );
        draw(Some((Start, 3, p(20., -10.))));
        assert_eq!(
            draw(Some((Move, 3, p(-25., 35.)))),
            (area, 2., vec2(55., -5.), 1)
        );
        assert_eq!(
            draw(Some((Cancel, 3, p(0., 0.)))),
            (area, 2., vec2(55., -5.), 0)
        );
    }
}
