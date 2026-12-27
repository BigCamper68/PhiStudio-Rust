//! Touch scrolling must win over buttons/text fields for vertical gestures.
//! Register actual viewport/layer geometry; the grid keeps its own gesture path.
use egui::{Context, Id, LayerId, Pos2, Rect, ScrollArea, Ui};

#[derive(Clone, Copy)]
pub struct Zone {
    pub id: Id,
    pub layer: LayerId,
    pub rect: Rect,
    pub max_offset: f32,
    pub axis: usize,
    exclusion: Option<Rect>,
}
fn key() -> Id {
    Id::unique("phistudio-scroll-zones")
}
fn reservations() -> Id {
    Id::unique("interactive-canvas-regions")
}
pub(crate) fn reserve(ui: &Ui, rect: Rect) {
    let layer = ui.layer_id();
    ui.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<(LayerId, Rect)>>(reservations())
            .push((layer, rect))
    });
}
pub fn begin_frame(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(reservations(), Vec::<(LayerId, Rect)>::new()));
    ctx.data_mut(|d| d.insert_temp(key(), Vec::<Zone>::new()));
}
pub fn at(ctx: &Context, pos: Pos2) -> Option<Zone> {
    let layer = ctx.layer_id_at(pos)?;
    if ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<(LayerId, Rect)>>(reservations())
            .iter()
            .any(|(l, r)| *l == layer && r.contains(pos))
    }) {
        return None;
    }
    ctx.data_mut(|d| d.get_temp::<Vec<Zone>>(key()))
        .unwrap_or_default()
        .into_iter()
        .filter(|z| {
            z.layer == layer
                && z.rect.contains(pos)
                && z.exclusion.is_none_or(|rect| !rect.contains(pos))
        })
        .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))
}
pub fn exists(ctx: &Context, zone: Zone, anchor: Pos2) -> bool {
    at(ctx, anchor).is_some_and(|z| z.id == zone.id && z.layer == zone.layer)
}
/// Reserve part of a scroll viewport for a child that handles its own drags.
pub(crate) fn exclude(ctx: &Context, id: Id, rect: Rect) {
    ctx.data_mut(|d| {
        if let Some(zone) = d
            .get_temp_mut_or_default::<Vec<Zone>>(key())
            .iter_mut()
            .find(|zone| zone.id == id)
        {
            zone.exclusion = Some(rect);
        }
    });
}
/// Apply a finger delta to its captured viewport. Synthetic wheel events can
/// escape into an ancestor when a nested list reaches its boundary.
pub fn move_by(ctx: &Context, zone: Zone, delta: f32) -> bool {
    if !delta.is_finite() {
        return false;
    }
    let live = ctx
        .data_mut(|d| d.get_temp::<Vec<Zone>>(key()))
        .unwrap_or_default()
        .into_iter()
        .find(|z| z.id == zone.id && z.layer == zone.layer);
    let Some(live) = live else {
        return false;
    };
    let Some(mut state) = crate::scroll::Position::load(ctx, zone.id) else {
        return false;
    };
    let before = state.offset[live.axis];
    state.offset[live.axis] = (before - delta).clamp(0., live.max_offset);
    let moved = (state.offset[live.axis] - before).abs() > 0.001;
    state.store(ctx, zone.id);
    if moved {
        ctx.request_repaint();
    }
    moved
}
// ScrollArea's offset is read-only. Accumulate all input samples until the
// next layout so that a fling starts from the final position of the drag.
#[derive(Clone, Copy, Default)]
pub(crate) struct Position {
    pub offset: egui::Vec2,
}
impl Position {
    pub fn from_state(state: &egui::scroll_area::State) -> Self {
        Self {
            offset: state.clamped_offset(),
        }
    }

    pub fn load(ctx: &Context, id: Id) -> Option<Self> {
        ctx.data(|d| d.get_temp::<Self>(id)).or_else(|| {
            egui::scroll_area::State::load(ctx, id)
                .as_ref()
                .map(Self::from_state)
        })
    }

