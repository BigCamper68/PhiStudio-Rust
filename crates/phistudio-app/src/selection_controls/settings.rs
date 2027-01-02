use super::*;
use crate::{
    form::Form,
    i18n::tr,
    scroll::TouchScroll as _,
    settings_ui::controls::slider_form,
    theme::{self, rows},
    toolkit::choice,
};
use egui::{Stroke, Ui};

pub(crate) fn button(app: &mut Workbench, ui: &mut Ui) {
    let resp = ui
        .add_sized(
            crate::timeline::NOTE_HEADER_ICON_SIZE,
            egui::Button::selectable(app.tools.axes.open, "").frame_when_inactive(false),
        )
        .on_hover_text(tr("Selection handles"));
    for (i, [r, g, b, _]) in app.options.handles.style.colors[0].into_iter().enumerate() {
        let color = if app.options.selection_handles {
            egui::Color32::from_rgb(r, g, b)
        } else {
            theme::muted()
        };
        ui.painter().circle_filled(
            resp.rect.center() + vec2(0., (i as f32 - 1.) * 7.),
            2.7,
            color,
        );
    }
    if resp.clicked() {
        app.tools.axes.open = !app.tools.axes.open;
        app.timeline.cancel_gesture();
    }
}

pub(crate) fn window(app: &mut Workbench, ctx: &egui::Context) {
    if !app.tools.axes.open || app.show_projects {
        return;
    }
    let mut open = true;
    let size = (ctx.viewport_rect().size() - vec2(28., 38.)).max(vec2(180., 128.));
    crate::i18n::window("Selection handles")
        .open(&mut open)
        .default_width(420.)
        .default_height(530.)
        .resize(|r| r.min_size(size.min(vec2(286., 200.))).max_size(size))
        .show(ctx, |ui| {
            if app.modal_open() {
                ui.disable();
            }
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            let page = &mut app.tools.axes.page;
            choice(
                ui,
                "handle-page",
                page,
                &[
                    (5, "Presets"),
                    (0, "General"),
                    (1, "Notes"),
                    (2, "Events"),
                    (3, "Appearance"),
                    (4, "Interaction"),
                ],
            );
            let page = *page;
            let tap = app
                .skin
                .as_ref()
                .map(|s| s.grid.as_ref().map_or(&s.normal, |g| &g.normal).tap);
            let height = ui.available_height();
            if height >= 240. {
                preview(ui, &app.options.handles, tap);
            }
            egui::ScrollArea::vertical()
                .id_salt(("handles-body", page))
                .max_height(ui.available_height())
                .touch_show_y(ui, |ui| {
                    if height < 240. {
                        preview(ui, &app.options.handles, tap);
                    }
                    // The preview moves into this scroll area when the keyboard
                    // shrinks the window. Keep field IDs independent of that move.
                    let id = egui::Id::unique(("selection-handle-fields", page));
                    ui.scope_builder(egui::UiBuilder::new().scope_id(id), |ui| {
                        body(app, ui, page);
                    });
                    // Reveal the editor on resize without fighting subsequent manual scrolling.
                    let shrank = ui.data_mut(|d| {
                        let previous = d.get_temp_mut_or_insert_with(id.with("height"), || height);
                        std::mem::replace(previous, height) > height
                    });
                    if shrank
                        && let Some(field) = ui.memory(|m| m.focused())
                        && let Some(response) = ctx.read_response(field)
                        && response.layer_id == ui.layer_id()
                        && egui::TextEdit::load_state(ctx, field).is_some()
                    {
                        ui.scroll_to_rect_animation(
                            response.rect,
                            None,
                            egui::style::ScrollAnimation::none(),
                        );
                    }
                });
        });
    app.tools.axes.open = open;
}

