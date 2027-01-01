mod note_surface;
mod notes;
pub(crate) mod paired;
pub use crate::grid_input::Gesture;
use crate::{
    grid_input::{self, Grid},
    theme::*,
    workbench::Workbench,
};
use egui::{Align2, Color32, FontId, Rect, Sense, Shape, Stroke, pos2, vec2};
pub(crate) use note_surface::{creation_note, gesture_note};
#[cfg(test)]
use notes::repeat_span;
pub(crate) use notes::{NoteBatch, draw_note, draw_texture_at};
pub(crate) use notes::{draw_with_outline, note_margin};
use phistudio_core::{Note, NoteId, NoteKind};

pub(crate) const NAVIGATION_HEIGHT: f32 = 36.;
pub(crate) fn note_header_icon_size(ui: &egui::Ui) -> egui::Vec2 {
    vec2(
        if ui.clip_rect().width() < 218. {
            32.
        } else {
            36.
        },
        32.,
    )
}
const LINE_GROUP_HEIGHT: f32 = 14.;

// Keep a small inset on both sides of the 38-point ruler. Measure the
// actual font so signs, long charts and fractional display scales fit too.
fn ruler_text(
    painter: &egui::Painter,
    anchor: egui::Pos2,
    align: Align2,
    label: String,
    width: f32,
    color: Color32,
) -> Rect {
    let layout = |label, size| painter.layout_no_wrap(label, FontId::monospace(size), color);
    let mut galley = layout(label, 11.);
    if galley.size().x > width {
        galley = layout(galley.text().to_owned(), 11. * width / galley.size().x);
    }
    let rect = align.anchor_rect(Rect::from_min_size(anchor, galley.size()));
    painter.galley(rect.min, galley, egui::Color32::WHITE);
    rect
}

fn beat_label(painter: &egui::Painter, edge: f32, y: f32, beat: f64) -> Rect {
    ruler_text(
        painter,
        pos2(edge - 5., y),
        Align2::RIGHT_CENTER,
        format!("{beat:.0}"),
        31.,
        muted(),
    )
}

fn current_beat_label(painter: &egui::Painter, left: f32, y: f32, beat: f64) -> Rect {
    let center = pos2(left + 22., y);
    painter.rect_filled(Rect::from_center_size(center, vec2(42., 22.)), 4., accent());
    ruler_text(
        painter,
        center,
        Align2::CENTER_CENTER,
        format!("{beat:.1}"),
        39.,
        base(),
    )
}

fn header_icon(ui: &mut egui::Ui, key: &str, selected: Option<bool>) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(note_header_icon_size(ui), Sense::click());
    let label = crate::i18n::tr(key);
    response.widget_info(|| match selected {
        Some(active) => {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, &label)
        }
        None => egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label),
    });
    let color = ButtonKind::Ghost.paint(ui, &response);
    rows::glyph(
        &ui.painter_at(rect),
        rect.center(),
        key,
        if selected == Some(true) {
            accent()
        } else {
            color
        },
    );
    if selected.is_none() {
        response.on_hover_text(label)
    } else {
        response
    }
}

