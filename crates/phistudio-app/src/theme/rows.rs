//! VUI-2. Canonical controls for editor panels, inspectors and dialogs.
//! Follow the Tools layout in `toolkit/ui/mod.rs` and the examples in
//! `toolkit/edit.rs`. Keep action grouping stable at every supported width.
use super::*;
use crate::i18n::tr;
use egui::{Response, Ui, pos2, vec2};

pub(crate) fn single_line(
    ui: &Ui,
    value: &str,
    width: f32,
    font: FontId,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(value.to_owned(), font, color, width.max(1.));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The arrow and the two button margins live outside the text galley.
pub(crate) fn combo(ui: &Ui, value: impl AsRef<str>) -> egui::WidgetText {
    let spacing = ui.spacing();
    let width = ui.available_width()
        - 2. * spacing.button_padding.x
        - spacing.icon_spacing
        - spacing.icon_width;
    single_line(
        ui,
        value.as_ref(),
        width,
        TextStyle::Button.resolve(ui.style()),
        ui.visuals().text_color(),
    )
    .into()
}

/// Horizontal swipe is reserved for tool strips where the canvas needs the
/// remaining height. Register a gesture zone only when the strip overflows.
pub(crate) fn strip<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    use crate::scroll::TouchScroll as _;
    let id = ui.next_auto_id();
    ui.scope(|ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.spacing_mut().scroll.bar_width = 2.;
        ui.spacing_mut().scroll.bar_inner_margin = 0.;
        egui::ScrollArea::horizontal()
            .max_height(ui.spacing().interact_size.y.max(36.))
            .id_salt(id)
            .min_scrolled_width(0.)
            .touch_show_x(ui, |ui| ui.horizontal(content).inner)
            .inner
    })
    .inner
}

/// Paint the grip as geometry so it works with every locale and plugin font.
pub(crate) fn drag_grip(ui: &mut Ui) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(24., 24.), egui::Sense::drag());
    if ui.is_rect_visible(rect) {
        let color = if response.dragged() || response.hovered() {
            accent()
        } else {
            muted()
        };
        for x in [-2.5, 2.5] {
            for y in [-5., 0., 5.] {
                ui.painter()
                    .circle_filled(rect.center() + vec2(x, y), 1.5, color);
            }
        }
    }
    response.on_hover_cursor(egui::CursorIcon::Grab)
}

fn compact(key: &str) -> Option<&'static str> {
    Some(match key {
        "Open Preview in workspace" => "In workspace",
        "Fullscreen Preview ↗" => "Fullscreen ↗",
        "Append keyframe" | "Add point" => "Add",
        "Reload" => "Refresh",
        "Reset to identity" => "Reset",
        "Apply value" | "Apply keyframe" | "Apply event" | "Apply effect" | "Apply field"
        | "Apply curve" | "Apply line" | "Apply BPM" => "Apply",
        "Delete keyframe" | "Delete event" | "Delete note" | "Delete group" | "Delete BPM" => {
            "Delete"
        }
        "Discard edits" | "Reset edits" => "Reset",
        "Paste at cursor" => "Paste",
        "Duplicate" => "Make copy",
        "Replace from file…" => "Replace…",
        "Confirm delete" => "Delete?",
        "Use selected note as defaults" => "For new notes",
        "Note speed curve…" => "Speed curve",
        "Edit custom easing…" => "Custom easing",
        "Transform and batch tools…" => "Transform / arrange",
        "Move checked lines to selected group" => "Move",
        "Split selected events at cursor" => "Split at cursor",
        "Subdivide selected events" => "Subdivide",
        "Join continuous linear events" => "Join linear events",
        "Connect start values to previous ends" => "Connect values",
        "Swap start / end values" => "Swap values",
        "Reverse events in time" => "Reverse time",
        "Select matching X/Y intervals" => "Select X/Y pairs",
        "Apply easing to selection" => "Apply easing",
        "Edit easing for selection…" => "Edit curve…",
        "Apply batch values" => "Apply",
        "Use selection bounds" => "From selection",
        "Remove exact duplicate notes" => "Remove duplicates",
        "Select all" => "All",
        _ => return None,
    })
}

