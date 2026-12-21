//! VUI-1. Shared geometry and expansion behavior for editor windows.
//! App windows retain their geometry across temporary software-keyboard insets.
use egui::{Context, Id, InnerResponse, Pos2, Rect, Resize, Ui, Vec2};

#[derive(Clone, Copy)]
struct Geometry {
    viewport: Rect,
    scale: f32,
    outer: Rect,
    content: Vec2,
}

#[derive(Clone, Default)]
struct GeometryMemory {
    last: Option<Geometry>,
    before_keyboard: Option<Geometry>,
}

/// The ordinary egui builder with one geometry safeguard at show().
pub(crate) struct Window<'a> {
    inner: egui::Window<'a>,
    open: Option<&'a mut bool>,
    id: Id,
    anchored: bool,
    expandable: bool,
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
        Self {
            inner: egui::Window::new(title).id(id),
            id,
            open: None,
            anchored: false,
            expandable: false,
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
        collapsible(collapsible: bool);
    }

    /// Reuse the left side of the title bar on large editors. The expanded
    /// window has independent geometry so restoring never loses its old bounds.
    pub(crate) fn expandable(mut self) -> Self {
        self.expandable = true;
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
        mut self,
        ctx: &Context,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<Option<R>>> {
        let expand_id = self.id.with("expanded");
        let expanded =
            self.expandable && ctx.data_mut(|d| d.get_temp::<bool>(expand_id).unwrap_or_default());
        let viewport = ctx.screen_rect();
        if expanded {
            // egui resolves anchors against the space left by editor panels.
            // Use the viewport origin even on the first frame after rotation,
            // when the area still reports its previous size.
            let inset = Vec2::splat(3.);
            let offset = viewport.min - ctx.available_rect().min + inset;
            let size = (viewport.size() - egui::vec2(18., 58.)).max(egui::vec2(120., 52.));
            self.inner = self
                .inner
                .id(expand_id)
                .anchor(egui::Align2::LEFT_TOP, offset)
                .drag_bounds(viewport)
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
            && memory.before_keyboard.is_none()
            && let Some(last) = memory.last
            && compatible(last)
            && viewport.height() < last.viewport.height() - 0.01
            && ctx.wants_keyboard_input()
        {
            // Save the first full-size frame, including during animated insets.
            memory.before_keyboard = Some(last);
        }
        if let Some(saved) = memory.before_keyboard {
            if !compatible(saved) {
                // Rotation, a different display or UI scale is a new layout.
                memory.before_keyboard = None;
            } else if viewport.height() >= saved.viewport.height() - 0.01 {
                self.inner = self.inner.resize(|resize| resize.fixed_size(saved.content));
                if !self.anchored {
                    self.inner = self.inner.current_pos(saved.outer.min);
                }
                memory.before_keyboard = None;
            }
        }
        let mut size = None;
        let mut open = self.open.as_deref().copied().unwrap_or(true);
        let window = if self.open.is_some() {
            self.inner.open(&mut open)
        } else {
            self.inner
        };
        let response = window.show(ctx, |ui| {
            // This is Resize's content rectangle, before any child scroll area.
            size = Some(ui.max_rect().size());
            if self.expandable {
                let side = ui.spacing().interact_size.y;
                let top = ui.min_rect().top() - ui.spacing().item_spacing.y - side;
                let rect =
                    Rect::from_min_size(egui::pos2(ui.min_rect().left(), top), Vec2::splat(side));
                let mut title = ui.child_ui(rect, egui::Layout::top_down(egui::Align::Center));
                title.set_clip_rect(rect.intersect(ctx.screen_rect()));
                let action = title
                    .interact(rect, expand_id.with("button"), egui::Sense::click())
                    .on_hover_text(crate::i18n::tr(if expanded {
                        "Restore window"
                    } else {
                        "Expand window"
                    }));
                let stroke = egui::Stroke::new(
                    1.6_f32,
                    if action.hovered() {
                        crate::theme::accent()
                    } else {
                        crate::theme::text()
                    },
                );
                for sign in [-1., 1.] {
                    let edge = if expanded { 2. } else { 7. };
                    let inside = if expanded { 7. } else { 2. };
                    let p = |x: f32, y: f32| rect.center() + egui::vec2(x * sign, -y * sign);
                    title.painter().add(egui::Shape::line(
                        vec![p(inside, edge), p(edge, edge), p(edge, inside)],
                        stroke,
                    ));
                }
                if action.clicked() {
                    ctx.data_mut(|d| d.insert_temp(expand_id, !expanded));
                }
            }
            content(ui)
        });
        if let Some(flag) = self.open {
            // egui only makes the icon clickable. Include the surrounding title
            // bar padding, leaving the glyph and the resize border unchanged.
            if let Some(window) = &response
                && window.response.clicked()
                && let Some(pos) = window.response.interact_pointer_pos()
            {
                let style = ctx.style();
                let margin = style.spacing.window_margin;
                let side = style.spacing.interact_size.y;
                let top_right = window.response.rect.right_top();
                let min = top_right + egui::vec2(-margin.right - side, margin.top);
                if Rect::from_min_size(min, Vec2::splat(side)).contains(pos) {
                    open = false;
                }
            }
            *flag = open;
        }
        if let (Some(response), Some(content)) = (&response, size) {
            memory.last = Some(Geometry {
                viewport,
                scale,
                outer: response.response.rect,
                content,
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
