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
    axis: usize,
    content: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let slot = ui.next_auto_id().with("touch-scroll-area");
    if let Some(position) = ui.data_mut(|d| {
        let id = d.get_temp::<Id>(slot)?;
        d.remove_temp::<Position>(id)
    }) {
        area = area.scroll_offset(position.offset);
    }
    // egui 0.38 clamps track clicks to [start, end - handle_length].
    // A nested viewport can have less room than the default handle, which
    // inverts those bounds and panics. Leave room for the handle to move.
    let length = ui.available_size_before_wrap()[axis].max(0.);
    let minimum = ui.spacing().scroll.handle_min_length;
    let compact = length < minimum * 2.;
    if compact {
        ui.spacing_mut().scroll.handle_min_length = length * 0.5;
    }
    let output = area.show(ui, content);
    if compact {
        ui.spacing_mut().scroll.handle_min_length = minimum;
    }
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
        touch_area(self.hscroll(false), ui, content, 1)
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
    // Respect the builder's axes. Only code editors opt into both directions.
    let output = show_area(area.auto_shrink([false, true]), ui, axis, content);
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
        // The track lies outside inner_rect. Without this reservation a
        // surrounding panel intercepts touch drags meant for the scrollbar.
        if let Some(bar) = ui.ctx().read_response(output.id.with(axis))
            && bar.sense.contains(egui::Sense::DRAG)
        {
            reserve(ui, bar.interact_rect);
        }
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

mod combo;
pub(crate) use combo::{TouchCombo, menu, placement};

#[test]
fn dragging_the_edge_of_a_track_shorter_than_the_default_handle_is_safe() {
    use egui::{Event, PointerButton, vec2};
    let ctx = Context::default();
    ctx.set_global_style(crate::theme::style());
    let frame = |events| {
        let mut rect = Rect::NOTHING;
        let mut offset = 0.;
        crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200., 100.))),
                events,
                ..Default::default()
            },
            |ctx| {
                begin_frame(ctx);
                ctx.root_ui(|ui| {
                    ui.set_width(160.);
                    ui.set_height(10.);
                    let out = ScrollArea::vertical()
                        .min_scrolled_height(0.)
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                        )
                        .touch_show_y(ui, |ui| ui.set_min_height(80.));
                    rect = out.inner_rect;
                    offset = out.state.clamped_offset().y;
                    assert_eq!(ui.spacing().scroll.handle_min_length, 12.);
                });
            },
        );
        (rect, offset)
    };
    for _ in 0..4 {
        frame(vec![]);
    }
    let rect = frame(vec![]).0;
    assert_eq!(rect.height(), 10.);
    let start = rect.right_center() + vec2(10., 0.);
    let end = start + vec2(0., 30.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Default::default(),
    };
    frame(vec![Event::PointerMoved(start), button(start, true)]);
    let (_, offset) = frame(vec![Event::PointerMoved(end)]);
    assert!(offset > 0.);
    frame(vec![button(end, false)]);
}
