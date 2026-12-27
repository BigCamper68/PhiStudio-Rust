//! Two time-synchronized surfaces use the existing grid router and divider.
use super::*;
use crate::grid_input;
use egui::{Rect, Sense, Stroke, pos2, vec2};
pub(crate) const COLUMN_WIDTH: f32 = 52.;

pub(crate) fn snap_column(grid: grid_input::Grid, lane: f64) -> f64 {
    if grid.snap_x_enabled {
        lane.round()
    } else {
        lane
    }
}

pub(crate) fn shifted_column(grid: grid_input::Grid, lane: f64, pixels: f32) -> f64 {
    // Keep imported fractional positions intact on vertical drags.
    if pixels.abs() <= 8. {
        lane
    } else {
        snap_column(grid, lane + f64::from(pixels) / f64::from(COLUMN_WIDTH))
    }
}

pub(crate) fn show(
    app: &mut Workbench,
    ui: &mut egui::Ui,
    canceled: bool,
    resizing: bool,
    header: fn(&mut Workbench, &mut egui::Ui, grid_input::Grid, Rect),
    paint: fn(&Workbench, &egui::Painter, grid_input::Grid),
) {
    let size = ui.available_size();
    if size.x < 80. || size.y < 90. {
        return;
    }
    let (frame, _) = ui.allocate_exact_size(size, Sense::hover());
    let area = Rect::from_min_max(frame.min + vec2(0., NAVIGATION_HEIGHT), frame.max);
    gradient::paint(ui.painter(), frame, &app.options.theme_gradient);
    let initial = grid_input::geometry(area, app);
    let splitter = Rect::from_min_max(
        pos2(initial.rect.right(), frame.top()),
        pos2(initial.event_rect.left(), frame.bottom()),
    );
    let response = ui
        .interact(
            splitter,
            ui.scope_id().with("paired-timeline-divider"),
            Sense::drag(),
        )
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if !app.modal_open()
        && response.dragged()
        && let Some(pos) = response.interact_pointer_pos()
    {
        app.timeline.split =
            ((pos.x - initial.full_rect().left()) / initial.full_rect().width()).clamp(0.35, 0.7);
        app.timeline.cancel_gesture();
    }
    let grid = grid_input::geometry(area, app);
    header(app, ui, grid, frame);
    app.timeline.area = area;
    app.timeline.hover = ui.input(|i| i.pointer.hover_pos());
    let mut events = ui.input(|i| i.events.clone());
    if ui.input(|i| i.modifiers.shift) {
        for event in &mut events {
            if let egui::Event::MouseWheel { delta: d, .. } = event
                && d.x.abs() < d.y.abs()
            {
                *d = vec2(d.y, 0.);
            }
        }
    }
    let input = Rect::from_min_max(pos2(frame.left(), grid.rect.top()), area.max);
    if !app.modal_open() {
        let chat = app.chat_button(grid);
        grid_input::handle(
            app,
            &events,
            grid,
            input,
            |pos| {
                !chat.contains(pos)
                    && !resizing
                    && !response.dragged()
                    && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
            },
            canceled,
        );
    } else {
        app.timeline.cancel_gesture();
    }
    let grid = grid_input::geometry(area, app);
    let p = ui.painter_at(frame);
    if app.options.preview_behind_grid {
        app.paint_grid_preview(&p, grid.full_rect());
    }
    let first =
        (grid.raw_beat(grid.rect.bottom() + 12.) * app.timeline.division as f64).floor() as i64;
    let count =
        (((grid.rect.height() + 24.) / grid.zoom) * app.timeline.division as f32).ceil() as i64 + 2;
    let clip = Rect::from_min_max(
        pos2(frame.left(), grid.rect.top()),
        pos2(grid.event_rect.right(), grid.rect.bottom()),
    );
    let q = p.with_clip_rect(clip);
    for tick in first..first + count {
        let beat = tick as f64 / app.timeline.division as f64;
        let y = grid.y(beat);
        let main = tick.rem_euclid(app.timeline.division as i64) == 0;
        if !main && !app.options.minor_grid {
            continue;
        }
        for rect in [grid.rect, grid.event_rect] {
            q.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(
                    if main { 1_f32 } else { 0.5_f32 },
                    if main { border() } else { raised() },
                ),
            );
        }
        if main && app.options.beat_labels {
            beat_label(&q, grid.rect.left(), y, beat);
        }
    }
    app.paint_peer_lines(&q, grid);
    paint(app, &p, grid);
    app.grid_cursors(ui, grid, canceled);
    app.chat_overlay(ui, grid);
    p.rect_filled(
        splitter,
        0.,
        if response.hovered() || response.dragged() {
            raised()
        } else {
            base()
        },
    );
    p.line_segment(
        [splitter.center_top(), splitter.center_bottom()],
        Stroke::new(1_f32, border()),
    );
    let y = grid.baseline();
    q.line_segment(
        [pos2(grid.rect.left(), y), pos2(grid.event_rect.right(), y)],
        Stroke::new(1.5_f32, accent()),
    );
    current_beat_label(&q, frame.left(), y, app.grid_beat());
}