pub(crate) fn row(ui: &mut Ui, key: &str) -> Response {
    enabled_row(ui, key, true)
}
pub(crate) fn enabled_row(ui: &mut Ui, key: &str, enabled: bool) -> Response {
    button(ui, key, enabled, false, ui.available_width())
}
pub(crate) fn link(ui: &mut Ui, key: &str) -> Response {
    button(ui, key, true, true, ui.available_width())
}

pub(crate) fn pair(ui: &mut Ui, left: (&str, bool), right: (&str, bool)) -> [Response; 2] {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
        [
            button(ui, left.0, left.1, false, width),
            button(ui, right.0, right.1, false, width),
        ]
    })
    .inner
}

fn button(ui: &mut Ui, key: &str, enabled: bool, link: bool, width: f32) -> Response {
    caption_button(ui, key, tr(key), enabled, link, width)
}

pub(crate) fn caption_button(
    ui: &mut Ui,
    key: &str,
    label: String,
    enabled: bool,
    link: bool,
    width: f32,
) -> Response {
    let response = ui.add_enabled(enabled, |ui: &mut Ui| {
        let size = vec2(width.max(1.), ui.spacing().interact_size.y.max(36.));
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if ui.is_rect_visible(rect) {
            let color = ButtonKind::action(key).paint(ui, &response);
            let painter = ui.painter_at(rect);
            let mut font = ui
                .style()
                .override_font_id
                .clone()
                .unwrap_or_else(|| TextStyle::Button.resolve(ui.style()));
            let mut start = rect.left() + 8.;
            let end = rect.right() - 8. - if link { 16. } else { 0. };
            if link {
                let c = pos2(rect.right() - 13., rect.center().y);
                painter.add(egui::Shape::line(
                    vec![c + vec2(-2., -4.), c + vec2(2., 0.), c + vec2(-2., 4.)],
                    Stroke::new(1.4, caption()),
                ));
            }
            let space = end - start;
            let normal_size = font.size;
            let fit = |s: &str, font: &mut FontId| {
                font.size = normal_size;
                loop {
                    let width = painter
                        .layout_no_wrap(s.to_owned(), font.clone(), color)
                        .size()
                        .x;
                    if width <= space
                        || font.size <= 10.
                        || !matches!(key, "Open Preview in workspace" | "Fullscreen Preview ↗")
                    {
                        return width;
                    }
                    // Measure again after scaling because glyph advances round to pixels.
                    font.size = (font.size * space / width).min(font.size - 0.5).max(10.);
                }
            };
            let mut display = label.clone();
            let mut measured = fit(&display, &mut font);
            if measured > space
                && let Some(short) = compact(key)
            {
                display = tr(short);
                measured = fit(&display, &mut font);
            }
            if !link
                && measured <= space - 23.
                && glyph(&painter, pos2(start + 7., rect.center().y), key, color)
            {
                start += 23.;
            }
            let galley = single_line(ui, &display, end - start, font, color);
            painter.galley(
                pos2(start, rect.center().y - galley.size().y * 0.5),
                galley,
                egui::Color32::WHITE,
            );
        }
        response
    });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
    response.on_hover_text(label)
}

/// Keep the same touch targets when toolbar captions have no room.
pub(crate) fn icon(ui: &mut Ui, key: &str, enabled: bool, width: f32) -> Response {
    let label = tr(key);
    let response = ui.add_enabled(enabled, |ui: &mut Ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(width, 36.), egui::Sense::click());
        let color = ButtonKind::action(key).paint(ui, &response);
        let painter = ui.painter_at(rect);
        glyph(&painter, rect.center(), key, color);
        response
    });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
    response.on_hover_text(label)
}