pub fn show(app: &mut Workbench, ui: &mut egui::Ui, canceled: bool, resizing_sidebar: bool) {
    // Resize handles extend outside the window, where layer_id_at still
    // reports the grid. Respect the widget that actually captured the drag.
    let ctx = ui.ctx();
    let resizing = resizing_sidebar
        || ctx
            .dragged_id()
            .or_else(|| ctx.drag_stopped_id())
            .and_then(|id| ctx.read_response(id))
            .is_some_and(|response| response.layer_id != ui.layer_id());
    if app.noise_note_picker_active() {
        ui.horizontal_wrapped(|ui| {
            app.ui_region(ui, "editor.noise.picker", |app, ui, id| match id {
                "editor.noise.picker.hint" => {
                    ui.label(app.ui_section_title(id, "Tap a note in the grid"));
                }
                "editor.noise.picker.cancel"
                    if ui
                        .add_enabled(
                            !app.modal_open(),
                            egui::Button::new(app.ui_section_title(id, "Cancel")),
                        )
                        .clicked() =>
                {
                    app.finish_noise_note_pick(None);
                }
                _ => {}
            });
        });
    }
    if app.advanced.right_mode == crate::advanced_ui::RightMode::Shaders {
        app.refresh_shaders();
        if app.shader_source_view(ui) {
            return;
        }
        crate::shader_ui::timeline::show(app, ui, canceled, resizing);
        return;
    }
    if app.advanced.right_mode == crate::advanced_ui::RightMode::NoiseFields {
        app.refresh_noise();
        crate::noise_ui::timeline::show(app, ui, canceled, resizing);
        return;
    }
    app.multi_line
        .lines
        .retain(|i| *i < app.editor.document().line_count());
    if app.multi_line.enabled && app.multi_line.lines.is_empty() {
        app.multi_line
            .lines
            .push(app.line.min(app.editor.document().line_count() - 1));
    }
    let size = ui.available_size().max(vec2(1., 1.));
    if size.x < 80. || size.y < 90. {
        return;
    }
    let (frame, _) = ui.allocate_exact_size(size, Sense::hover());
    // Only the event grid needs a second row above its axis labels.
    let group_height = if app.multi_active(true) {
        LINE_GROUP_HEIGHT
    } else {
        0.
    };
    let area = Rect::from_min_max(
        frame.min + vec2(0., NAVIGATION_HEIGHT + group_height),
        frame.max,
    );
    let painter = ui.painter_at(frame);
    gradient::paint(&painter, frame, &app.options.theme_gradient);

    let initial = grid_input::geometry(area, app);
    let split_rect = Rect::from_min_max(
        pos2(initial.rect.right(), frame.top()),
        pos2(initial.event_rect.left(), frame.bottom()),
    );
    let splitter = ui
        .interact(
            split_rect,
            ui.scope_id().with("timeline-divider"),
            Sense::drag(),
        )
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let dragging = !canceled
        && !resizing
        && !app.modal_open()
        && resize_divider(app, &splitter, initial.full_rect());
    let divider_active = splitter.hovered() || dragging;

    let grid = grid_input::geometry(area, app);
    if app.options.preview_behind_grid {
        // Fit the complete image inside the data surface. Navigation, coordinate
        // labels and track titles live above this rect and must remain opaque.
        app.paint_grid_preview(&painter, grid.full_rect());
    }

    let notes_header = Rect::from_min_max(
        pos2(grid.rect.left(), frame.top()),
        pos2(grid.rect.right(), frame.top() + NAVIGATION_HEIGHT),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(notes_header), |ui| {
        ui.set_clip_rect(notes_header.intersect(ui.clip_rect()));
        if app.modal_open() {
            ui.disable()
        };
        let compact = notes_header.width() < 218.;
        if compact {
            ui.spacing_mut().item_spacing.x = 2.;
        }
        navigation_row(ui, "notes-navigation-scroll", |ui| {
            app.ui_region(ui, "editor.timeline.notes", |app, ui, id| match id {
                "editor.timeline.notes.camera" => {
                    let label =
                        crate::i18n::format("X {0}", &[format!("{:.0}", app.timeline.camera_x)]);
                    let color = if app.options.lock_horizontal {
                        muted()
                    } else {
                        text()
                    };
                    let galley = ui.painter().layout_no_wrap(
                        label,
                        egui::TextStyle::Button.resolve(ui.style()),
                        color,
                    );
                    let (rect, response) = ui.allocate_exact_size(
                        vec2(galley.size().x.max(if compact { 32. } else { 48. }), 32.),
                        Sense::click(),
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            ui.is_enabled(),
                            &galley.job.text,
                        )
                    });
                    ButtonKind::Ghost.paint(ui, &response);
                    ui.painter().galley(
                        rect.left_center() - vec2(0., galley.size().y * 0.5),
                        galley,
                        color,
                    );
                    if response
                        .on_hover_text(crate::i18n::tr(
                            "Reset horizontal camera; ±675 is the standard playfield",
                        ))
                        .clicked()
                    {
                        app.timeline.camera_x = 0.;
                    }
                }
                "editor.timeline.notes.lock" => {
                    let locked = app.options.lock_horizontal;
                    let key = if locked { "X locked" } else { "Lock X" };
                    if header_icon(ui, key, Some(locked))
                        .on_hover_text(crate::i18n::tr(
                            "Lock horizontal note-grid navigation; keep vertical scrubbing",
                        ))
                        .clicked()
                    {
                        app.options.lock_horizontal = !locked;
                        app.timeline.cancel_gesture();
                        app.timeline.navigation_axis = None;
                    }
                }
                "editor.timeline.notes.handles" => crate::selection_controls::button(app, ui),
                "editor.timeline.notes.audio" if header_icon(ui, "Audio guide", None).clicked() => {
                    app.audio_guide.show = true;
                }
                "editor.timeline.notes.multi"
                    if header_icon(ui, "Multiple lines", None).clicked() =>
                {
                    app.open_multi_line();
                }
                _ => {}
            });
        });
    });
    let header = Rect::from_min_max(
        pos2(grid.event_rect.left(), frame.top()),
        pos2(grid.event_rect.right(), frame.top() + NAVIGATION_HEIGHT),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(header), |ui| {
        ui.set_clip_rect(header.intersect(ui.clip_rect()));
        if app.modal_open() {
            ui.disable()
        };
        navigation_row(ui, "events-navigation-scroll", |ui| {
            use crate::advanced_ui::RightMode;
            app.ui_region(ui, "editor.timeline.events", |app, ui, id| match id {
                "editor.timeline.events.mode" if !app.noise_note_picker_active() => {
                    app.workspace_selector(ui)
                }
                "editor.timeline.events.layer" if app.advanced.right_mode == RightMode::Events => {
                    app.event_layer_picker(ui)
                }
                _ => {}
            });
        });
    });

    app.multi_line.base = Some(grid);
    app.timeline.area = area;
    app.tools.axes.clock = ui.input(|i| i.time);
    app.timeline.hover = ui.input(|i| i.pointer.hover_pos());
    let events = ui.input(|i| i.events.clone());
    let input_area = Rect::from_min_max(pos2(area.left(), grid.rect.top()), area.max);
    if !app.modal_open() && !resizing && !dragging {
        let chat = app.chat_button(grid);
        grid_input::handle(
            app,
            &events,
            grid,
            input_area,
            |pos| {
                !chat.contains(pos)
                    && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
                    && (pos.x <= grid.rect.right() || pos.x >= grid.event_rect.left())
            },
            canceled,
        );
    } else if !dragging {
        app.timeline.cancel_gesture();
    }
    let grid = grid_input::geometry(area, app);
    crate::selection_controls::tick(app, ui.ctx());
    app.multi_header(
        ui,
        grid,
        frame.top() + NAVIGATION_HEIGHT,
        canceled || resizing || dragging,
    );
    // Keep whole glyphs in the draw list until they leave the viewport. Scissoring
    // hides only the part beyond an edge, including half-pixel grid strokes.
    let viewport = Rect::from_min_max(
        pos2(frame.left(), grid.rect.top()),
        pos2(grid.event_rect.right(), grid.rect.bottom()),
    );
    let grid_painter = painter.with_clip_rect(viewport.intersect(painter.clip_rect()));
    let show_audio_guide = app.audio_guide.current(
        app.session,
        app.asset_revision,
        app.project_options.music.as_deref(),
    );
    let first =
        (grid.raw_beat(grid.rect.bottom() + 12.) * app.timeline.division as f64).floor() as i64;
    let rows =
        (((grid.rect.height() + 24.) / grid.zoom) * app.timeline.division as f32).ceil() as i64 + 2;
    for tick in first..first + rows {
        let beat = tick as f64 / app.timeline.division as f64;
        let y = grid.y(beat);
        let main = tick.rem_euclid(app.timeline.division as i64) == 0;
        if !main && !app.options.minor_grid {
            continue;
        }
        grid_painter.line_segment(
            [pos2(grid.rect.left(), y), pos2(grid.event_rect.right(), y)],
            Stroke::new(
                if main { 1_f32 } else { 0.5_f32 },
                if main { border() } else { raised() },
            ),
        );
        if main && app.options.beat_labels {
            beat_label(&grid_painter, grid.rect.left(), y, beat);
        }
    }

    paint_divider(&painter, grid, frame.top(), divider_active);
    app.paint_peer_lines(&grid_painter, grid);
    let original_focus = app.line;
    let multi_enabled = app.multi_line.enabled;
    if let Some((events, line)) = crate::selection_controls::preview_line(app) {
        if app.multi_active(events)
            && !app
                .line_panels(grid, events)
                .iter()
                .any(|(i, _)| *i == line)
        {
            app.multi_line.enabled = false;
        }
        app.line = line;
    }
    note_surface::paint(app, ui, &grid_painter, grid, frame, show_audio_guide);

    let original_line = app.line;
    for (line, panel) in app.line_panels(grid, true) {
        app.line = line;
        let clip = Rect::from_min_max(
            pos2(
                panel.event_rect.left().max(grid.event_rect.left()),
                area.top(),
            ),
            pos2(
                panel.event_rect.right().min(grid.event_rect.right()),
                grid.event_rect.bottom(),
            ),
        );
        if crate::story_grid::active(app) {
            crate::story_grid::paint(app, &painter.with_clip_rect(clip), panel.events());
        } else {
            crate::event_grid::paint(app, &painter.with_clip_rect(clip), panel.events());
        }
        if group_height > 0. {
            event_group_header(
                &painter,
                clip,
                grid.event_rect.top(),
                line,
                line == original_line,
            );
        }
    }
    app.line = original_line;

    let y = grid.baseline();
    if grid.rect.contains(pos2(grid.rect.center().x, y)) {
        painter.line_segment(
            [pos2(grid.rect.right(), y), pos2(grid.event_rect.right(), y)],
            Stroke::new(1.5_f32, accent()),
        );
        current_beat_label(&painter, area.left(), y, app.grid_beat());
    }
    if show_audio_guide {
        // An overlay is one audio surface regardless of how many lines share it.
        let surfaces = if app.multi_active(false) && app.multi_line.merged {
            1
        } else {
            usize::MAX
        };
        for (_, panel) in app.line_panels(grid, false).into_iter().take(surfaces) {
            // Passive attack ticks/diamonds stay above every grid stroke, including
            // the current-beat line. Waveform is above grid strokes, below notes.
            app.audio_guide.paint_markers(
                &grid_painter.with_clip_rect(grid.rect),
                panel,
                app.editor.document().tempo(),
                app.project_options
                    .music_offset_seconds(app.editor.document()),
                &app.options.audio_guide,
                app.pixels_per_point,
            );
        }
    }
    app.line = original_focus;
    app.multi_line.enabled = multi_enabled;
    crate::selection_controls::paint(app, &painter, grid);
    paint_overlays(app, ui, grid, &grid_painter, canceled);
}

