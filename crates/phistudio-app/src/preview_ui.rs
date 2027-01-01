use crate::grid_input::pinch_zoom;
use crate::touch::pinch_pair;
use crate::{theme::*, workbench::Workbench};
use egui::{self, Rect, Sense, Vec2, pos2, vec2};
use std::collections::BTreeMap;

const SIDEBAR_PREVIEW_BUTTON_SIZE: Vec2 = vec2(34., 32.);

pub(crate) struct PreviewState {
    pub rect: Rect,
    editor_rect: Rect,
    pub texture: Option<egui::TextureId>,
    pub size: [u32; 2],
    pub fullscreen: bool,
    pub in_workspace: bool,
    pub(crate) placement: crate::direct_placement::State,
    pub floating: bool,
    pub exit_bounds: [f32; 4],
    touches: BTreeMap<u64, egui::Pos2>,
    pinch: Option<PreviewPinch>,
    blocked: bool,
    pub pick: Option<[f32; 2]>,
    pub drag: Option<PreviewDrag>,
}
impl Default for PreviewState {
    fn default() -> Self {
        Self {
            rect: Rect::NOTHING,
            editor_rect: Rect::NOTHING,
            texture: None,
            size: [1280, 720],
            fullscreen: false,
            in_workspace: false,
            placement: Default::default(),
            floating: false,
            exit_bounds: [0., 0., 0.09, 0.15],
            touches: Default::default(),
            pinch: None,
            blocked: false,
            pick: None,
            drag: None,
        }
    }
}
impl PreviewState {
    pub fn expanded(&self) -> bool {
        self.fullscreen || self.in_workspace
    }

    pub fn cancel_gesture(&mut self) {
        self.drag = None;
        self.touches.clear();
        self.pinch = None;
        self.blocked = false;
    }

    pub fn owns_multitouch(&self) -> bool {
        self.blocked && !self.touches.is_empty()
    }
}
struct PreviewPinch {
    grid_zoom: f32,
    distance: f32,
}
pub(crate) struct PreviewDrag {
    pub origin: egui::Pos2,
    pub last: egui::Pos2,
    pub vertical: Option<bool>,
    pub moved: bool,
    pub exit: bool,
}
impl Workbench {
    pub(crate) fn open_fullscreen_preview(&mut self) {
        self.open_expanded_preview(true);
    }

    pub(crate) fn open_expanded_preview(&mut self, fullscreen: bool) {
        self.close_direct_placement();
        self.cancel_plugin_input();
        self.preview.cancel_gesture();
        if !self.preview.expanded() {
            self.preview.editor_rect = self.preview.rect;
        }
        self.preview.fullscreen = fullscreen;
        self.preview.in_workspace = !fullscreen;
        self.timeline.cancel_gesture();
        self.transport.scrubbing = false;
    }

    pub(crate) fn preview_rect_in(&self, area: Rect) -> Rect {
        let aspect = self.preview_aspect();
        let size = if area.width() / area.height() > aspect {
            vec2(area.height() * aspect, area.height())
        } else {
            vec2(area.width(), area.width() / aspect)
        };
        Rect::from_center_size(area.center(), size)
    }

