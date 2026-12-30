use super::*;
use crate::theme;
use egui::{Pos2, Rect, pos2, vec2};
mod paint;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bounds {
    pub lo: [f64; 2],
    pub span: [f64; 2],
}
impl Default for Bounds {
    fn default() -> Self {
        Self {
            lo: [-0.1, -0.15],
            span: [1.2, 1.3],
        }
    }
}
impl Bounds {
    pub fn fit(curve: &Curve) -> Self {
        let (mut lo, mut hi) = ([0_f64, 0_f64], [1_f64, 1_f64]);
        if let Ok(segments) = curve.segments() {
            for segment in segments {
                for point in segment.points {
                    for axis in 0..2 {
                        lo[axis] = lo[axis].min(point[axis]);
                        hi[axis] = hi[axis].max(point[axis]);
                    }
                }
            }
        }
        let span = [(hi[0] - lo[0]).max(0.1), (hi[1] - lo[1]).max(0.1)];
        Self {
            lo: [lo[0] - span[0] * 0.1, lo[1] - span[1] * 0.1],
            span: [span[0] * 1.2, span[1] * 1.2],
        }
    }
    pub fn clamp(&mut self) {
        for axis in 0..2 {
            self.span[axis] = self.span[axis].clamp(0.0001, 40_000.);
            self.lo[axis] = self.lo[axis].clamp(-20_000., 20_000.);
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct View {
    pub rect: Rect,
    pub bounds: Bounds,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Node(usize),
    Handle { index: usize, outgoing: bool },
}
impl View {
    pub fn point(&self, p: [f64; 2]) -> Pos2 {
        pos2(
            self.rect.left()
                + ((p[0] - self.bounds.lo[0]) / self.bounds.span[0]) as f32 * self.rect.width(),
            self.rect.bottom()
                - ((p[1] - self.bounds.lo[1]) / self.bounds.span[1]) as f32 * self.rect.height(),
        )
    }
    pub fn world(&self, p: Pos2) -> [f64; 2] {
        [
            self.bounds.lo[0]
                + f64::from((p.x - self.rect.left()) / self.rect.width()) * self.bounds.span[0],
            self.bounds.lo[1]
                + f64::from((self.rect.bottom() - p.y) / self.rect.height()) * self.bounds.span[1],
        ]
    }
    pub fn hit(&self, draft: &Draft, pos: Pos2) -> Option<Hit> {
        let node = draft
            .curve
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (i, self.point(n.point()).distance(pos)))
            .filter(|(_, d)| *d <= 14.)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = node {
            return Some(Hit::Node(i));
        }
        let material = draft.curve.materialized().ok()?;
        let mut nearest = None;
        for &index in &draft.selected {
            let node = material.nodes.get(index)?;
            for (outgoing, handle) in [(false, node.incoming), (true, node.outgoing)] {
                let Some(handle) = handle else { continue };
                let distance = self.point(handle).distance(pos);
                if distance <= 17. && nearest.is_none_or(|(_, old)| distance < old) {
                    nearest = Some((Hit::Handle { index, outgoing }, distance));
                }
            }
        }
        nearest.map(|(hit, _)| hit)
    }
}

pub(super) fn canvas(ui: &mut egui::Ui, state: &mut State, height: f32) {
    let (outer, response) = ui.allocate_exact_size(
        vec2(ui.available_width().max(1.), height),
        egui::Sense::click_and_drag(),
    );
    let rect = if height < 80. {
        outer.shrink2(vec2(12., 6.))
    } else {
        Rect::from_min_max(outer.min + vec2(46., 15.), outer.max - vec2(15., 26.))
    };
    if rect.width() < 20. || rect.height() < 20. {
        return;
    }
    let mut view = View {
        rect,
        bounds: state.view,
    };
    if !ui.is_enabled() {
        state.cancel_gesture();
    } else {
        input::handle(ui, state, &view, &response);
    }
    view.bounds = state.view;
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique("custom-easing-plot"), rect));
    paint::draw(ui, outer, view, state);
}

pub(super) fn handle_color(outgoing: bool) -> egui::Color32 {
    if outgoing {
        theme::drag()
    } else {
        theme::hold()
    }
}