    pub fn store(self, ctx: &Context, id: Id) {
        ctx.data_mut(|d| d.insert_temp(id, self));
    }
}

// The builder exposes its resolved id only after show. Remember it at the
// parent UI slot to apply queued offsets before laying out the children.
fn show_area<R>(
    mut area: ScrollArea,
    ui: &mut Ui,
    content: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let slot = ui.next_auto_id().with("touch-scroll-area");
    if let Some(position) = ui.data_mut(|d| {
        let id = d.get_temp::<Id>(slot)?;
        d.remove_temp::<Position>(id)
    }) {
        area = area.scroll_offset(position.offset);
    }
    let parent_clip = ui.clip_rect();
    let output = area.show(ui, |ui| {
        // Leave room for strokes that straddle the scroll viewport edge.
        ui.set_clip_rect(ui.clip_rect().expand(2.).intersect(parent_clip));
        content(ui)
    });
    ui.data_mut(|d| d.insert_temp(slot, output.id));
    output
}

pub trait TouchScroll {
    fn touch_show_y<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R>;
    fn touch_show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R>;
    fn touch_show_x<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R>;
}
impl TouchScroll for ScrollArea {
    fn touch_show_y<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R> {
        let layer = ui.layer_id();
        let output = show_area(self.hscroll(false).auto_shrink([false, true]), ui, content);
        register(ui, layer, &output, 1);
        output
    }
    fn touch_show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R> {
        touch_area(self, ui, content, 1)
    }
    fn touch_show_x<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R> {
        touch_area(self, ui, content, 0)
    }
}
fn touch_area<R>(
    area: ScrollArea,
    ui: &mut Ui,
    content: impl FnOnce(&mut Ui) -> R,
    axis: usize,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let layer = ui.layer_id();
    // Non-scrollable X in egui 0.21 expands to its widest child even with
    // max_width. A bounded viewport keeps oversized fields reachable.
    let output = show_area(area.hscroll(true).auto_shrink([false, true]), ui, content);
    register(ui, layer, &output, axis);
    output
}
fn register<R>(
    ui: &Ui,
    layer: LayerId,
    output: &egui::scroll_area::ScrollAreaOutput<R>,
    axis: usize,
) {
    if output.content_size[axis] > output.inner_rect.size()[axis] + 0.5 {
        let zone = Zone {
            id: output.id,
            layer,
            rect: output.inner_rect.intersect(ui.clip_rect()),
            max_offset: (output.content_size[axis] - output.inner_rect.size()[axis]).max(0.),
            axis,
            exclusion: None,
        };
        ui.ctx()
            .data_mut(|d| d.get_temp_mut_or_default::<Vec<Zone>>(key()).push(zone));
    }
}

pub trait TouchCombo: Sized {
    fn touch_show_ui<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        self.touch_show_list(ui, 0., content)
    }

    /// Set a minimum width for the popup without widening the closed field.
    fn touch_show_list<R>(
        self,
        ui: &mut Ui,
        min_width: f32,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>>;
}
impl TouchCombo for egui::ComboBox<'_> {
    fn touch_show_list<R>(
        self,
        ui: &mut Ui,
        min_width: f32,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        let screen = ui.ctx().viewport_rect().height();
        let height = (screen - 96.)
            .clamp(120., 360.)
            .min((screen - 28.).max(36.));
        let previous = ui.spacing().combo_height;
        ui.spacing_mut().combo_height = height;
        let response = self
            .wrap_mode(ui.style().wrap_mode.unwrap_or(egui::TextWrapMode::Extend))
            .show_ui(ui, |ui| {
                if min_width > 0. {
                    ui.set_min_width(
                        min_width.min((ui.ctx().viewport_rect().width() - 24.).max(1.)),
                    );
                }
                ScrollArea::vertical()
                    .id_salt("combo-touch-list")
                    .min_scrolled_height(0.)
                    .max_height(height)
                    .touch_show(ui, content)
                    .inner
            });
        ui.spacing_mut().combo_height = previous;
        response
    }
}
