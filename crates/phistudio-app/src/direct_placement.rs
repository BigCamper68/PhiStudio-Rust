//! Project the existing note tools onto a judge line inside workspace Preview.
mod paint;
#[cfg(test)]
mod tests;

use crate::{
    advanced_ui::RightMode,
    grid_input::{self, Grid},
    i18n::tr,
    scroll::TouchScroll as _,
    theme::rows,
    workbench::Workbench,
};
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use phistudio_core::Beat;
use phistudio_prpr::{PlacementFlow, PlacementLine, Preview};

#[derive(Default)]
pub(crate) struct State {
    pub enabled: bool,
    previous_mode: RightMode,
    choosing: bool,
    choices: Vec<PlacementLine>,
    reset_choices_scroll: bool,
    lines: Vec<PlacementLine>,
    clock: Option<((u64, u64, usize), PlacementFlow)>,
    plane: Option<Plane>,
    echo_sources: Vec<usize>,
    echoes: std::collections::BTreeMap<usize, [f32; 2]>,
}

#[derive(Clone, Copy)]
struct Plane {
    origin: Pos2,
    along: Vec2,
    down: Vec2,
    x_scale: f32,
    distance_scale: f32,
}

impl State {
    pub(crate) fn editing(&self) -> bool {
        self.enabled && !self.choosing
    }

    pub(crate) fn choosing_line(&self) -> bool {
        self.enabled && self.choosing
    }
}

impl Plane {
    fn new(line: PlacementLine, rect: Rect) -> Self {
        let (sin, cos) = line.rotation.to_radians().sin_cos();
        let flip = if line.mirrored { -1. } else { 1. };
        Self {
            origin: rect.min
                + vec2(
                    line.center[0] * rect.width(),
                    line.center[1] * rect.height(),
                ),
            along: vec2(cos, sin) * flip,
            down: vec2(-sin, cos),
            x_scale: rect.width() / 1350.,
            distance_scale: rect.height() / 2.,
        }
    }

    fn local(self, point: Pos2) -> Pos2 {
        let delta = point - self.origin;
        pos2(delta.dot(self.along), delta.dot(self.down))
    }

    fn screen(self, point: Pos2) -> Pos2 {
        self.origin + self.along * point.x + self.down * point.y
    }

    fn local_bounds(self, rect: Rect) -> Rect {
        Rect::from_points(&[
            self.local(rect.left_top()),
            self.local(rect.left_bottom()),
            self.local(rect.right_top()),
            self.local(rect.right_bottom()),
        ])
    }

    fn grid(self, app: &Workbench, rect: Rect) -> Grid {
        Grid {
            rect: self.local_bounds(rect),
            event_rect: Rect::NOTHING,
            beat: app.transport.beat,
            zoom: app.timeline.zoom,
            division: if app.options.snap_time {
                app.timeline.division
            } else {
                1920
            },
            lanes: app.timeline.lanes,
            snap_x_enabled: app.options.snap_x,
            scroll_speed: app.options.scroll_speed,
            note_width: (rect.width() * 0.118 * app.options.preview_note_scale).max(10.),
            camera_x: 0.,
            placement: Some(self.x_scale),
        }
    }
}