fn preview(ui: &mut Ui, h: &Handles, tap: Option<phistudio_prpr::SkinTexture>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 102.), egui::Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 5., theme::base());
    for i in 0..2 {
        let w = r.width() * 0.5;
        let pane =
            Rect::from_min_size(r.min + vec2(w * i as f32, 0.), vec2(w, r.height())).shrink(3.);
        let p = &p.with_clip_rect(pane);
        for k in 1..5 {
            p.hline(
                pane.x_range(),
                pane.top() + pane.height() * k as f32 / 5.,
                Stroke::new(1., theme::border()),
            );
        }
        let bounds = Rect::from_center_size(pane.center(), vec2(80., 56.));
        if i == 0 {
            for dy in [-20., 0., 20.] {
                let center = bounds.center() + vec2(0., dy);
                if let Some(texture) = tap {
                    let size = egui::Vec2::from(texture.size);
                    let scale = (bounds.width() / size.x).min(18. / size.y);
                    let [u, v, right, bottom] = texture.uv;
                    p.image(
                        egui::TextureId::User(texture.id),
                        Rect::from_center_size(center, size * scale),
                        Rect::from_min_max(pos2(u, v), pos2(right, bottom)),
                        egui::Color32::WHITE,
                    );
                } else {
                    p.rect_filled(
                        Rect::from_center_size(center, vec2(bounds.width(), 6.)),
                        2.,
                        theme::tap(),
                    );
                }
            }
        } else {
            let event = LineEvent {
                start: -360.,
                end: 360.,
                easing_type: 6,
                ..Default::default()
            };
            crate::event_grid::draw_block(
                p,
                bounds,
                pane,
                phistudio_core::EventType::MoveX,
                &event,
                None,
                false,
            );
        }
        let show = if i == 0 { h.notes.show } else { h.events.show };
        let order: Vec<_> = h.style.order[i].into_iter().filter(|k| show[*k]).collect();
        if let Some((_, pts, hit)) =
            layout::centers(pane, bounds, &h.style, i, order.len(), egui::Vec2::ZERO)
        {
            for (at, k) in pts.into_iter().zip(order) {
                visual::marker(p, &h.style, (i, k), at, 1., false, hit);
            }
        }
    }
}

fn toggle(ui: &mut Ui, v: &mut bool, key: &str) {
    theme::checkbox(ui, v, tr(key));
}
fn select(ui: &mut Ui, form: &Form, key: &str, v: &mut u8, labels: &[&str]) {
    let choices: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| (i as u8, *l))
        .collect();
    form.field(ui, key, |ui| choice(ui, key, v, &choices));
}

