//! Shader effects and all selected-shader uniforms share one paired timeline.
use super::*;
use crate::timeline::NAVIGATION_HEIGHT;
use egui::pos2;
pub(crate) fn show(app: &mut Workbench, ui: &mut egui::Ui, canceled: bool, resizing: bool) {
    crate::timeline::paired::show(app, ui, canceled, resizing, header, super::grid::paint);
}
fn header(app: &mut Workbench, ui: &mut egui::Ui, grid: crate::grid_input::Grid, frame: Rect) {
    for keys in [false, true] {
        let surface = if keys { grid.event_rect } else { grid.rect };
        let header = Rect::from_min_max(
            pos2(surface.left(), frame.top()),
            pos2(surface.right(), frame.top() + NAVIGATION_HEIGHT),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(header), |ui| {
            ui.set_clip_rect(header.intersect(ui.clip_rect()));
            if keys {
                app.shader_navigation(ui, grid);
            } else {
                app.shader_left_navigation(ui);
            }
        });
    }
}
