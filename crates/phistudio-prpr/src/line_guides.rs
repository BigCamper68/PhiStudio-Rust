//! Editor line IDs at the native judge line origins.
use macroquad::prelude::*;
use prpr::{
    core::{Chart, Matrix, Resource},
    parse::RPE_WIDTH,
    ui::Ui,
};
use std::{collections::HashMap, fmt::Write};

pub(super) const ACTIVE_COLOR: Color = Color::new(91. / 255., 211. / 255., 172. / 255., 1.);
const MERGE_RADIUS: f32 = 10. * 2. / RPE_WIDTH;
const ANGLE_TOLERANCE: f64 = 0.01;
const ANGLE_CELLS: i32 = (360. / ANGLE_TOLERANCE) as i32;
const MAX_LABEL_WIDTH: f32 = 1.8;
const LABEL_Y: f32 = 0.008;
const LABEL_CELL_SIZE: f32 = 0.125;

struct Guide {
    id: usize,
    center: Vec2,
    angle: f64,
}

struct Group {
    anchor: Guide,
    ids: Vec<usize>,
}

#[derive(Default)]
struct LabelSpace {
    cells: HashMap<(i32, i32), Vec<Rect>>,
}

impl LabelSpace {
    fn place(&mut self, bounds: Rect, screen: Rect, tangent: Vec2, step: f32) -> f32 {
        if self.reserve(bounds) {
            return 0.;
        }
        // Move crossing captions along their own lines and keep the first caption in place.
        for offset in [-step, step, -2. * step, 2. * step, -3. * step, 3. * step] {
            let shift = tangent * offset;
            let shifted = Rect::new(bounds.x + shift.x, bounds.y + shift.y, bounds.w, bounds.h);
            if screen.contains(vec2(shifted.left(), shifted.top()))
                && screen.contains(vec2(shifted.right(), shifted.bottom()))
                && self.reserve(shifted)
            {
                return offset;
            }
        }
        0.
    }

    fn reserve(&mut self, bounds: Rect) -> bool {
        let cell = |value: f32| (value / LABEL_CELL_SIZE).floor() as i32;
        let columns = cell(bounds.left())..=cell(bounds.right());
        let rows = cell(bounds.top())..=cell(bounds.bottom());
        let keys = || {
            columns
                .clone()
                .flat_map(|x| rows.clone().map(move |y| (x, y)))
        };
        if keys().any(|key| {
            self.cells
                .get(&key)
                .is_some_and(|placed| placed.iter().any(|rect| rect.overlaps(&bounds)))
        }) {
            return false;
        }
        for key in keys() {
            self.cells.entry(key).or_default().push(bounds);
        }
        true
    }
}

fn group_guides(guides: impl IntoIterator<Item = Guide>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut cells: HashMap<_, Vec<usize>> = HashMap::new();
    for mut guide in guides {
        if !guide.center.is_finite() || !guide.angle.is_finite() {
            continue;
        }
        guide.angle = guide.angle.rem_euclid(360.);
        let x = (guide.center.x / MERGE_RADIUS).floor() as i32;
        let y = (guide.center.y / MERGE_RADIUS).floor() as i32;
        let angle = (guide.angle / ANGLE_TOLERANCE).floor() as i32;
        let mut first = groups.len();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for da in -1..=1 {
                    let cell = (
                        x.saturating_add(dx),
                        y.saturating_add(dy),
                        (angle + da).rem_euclid(ANGLE_CELLS),
                    );
                    if let Some(indices) = cells.get(&cell) {
                        for &index in indices {
                            let anchor = &groups[index].anchor;
                            let angle_delta = (guide.angle - anchor.angle).abs();
                            if index < first
                                && angle_delta.min(360. - angle_delta) < ANGLE_TOLERANCE
                                && guide.center.distance_squared(anchor.center)
                                    < MERGE_RADIUS * MERGE_RADIUS
                            {
                                first = index;
                            }
                        }
                    }
                }
            }
        }
        if let Some(group) = groups.get_mut(first) {
            group.ids.push(guide.id);
        } else {
            cells
                .entry((x, y, angle.rem_euclid(ANGLE_CELLS)))
                .or_default()
                .push(first);
            let id = guide.id;
            groups.push(Group {
                anchor: guide,
                ids: vec![id],
            });
        }
    }
    groups
}

fn label(ids: &mut [usize], parent: impl Fn(usize) -> Option<usize>) -> String {
    ids.sort_unstable();
    let mut ids = ids.iter().copied().peekable();
    let mut text = String::new();
    while let Some(first) = ids.next() {
        if !text.is_empty() {
            text.push_str(", ");
        }
        let _ = write!(text, "{first}");
        if let Some(parent) = parent(first) {
            let _ = write!(text, "({parent})");
            continue;
        }
        let mut last = first;
        while let Some(&next) = ids.peek() {
            if next != last + 1 || parent(next).is_some() {
                break;
            }
            last = next;
            ids.next();
        }
        if last != first {
            let _ = write!(text, "–{last}");
        }
    }
    text
}

