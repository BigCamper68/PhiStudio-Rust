//! VUI-2. Shared geometry and expansion behavior for editor windows.
//! App windows retain their geometry across temporary software-keyboard insets.
use egui::{Context, Id, InnerResponse, Pos2, Rect, Resize, Ui, Vec2};

mod title;
use title::{Action, TitleBar};

#[derive(Clone, Copy)]
struct Geometry {
    viewport: Rect,
    scale: f32,
    outer: Rect,
    content_size: Vec2,
}

#[derive(Clone, Default)]
struct GeometryMemory {
    last: Option<Geometry>,
    before_keyboard: Option<Geometry>,
}

/// Shared floating controls and geometry for editor windows.
pub(crate) struct Window<'a> {
    inner: egui::Window<'a>,
    open: Option<&'a mut bool>,
    id: Id,
    anchored: bool,
    title: Option<egui::WidgetText>,
}

macro_rules! builder {
    ($($method:ident($argument:ident: $ty:ty);)*) => {$ (
        pub(crate) fn $method(mut self, $argument: $ty) -> Self {
            self.inner = self.inner.$method($argument);
            self
        }
    )*};
}

impl<'a> Window<'a> {
    pub(crate) fn new(title: impl Into<egui::WidgetText>, id: Id) -> Self {
        let title = title.into();
        Self {
            inner: egui::Window::new(title.clone())
                .id(id)
                .fade_in(false)
                .fade_out(false),
            id,
            open: None,
            anchored: false,
            title: Some(title),
        }
    }

    pub(crate) fn id(mut self, id: Id) -> Self {
        self.id = id;
        self.inner = self.inner.id(id);
        self
    }