// A press and a move can arrive in one frame. egui hit-tests the last
// position, while the grid router starts the gesture at the actual press.
fn resize_divider(app: &mut Workbench, response: &egui::Response, full: Rect) -> bool {
    if app.timeline.input.is_scrubbing() {
        return false;
    }
    let (press, pos, down) = response.ctx.input(|i| {
        let mut press = None;
        for event in &i.events {
            if let egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                ..
            } = event
            {
                if *pressed {
                    press = Some(*pos);
                } else {
                    return (press, Some(*pos), false);
                }
            }
        }
        (press, i.pointer.interact_pos(), i.pointer.primary_down())
    });
    if let Some(start) = press {
        // Match egui's hover tolerance without extending over toolbar controls.
        let radius = response.ctx.global_style().interaction.interact_radius;
        let hit = response.rect.contains(start)
            || (start.y >= full.top() && response.rect.expand2(vec2(radius, 0.)).contains(start));
        if !hit || response.ctx.layer_id_at(start) != Some(response.layer_id) {
            return false;
        }
        app.timeline.cancel_gesture();
        app.timeline.input.divider_offset = Some(start.x - response.rect.center().x);
    }
    let Some(offset) = app.timeline.input.divider_offset else {
        return false;
    };
    if let Some(pos) = pos {
        app.timeline.split = ((pos.x - offset - full.left()) / full.width()).clamp(0.35, 0.7);
    }
    if !down {
        app.timeline.input.divider_offset = None;
    }
    true
}