    pub(crate) fn paint_grid_preview(&mut self, painter: &egui::Painter, area: Rect) {
        if !area.is_positive() {
            self.preview.rect = Rect::NOTHING;
            return;
        }
        if self.render_error.is_some() {
            return;
        }
        if let Some(texture) = self.preview.texture {
            let rect = self.preview_rect_in(area);
            painter.with_clip_rect(area).image(
                texture,
                rect,
                self.preview_uv(),
                egui::Color32::from_white_alpha(
                    (self.options.preview_grid_brightness * 255.).round() as u8,
                ),
            );
            self.preview.rect = rect;
            self.paint_note_trace_path(&painter.with_clip_rect(area), rect);
            self.plugin_preview_overlay(&painter.with_clip_rect(area), rect, "grid-preview");
        }
    }
    pub(crate) fn preview_aspect(&self) -> f32 {
        let document = self.editor.document();
        let aspect = self
            .project_options
            .aspect_ratio(document)
            .unwrap_or(16. / 9.);
        if !self.project_options.force_aspect_ratio(document) {
            aspect.min(16. / 9.)
        } else {
            aspect
        }
    }
    pub(crate) fn preview_uv(&self) -> Rect {
        let aspect = self.preview_aspect();
        let [width, height] = self.preview.size.map(|v| v as f32);
        let (w, h) = if aspect > width / height {
            (width, width / aspect)
        } else {
            (height * aspect, height)
        };
        let x = ((width - w) / 2.).round();
        let y = ((height - h) / 2.).round();
        Rect::from_min_max(
            pos2(x / width, 1. - y / height),
            pos2((x + w.floor()) / width, 1. - (y + h.floor()) / height),
        )
    }
    pub(crate) fn paint_preview(&mut self, ui: &mut egui::Ui, rect: Rect) {
        self.preview.rect = rect;
        if self.render_error.is_none()
            && let Some(texture) = self.preview.texture
        {
            ui.painter()
                .image(texture, rect, self.preview_uv(), egui::Color32::WHITE);
        } else {
            ui.painter().rect_filled(rect, 0., base());
        }
        self.paint_note_trace_path(ui.painter(), rect);
        self.plugin_preview_overlay(ui.painter(), rect, "preview");
    }
    pub(crate) fn sidebar_preview(&mut self, ui: &mut egui::Ui) {
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Preview);
        use crate::i18n::tr;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), SIDEBAR_PREVIEW_BUTTON_SIZE.y),
            egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
            |ui| {
                ui.spacing_mut().button_padding = vec2(3., 1.);
                if ui.max_rect().width() < 150. {
                    ui.spacing_mut().item_spacing.x = 2.;
                }
                self.ui_region(ui, "editor.preview", |app, ui, id| match id {
                    "editor.preview.sounds" => app.hitsound_menu(ui, SIDEBAR_PREVIEW_BUTTON_SIZE),
                    "editor.preview.float"
                        if !app.options.preview_behind_grid
                            && !app.preview.floating
                            && ui
                                .add(
                                    egui::Button::new("↗")
                                        .small()
                                        .min_size(SIDEBAR_PREVIEW_BUTTON_SIZE),
                                )
                                .on_hover_text(tr("Open in a floating window"))
                                .clicked() =>
                    {
                        app.preview.floating = true;
                    }
                    "editor.preview.mode" => {
                        let response = ui
                            .add(
                                egui::Button::new("▣")
                                    .small()
                                    .min_size(SIDEBAR_PREVIEW_BUTTON_SIZE),
                            )
                            .on_hover_text(tr("Open preview in…"));
                        let popup = ui.make_persistent_id("preview-destinations");
                        if response.clicked() {
                            egui::Popup::toggle_id(ui.ctx(), popup);
                        }
                        egui::Popup::from_response(&response)
                            .align(crate::scroll::placement(&response).0)
                            .align_alternatives(&[])
                            .id(popup)
                            .open_memory(None)
                            .show(|ui| {
                                ui.set_width((ui.ctx().viewport_rect().width() - 32.).min(280.));
                                *ui.spacing_mut() = ui.ctx().global_style().spacing.clone();
                                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                    use crate::scroll::TouchScroll as _;
                                    egui::ScrollArea::vertical()
                                        .max_height(
                                            (ui.ctx().viewport_rect().height() - 88.).max(96.),
                                        )
                                        .touch_show_y(ui, |ui| {
                                            ui.strong(tr("Open preview in…"));
                                            for (key, fullscreen) in [
                                                ("Open Preview in workspace", false),
                                                ("Open Preview fullscreen", true),
                                            ] {
                                                if rows::row(ui, key).clicked() {
                                                    app.open_expanded_preview(fullscreen);
                                                    ui.close();
                                                }
                                            }
                                            if rows::enabled_row(
                                                ui,
                                                "Open in a floating window",
                                                !app.options.preview_behind_grid
                                                    && !app.preview.floating,
                                            )
                                            .clicked()
                                            {
                                                app.preview.floating = true;
                                                ui.close();
                                            }
                                            crate::theme::checkbox(
                                                ui,
                                                &mut app.options.preview_in_workspace,
                                                tr("Use workspace by default"),
                                            );
                                            ui.separator();
                                            if rows::enabled_row(
                                                ui,
                                                "Direct note placement",
                                                !app.editor.read_only(),
                                            )
                                            .clicked()
                                            {
                                                app.open_expanded_preview(false);
                                                app.open_direct_placement();
                                                ui.close();
                                            }
                                            if rows::row(ui, "Playtest…").clicked() {
                                                app.playtest.setup = true;
                                                ui.close();
                                            }
                                            if rows::row(ui, "Export MP4…").clicked() {
                                                app.open_video();
                                                ui.close();
                                            }
                                        });
                                });
                            });
                    }
                    "editor.preview.title" => {
                        // Allow two words to stack next to the controls. On very narrow
                        // panels, move the title to its own row instead of hiding it.
                        let title = app.ui_section_title(id, "PREVIEW");
                        let font = egui::TextStyle::Small.resolve(ui.style());
                        let width = ui.available_size_before_wrap().x.max(1.);
                        let mut galley =
                            ui.painter()
                                .layout(title.clone(), font.clone(), muted(), width);
                        let mut size = vec2(width, SIDEBAR_PREVIEW_BUTTON_SIZE.y);
                        if galley.rows.len() > 1 && !title.contains(' ') {
                            let mut small = font.clone();
                            small.size = 9.;
                            galley = ui.painter().layout(title.clone(), small, muted(), width);
                        }
                        if galley.size().y > size.y {
                            size.x = ui.max_rect().width();
                            galley = ui.painter().layout(title, font, muted(), size.x);
                            size.y = size.y.max(galley.size().y);
                        }
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        ui.painter().galley(
                            rect.left_center() - vec2(0., galley.size().y * 0.5),
                            galley,
                            egui::Color32::WHITE,
                        );
                    }
                    _ => {}
                });
            },
        );

        if self.options.preview_behind_grid {
            let action = if self.options.preview_in_workspace {
                "Open Preview in workspace"
            } else {
                "Fullscreen Preview ↗"
            };
            if crate::theme::rows::row(ui, action).clicked() {
                self.open_expanded_preview(!self.options.preview_in_workspace);
            }
        } else if !self.preview.floating {
            // Size the stage to the scroll viewport, excluding the paint margin
            // reserved for button outlines on short screens.
            let room = ui.max_rect().height()
                - SIDEBAR_PREVIEW_BUTTON_SIZE.y
                - ui.spacing().item_spacing.y;
            self.preview_panel_contents(ui, room.max(44.), true);
        }
        ui.separator();
    }
    pub(crate) fn preview_panel(&mut self, ui: &mut egui::Ui, maximized: bool) {
        if maximized {
            ui.centered_and_justified(|ui| {
                self.preview_panel_contents(ui, ui.available_height(), false);
            });
        } else {
            let limit = (ui.ctx().viewport_rect().height() * 0.4).clamp(90., 240.);
            self.preview_panel_contents(ui, limit, false);
        }
    }

    fn preview_panel_contents(&mut self, ui: &mut egui::Ui, limit: f32, fill_width: bool) {
        let aspect = self.preview_aspect();
        let width = ui.available_width().max(1.);
        let height = (width / aspect).min(limit);
        let size = vec2((height * aspect).min(width), height);
        let (slot, response) = ui.allocate_exact_size(
            if fill_width {
                vec2(width, height)
            } else {
                size
            },
            Sense::click(),
        );
        let rect = Rect::from_center_size(slot.center(), size);
        self.preview.rect = rect;
        let plugin_input = self.plugin_preview_input(ui, rect, Rect::NOTHING).is_some();
        if response.clicked() && !self.modal_open() && !plugin_input {
            self.open_expanded_preview(!self.options.preview_in_workspace);
            if self.preview.in_workspace && fill_width {
                return;
            }
        }
        self.paint_preview(ui, rect);
        ui.painter().rect_stroke(
            rect,
            0.,
            egui::Stroke::new(1_f32, border()),
            egui::StrokeKind::Middle,
        );
    }
    pub(crate) fn close_expanded_preview(&mut self) {
        self.close_direct_placement();
        self.cancel_plugin_input();
        self.cancel_noise_preview_editor();
        self.noise.sample_target = None;
        self.preview.cancel_gesture();
        // The runtime chooses the next render target before laying out the
        // editor. Restore its previous bounds on a HUD or Back exit.
        if self.preview.expanded() {
            self.preview.rect = self.preview.editor_rect;
        }
        self.preview.fullscreen = false;
        self.preview.in_workspace = false;
        self.timeline.cancel_gesture();
        self.transport.scrubbing = false;
    }
    pub(crate) fn fullscreen_exit_rect(&self, rect: Rect) -> Rect {
        let [l, t, r, b] = self.preview.exit_bounds;
        let bounds = Rect::from_min_max(
            pos2(
                rect.left() + l * rect.width(),
                rect.top() + t * rect.height(),
            ),
            pos2(
                rect.left() + r * rect.width(),
                rect.top() + b * rect.height(),
            ),
        );
        let size = bounds.size().max(Vec2::splat(44.)).min(rect.size());
        let center = pos2(
            bounds
                .center()
                .x
                .clamp(rect.left() + size.x / 2., rect.right() - size.x / 2.),
            bounds
                .center()
                .y
                .clamp(rect.top() + size.y / 2., rect.bottom() - size.y / 2.),
        );
        Rect::from_center_size(center, size)
    }
    pub(crate) fn expanded_preview_shortcuts(&mut self, ctx: &egui::Context) {
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                && !self.cancel_plugin_editor_action()
            {
                self.close_expanded_preview();
            }
            if !self.modal_open() && self.preview.expanded() {
                i.events.retain(|event| {
                    if let egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        repeat: false,
                        ..
                    } = event
                        && self.resolve_tool_key(*key, *modifiers)
                            == Some((egui::Key::Space, egui::Modifiers::NONE))
                    {
                        self.request_editor_playback(!self.transport.playing);
                        return false;
                    }
                    true
                });
            }
        });
    }

    pub(crate) fn fullscreen_preview(&mut self, ctx: &egui::Context) {
        ctx.root_ui(|root| {
            egui::CentralPanel::default_margins()
                .frame(egui::Frame::new().fill(egui::Color32::BLACK))
                .show(root, |ui| self.expanded_preview(ui, true))
        });
        self.plugin_editor_action_window(ctx);
    }

    pub(crate) fn workspace_preview(
        &mut self,
        ui: &mut egui::Ui,
        accepts_input: bool,
        canceled: bool,
    ) {
        if !accepts_input || self.modal_open() {
            self.preview.cancel_gesture();
        }
        ui.painter()
            .rect_filled(ui.max_rect(), 0., egui::Color32::BLACK);
        if self.preview.placement.enabled {
            self.timeline.area = Rect::NOTHING;
            let area = ui.max_rect();
            if !area.is_positive() {
                self.preview.rect = Rect::NOTHING;
                return;
            }
            let rect = self.preview_rect_in(area);
            self.paint_preview(ui, rect);
            if self.preview.placement.choosing_line() {
                if accepts_input && !self.modal_open() && self.render_error.is_none() {
                    let mut events = ui.input(|i| i.events.clone());
                    retain_workspace_preview_events(ui, rect, &mut events);
                    self.expanded_preview_input(&events, None, rect, Rect::NOTHING);
                }
            } else {
                self.direct_placement_view(ui, rect, accepts_input, canceled);
            }
        } else {
            self.expanded_preview(ui, accepts_input);
        }
    }

    fn expanded_preview(&mut self, ui: &mut egui::Ui, accepts_input: bool) {
        self.timeline.area = Rect::NOTHING;
        let area = ui.max_rect();
        if !area.is_positive() {
            self.preview.rect = Rect::NOTHING;
            return;
        }
        let rect = self.preview_rect_in(area);
        self.paint_preview(ui, rect);
        let exit = self.fullscreen_exit_rect(rect);
        ui.interact(
            exit,
            ui.scope_id().with("preview-HUD-return"),
            Sense::hover(),
        );
        if !accepts_input || self.modal_open() {
            return;
        }
        self.noise_preview_editor(ui, rect);
        self.noise_sample_input(ui, rect);
        if !self.preview.expanded() {
            return;
        }
        let mut events = ui.input(|i| i.events.clone());
        if self.preview.in_workspace {
            retain_workspace_preview_events(ui, rect, &mut events);
        }
        let routed = self.plugin_preview_input(ui, rect, exit);
        self.expanded_preview_input(&events, routed.as_deref(), rect, exit);
    }
    fn preview_move(&mut self, pos: egui::Pos2) {
        if !self.preview.placement.choosing_line() && self.noise_preview_move(pos) {
            return;
        }
        if let Some(d) = &mut self.preview.drag {
            if d.exit {
                return;
            }
            let delta = pos - d.origin;
            if d.vertical.is_none() && delta.length() > 8. {
                d.moved = true;
                d.vertical = Some(delta.y.abs() >= delta.x.abs());
            }
            if d.vertical == Some(true) {
                // Lock the gesture once; consume clamp overscroll so reversing at
                // beat zero immediately moves the cursor again.
                self.transport.beat = (self.transport.beat
                    + ((pos.y - d.last.y) * self.options.scroll_speed / self.timeline.zoom) as f64)
                    .max(0.);
            }
            if d.vertical.is_some() {
                d.last = pos;
            }
        }
    }
    fn preview_press(&mut self, pos: egui::Pos2, rect: Rect, exit: Rect) {
        if !self.preview.placement.choosing_line() && self.noise_preview_press(pos) {
            return;
        }
        if rect.contains(pos) {
            self.preview.drag = Some(crate::preview_ui::PreviewDrag {
                origin: pos,
                last: pos,
                vertical: None,
                moved: false,
                exit: self.noise.sample_target.is_none() && exit.contains(pos),
            });
        }
    }
    fn preview_release(&mut self, pos: egui::Pos2, rect: Rect) {
        self.preview_move(pos);
        if self.preview.placement.choosing_line() {
            if self.preview.drag.take().is_some_and(|drag| !drag.moved) && rect.contains(pos) {
                self.pick_direct_placement_line(pos, rect);
            }
            return;
        }
        if self.noise.sample_target.is_some() {
            self.noise_sample_release(pos);
            self.noise_preview_end_gesture();
            self.preview.drag = None;
            return;
        }
        if self.noise.preview_original.is_some() {
            self.noise_preview_end_gesture();
            self.preview.drag = None;
            return;
        }
        if let Some(d) = self.preview.drag.take()
            && !d.moved
        {
            if d.exit {
                if self.fullscreen_exit_rect(rect).contains(pos) {
                    self.close_expanded_preview();
                }
            } else if rect.contains(pos) {
                self.preview.pick = Some([
                    (pos.x - rect.left()) / rect.width(),
                    (pos.y - rect.top()) / rect.height(),
                ]);
            }
        }
    }
    fn start_preview_pinch(&mut self) {
        self.preview.pinch = if self.preview.touches.len() == 2
            && (self.preview.placement.choosing_line()
                || self.noise.preview_original.is_none() && self.noise.sample_target.is_none())
            && let Some((_, distance)) = pinch_pair(&self.preview.touches)
        {
            Some(PreviewPinch {
                grid_zoom: self.timeline.zoom,
                distance,
            })
        } else {
            None
        };
    }

    fn update_preview_pinch(&mut self) {
        if let Some(pinch) = &self.preview.pinch
            && let Some((_, distance)) = pinch_pair(&self.preview.touches)
        {
            self.timeline.zoom = pinch_zoom(pinch.grid_zoom, distance, pinch.distance);
        }
    }

    fn expanded_preview_input(
        &mut self,
        events: &[egui::Event],
        routed: Option<&[egui::Event]>,
        rect: Rect,
        exit: Rect,
    ) {
        let touch_frame = events
            .iter()
            .any(|e| matches!(e, egui::Event::Touch { .. }));
        let choosing_line = self.preview.placement.choosing_line();
        for event in events {
            if !self.preview.expanded() || choosing_line && !self.preview.placement.choosing_line()
            {
                break;
            }
            // Count all fingers for navigation. A plugin may consume an
            // individual contact before a second finger promotes it to a pinch.
            let native = routed.is_none_or(|events| events.contains(event));
            match *event {
                egui::Event::Touch { id, phase, pos, .. } => match phase {
                    egui::TouchPhase::Start => {
                        self.preview.touches.insert(id.0, pos);
                        if self.preview.touches.len() > 1 {
                            self.cancel_noise_bounds_drag();
                            self.preview.blocked = true;
                            self.preview.drag = None;
                            self.start_preview_pinch();
                        } else if !self.preview.blocked && native {
                            self.preview_press(pos, rect, exit);
                        }
                    }
                    egui::TouchPhase::Move => {
                        if let Some(point) = self.preview.touches.get_mut(&id.0) {
                            *point = pos;
                            if self.preview.blocked {
                                self.update_preview_pinch();
                            } else if native {
                                self.preview_move(pos);
                            }
                        }
                    }
                    egui::TouchPhase::End => {
                        if let Some(point) = self.preview.touches.get_mut(&id.0) {
                            *point = pos;
                            self.update_preview_pinch();
                            self.preview.touches.remove(&id.0);
                            self.start_preview_pinch();
                            if !self.preview.blocked && native {
                                self.preview_release(pos, rect);
                            }
                        }
                        if self.preview.touches.is_empty() {
                            self.preview.blocked = false;
                        }
                    }
                    egui::TouchPhase::Cancel => {
                        self.cancel_noise_bounds_drag();
                        self.preview.cancel_gesture();
                        self.transport.playing = false;
                    }
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } if native && !touch_frame && !self.preview.owns_multitouch() => {
                    if pressed {
                        self.preview_press(pos, rect, exit);
                    } else {
                        self.preview_release(pos, rect);
                    }
                }
                egui::Event::PointerMoved(pos)
                    if native && !touch_frame && !self.preview.owns_multitouch() =>
                {
                    self.preview_move(pos);
                }
                egui::Event::MouseWheel { delta, .. }
                    if native && !self.preview.owns_multitouch() =>
                {
                    self.transport.beat = (self.transport.beat
                        + (delta.y * self.options.scroll_speed / self.timeline.zoom) as f64)
                        .max(0.);
                }
                egui::Event::Zoom(factor)
                    if native
                        && !self.preview.owns_multitouch()
                        && factor.is_finite()
                        && factor > 0. =>
                {
                    self.timeline.zoom = pinch_zoom(self.timeline.zoom, factor, 1.);
                }
                _ => {}
            }
        }
    }
}

