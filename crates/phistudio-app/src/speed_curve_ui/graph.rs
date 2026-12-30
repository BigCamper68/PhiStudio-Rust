mod input;
mod navigation;
mod paint;
use super::*;
use crate::{i18n::tr, theme};
use egui::{Align2, FontId, Pos2, Rect, Shape, Stroke, pos2, vec2};
pub(super) use input::PointerGesture;
pub(super) use navigation::Navigation;
struct View {
    rect: Rect,
    start: f64,
    span: f64,
    limit: f64,
}
impl View {
    fn point(&self, beat: f64, distance: f64) -> Pos2 {
        pos2(
            self.rect.left() + ((beat - self.start) / self.span) as f32 * self.rect.width(),
            self.rect.center().y - (distance / self.limit) as f32 * self.rect.height() * 0.5,
        )
    }
    fn world(&self, pos: Pos2) -> [f64; 2] {
        [
            self.start + f64::from((pos.x - self.rect.left()) / self.rect.width()) * self.span,
            f64::from((self.rect.center().y - pos.y) / (self.rect.height() * 0.5)) * self.limit,
        ]
    }
    fn nearest(&self, points: &[SpeedCurvePoint], pos: Pos2) -> Option<usize> {
        points
            .iter()
            .enumerate()
            .map(|(i, p)| (i, self.point(p.beat.as_f64(), p.distance).distance(pos)))
            .filter(|(_, d)| *d <= 16.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|p| p.0)
    }
}
pub(super) fn distance_at(profile: &SpeedCurveProfile, beat: f64) -> f64 {
    let samples = &profile.samples;
    let index = samples
        .partition_point(|p| p[0] < beat)
        .min(samples.len() - 1);
    if index == 0 {
        return samples[0][1];
    }
    let a = samples[index - 1];
    let b = samples[index];
    let u = ((beat - a[0]) / (b[0] - a[0])).clamp(0., 1.);
    a[1] + (b[1] - a[1]) * u
}
pub(super) fn canvas(
    ui: &mut egui::Ui,
    state: &mut State,
    division: i32,
    cursor: &mut f64,
    height: f32,
) -> bool {
    let (outer, response) = ui.allocate_exact_size(
        vec2(ui.available_width().max(1.), height),
        egui::Sense::click_and_drag(),
    );
    let rect = Rect::from_min_max(outer.min + vec2(60., 30.), outer.max - vec2(16., 37.));
    if rect.width() < 16. || rect.height() < 16. {
        return false;
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(egui::Id::unique("speed-curve-plot"), rect));
    let view = View {
        rect,
        start: state.start,
        span: state.span.max(1e-9),
        limit: state.limit.max(1.),
    };
    paint::draw(ui, outer, &view, state, *cursor);
    if !ui.is_enabled() {
        return false;
    }
    if navigation::handle(ui, state, &view) {
        return false;
    }
    if state.busy() {
        return false;
    }
    if response.hovered() {
        let (scroll, zoom) = ui.input(|i| {
            (
                i.smooth_scroll_delta(),
                i.modifiers.ctrl || i.modifiers.command,
            )
        });
        if scroll != egui::Vec2::ZERO {
            if zoom {
                state.span = (state.span * (f64::from(scroll.y) * -0.005).exp()).clamp(
                    (state.range[1].as_f64() - state.range[0].as_f64()).min(0.05),
                    state.range[1].as_f64() - state.range[0].as_f64(),
                );
            } else {
                state.start -= f64::from(scroll.x + scroll.y) * state.span / 600.;
            }
            state.clamp_view();
            state.load_visible_range();
        }
    }
    input::handle(ui, state, &view, division, cursor)
}
