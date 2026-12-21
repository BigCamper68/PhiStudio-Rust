use super::*;

pub(crate) fn paint(app: &Workbench, painter: &egui::Painter, grid: Grid) {
    for keys in [false, true] {
        let surface = if keys {
            grid.events()
        } else {
            Grid {
                event_rect: grid.rect,
                ..grid
            }
        };
        let p = painter.with_clip_rect(surface.rect);
        if keys {
            for (index, parameter) in app.shaders.parameters.iter().enumerate() {
                let col = layout::column(app, surface, true, index as f64);
                heading(painter, surface, col, &parameter.name, index == 0, true);
            }
            for parameter in &app.shaders.parameters {
                paint_rows(app, &p, surface, Some(&parameter.name));
            }
        } else {
            let offset = app.shaders.offsets[0];
            let first = offset.floor();
            let count = (surface.rect.width() / layout::EFFECT_WIDTH).ceil() as usize + 2;
            for n in 0..count {
                let i = first + n as f64;
                let col = layout::column(app, surface, false, i);
                if app.options.minor_grid {
                    p.line_segment(
                        [col.center_top(), col.center_bottom()],
                        Stroke::new(0.5_f32, raised()),
                    );
                }
                heading(
                    painter,
                    surface,
                    col,
                    &format!("X {:.0}", i + 1.),
                    n == 0,
                    false,
                );
            }
            paint_rows(app, &p, surface, None);
            if let Some(error) = &app.shaders.error {
                p.text(
                    surface.rect.left_top() + vec2(6., 6.),
                    Align2::LEFT_TOP,
                    crate::i18n::tr(error),
                    FontId::proportional(12.),
                    flick(),
                );
            }
        }
    }
}
fn heading(p: &egui::Painter, grid: Grid, col: Rect, label: &str, first: bool, keys: bool) {
    let q = p.with_clip_rect(grid.rect.intersect(p.clip_rect()));
    if first {
        q.line_segment(
            [col.left_top(), col.left_bottom()],
            Stroke::new(1_f32, border()),
        );
    }
    q.line_segment(
        [col.right_top(), col.right_bottom()],
        Stroke::new(1_f32, border()),
    );
    let header = Rect::from_min_max(pos2(col.left(), col.top() - 20.), col.right_top());
    let clip = Rect::from_min_max(pos2(grid.rect.left(), header.top()), grid.rect.right_top());
    p.with_clip_rect(header.intersect(clip).intersect(p.clip_rect()))
        .text(
            pos2(col.center().x, col.top() - 11.),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if keys { 11. } else { 10. }),
            if keys { accent() } else { muted() },
        );
}
fn paint_rows(app: &Workbench, p: &egui::Painter, grid: Grid, name: Option<&str>) {
    let keys = name.is_some();
    let fixed = if let Some(name) = name {
        let Some(col) =
            layout::parameter_column(app, grid, name).filter(|col| col.intersects(grid.rect))
        else {
            return;
        };
        Some(col)
    } else {
        None
    };
    for (index, row) in view::Rows::new(app, name).iter() {
        let raw = row.as_ref();
        if let Some(Gesture::Shader(d)) = &app.timeline.drag
            && let ShaderGesture::Erase {
                ids,
                keys: erase_keys,
                ..
            } = &**d
            && *erase_keys == keys
            && ids.contains(&Item::new(name, index))
        {
            continue;
        }
        let col =
            fixed.unwrap_or_else(|| layout::column(app, grid, false, layout::lane(raw, index)));
        let Some(r) = interval(grid, col, raw, keys) else {
            continue;
        };
        if !r.intersects(grid.rect) {
            continue;
        }
        let selected = (!app.shaders.selection.is_empty()
            && app.shaders.selection.contains(&Item::new(name, index)))
            || if keys {
                app.shaders
                    .animation
                    .as_ref()
                    .is_some_and(|a| Some(a.name.as_str()) == name && a.index == index)
            } else {
                app.shaders.selected == Some(index)
            };
        crate::story_grid::paint_block_shape(p, grid.rect, r, selected, accent(), |p| {
            if keys {
                let mut event = StoryEvent::new(StoryKind::ScaleX, Beat::ZERO, Beat::ONE);
                event.start = raw["start"].clone();
                event.end = raw["end"].clone();
                event.easing_type = raw["easingType"].as_i64().unwrap_or(1) as i32;
                event.easing_left = raw["easingLeft"].as_f64().unwrap_or(0.);
                event.easing_right = raw["easingRight"].as_f64().unwrap_or(1.);
                crate::story_grid::paint_curve(p, r, &event, accent(), None);
            }
        });
        let q = p.with_clip_rect(r.intersect(grid.rect));
        if keys {
            crate::event_grid::paint_interval_labels(
                &q,
                r,
                &raw["start"].to_string(),
                &raw["end"].to_string(),
            );
        } else if r.height() > 12. {
            q.text(
                r.left_bottom() + vec2(3., -3.),
                Align2::LEFT_BOTTOM,
                format!("#{}", index + 1),
                FontId::monospace(10.),
                text(),
            );
        }
    }
    if let Some(Gesture::Shader(d)) = &app.timeline.drag
        && let ShaderGesture::Box {
            origin,
            current,
            keys: box_keys,
            ..
        } = &**d
        && *box_keys == keys
    {
        p.rect_stroke(
            Rect::from_two_pos(*origin, *current),
            0.,
            Stroke::new(1_f32, accent()),
        );
    }
    if let Some(Gesture::Shader(d)) = &app.timeline.drag
        && let ShaderGesture::Erase { last, .. } = &**d
        && app.shaders.animation_track() == name
    {
        p.circle_stroke(*last, 14., Stroke::new(1_f32, flick()));
    }
}