fn body(app: &mut Workbench, ui: &mut Ui, page: usize) {
    // Measure the whole page, including optional fields. Changing a toggle
    // should not move the other sliders or their numeric editors.
    let h = &mut app.options.handles;
    match page {
        0 => {
            let form = slider_form(ui, &["Auto-hide (s, 0 = off)"]);
            ui.small(tr(
                "The three dots open selection handles. Drag a handle to adjust selected objects.",
            ));
            toggle(ui, &mut app.options.selection_handles, "Selection handles");
            if rows::link(ui, "Presets").clicked() {
                app.tools.axes.page = 5;
            }
            let g = &mut h.general;
            form.slider(ui, "Auto-hide (s, 0 = off)", &mut g.idle, 0. ..=30.);
            ui.separator();
            toggle(ui, &mut g.single, "Single selection");
            toggle(ui, &mut g.group, "Multiple selection");
            toggle(ui, &mut g.mixed, "Mixed selection");
            ui.separator();
            toggle(ui, &mut g.select, "Select");
            toggle(ui, &mut g.box_select, "Box select");
            toggle(ui, &mut g.playback, "During playback");
            toggle(ui, &mut g.smart, "Hide unavailable actions");
            ui.separator();
            toggle(ui, &mut g.reposition, "Allow repositioning handles");
            if g.reposition {
                ui.small(tr(
                    "Hold a handle or the gap between handles to reposition the group.",
                ));
            }
        }
        1 => {
            let form = slider_form(
                ui,
                &[
                    "Position",
                    "X scaling anchor",
                    "Scale sensitivity",
                    "Scale step",
                    "Selection frame",
                ],
            );
            arrange(ui, &form, h, 0);
            let n = &mut h.notes;
            toggle(ui, &mut n.x, "Horizontal movement");
            toggle(ui, &mut n.time, "Vertical movement");
            toggle(ui, &mut n.lock, "Lock drag direction");
            toggle(ui, &mut n.snap_x, "Snap X");
            toggle(ui, &mut n.snap_time, "Snap time");
            ui.separator();
            form.field(ui, "X scaling anchor", |ui| {
                choice(
                    ui,
                    "handle-anchor",
                    &mut n.anchor,
                    &[
                        (Anchor::First, "First note"),
                        (Anchor::Center, "Selection center"),
                        (Anchor::Last, "Last note"),
                    ],
                );
            });
            form.slider(ui, "Scale sensitivity", &mut n.scale, 0.1..=5.);
            toggle(ui, &mut n.negative, "Allow negative scale");
            toggle(ui, &mut n.snap, "Snap scale");
            if n.snap {
                form.slider(ui, "Scale step", &mut n.step, 0.01..=1.);
            }
            select(
                ui,
                &form,
                "Selection frame",
                &mut n.frame,
                &["Off", "While scaling", "Always"],
            );
            toggle(ui, &mut n.axis, "Scale axis");
        }
        2 => {
            let form = slider_form(
                ui,
                &[
                    "Position",
                    "Scale sensitivity",
                    "Direction threshold",
                    "Scale step",
                ],
            );
            arrange(ui, &form, h, 1);
            let e = &mut h.events;
            toggle(ui, &mut e.lines, "Horizontal line transfer");
            toggle(ui, &mut e.link, "Link X/Y timing");
            ui.separator();
            toggle(ui, &mut e.values, "Scale event values");
            if e.values {
                ui.small(tr("Drag the middle event handle vertically to resize or horizontally to scale values. Tap to toggle axes."));
                form.slider(ui, "Scale sensitivity", &mut e.scale, 0.1..=5.);
                form.slider(ui, "Direction threshold", &mut e.direction, 2. ..=48.);
                toggle(
                    ui,
                    e.snap.get_or_insert(app.options.snap_event_scale),
                    "Snap scale",
                );
                if e.snap == Some(true) {
                    form.slider(ui, "Scale step", &mut e.step, 0.01..=1.);
                }
                toggle(ui, &mut e.ruler, "Scale ruler");
                toggle(ui, &mut e.snap_axes, "Snap axes");
                toggle(ui, &mut e.axes, "Event scaling axes");
                if e.axes {
                    let selection = app.selection();
                    app.tools.axes.settings(ui, &selection);
                }
                ui.separator();
                ui.strong(tr("Events"));
                for (k, v) in phistudio_core::EventType::ALL
                    .into_iter()
                    .zip(&mut app.options.handles.events.kinds)
                {
                    toggle(ui, v, k.label());
                }
            }
        }
        3 => {
            let form = slider_form(
                ui,
                &[
                    "Radius",
                    "Touch target",
                    "Spacing",
                    "Distance",
                    "Opacity",
                    "Side",
                    "Shape",
                    "Style",
                ],
            );
            let s = &mut h.style;
            form.slider(ui, "Radius", &mut s.radius, 6. ..=24.);
            form.slider(ui, "Touch target", &mut s.touch, 24. ..=72.);
            form.slider(ui, "Spacing", &mut s.spacing, 24. ..=80.);
            form.slider(ui, "Distance", &mut s.gap, 0. ..=150.);
            form.slider(ui, "Opacity", &mut s.opacity, 0.1..=1.);
            ui.separator();
            select(ui, &form, "Side", &mut s.side, &["Auto", "Left", "Right"]);
            select(
                ui,
                &form,
                "Shape",
                &mut s.shape,
                &["Circle", "Diamond", "Rounded square"],
            );
            select(
                ui,
                &form,
                "Style",
                &mut s.display,
                &["Color", "Symbols", "Monochrome"],
            );
            toggle(ui, &mut s.horizontal, "Horizontal");
            toggle(ui, &mut s.border, "Outline");
            toggle(ui, &mut s.appear, "Fade in");
            toggle(ui, &mut s.spring, "Animate return");
        }
        4 => {
            let form = slider_form(
                ui,
                &[
                    "Move sensitivity",
                    "Drag threshold",
                    "Long press (s)",
                    "Line step (px)",
                    "Event line threshold",
                    "Edge width",
                    "Delay (s)",
                    "Lines per second",
                    "Drag information",
                    "Offset X",
                    "Offset Y",
                    "Font size",
                ],
            );
            let t = &mut h.input;
            form.slider(ui, "Move sensitivity", &mut t.sensitivity, 0.1..=4.);
            form.slider(ui, "Drag threshold", &mut t.slop, 2. ..=36.);
            form.slider(ui, "Long press (s)", &mut t.hold, 0.2..=1.5);
            ui.separator();
            form.slider(ui, "Line step (px)", &mut t.line_step, 12. ..=180.);
            form.slider(
                ui,
                "Event line threshold",
                &mut t.event_threshold,
                12. ..=240.,
            );
            toggle(ui, &mut t.edge, "Advance at edges");
            if t.edge {
                form.slider(ui, "Edge width", &mut t.zone, 8. ..=120.);
                form.slider(ui, "Delay (s)", &mut t.delay, 0.1..=2.);
                form.slider(ui, "Lines per second", &mut t.rate, 1. ..=15.);
            }
            ui.separator();
            toggle(ui, &mut t.sound, "Sound");
            toggle(ui, &mut t.cancel, "Cancel with second finger");
            select(
                ui,
                &form,
                "Drag information",
                &mut t.info,
                &["Off", "Near pointer", "Fixed at top"],
            );
            if t.info == 1 {
                form.slider(ui, "Offset X", &mut t.dx, 0. ..=200.);
                form.slider(ui, "Offset Y", &mut t.dy, 0. ..=200.);
            }
            if t.info != 0 {
                form.slider(ui, "Font size", &mut t.font, 10. ..=28.);
            }
        }
        _ => return presets(app, ui),
    }
    ui.separator();
    let [reset, all] = rows::pair(ui, ("Reset section", true), ("Reset all", true));
    let h = &mut app.options.handles;
    if all.clicked() {
        *h = Handles::default();
        app.options.selection_handles = true;
        app.options.snap_event_scale = true;
        app.tools.axes.values.clear();
    }
    if reset.clicked() {
        match page {
            0 => {
                h.general = Default::default();
                app.options.selection_handles = true;
            }
            1 => {
                h.notes = Default::default();
                reset_group(&mut h.style, 0);
            }
            2 => {
                h.events = Default::default();
                reset_group(&mut h.style, 1);
                app.tools.axes.values.clear();
                app.options.snap_event_scale = true;
            }
            3 => {
                let old = h.style.clone();
                h.style = HandleStyle {
                    order: old.order,
                    colors: old.colors,
                    offset: old.offset,
                    fixed: old.fixed,
                    position: old.position,
                    ..Default::default()
                };
            }
            _ => h.input = Default::default(),
        }
    }
}

