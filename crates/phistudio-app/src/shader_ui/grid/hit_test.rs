use super::*;

pub(super) fn at(_app: &Workbench, grid: Grid, y: f32) -> Beat {
    grid.beat(y)
}

pub(super) fn interval(grid: Grid, col: Rect, raw: &Value, keyframe: bool) -> Option<Rect> {
    if col.right() < grid.rect.left() || col.left() > grid.rect.right() {
        return None;
    }
    let [start, end] = interval_fields(keyframe);
    let start = Beat::deserialize(&raw[start]).ok()?;
    let end = Beat::deserialize(&raw[end]).ok()?;
    Some(interval_rect(grid, col, [start, end]))
}

pub(super) fn interval_rect(grid: Grid, col: Rect, [start, end]: [Beat; 2]) -> Rect {
    Rect::from_min_max(
        pos2(col.left() + 3., grid.y(end.as_f64())),
        pos2(col.right() - 3., grid.y(start.as_f64())),
    )
}

pub(super) fn rows_for<'a>(app: &'a Workbench, name: Option<&str>) -> &'a [Value] {
    if let Some(name) = name {
        app.shaders
            .selected
            .and_then(|i| app.shaders.source["effects"][i]["vars"][name].as_array())
            .filter(|rows| rows.first().is_some_and(Value::is_object))
            .map(Vec::as_slice)
            .unwrap_or_default()
    } else {
        app.shaders.source["effects"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}
pub(super) fn rows(app: &Workbench) -> &[Value] {
    rows_for(app, app.shaders.animation_track())
}
pub(super) fn row_column(
    app: &Workbench,
    grid: Grid,
    name: Option<&str>,
    index: usize,
    raw: &Value,
) -> Option<Rect> {
    if let Some(name) = name {
        layout::parameter_column(app, grid, name)
    } else {
        Some(layout::column(app, grid, false, layout::lane(raw, index)))
    }
}
// Iterate from front to back so a plain tap can stop at the first hit.
fn hits(app: &Workbench, grid: Grid, pos: Pos2) -> impl Iterator<Item = usize> + '_ {
    let name = app.shaders.animation_track();
    let source = if grid.rect.contains(pos) {
        rows(app)
    } else {
        &[]
    };
    let fixed = name.and_then(|name| layout::parameter_column(app, grid, name));
    source.iter().enumerate().rev().filter_map(move |(i, raw)| {
        let col = if name.is_some() {
            fixed?
        } else {
            layout::column(app, grid, false, layout::lane(raw, i))
        };
        if pos.x < col.left() || pos.x > col.right() {
            return None;
        }
        interval(grid, col, raw, name.is_some())
            .filter(|r| r.expand2(vec2(0., 8.)).contains(pos))
            .map(|_| i)
    })
}

pub(super) fn hit(
    app: &Workbench,
    grid: Grid,
    pos: Pos2,
    preferred: Option<usize>,
) -> Option<usize> {
    let mut candidates = hits(app, grid, pos);
    let front = candidates.next()?;
    if let Some(selected) = preferred
        && selected != front
        && candidates.any(|i| i == selected)
    {
        return Some(selected);
    }
    Some(front)
}

pub(crate) fn selected_hit(app: &Workbench) -> Option<crate::picking::Hit> {
    if let Some(name) = app.shaders.animation_track() {
        Some(crate::picking::Hit::Keyframe {
            effect: app.shaders.selected?,
            parameter: name.to_owned(),
            index: app.shaders.animation.as_ref()?.index,
        })
    } else {
        app.shaders.selected.map(crate::picking::Hit::Shader)
    }
}

pub(crate) fn cycle_hits(app: &Workbench, grid: Grid, pos: Pos2) -> Vec<crate::picking::Hit> {
    hits(app, grid, pos)
        .filter_map(|index| {
            if let Some(name) = app.shaders.animation_track() {
                Some(crate::picking::Hit::Keyframe {
                    effect: app.shaders.selected?,
                    parameter: name.to_owned(),
                    index,
                })
            } else {
                Some(crate::picking::Hit::Shader(index))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_effects_prefer_selection_and_cycle_in_reverse_paint_order() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Hits", 120.).unwrap(),
            None,
        );
        let row = json!({"start":[0,0,1],"end":[2,0,1],"phiStudioEditorX":0.});
        app.shaders.source = json!({"effects":[row,row,{"start":false},row]});
        let grid =
            crate::grid_input::geometry(Rect::from_min_size(Pos2::ZERO, vec2(1000., 800.)), &app);
        let col = layout::column(&app, grid, false, 0.);
        let pos = pos2(col.center().x, grid.y(1.));
        assert_eq!(hits(&app, grid, pos).collect::<Vec<_>>(), [3, 1, 0]);
        assert_eq!(hit(&app, grid, pos, None), Some(3));
        assert_eq!(hit(&app, grid, pos, Some(1)), Some(1));
        assert_eq!(hit(&app, grid, pos, Some(2)), Some(3));
        assert_eq!(hit(&app, grid, pos2(col.left(), pos.y), None), None);
        assert_eq!(hit(&app, grid, pos2(pos.x, grid.y(0.) + 7.), None), Some(3));
        assert_eq!(hit(&app, grid, Pos2::ZERO, None), None);
    }
}