pub(super) fn draw(
    chart: &Chart,
    resource: &Resource,
    ui: &mut Ui,
    source_lines: usize,
    active_line: Option<usize>,
) {
    let flip = if resource.config.flip_x() { -1. } else { 1. };
    let guides = chart.order.iter().copied().filter_map(|id| {
        // Anchor helper lines have no corresponding ID in the editor.
        if id >= source_lines {
            return None;
        }
        let line = &chart.lines[id];
        let center = line.fetch_pos(resource, &chart.lines);
        Some(Guide {
            id,
            center: vec2(flip * center.x, -center.y),
            angle: f64::from(-flip * line.fetch_rot(&chart.lines)),
        })
    });
    let mut groups = group_guides(guides);
    let mut space = LabelSpace::default();
    if let Some(id) = active_line
        && let Some(index) = groups.iter().position(|group| group.ids.contains(&id))
    {
        draw_group(ui, chart, groups.remove(index), true, &mut space);
    }
    for group in groups {
        draw_group(ui, chart, group, false, &mut space);
    }
}

fn draw_group(ui: &mut Ui, chart: &Chart, mut group: Group, active: bool, space: &mut LabelSpace) {
    let screen = ui.screen_rect();
    let Guide { center, angle, .. } = group.anchor;
    let (sin, cos) = (angle.to_radians() as f32).sin_cos();
    // Include both the caption and arrow in the rotated bounds near the viewport edges.
    let horizontal = cos.abs() * MAX_LABEL_WIDTH / 2. + sin.abs() * 0.05;
    let vertical = sin.abs() * MAX_LABEL_WIDTH / 2. + cos.abs() * 0.05;
    if center.x.abs() > screen.w / 2. + horizontal || center.y.abs() > screen.h / 2. + vertical {
        return;
    }
    let text = label(&mut group.ids, |id| chart.lines[id].parent);
    ui.with(
        Matrix::new(cos, -sin, center.x, sin, cos, center.y, 0., 0., 1.),
        |ui| {
            let color = if active { ACTIVE_COLOR } else { WHITE };
            let mut caption = ui
                .text(text)
                .pos(0., LABEL_Y)
                .anchor(0.5, 0.)
                .size(0.55)
                .max_width(MAX_LABEL_WIDTH)
                .color(color);
            let local = caption.measure();
            let top = if active { -0.037 } else { local.top() };
            let half_size = vec2(local.w / 2. + 0.004, (local.bottom() - top) / 2. + 0.004);
            let normal = vec2(-sin, cos);
            let tangent = vec2(cos, sin);
            let extent = tangent.abs() * half_size.x + normal.abs() * half_size.y;
            let midpoint = center + normal * ((top + local.bottom()) / 2.);
            let bounds = Rect::new(
                midpoint.x - extent.x,
                midpoint.y - extent.y,
                extent.x * 2.,
                extent.y * 2.,
            );
            if !screen.overlaps(&bounds) {
                return;
            }
            let step = (half_size.x + 0.025).max(0.08);
            let offset = space.place(bounds, screen, tangent, step);
            caption.pos(offset, LABEL_Y).draw();
            if active {
                ui.apply(|_| {
                    draw_triangle(
                        vec2(0., -0.037),
                        vec2(-0.016, -0.013),
                        vec2(0.016, -0.013),
                        color,
                    );
                });
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide(id: usize, x: f32, y: f32, angle: f64) -> Guide {
        Guide {
            id,
            center: vec2(x, y) * MERGE_RADIUS,
            angle,
        }
    }

    #[test]
    fn merges_the_first_nearby_anchor_with_the_same_direction() {
        let groups = group_guides([
            guide(4, -0.9, 0., 359.999),
            guide(2, 0.9, 0., 0.001),
            guide(3, 0., 0., 0.),
            guide(1, -0.9, 0., 180.),
            guide(0, -0.9, 0., 0.02),
            guide(5, -0.9, 1., 0.),
        ]);
        let ids: Vec<_> = groups.into_iter().map(|group| group.ids).collect();
        assert_eq!(ids, [vec![4, 3], vec![2], vec![1], vec![0], vec![5]]);
    }

    #[test]
    fn dense_stack_formats_as_one_range() {
        let mut groups = group_guides((0..4000).rev().map(|id| guide(id, 0., 0., 0.)));
        assert_eq!(groups.len(), 1);
        assert_eq!(label(&mut groups[0].ids, |_| None), "0–3999");
    }

    #[test]
    fn labels_keep_parent_ids_and_gaps() {
        assert_eq!(
            label(&mut [9, 2, 0, 3, 1, 4, 5], |id| (id == 2).then_some(0)),
            "0–1, 2(0), 3–5, 9"
        );
    }

    #[test]
    fn crossing_captions_move_along_the_line_and_stay_inside_the_preview() {
        let screen = Rect::new(-1., -0.5, 2., 1.);
        let bounds = Rect::new(-0.02, -0.49, 0.04, 0.04);
        let mut space = LabelSpace::default();
        assert_eq!(space.place(bounds, screen, Vec2::X, 0.08), 0.);
        assert_eq!(space.place(bounds, screen, Vec2::Y, 0.08), 0.08);
    }
}