fn reset_group(s: &mut HandleStyle, i: usize) {
    let d = HandleStyle::default();
    s.order[i] = d.order[i];
    s.colors[i] = d.colors[i];
    s.position[i] = 0;
    s.offset[i] = d.offset[i];
    s.fixed[i] = d.fixed[i];
}

fn arrange(ui: &mut Ui, form: &Form, h: &mut Handles, i: usize) {
    let s = &mut h.style;
    let (show, labels) = if i == 0 {
        (&mut h.notes.show, ["Move notes", "Scale X", "Move to line"])
    } else {
        (
            &mut h.events.show,
            ["Move events", "End beat / scale values", "Start beat"],
        )
    };
    let mut slots = [Rect::NOTHING; 3];
    let mut drag = None;
    for (idx, k) in s.order[i].into_iter().enumerate() {
        ui.push_id((i, k), |ui| {
            ui.horizontal(|ui| {
                ui.color_edit_button_srgba_unmultiplied(&mut s.colors[i][k]);
                theme::checkbox(ui, &mut show[k], "");
                let width = ui.available_width();
                let caption = ui.painter().layout(
                    tr(labels[k]),
                    egui::TextStyle::Body.resolve(ui.style()),
                    theme::text(),
                    (width - 28.).max(1.),
                );
                let (rect, _) = ui.allocate_exact_size(
                    vec2(width, caption.size().y.max(32.)),
                    egui::Sense::hover(),
                );
                slots[idx] = rect;
                let id = ui.make_persistent_id("handle-order");
                let response = ui
                    .interact(rect, id, egui::Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Grab);
                crate::scroll::reserve(ui, rect.intersect(ui.clip_rect()));
                if response.clicked() {
                    show[k] = !show[k];
                }
                if (response.dragged() || response.drag_stopped())
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    drag = Some((idx, pos.y));
                }
                let p = ui.painter_at(rect);
                if response.dragged() || response.hovered() {
                    p.rect_filled(
                        rect,
                        4.,
                        theme::accent().gamma_multiply(if response.dragged() {
                            0.24
                        } else {
                            0.09
                        }),
                    );
                }
                for dy in [-4., 0., 4.] {
                    p.hline(
                        rect.left() + 6. ..=rect.left() + 20.,
                        rect.center().y + dy,
                        Stroke::new(1.5, theme::muted()),
                    );
                }
                p.galley(
                    rect.left_center() + vec2(28., -caption.size().y * 0.5),
                    caption,
                    theme::text(),
                );
            });
        });
    }
    if let Some((from, y)) = drag {
        let to = slots.iter().position(|r| y <= r.bottom()).unwrap_or(2);
        if from < to {
            s.order[i][from..=to].rotate_left(1);
        } else if from > to {
            s.order[i][to..=from].rotate_right(1);
        }
        if from != to {
            ui.ctx().request_repaint();
        }
    }
    select(
        ui,
        form,
        "Position",
        &mut s.position[i],
        &["Auto", "Fixed", "Free"],
    );
    if rows::row(ui, "Reset position").clicked() {
        s.offset[i] = [0.; 2];
        s.fixed[i] = [0.85, 0.5];
        s.position[i] = 0;
    }
    ui.separator();
}