fn retain_workspace_preview_events(ui: &egui::Ui, rect: Rect, events: &mut Vec<egui::Event>) {
    let inside = |pos| rect.contains(pos) && ui.ctx().layer_id_at(pos) == Some(ui.layer_id());
    let hover = ui.input(|i| i.pointer.hover_pos());
    events.retain(|event| match event {
        egui::Event::Touch {
            phase: egui::TouchPhase::Start,
            pos,
            ..
        }
        | egui::Event::PointerButton {
            pressed: true, pos, ..
        } => inside(*pos),
        egui::Event::MouseWheel { .. } | egui::Event::Zoom(_) => hover.is_some_and(inside),
        _ => true,
    });
}

#[cfg(test)]
mod noise_edit_tests {
    use super::*;
    use phistudio_core::{
        ChartDocument,
        noise_fields::{self as noise, Format},
    };
    fn editor(format: Format) -> Workbench {
        let mut app = Workbench::new(ChartDocument::empty("Field gestures", 120.).unwrap(), None);
        app.advanced.right_mode = crate::advanced_ui::RightMode::NoiseFields;
        app.noise.format = format;
        app.add_noise();
        app.options.snap_x = false;
        app.options.snap_time = false;
        app.open_noise_preview_editor();
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let _ = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000., 700.))),
                    ..Default::default()
                },
                |ctx| app.fullscreen_preview(ctx),
            );
        }
        app
    }
    fn point_editor(
        format: Format,
        track: noise::Track,
        target: crate::noise_ui::SampleTarget,
    ) -> Workbench {
        let mut app = editor(format);
        app.close_expanded_preview();
        app.noise.animation = true;
        app.noise.track = track;
        app.add_noise();
        app.open_noise_sample(target);
        draw_point(&mut app);
        app
    }
    fn draw_point(app: &mut Workbench) {
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let _ = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000., 700.))),
                    ..Default::default()
                },
                |ctx| app.fullscreen_preview(ctx),
            );
        }
    }
    fn point(app: &Workbench) -> serde_json::Value {
        let (_, field) = app.noise_preview_override().unwrap();
        field[app.noise.track.key()][app.noise.key_selected.unwrap()].clone()
    }
    #[test]
    fn preview_points_stay_open_snap_and_apply_with_one_undo() {
        use crate::noise_ui::SampleTarget;
        for (format, track, target, name) in [
            (
                Format::Native,
                noise::Track::Move,
                SampleTarget::Position,
                "endPosition",
            ),
            (
                Format::Native,
                noise::Track::Scale,
                SampleTarget::Anchor,
                "anchor",
            ),
            (
                Format::Next,
                noise::Track::Rotate,
                SampleTarget::Anchor,
                "anchor",
            ),
        ] {
            let mut app = point_editor(format, track, target);
            app.timeline.lanes = 9;
            app.timeline.division = 8;
            app.options.snap_x = true;
            app.options.snap_time = true;
            let source = app.editor.document().as_json().clone();
            for p in [[0.13, 0.77], [0.86, 0.27]] {
                let pos = pos2(
                    app.preview.rect.left() + app.preview.rect.width() * p[0],
                    app.preview.rect.bottom() - app.preview.rect.height() * p[1],
                );
                input(
                    &mut app,
                    &[
                        touch(1, egui::TouchPhase::Start, pos),
                        touch(1, egui::TouchPhase::End, pos),
                    ],
                );
                assert!(app.preview.fullscreen);
                assert_eq!(app.noise.sample_target, Some(target));
                assert!(app.preview.pick.is_none());
                assert_eq!(app.editor.document().as_json(), &source);
            }
            let value = point(&app);
            let expected = if format == Format::Native {
                [0.875, 0.25]
            } else {
                [506.25, -225.]
            };
            assert_eq!(value[name]["x"], serde_json::json!(expected[0]));
            assert_eq!(value[name]["y"], serde_json::json!(expected[1]));
            assert!(app.apply_noise_sample());
            assert!(!app.preview.fullscreen);
            assert!(app.noise.sample_target.is_none());
            assert!(app.editor.undo());
            assert_eq!(app.editor.document().as_json(), &source);
        }
    }
    #[test]
    fn preview_point_drag_cancel_and_scrub_preserve_prior_staged_choice() {
        use crate::noise_ui::SampleTarget;
        let mut app = point_editor(Format::Next, noise::Track::ScaleX, SampleTarget::Anchor);
        let source = app.editor.document().as_json().clone();
        let initial = point(&app);
        let pos = pos2(
            app.preview.rect.left() + app.preview.rect.width() * 0.75,
            app.preview.rect.bottom() - app.preview.rect.height() * 0.25,
        );
        input(
            &mut app,
            &[
                touch(1, egui::TouchPhase::Start, pos),
                touch(1, egui::TouchPhase::End, pos),
            ],
        );
        let staged = point(&app);
        assert_ne!(staged, initial);
        draw_point(&mut app);
        let a = app.noise.preview_handles[0].center();
        let b = a + vec2(-80., -40.);
        input(
            &mut app,
            &[
                touch(1, egui::TouchPhase::Start, a),
                touch(1, egui::TouchPhase::Move, b),
            ],
        );
        assert_ne!(point(&app), staged);
        input(
            &mut app,
            &[
                touch(2, egui::TouchPhase::Start, b),
                touch(1, egui::TouchPhase::End, b),
                touch(2, egui::TouchPhase::End, b),
            ],
        );
        assert_eq!(point(&app), staged);
        let a = app.preview.rect.center_bottom() - vec2(200., 40.);
        let beat = app.transport.beat;
        input(
            &mut app,
            &[
                touch(1, egui::TouchPhase::Start, a),
                touch(1, egui::TouchPhase::End, a + vec2(0., 30.)),
            ],
        );
        assert!(app.transport.beat > beat);
        assert_eq!(point(&app), staged);
        app.close_expanded_preview();
        assert!(app.noise.sample_target.is_none());
        assert!(app.flush_noise_draft());
        assert_eq!(app.editor.document().as_json(), &source);
    }
    fn touch(id: u64, phase: egui::TouchPhase, pos: egui::Pos2) -> egui::Event {
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(id),
            phase,
            pos,
            force: None,
        }
    }
    fn input(app: &mut Workbench, events: &[egui::Event]) {
        let rect = app.preview.rect;
        app.expanded_preview_input(events, None, rect, app.fullscreen_exit_rect(rect));
    }
    #[test]
    fn field_handles_stage_both_dialects_and_commit_as_one_undo() {
        for format in [Format::Native, Format::Next] {
            let mut app = editor(format);
            let source = app.editor.document().as_json().clone();
            let original = app.noise_preview_override().unwrap().1;
            let a = app.noise.preview_handles[0].center();
            let b = a + vec2(50., -30.);
            input(
                &mut app,
                &[
                    touch(1, egui::TouchPhase::Start, a),
                    touch(1, egui::TouchPhase::Move, b),
                    touch(1, egui::TouchPhase::End, b),
                ],
            );
            let modified = app.noise_preview_override().unwrap().1;
            assert_ne!(original, modified);
            let before = noise::bounds(&original).unwrap();
            let after = noise::bounds(&modified).unwrap();
            assert_eq!(before[1], after[1]);
            assert!(after[0][0] > before[0][0] && after[0][1] > before[0][1]);
            assert_eq!(app.editor.document().as_json(), &source);
            assert!(app.preview.pick.is_none());
            assert!(app.flush_noise_draft());
            app.noise.preview_original = None;
            app.close_expanded_preview();
            assert!(app.editor.undo());
            assert_eq!(app.editor.document().as_json(), &source);
        }
    }
    #[test]
    fn background_swipes_scrub_and_center_handle_preserves_dimensions() {
        let mut app = editor(Format::Native);
        let original = app.noise_preview_override().unwrap().1;
        let a = app.preview.rect.center_bottom() - vec2(100., 30.);
        let b = a + vec2(0., 50.);
        let beat = app.transport.beat;
        input(
            &mut app,
            &[
                touch(1, egui::TouchPhase::Start, a),
                touch(1, egui::TouchPhase::Move, b),
                touch(1, egui::TouchPhase::End, b),
            ],
        );
        assert!(app.transport.beat > beat);
        assert_eq!(app.noise_preview_override().unwrap().1, original);
        let a = app.noise.preview_handles[2].center();
        let b = a + vec2(40., -20.);
        input(
            &mut app,
            &[
                touch(2, egui::TouchPhase::Start, a),
                touch(2, egui::TouchPhase::End, b),
            ],
        );
        let before = noise::bounds(&original).unwrap();
        let after = noise::bounds(&app.noise_preview_override().unwrap().1).unwrap();
        for axis in 0..2 {
            assert!(
                ((after[1][axis] - after[0][axis]) - (before[1][axis] - before[0][axis])).abs()
                    < 1e-9
            );
        }
        app.close_expanded_preview();
        assert!(app.noise_preview_override().is_none());
        assert!(app.flush_noise_draft());
        assert_eq!(noise::fields(app.editor.document()).unwrap()[0], original);
    }
    #[test]
    fn preview_grid_snap_uses_main_density_and_taps_do_not_change_geometry() {
        for format in [Format::Native, Format::Next] {
            let mut app = editor(format);
            app.timeline.lanes = 9;
            app.timeline.division = 8;
            app.options.snap_x = true;
            app.options.snap_time = true;
            let original = app.noise_preview_override().unwrap().1;
            let a = app.noise.preview_handles[0].center();
            input(
                &mut app,
                &[
                    touch(1, egui::TouchPhase::Start, a),
                    touch(1, egui::TouchPhase::End, a),
                ],
            );
            assert_eq!(app.noise_preview_override().unwrap().1, original);
            let b = a + vec2(63., -53.);
            input(
                &mut app,
                &[
                    touch(2, egui::TouchPhase::Start, a),
                    touch(2, egui::TouchPhase::End, b),
                ],
            );
            let bounds = noise::bounds(&app.noise_preview_override().unwrap().1).unwrap();
            let scales = if format == Format::Native {
                [1., 1.]
            } else {
                [1350., 900.]
            };
            for (axis, scale) in scales.into_iter().enumerate() {
                let n = (bounds[0][axis] / scale + if format == Format::Native { 0. } else { 0.5 })
                    * 8.;
                assert!((n - n.round()).abs() < 1e-9);
            }
        }
        let mut options: phistudio_core::EditorOptions = serde_json::from_str("{}").unwrap();
        assert!(options.noise_preview_grid);
        options.noise_preview_grid = false;
        let saved = serde_json::to_string(&options).unwrap();
        let restored: phistudio_core::EditorOptions = serde_json::from_str(&saved).unwrap();
        assert!(!restored.noise_preview_grid);
    }
    #[test]
    fn second_finger_and_touch_cancel_restore_only_the_current_drag() {
        for second_finger in [false, true] {
            let mut app = editor(Format::Next);
            let original = app.noise_preview_override().unwrap().1;
            let a = app.noise.preview_handles[0].center();
            let b = a + vec2(40., -20.);
            input(
                &mut app,
                &[
                    touch(1, egui::TouchPhase::Start, a),
                    touch(1, egui::TouchPhase::Move, b),
                ],
            );
            assert_ne!(app.noise_preview_override().unwrap().1, original);
            let phase = if second_finger {
                egui::TouchPhase::Start
            } else {
                egui::TouchPhase::Cancel
            };
            input(&mut app, &[touch(2, phase, b)]);
            input(
                &mut app,
                &[
                    touch(1, egui::TouchPhase::Move, b + vec2(30., 30.)),
                    touch(1, egui::TouchPhase::End, b),
                ],
            );
            assert_eq!(app.noise_preview_override().unwrap().1, original);
            assert!(app.preview.pick.is_none());
            assert!(app.noise.preview_original.is_some());
        }
    }
}