    pub(crate) fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }

    builder! {
        default_pos(position: impl Into<Pos2>);
        default_size(size: impl Into<Vec2>);
        default_width(width: f32);
        default_height(height: f32);
        min_width(width: f32);
        resizable(resizable: bool);
    }

    /// Modal prompts keep their native title and cannot hide their decision buttons.
    pub(crate) fn dialog(mut self) -> Self {
        self.title = None;
        self.inner = self.inner.collapsible(false);
        self
    }

    pub(crate) fn resize(mut self, resize: impl Fn(Resize) -> Resize) -> Self {
        self.inner = self.inner.resize(resize);
        self
    }

    pub(crate) fn anchor(mut self, align: egui::Align2, offset: impl Into<Vec2>) -> Self {
        self.anchored = true;
        self.inner = self.inner.anchor(align, offset);
        self
    }

    pub(crate) fn show<R>(
        self,
        ctx: &Context,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        self.show_with_state(ctx, |ui, _| content(ui))
    }

    /// The second argument lets content with a compact size limit fill a maximized window.
    pub(crate) fn show_with_state<R>(
        mut self,
        ctx: &Context,
        content: impl FnOnce(&mut Ui, bool) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        let expand_id = self.id.with("expanded");
        let minimize_id = self.id.with("minimized");
        let (minimized, maximized) = ctx.data_mut(|d| {
            if self.title.is_none() {
                return (false, false);
            }
            (
                d.get_temp::<bool>(minimize_id).unwrap_or_default(),
                d.get_temp::<bool>(expand_id).unwrap_or_default(),
            )
        });
        let expanded = !minimized && maximized;
        let viewport = ctx.viewport_rect();
        let style = ctx.global_style();
        let side = style.spacing.interact_size.y;
        let gap = style.spacing.item_spacing.y;
        let mut margin = style.spacing.window_margin;
        // Keep the bottom resize handle outside the scroll area's paint margin.
        if !minimized {
            margin.bottom = margin
                .bottom
                .max(style.interaction.resize_grab_radius_side.ceil() as i8);
        }
        let header = self.title.map(|title| TitleBar {
            title,
            minimized,
            expanded,
            closable: self.open.is_some(),
        });
        let reserve = if minimized { side } else { side + gap };
        if header.is_some() {
            // Reserve the header in the frame so resize gestures still measure
            // the content alone and the scroll area never clips the controls.
            let mut frame = egui::Frame::window(&style);
            frame.inner_margin = margin;
            frame.inner_margin.top = frame.inner_margin.top.saturating_add(reserve.round() as i8);
            self.inner = self.inner.title_bar(false).frame(frame);
        }
        if minimized {
            self.inner = self.inner.resizable(false);
        }
        if expanded {
            // Window sizing includes margins and the custom title bar in egui 0.38.
            let inset = Vec2::splat(3.);
            let size = viewport.size() - 2. * inset;
            self.inner = self
                .inner
                .id(expand_id)
                .anchor(egui::Align2::LEFT_TOP, inset)
                .constrain_to(viewport)
                .fixed_size(size);
            self.anchored = true;
        }
        let key = if expanded { expand_id } else { self.id }.with("phistudio-window-geometry");
        let mut memory = ctx
            .data_mut(|data| data.get_temp::<GeometryMemory>(key))
            .unwrap_or_default();
        let scale = ctx.pixels_per_point();
        let compatible = |geometry: Geometry| {
            (viewport.width() - geometry.viewport.width()).abs() < 1.
                && (viewport.min - geometry.viewport.min).length() < 1.
                && (scale - geometry.scale).abs() < 0.001
        };
        if !expanded
            && !minimized
            && memory.before_keyboard.is_none()
            && let Some(last) = memory.last
            && compatible(last)
            && viewport.height() < last.viewport.height() - 0.01
            && ctx.egui_wants_keyboard_input()
        {
            // Save the first full-size frame, including during animated insets.
            memory.before_keyboard = Some(last);
        }
        if let Some(saved) = memory.before_keyboard {
            if !compatible(saved) {
                // Rotation, a different display or UI scale is a new layout.
                memory.before_keyboard = None;
            } else if viewport.height() >= saved.viewport.height() - 0.01 {
                self.inner = self
                    .inner
                    .resize(|resize| resize.fixed_size(saved.outer.size()));
                if !self.anchored {
                    self.inner = self.inner.current_pos(saved.outer.min);
                }
                memory.before_keyboard = None;
            }
        }
        let mut body_visible = false;
        let mut open = self.open.as_deref().copied().unwrap_or(true);
        let window = if self.open.is_some() {
            self.inner.open(&mut open)
        } else {
            self.inner
        };
        let mut action = None;
        let draw = |ui: &mut Ui| {
            let Some(header) = &header else {
                body_visible = true;
                return Some(content(ui, false));
            };
            let visible = ui.is_visible();
            let origin = ui.min_rect().min - Vec2::Y * reserve;
            let min_width = side * 4. + 3. * style.spacing.item_spacing.x;
            ui.set_min_width(min_width.min(viewport.width() - margin.sum().x));
            let result = if minimized {
                if let Some(last) = memory.last {
                    ui.set_min_width(
                        last.outer.width().min(viewport.width())
                            - margin.sum().x
                            - 2. * style.visuals.window_stroke.width,
                    );
                }
                None
            } else {
                body_visible = true;
                if expanded {
                    ui.set_min_size(ui.max_rect().size());
                }
                ui.add_space(2. * gap);
                Some(content(ui, expanded))
            };
            if !visible {
                return result;
            }
            let rect = Rect::from_min_size(origin, egui::vec2(ui.min_rect().width(), side));
            let band = Rect::from_min_max(
                rect.min - egui::vec2(f32::from(margin.left), f32::from(margin.top)),
                rect.max
                    + egui::vec2(
                        f32::from(margin.right),
                        if minimized {
                            f32::from(margin.bottom)
                        } else {
                            1.5 * gap
                        },
                    ),
            );
            let mut corners = style.visuals.window_corner_radius;
            if !minimized {
                corners.sw = 0;
                corners.se = 0;
            }
            ctx.layer_painter(ui.layer_id())
                .rect_filled(band, corners, crate::theme::title_fill());
            if !minimized {
                let x =
                    rect.left() - f32::from(margin.left)..=rect.right() + f32::from(margin.right);
                let stroke = style.visuals.widgets.noninteractive.bg_stroke;
                ctx.layer_painter(ui.layer_id())
                    .hline(x, rect.bottom() + 1.5 * gap, stroke);
            }
            action = header.show(ui, rect);
            result
        };
        let mut content_size = Vec2::ZERO;
        let response = window
            .show(ctx, |parent| {
                // egui normally discards its minimum-width probe on resize start.
                // Our single-pass renderer displays it with the previous outer frame.
                // Use a stable child UI so scroll and widget IDs survive the probe.
                let probe = memory
                    .last
                    .filter(|_| parent.is_visible() && parent.is_sizing_pass());
                let mut builder = egui::UiBuilder::new();
                if let Some(last) = probe {
                    builder = builder.no_sizing_pass().max_rect(Rect::from_min_size(
                        parent.max_rect().min,
                        last.content_size,
                    ));
                }
                let mut child = parent.new_child(builder);
                let result = draw(&mut child);
                content_size = child.min_size();
                // Reporting the previous width as the minimum would prevent shrinking.
                if probe.is_none() {
                    parent.advance_cursor_after_rect(child.min_rect());
                }
                result
            })
            .map(|r| InnerResponse {
                inner: r.inner.flatten(),
                response: r.response,
            });
        if let Some(action) = action {
            ctx.data_mut(|d| match action {
                Action::Minimize => {
                    d.insert_temp(minimize_id, !minimized);
                }
                Action::Maximize => {
                    d.insert_temp(minimize_id, false);
                    d.insert_temp(expand_id, !expanded);
                }
                Action::Close => {
                    d.insert_temp(minimize_id, false);
                    d.insert_temp(expand_id, false);
                    open = false;
                }
            });
            ctx.request_repaint();
        }
        if let Some(flag) = self.open {
            // egui only makes the icon clickable. Include the surrounding title
            // bar padding, leaving the glyph and the resize border unchanged.
            if header.is_none()
                && let Some(window) = &response
                && window.response.clicked()
                && let Some(pos) = window.response.interact_pointer_pos()
            {
                let style = ctx.global_style();
                let margin = style.spacing.window_margin;
                let side = style.spacing.interact_size.y;
                let top_right = window.response.rect.right_top();
                let min =
                    top_right + egui::vec2(-f32::from(margin.right) - side, f32::from(margin.top));
                if Rect::from_min_size(min, Vec2::splat(side)).contains(pos) {
                    open = false;
                }
            }
            *flag = open;
        }
        if let (Some(response), true) = (&response, body_visible) {
            memory.last = Some(Geometry {
                viewport,
                scale,
                outer: response.response.rect,
                content_size,
            });
        }
        ctx.data_mut(|data| data.insert_temp(key, memory));
        response
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn visible_rect(ctx: &Context, id: Id) -> Option<Rect> {
    ctx.data_mut(|data| data.get_temp::<GeometryMemory>(id.with("phistudio-window-geometry")))
        .and_then(|memory| memory.last.map(|geometry| geometry.outer))
}

#[cfg(test)]
mod tests;
