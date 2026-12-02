use super::*;

pub(super) fn column(grid: Grid, kind: EventType) -> Rect {
    let index = EventType::ALL.iter().position(|v| *v == kind).unwrap();
    let width = grid.rect.width() / 5.;
    Rect::from_min_max(
        pos2(grid.rect.left() + index as f32 * width, grid.rect.top()),
        pos2(
            grid.rect.left() + (index + 1) as f32 * width,
            grid.rect.bottom(),
        ),
    )
}

pub(super) fn kind_at(grid: Grid, pos: Pos2) -> EventType {
    EventType::ALL[(((pos.x - grid.rect.left()) / grid.rect.width() * 5.).floor() as usize).min(4)]
}

pub fn event_rect(grid: Grid, kind: EventType, event: &LineEvent) -> Rect {
    let col = column(grid, kind).shrink2(vec2(4., 0.));
    Rect::from_min_max(
        pos2(col.left(), grid.y(event.end_time.as_f64())),
        pos2(col.right(), grid.y(event.start_time.as_f64())),
    )
}

pub(crate) fn hits(app: &mut Workbench, grid: Grid, pos: Pos2) -> Vec<(EventId, LineEvent)> {
    if !grid.rect.contains(pos) {
        return vec![];
    }
    let kind = kind_at(grid, pos);
    app.event_rows()
        .iter()
        .rev()
        .filter(|(id, event)| {
            id.kind == kind
                && pos.y >= grid.y(event.end_time.as_f64()) - 8.
                && pos.y <= grid.y(event.start_time.as_f64()) + 8.
        })
        .cloned()
        .collect()
}

pub fn pick(app: &mut Workbench, grid: Grid, pos: Pos2) -> Option<(EventId, LineEvent)> {
    hits(app, grid, pos).into_iter().next()
}

pub(crate) fn erase_target(app: &mut Workbench, grid: Grid, pos: Pos2) -> Option<EventId> {
    if !grid.rect.contains(pos) {
        return None;
    }
    let kind = kind_at(grid, pos);
    app.event_rows()
        .iter()
        .rev()
        .filter(|(id, _)| id.kind == kind && id.layer < 4)
        .filter_map(|(id, event)| {
            let rect = event_rect(grid, kind, event).intersect(grid.rect);
            let distance = (rect.top() - pos.y).max(pos.y - rect.bottom()).max(0.);
            (rect.height() >= 0. && distance <= 8.).then_some((*id, distance, rect.height()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.total_cmp(&b.2)))
        .map(|(id, _, _)| id)
}

pub(crate) fn erase_sweep(
    app: &mut Workbench,
    grid: Grid,
    visible: Rect,
    from: Pos2,
    to: Pos2,
) -> Vec<EventId> {
    let bounds = Rect::from_two_pos(from, to);
    let delta = to - from;
    let tracks = EventType::ALL.map(|kind| {
        let clip = column(grid, kind).intersect(visible);
        if !clip.is_positive() || !bounds.intersects(clip) {
            return (kind, None);
        }
        let [a, b] = if delta.x == 0. {
            [from.y, to.y]
        } else {
            [clip.left(), clip.right()]
                .map(|x| from.y + delta.y * ((x - from.x) / delta.x).clamp(0., 1.))
        };
        (
            kind,
            Some((a.min(b).max(clip.top()), a.max(b).min(clip.bottom()))),
        )
    });
    app.event_rows()
        .iter()
        .filter_map(|(id, event)| {
            let (top, bottom) = tracks.iter().find(|(kind, _)| *kind == id.kind)?.1?;
            (id.layer < 4
                && top <= bottom
                && grid.y(event.end_time.as_f64()) <= bottom
                && grid.y(event.start_time.as_f64()) >= top)
                .then_some(*id)
        })
        .collect()
}