impl Workbench {
    pub(crate) fn direct_placement_controls(&mut self, ui: &mut egui::Ui) {
        let enabled = self.preview.placement.enabled;
        if ui
            .add_sized(
                [ui.available_width(), 32.],
                egui::Button::selectable(
                    enabled,
                    (tr("Direct note placement"), egui::Atom::grow()),
                )
                .truncate(),
            )
            .clicked()
        {
            if enabled {
                self.close_direct_placement();
            } else {
                self.open_direct_placement();
            }
        }
        if !self.preview.placement.enabled {
            return;
        }
        if self.preview.placement.choosing {
            if self
                .preview
                .placement
                .lines
                .iter()
                .any(|line| line.id == self.line)
                && rows::row(ui, "Current line").clicked()
            {
                self.select_placement_line(self.line);
            }
            ui.small(tr("Choose a judge line in Preview"));
        } else if rows::row(ui, "Choose a judge line").clicked() {
            self.timeline.cancel_gesture();
            self.select(None);
            self.preview.placement.choosing = true;
        }
        let choices = &self.preview.placement.choices;
        if choices.len() > 1 {
            ui.label(
                egui::RichText::new(crate::i18n::format(
                    "Matching lines ({0})",
                    &[choices.len().to_string()],
                ))
                .strong(),
            );
            let reveal = std::mem::take(&mut self.preview.placement.reset_choices_scroll);
            let mut selected = None;
            let list = egui::Frame::new()
                .stroke(egui::Stroke::new(1_f32, crate::theme::border()))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    // The sidebar can scroll past these controls. Never shrink the
                    // nested list to the space left below the heading.
                    let row_height = ui.spacing().interact_size.y;
                    let gap = ui.spacing().item_spacing.y;
                    let height = |rows: usize| rows as f32 * (row_height + gap) - gap;
                    let rows = if choices.len() >= 3 && ui.available_height() >= height(3) {
                        3
                    } else {
                        2
                    };
                    ui.set_height(height(rows));
                    let mut scroll = egui::ScrollArea::vertical()
                        .id_salt("placement-line-choices")
                        .scroll_bar_visibility(if choices.len() > rows {
                            egui::scroll_area::ScrollBarVisibility::AlwaysVisible
                        } else {
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                        });
                    if reveal {
                        scroll = scroll.vertical_scroll_offset(0.);
                    }
                    scroll.touch_show_y(ui, |ui| {
                        for line in choices {
                            if ui
                                .add_sized(
                                    [ui.available_width(), row_height],
                                    egui::Button::new(format!(
                                        "L{} · {:.0}%",
                                        line.id,
                                        line.alpha * 100.
                                    )),
                                )
                                .clicked()
                            {
                                selected = Some(line.id);
                            }
                        }
                    });
                });
            if reveal {
                ui.scroll_to_rect_animation(
                    list.response.rect,
                    None,
                    egui::style::ScrollAnimation::none(),
                );
            }
            if let Some(id) = selected {
                self.select_placement_line(id);
            }
        }
    }

    fn open_direct_placement(&mut self) {
        if !self.preview.in_workspace || self.guard_inspector(Self::open_direct_placement) {
            return;
        }
        self.cancel_plugin_input();
        self.preview.cancel_gesture();
        self.timeline.cancel_gesture();
        self.transport.playing = false;
        self.transport.scrubbing = false;
        self.preview.pick = None;
        self.finish_noise_note_pick(None);
        self.preview.placement = State {
            enabled: true,
            choosing: true,
            previous_mode: std::mem::replace(&mut self.advanced.right_mode, RightMode::Events),
            ..Default::default()
        };
        self.select(None);
        self.tools.scope = crate::toolkit::Scope::Notes;
    }

    pub(crate) fn close_direct_placement(&mut self) {
        if self.preview.placement.enabled {
            self.advanced.right_mode = std::mem::take(&mut self.preview.placement).previous_mode;
            self.timeline.cancel_gesture();
            self.timeline.hover = None;
            self.multi_line.base = None;
            self.preview.cancel_gesture();
        }
    }

    fn select_placement_line(&mut self, line: usize) {
        self.preview.cancel_gesture();
        self.timeline.cancel_gesture();
        self.line = line;
        self.select(None);
        self.tools.scope = crate::toolkit::Scope::Notes;
        self.preview.placement.choices.clear();
        self.preview.placement.choosing = false;
        self.preview.placement.clock = None;
        self.preview.placement.plane = None;
        self.preview.placement.echo_sources.clear();
        self.preview.placement.echoes.clear();
        self.transport.playing = false;
    }

    pub(crate) fn pick_direct_placement_line(&mut self, point: Pos2, rect: Rect) {
        let mut hits: Vec<_> = self
            .preview
            .placement
            .lines
            .iter()
            .copied()
            .filter(|&line| {
                let local = Plane::new(line, rect).local(point);
                local.x.abs() <= (line.half_width * rect.width()).max(14.) && local.y.abs() <= 14.
            })
            .collect();
        hits.sort_by(|a, b| b.alpha.total_cmp(&a.alpha).then(a.id.cmp(&b.id)));
        if let [line] = hits.as_slice() {
            self.select_placement_line(line.id);
        } else {
            self.preview.placement.choices = hits;
            self.preview.placement.reset_choices_scroll = true;
        }
    }

    pub(crate) fn update_direct_placement(&mut self, preview: &mut Preview) {
        let state = &mut self.preview.placement;
        if !state.enabled || self.render_error.is_some() {
            return;
        }
        state.lines.clear();
        if state.choosing {
            state.lines.extend(preview.placement_lines());
        } else {
            state.lines.extend(preview.placement_line(self.line));
        }
        let key = (self.session, self.editor.revision(), self.line);
        if !state.choosing && state.lines.is_empty() {
            state.choosing = true;
        }
        if !state.choosing && state.clock.as_ref().is_none_or(|(old, _)| *old != key) {
            state.clock = preview.placement_flow(self.line).map(|flow| (key, flow));
            state.echo_sources.clear();
        }
        state.echoes.clear();
        if !state.choosing {
            preview.placement_echoes(self.line, &state.echo_sources, &mut state.echoes);
        }
    }

    pub(crate) fn direct_placement_view(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        input: bool,
        canceled: bool,
    ) {
        if !rect.is_positive() || self.render_error.is_some() {
            self.timeline.cancel_gesture();
            return;
        }
        if !input || self.modal_open() {
            self.timeline.cancel_gesture();
        }
        if !self.timeline.input.is_scrubbing() {
            self.preview.placement.plane = self
                .preview
                .placement
                .lines
                .iter()
                .find(|line| line.id == self.line)
                .map(|&line| Plane::new(line, rect))
                .filter(|plane| {
                    plane.origin.x.is_finite()
                        && plane.origin.y.is_finite()
                        && plane.along.is_finite()
                });
        }
        let Some(plane) = self.preview.placement.plane else {
            return;
        };
        if self
            .preview
            .placement
            .clock
            .as_ref()
            .is_none_or(|(key, _)| *key != (self.session, self.editor.revision(), self.line))
        {
            return;
        }
        let grid = plane.grid(self, rect);
        if input && !self.modal_open() {
            let (mut events, hover) = ui.input(|i| (i.events.clone(), i.pointer.hover_pos()));
            for event in &mut events {
                match event {
                    egui::Event::Touch { pos, .. }
                    | egui::Event::PointerButton { pos, .. }
                    | egui::Event::PointerMoved(pos) => *pos = plane.local(*pos),
                    _ => {}
                }
            }
            self.timeline.hover = hover.map(|point| plane.local(point));
            grid_input::handle(
                self,
                &events,
                grid,
                grid.rect,
                |local| {
                    let point = plane.screen(local);
                    rect.contains(point) && ui.ctx().layer_id_at(point) == Some(ui.layer_id())
                },
                canceled,
            );
        }
        if self.preview.placement.enabled {
            paint::draw(self, ui.painter_at(rect), plane, plane.grid(self, rect));
        }
    }

    pub(crate) fn note_grid_raw_beat(&self, grid: Grid, y: f32, above: Option<bool>) -> f64 {
        let (Some(plane), Some((_, flow))) =
            (self.preview.placement.plane, &self.preview.placement.clock)
        else {
            return grid.raw_beat(y);
        };
        if grid.placement.is_none() {
            return grid.raw_beat(y);
        }
        let distance = match above {
            Some(true) => -y,
            Some(false) => y,
            None => y.abs(),
        };
        if distance <= 0. {
            return grid.beat;
        }
        let tempo = self.editor.document().tempo();
        let current = flow.distance(tempo.seconds_at(grid.beat));
        tempo.beat_at(flow.seconds(current + f64::from(distance / plane.distance_scale)))
    }

    pub(crate) fn note_grid_beat(&self, grid: Grid, y: f32, above: Option<bool>) -> Beat {
        Beat::from_grid(
            self.note_grid_raw_beat(grid, y, above).max(0.),
            grid.division,
        )
        .unwrap_or(Beat::ZERO)
    }

    pub(crate) fn note_grid_y(&self, grid: Grid, beat: f64, above: bool) -> f32 {
        if grid.placement.is_none() {
            return grid.y(beat);
        }
        let distance = self.placement_distance(grid, beat).max(0.);
        if above { -distance } else { distance }
    }

    // Grid spacing needs the signed position of the previous whole beat,
    // even after notes at that beat have reached the judgment line.
    fn placement_distance(&self, grid: Grid, beat: f64) -> f32 {
        let (Some(plane), Some((_, flow))) =
            (self.preview.placement.plane, &self.preview.placement.clock)
        else {
            return -grid.y(beat);
        };
        let tempo = self.editor.document().tempo();
        let distance =
            flow.distance(tempo.seconds_at(beat)) - flow.distance(tempo.seconds_at(grid.beat));
        distance as f32 * plane.distance_scale
    }

    pub(crate) fn direct_paste_beat(&self) -> Option<Beat> {
        let state = &self.preview.placement;
        let (Some(plane), Some(hover)) = (state.plane, self.timeline.hover) else {
            return None;
        };
        let rect = self.preview.rect;
        (state.editing() && rect.contains(plane.screen(hover)))
            .then(|| self.note_grid_beat(plane.grid(self, rect), hover.y, None))
    }

    pub(crate) fn note_grid_range(&self, grid: Grid, rect: Rect) -> [f64; 2] {
        if grid.placement.is_none() {
            return [grid.raw_beat(rect.bottom()), grid.raw_beat(rect.top())];
        }
        let a = rect.top().abs();
        let b = rect.bottom().abs();
        [
            self.note_grid_raw_beat(
                grid,
                if rect.top() <= 0. && rect.bottom() >= 0. {
                    0.
                } else {
                    a.min(b)
                },
                None,
            ),
            self.note_grid_raw_beat(grid, a.max(b), None),
        ]
    }
}