pub(crate) fn glyph(painter: &egui::Painter, c: egui::Pos2, key: &str, color: Color32) -> bool {
    let p = |x, y| c + vec2(x, y);
    let stroke = Stroke::new(1.35_f32, color);
    let line = |a, b| {
        painter.line_segment([a, b], stroke);
    };
    let frame = |a, b| {
        painter.rect_stroke(
            egui::Rect::from_min_max(a, b),
            1.5,
            stroke,
            egui::StrokeKind::Middle,
        );
    };
    // Web Alpha's Icon.svelte stack and lock share a 24-unit viewBox at 17 points.
    let scale = 17. / 24.;
    let point = |x: f32, y: f32| p((x - 12.) * scale, (y - 12.) * scale);
    let ink = Stroke::new(1.8 * scale, color);
    match key {
        "Audio guide" => {
            for (i, height) in [2., 4.5, 7., 3., 5.5, 3.5, 1.5].into_iter().enumerate() {
                let x = (i as f32 - 3.) * 2.5;
                line(p(x, -height), p(x, height));
            }
        }
        "Multiple lines" => {
            painter.add(egui::Shape::closed_line(
                vec![
                    point(3., 7.),
                    point(12., 3.),
                    point(21., 7.),
                    point(12., 11.),
                ],
                ink,
            ));
            for y in [12., 17.] {
                painter.add(egui::Shape::line(
                    vec![point(3., y), point(12., y + 4.), point(21., y)],
                    ink,
                ));
            }
        }
        "Lock X" | "X locked" => {
            painter.add(egui::Shape::closed_line(
                vec![
                    point(5., 10.),
                    point(19., 10.),
                    point(19., 21.),
                    point(5., 21.),
                ],
                ink,
            ));
            let mut shackle = vec![point(8., 10.)];
            for i in 0..=12 {
                let angle = std::f32::consts::PI * i as f32 / 12.;
                shackle.push(point(12. - 4. * angle.cos(), 7. - 4. * angle.sin()));
            }
            if key == "X locked" {
                shackle.push(point(16., 10.));
            }
            painter.add(egui::Shape::line(shackle, ink));
            painter.line_segment([point(12., 14.), point(12., 17.)], ink);
        }
        "Cut" => {
            for sign in [-1., 1.] {
                painter.circle_stroke(p(-4., sign * 4.), 2.3, stroke);
                line(p(-2.5, sign * 2.5), p(6., -sign * 5.));
            }
        }
        "Pick element" | "Highlight" => {
            painter.circle_stroke(c, 5., stroke);
            painter.circle_filled(c, 1.5, color);
            for sign in [-1., 1.] {
                line(p(0., sign * 5.), p(0., sign * 8.));
                line(p(sign * 5., 0.), p(sign * 8., 0.));
            }
        }
        "Refresh tree" | "Reload library" | "Reset my edits" | "Reset" => {
            let path = (0..=20)
                .map(|i| {
                    let a = 0.15 + i as f32 * 0.26;
                    p(6. * a.cos(), 6. * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(path, stroke));
            line(p(3.6, -4.8), p(-0.4, -4.2));
            line(p(3.6, -4.8), p(2.6, -8.));
        }
        "Undo" => {
            line(p(-7., -2.), p(-3., -6.));
            line(p(-7., -2.), p(-3., 2.));
            line(p(-7., -2.), p(2., -2.));
            painter.add(egui::Shape::line(
                vec![
                    p(2., -2.),
                    p(5., -1.),
                    p(6., 1.),
                    p(6., 3.),
                    p(4., 5.),
                    p(-2., 5.),
                ],
                stroke,
            ));
        }
        "Copy" | "Copy ID" | "Copy JSON" | "Copy Rust" | "Duplicate" => {
            frame(p(-3., -3.), p(6., 6.));
            painter.add(egui::Shape::line(
                vec![p(-6., 3.), p(-6., -6.), p(3., -6.)],
                stroke,
            ));
            if key == "Duplicate" {
                line(p(1.5, -1.), p(1.5, 4.));
                line(p(-1., 1.5), p(4., 1.5));
            }
        }
        "Paste at cursor" => {
            frame(p(-5., -5.), p(5., 7.));
            frame(p(-2., -7.), p(2., -3.));
            line(p(-2., 0.), p(2., 0.));
            line(p(-2., 3.), p(2., 3.));
        }
        _ if key.starts_with("Delete")
            || key == "Remove"
            || key.starts_with("Discard and")
            || key == "Discard recovery" =>
        {
            frame(p(-4., -2.), p(4., 6.));
            line(p(-6., -4.), p(6., -4.));
            line(p(-2., -6.), p(2., -6.));
        }
        _ if key.starts_with("Apply") => {
            painter.add(egui::Shape::line(
                vec![p(-6., 0.), p(-2., 4.), p(6., -5.)],
                stroke,
            ));
        }
        _ if key.starts_with("Add ") || key == "Append keyframe" => {
            line(p(0., -6.), p(0., 6.));
            line(p(-6., 0.), p(6., 0.));
        }
        _ => return false,
    }
    true
}