fn preset(index: usize) -> Handles {
    let mut h = Handles::default();
    match index {
        1 => {
            h.style.radius = 7.;
            h.style.touch = 28.;
            h.style.spacing = 31.;
            h.style.gap = 18.;
        }
        2 => {
            h.style.radius = 14.;
            h.style.touch = 56.;
            h.style.spacing = 58.;
            h.style.gap = 36.;
        }
        3 => {
            h.style.display = 2;
            h.style.opacity = 0.72;
            h.style.appear = false;
            h.style.spring = false;
            h.notes.frame = 0;
            h.general.single = false;
        }
        4 => {
            h.style.radius = 9.;
            h.style.touch = 34.;
            h.style.spacing = 34.;
            h.input.info = 1;
            h.general.smart = false;
        }
        _ => {}
    }
    h.events.snap = Some(true);
    h
}
fn presets(app: &mut Workbench, ui: &mut Ui) {
    for (i, key) in ["Default", "Compact", "Touch", "Minimal", "RPEN Classic"]
        .into_iter()
        .enumerate()
    {
        if rows::row(ui, key).clicked() {
            app.options.handles = preset(i);
        }
    }
    ui.separator();
    let state = &mut app.tools.axes;
    let options = &mut app.options;
    ui.add(
        crate::form::text_field(ui, &mut state.name)
            .desired_width(ui.available_width())
            .char_limit(64)
            .hint_text(tr("Preset name")),
    );
    let name = state.name.trim();
    let allowed = !name.is_empty()
        && (options.handle_presets.len() < 64 || options.handle_presets.contains_key(name));
    if rows::enabled_row(
        ui,
        if options.handle_presets.contains_key(name) {
            "Update preset"
        } else {
            "Save preset"
        },
        allowed,
    )
    .clicked()
    {
        let mut h = options.handles.clone();
        h.events.snap.get_or_insert(options.snap_event_scale);
        options.handle_presets.insert(name.to_owned(), h);
    }
    if !options.handle_presets.is_empty() {
        ui.separator();
    }
    let mut delete = None;
    for (name, h) in &options.handle_presets {
        ui.push_id(name, |ui| {
            ui.label(name.as_str());
            let [load, remove] = rows::pair(ui, ("Load", true), ("Delete", true));
            if load.clicked() {
                options.handles = h.clone();
                state.name = name.clone();
            }
            if remove.clicked() {
                delete = Some(name.clone());
            }
        });
    }
    if let Some(name) = delete {
        options.handle_presets.remove(&name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn built_in_presets_share_defaults_except_classic_label_position() {
        let defaults = Handles::default();
        for (index, h) in (0..5).map(|i| (i, preset(i))).chain([(5, defaults)]) {
            assert!(!h.general.reposition);
            assert!(!h.input.edge);
            assert_eq!(h.input.font, 11.);
            assert_eq!(h.input.info, if index == 4 { 1 } else { 2 });
        }
    }

    #[test]
    fn handle_slider_columns_stay_aligned_when_optional_fields_appear() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Handles", 120.).unwrap(),
            None,
        );
        let ctx = egui::Context::default();
        ctx.set_global_style(theme::style());
        ctx.set_fonts(crate::fonts::definitions());
        for language in phistudio_core::Language::ALL {
            let _language = crate::i18n::Scope::enter(language);
            for width in [234., 286., 420., 640.] {
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, 1600.));
                for (page, counts) in [
                    (0, [1, 1]),
                    (1, [1, 2]),
                    (2, [2, 3]),
                    (3, [5, 5]),
                    (4, [5, 11]),
                ] {
                    let mut reference = None;
                    for (expanded, count) in [false, true].into_iter().zip(counts) {
                        let h = &mut app.options.handles;
                        h.notes.snap = expanded;
                        h.events.snap = Some(expanded);
                        h.input.edge = expanded;
                        h.input.info = u8::from(expanded);
                        let out = crate::gui::run_headless(
                            ctx.clone(),
                            egui::RawInput {
                                screen_rect: Some(screen),
                                ..Default::default()
                            },
                            |ctx| {
                                ctx.root_ui(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                    body(&mut app, ui, page);
                                });
                            },
                        );
                        let rails: Vec<_> = out
                            .shapes
                            .iter()
                            .filter_map(|shape| match &shape.shape {
                                egui::Shape::Rect(r)
                                    if r.rect.height() == 16. && r.rect.width() >= 36. =>
                                {
                                    Some(r.rect)
                                }
                                _ => None,
                            })
                            .collect();
                        assert_eq!(
                            rails.len(),
                            count,
                            "{language:?} {width} page {page} {rails:?}"
                        );
                        let expected = *reference.get_or_insert(rails[0].x_range());
                        for r in &rails {
                            assert_eq!(
                                r.x_range(),
                                expected,
                                "{language:?} {width} page {page} {rails:?}"
                            );
                            assert!(
                                screen.contains_rect(*r) && r.right() + 66. <= width,
                                "{language:?} {width} {r:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn settings_pages_and_preset_previews_fit_compact_windows() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Settings", 120.).unwrap(),
            None,
        );
        let before = app.editor.revision();
        for size in [vec2(360., 640.), vec2(780., 360.)] {
            let ctx = egui::Context::default();
            app.tools.axes.open = true;
            for page in 0..6 {
                app.tools.axes.page = page;
                app.options.handles = preset(page % 5);
                let out = crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ctx| window(&mut app, ctx),
                );
                assert!(!out.shapes.is_empty());
                assert!(out.shapes.iter().all(|s| s.clip_rect.is_finite()));
            }
        }
        assert_eq!(before, app.editor.revision());
    }
    #[test]
    fn drag_caption_reorders_each_group_without_toggling_visibility() {
        for (page, source, target) in [
            (1, "Scale X", "Move notes"),
            (2, "End beat / scale values", "Move events"),
        ] {
            let mut app = Workbench::new(
                phistudio_core::ChartDocument::empty("Rows", 120.).unwrap(),
                None,
            );
            app.tools.axes.open = true;
            app.tools.axes.page = page;
            let ctx = egui::Context::default();
            let mut frame = |events| {
                crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(540., 720.))),
                        events,
                        ..Default::default()
                    },
                    |ctx| window(&mut app, ctx),
                )
            };
            for _ in 0..3 {
                frame(vec![]);
            }
            let output = frame(vec![]);
            let center = |label: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == label => {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            let a = center(source);
            let b = center(target);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(a), button(a, true)]);
            frame(vec![egui::Event::PointerMoved(b)]);
            frame(vec![button(b, false)]);
            let h = &app.options.handles;
            assert_eq!(h.style.order[page - 1], [1, 0, 2]);
            assert_eq!(h.style.order[2 - page], [0, 1, 2]);
            assert!(h.notes.show[1] && h.events.show[1]);
        }
    }

    #[test]
    fn preview_uses_skin_region_and_fixed_sample_sizes() {
        for width in [340., 800.] {
            let ctx = egui::Context::default();
            let mut app = Workbench::new(
                phistudio_core::ChartDocument::empty("Skin", 120.).unwrap(),
                None,
            );
            let skin = crate::timeline::tests::style();
            app.skin = Some(phistudio_prpr::EditorSkin {
                name: String::new(),
                author: String::new(),
                normal: skin.clone(),
                highlighted: skin,
                grid: None,
            });
            app.tools.axes.open = true;
            let mut frame = || {
                crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 720.))),
                        ..Default::default()
                    },
                    |ctx| window(&mut app, ctx),
                )
            };
            for _ in 0..3 {
                frame();
            }
            let out = frame();
            let mut count = 0;
            let mut event = false;
            for shape in out.shapes {
                match shape.shape {
                    egui::Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::User(77) => {
                        assert_eq!(mesh.vertices[0].uv, pos2(0.1, 0.2));
                        assert_eq!(mesh.calc_bounds().size(), vec2(80., 16.));
                        count += 1;
                    }
                    egui::Shape::Rect(r) if r.rect.size() == vec2(80., 56.) => event = true,
                    _ => {}
                }
            }
            assert_eq!(count, 3);
            assert!(event);
        }
    }
}