fn paint_divider(p: &egui::Painter, grid: Grid, top: f32, active: bool) {
    let rect = Rect::from_min_max(pos2(grid.rect.right(), top), grid.event_rect.left_bottom());
    p.rect_filled(rect, 0., if active { raised() } else { base() });
    p.line_segment(
        [rect.center_top(), rect.center_bottom()],
        Stroke::new(1_f32, border()),
    );
}

// Gestures span the divider even when the edited objects belong to one pane.
fn paint_overlays(
    app: &mut Workbench,
    ui: &mut egui::Ui,
    grid: Grid,
    p: &egui::Painter,
    canceled: bool,
) {
    app.grid_cursors(ui, grid, canceled);
    if let Some(drag) = &app.timeline.drag {
        if let Some((origin, current)) = drag.box_points() {
            selection_box(p, Rect::from_two_pos(origin, current), accent());
        } else if let Some(last) = drag.eraser() {
            p.circle_stroke(last, 14., Stroke::new(1_f32, flick()));
        }
    }
    app.chat_overlay(ui, grid);
}

pub(crate) fn selection_box(p: &egui::Painter, rect: Rect, color: Color32) {
    p.rect_filled(rect, 0., color.gamma_multiply(0.12));
    p.rect_stroke(
        rect,
        0.,
        Stroke::new(1_f32, color),
        egui::StrokeKind::Middle,
    );
}

