use egui::{Pos2, Rect, Vec2};

const MAX_SCALE: f32 = 4.;

pub(super) struct Zoom {
    scale: f32,
    // Relative to the fitted chart size so the view survives a viewport resize.
    offset: Vec2,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            scale: 1.,
            offset: Vec2::ZERO,
        }
    }
}

pub(super) struct Pinch {
    pub viewport: Rect,
    scale: f32,
    distance: f32,
    anchor: Vec2,
}

impl Zoom {
    pub fn image(&self, viewport: Rect) -> Rect {
        if self.scale == 1. {
            viewport
        } else {
            Rect::from_center_size(
                viewport.center() + self.offset * viewport.size(),
                viewport.size() * self.scale,
            )
        }
    }

    pub fn start(&self, viewport: Rect, center: Pos2, distance: f32) -> Pinch {
        Pinch {
            viewport,
            scale: self.scale,
            distance,
            anchor: ((center - viewport.center()) / viewport.size() - self.offset) / self.scale,
        }
    }

    pub fn update(&mut self, pinch: &Pinch, center: Pos2, distance: f32) {
        let viewport = pinch.viewport;
        self.scale = (pinch.scale * distance / pinch.distance).clamp(1., MAX_SCALE);
        let offset = (center - viewport.center()) / viewport.size() - pinch.anchor * self.scale;
        let limit = (self.scale - 1.) * 0.5;
        self.offset = Vec2::new(offset.x.clamp(-limit, limit), offset.y.clamp(-limit, limit));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test]
    fn pinch_limits_keep_the_view_covered_and_allow_returning_to_fit() {
        let viewport = Rect::from_min_size(pos2(20., 40.), vec2(320., 200.));
        let center = viewport.center();
        let mut zoom = Zoom::default();
        let pinch = zoom.start(viewport, center, 50.);
        zoom.update(&pinch, center + vec2(500., 600.), 1000.);
        let enlarged = zoom.image(viewport);
        assert_eq!(enlarged.size(), viewport.size() * MAX_SCALE);
        assert!(enlarged.contains_rect(viewport));
        zoom.update(&pinch, center, 10.);
        assert_eq!(zoom.image(viewport), viewport);
    }
}