/// Shared controls for the shader and noise timeline cameras.
pub(crate) fn offset_control(ui: &mut egui::Ui, offset: &mut f64) -> bool {
    let mut x = *offset + 1.;
    // Center the field's two-point outer margins around the 28-point row.
    let (_, slot) = ui.allocate_space(vec2(64., 28.));
    let changed = ui
        .place(
            slot.expand2(vec2(0., 2.)),
            crate::numeric::Value::new(&mut x)
                .speed(0.05)
                .prefix("X ")
                .max_decimals(2),
        )
        .changed();
    if changed {
        *offset = x - 1.;
    }
    changed
}

fn event_group_header(
    painter: &egui::Painter,
    clip: Rect,
    grid_top: f32,
    line: usize,
    active: bool,
) {
    let edge = if active { accent() } else { border() };
    if active {
        painter.hline(clip.x_range(), grid_top - 1., Stroke::new(1.5, accent()));
    }
    // Center the ID on the visible part, even when the column is wider than the pane.
    let color = if active { accent() } else { muted() };
    let label = painter.layout_no_wrap(format!("L{line}"), FontId::monospace(10.5), color);
    if label.size().x > clip.width() {
        return;
    }
    let y = clip.top() - LINE_GROUP_HEIGHT * 0.5 + 1.;
    let center = pos2(clip.center().x, y);
    let bounds = Align2::CENTER_CENTER.anchor_rect(Rect::from_min_size(center, label.size()));
    painter.galley(bounds.min, label, color);
    if bounds.left() > clip.left() + 6. {
        painter.hline(clip.left()..=bounds.left() - 5., y, Stroke::new(1., edge));
        painter.hline(
            bounds.right() + 5. ..=clip.right(),
            y,
            Stroke::new(1., edge),
        );
    }
}

pub(crate) fn navigation_row(ui: &mut egui::Ui, id: &str, content: impl FnOnce(&mut egui::Ui)) {
    use crate::scroll::TouchScroll as _;
    let widgets = &mut ui.visuals_mut().widgets;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.bg_stroke.color = Color32::TRANSPARENT;
        state.weak_bg_fill = Color32::TRANSPARENT;
        state.expansion = 0.;
    }
    ui.spacing_mut().interact_size.y = 32.;
    ui.spacing_mut().scroll.bar_width = 3.;
    ui.spacing_mut().scroll.bar_inner_margin = 1.;
    let output = egui::ScrollArea::horizontal()
        .id_salt(id)
        .touch_show_x(ui, |ui| {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 32.),
                egui::Layout::left_to_right(egui::Align::Center),
                content,
            );
        });
    scroll_edges(ui, &output);
}

pub(crate) fn scroll_edges<R>(ui: &egui::Ui, output: &egui::scroll_area::ScrollAreaOutput<R>) {
    let rect = output.inner_rect;
    let offset = output.state.clamped_offset().x;
    for (enabled, center, dir) in [
        (offset > 1., rect.left_center(), -1.),
        (
            offset + rect.width() + 1. < output.content_size.x,
            rect.right_center(),
            1.,
        ),
    ] {
        if enabled {
            let at = center - vec2(dir * 5., 0.);
            let painter = ui.painter_at(rect);
            painter.rect_filled(
                Rect::from_center_size(at, vec2(10., 20.)),
                3.,
                crate::theme::panel(),
            );
            let tip = at + vec2(dir * 2., 0.);
            for dy in [-4., 4.] {
                painter.line_segment(
                    [at + vec2(-dir * 2., dy), tip],
                    egui::Stroke::new(1.5, crate::theme::accent()),
                );
            }
        }
    }
}

// Work is proportional to the visible portion, even for a Hold spanning hours.
// Tiny repeat periods retain the native sampler instead of expanding geometry.

#[cfg(test)]
pub(crate) mod tests;
