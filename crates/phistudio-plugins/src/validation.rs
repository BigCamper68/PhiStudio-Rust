use phistudio_sdk::{DrawLayer, DrawPrimitive, DrawSpace, TreeNode, Widget, valid_id};
use std::collections::BTreeSet;

pub fn translations(
    locales: &std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
) -> Result<(), String> {
    if locales.len() > 32
        || locales.iter().any(|(code, entries)| {
            code.is_empty()
                || code.len() > 32
                || !code.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                || entries.len() > 1024
                || entries.iter().any(|(key, value)| {
                    key.trim().is_empty()
                        || key.len() > 512
                        || value.trim().is_empty()
                        || value.len() > 1024
                        || value.chars().any(char::is_control)
                })
        })
    {
        return Err("Invalid plugin translation catalogue".into());
    }
    Ok(())
}

pub fn widgets(widgets: &[Widget]) -> Result<(), String> {
    fn walk(
        widgets: &[Widget],
        depth: usize,
        count: &mut usize,
        ids: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        if depth > 32 {
            return Err("Widget tree exceeds 32 levels".into());
        }
        for widget in widgets {
            *count += 1;
            if *count > 2048 {
                return Err("Panel exceeds 2048 widgets".into());
            }
            let id = match widget {
                Widget::ActionRow { children } => {
                    if !(1..=2).contains(&children.len())
                        || children.iter().any(|w| !matches!(w, Widget::Button { .. }))
                    {
                        return Err("An action row requires one or two buttons".into());
                    }
                    walk(children, depth + 1, count, ids)?;
                    None
                }
                Widget::Row { children } | Widget::Column { children } => {
                    walk(children, depth + 1, count, ids)?;
                    None
                }
                Widget::Group { id, children, .. } => {
                    walk(children, depth + 1, count, ids)?;
                    Some(id)
                }
                Widget::Curve { id, points } => {
                    if !(2..=128).contains(&points.len())
                        || points.iter().flatten().any(|v| !(0.0..=1.0).contains(v))
                        || points.windows(2).any(|p| p[0][0] > p[1][0])
                    {
                        return Err("Expected 2–128 ordered normalized points".into());
                    }
                    Some(id)
                }
                Widget::Gradient { id, colors } => {
                    if !(2..=16).contains(&colors.len()) {
                        return Err("Expected 2–16 gradient colors".into());
                    }
                    Some(id)
                }
                Widget::Label { .. } => None,
                Widget::InteractiveCanvas {
                    id,
                    height,
                    fps,
                    transform,
                    layers: content,
                } => {
                    if !(16.0..=2048.).contains(height) || *fps > 60 || !transform.valid() {
                        return Err("Invalid interactive canvas viewport or frame rate".into());
                    }
                    layers(content, false)?;
                    Some(id)
                }
                Widget::Canvas {
                    height,
                    layers: content,
                } => {
                    if !height.is_finite() || !(16. ..=1024.).contains(height) {
                        return Err("Canvas height must be between 16 and 1024 points".into());
                    }
                    layers(content, false)?;
                    None
                }
                Widget::Button { id, .. } | Widget::Bool { id, .. } | Widget::Text { id, .. } => {
                    Some(id)
                }
                Widget::Password { id, value, .. } => {
                    if value.0.len() > 16 * 1024 {
                        return Err("Secret input exceeds 16 KiB".into());
                    }
                    Some(id)
                }
                Widget::Tabs { id, selected, tabs } => {
                    let mut tab_ids = BTreeSet::new();
                    if tabs.is_empty() || tabs.len() > 32 || !tabs.iter().any(|t| &t.id == selected)
                    {
                        return Err("Tabs require 1–32 pages and a valid selected page".into());
                    }
                    for tab in tabs {
                        if !valid_id(&tab.id) || !tab_ids.insert(&tab.id) || tab.title.len() > 2048
                        {
                            return Err("Tab IDs must be valid and unique".into());
                        }
                        walk(&tab.children, depth + 1, count, ids)?;
                    }
                    Some(id)
                }
                Widget::Table {
                    id,
                    columns,
                    rows,
                    selected,
                    height,
                } => {
                    let mut row_ids = BTreeSet::new();
                    if columns.is_empty()
                        || columns.len() > 32
                        || rows.len() > 1024
                        || !height.is_finite()
                        || !(32. ..=1024.).contains(height)
                        || columns.iter().any(|s| s.len() > 2048)
                    {
                        return Err("Invalid table size or columns".into());
                    }
                    for row in rows {
                        if !valid_id(&row.id)
                            || !row_ids.insert(&row.id)
                            || row.cells.len() != columns.len()
                            || row.cells.iter().any(|s| s.len() > 4096)
                        {
                            return Err("Invalid table row or duplicate row ID".into());
                        }
                    }
                    if selected.as_ref().is_some_and(|s| !row_ids.contains(s)) {
                        return Err("Table selection is not a row".into());
                    }
                    *count += rows.len() * columns.len();
                    if *count > 2048 {
                        return Err("Panel exceeds 2048 widgets/cells".into());
                    }
                    Some(id)
                }
                Widget::Tree {
                    id,
                    nodes,
                    selected,
                } => {
                    fn tree(
                        nodes: &[TreeNode],
                        depth: usize,
                        count: &mut usize,
                        ids: &mut BTreeSet<String>,
                    ) -> Result<(), String> {
                        if depth > 32 {
                            return Err("Tree exceeds 32 levels".into());
                        }
                        for node in nodes {
                            *count += 1;
                            if *count > 2048
                                || !valid_id(&node.id)
                                || !ids.insert(node.id.clone())
                                || node.text.len() > 4096
                            {
                                return Err("Tree exceeds its node limits or contains duplicate/invalid IDs".into());
                            }
                            tree(&node.children, depth + 1, count, ids)?;
                        }
                        Ok(())
                    }
                    let mut node_ids = BTreeSet::new();
                    tree(nodes, depth + 1, count, &mut node_ids)?;
                    if selected.as_ref().is_some_and(|s| !node_ids.contains(s)) {
                        return Err("Tree selection is not a node".into());
                    }
                    Some(id)
                }
                Widget::Number {
                    id,
                    value,
                    min,
                    max,
                    ..
                } => {
                    if ![value, min, max].into_iter().all(|v| v.is_finite())
                        || min > max
                        || value < min
                        || value > max
                    {
                        return Err("Invalid numeric widget bounds/value".into());
                    }
                    Some(id)
                }
                Widget::Choice {
                    id, value, options, ..
                } => {
                    if !options.iter().any(|(key, _)| key == value) {
                        return Err("Choice value is not an option".into());
                    }
                    Some(id)
                }
            };
            if let Some(id) = id
                && (!valid_id(id) || !ids.insert(id.clone()))
            {
                return Err("Widget IDs must be valid and unique within a panel".into());
            }
        }
        Ok(())
    }
    walk(widgets, 0, &mut 0, &mut BTreeSet::new())
}

pub fn has_interactive_canvas(widgets: &[Widget]) -> bool {
    widgets.iter().any(|widget| match widget {
        Widget::InteractiveCanvas { .. } => true,
        Widget::Row { children } | Widget::Column { children } | Widget::Group { children, .. } => {
            has_interactive_canvas(children)
        }
        Widget::Tabs { tabs, .. } => tabs.iter().any(|t| has_interactive_canvas(&t.children)),
        _ => false,
    })
}

pub fn has_password(widgets: &[Widget]) -> bool {
    widgets.iter().any(|widget| match widget {
        Widget::Password { .. } => true,
        Widget::Row { children } | Widget::Column { children } | Widget::Group { children, .. } => {
            has_password(children)
        }
        Widget::Tabs { tabs, .. } => tabs.iter().any(|t| has_password(&t.children)),
        _ => false,
    })
}

pub fn layers(layers: &[DrawLayer], timeline: bool) -> Result<(), String> {
    if layers.len() > 32 || layers.iter().map(|l| l.primitives.len()).sum::<usize>() > 20_000 {
        return Err("Drawing exceeds 32 layers or 20,000 primitives".into());
    }
    let mut text_bytes = 0;
    let mut vertices = 0;
    for layer in layers {
        if layer.space == DrawSpace::Timeline && !timeline {
            return Err("Timeline coordinates need a timeline viewport".into());
        }
        for p in &layer.primitives {
            vertices += match p {
                DrawPrimitive::Polygon { points, .. } => points.len(),
                DrawPrimitive::Bezier { .. } => 32,
                _ => 1,
            };
            if vertices > 80_000 {
                return Err("Drawing exceeds vertex budget".into());
            }
            if let DrawPrimitive::Text { text, .. } = p {
                text_bytes += text.len();
            }
        }
        drawing(&layer.primitives)?;
    }
    if text_bytes > 256 * 1024 {
        return Err("Drawing exceeds 256 KiB of text".into());
    }
    Ok(())
}

pub fn drawing(primitives: &[DrawPrimitive]) -> Result<(), String> {
    if primitives.len() > 20_000 {
        return Err("Drawing exceeds 20,000 primitives".into());
    }
    for primitive in primitives {
        let valid = match primitive {
            DrawPrimitive::Polygon { points, .. } => {
                (3..=1024).contains(&points.len()) && coordinates(points.iter().flatten())
            }
            DrawPrimitive::Bezier { points, width, .. } => {
                coordinates(points.iter().flatten()) && (0.0..=256.).contains(width)
            }
            DrawPrimitive::Image { file, min, max, .. } => {
                *file != 0
                    && coordinates(min.iter().chain(max))
                    && min[0] <= max[0]
                    && min[1] <= max[1]
            }
            DrawPrimitive::Line {
                from, to, width, ..
            } => {
                coordinates(from.iter().chain(to))
                    && width.is_finite()
                    && (0. ..=256.).contains(width)
            }
            DrawPrimitive::Rect { min, max, .. } => {
                coordinates(min.iter().chain(max)) && min[0] <= max[0] && min[1] <= max[1]
            }
            DrawPrimitive::Circle { center, radius, .. } => {
                coordinates(center.iter()) && radius.is_finite() && (0. ..=8192.).contains(radius)
            }
            DrawPrimitive::Text {
                position,
                size,
                text,
                ..
            } => {
                coordinates(position.iter())
                    && size.is_finite()
                    && (1. ..=256.).contains(size)
                    && text.len() <= 16_384
            }
        };
        if !valid {
            return Err("Invalid drawing geometry".into());
        }
    }
    Ok(())
}
fn coordinates<'a>(values: impl Iterator<Item = &'a f64>) -> bool {
    values.into_iter().all(|v| v.is_finite() && v.abs() <= 1e12)
}

#[test]
fn nested_authoring_widgets_validate_ranges_and_ids() {
    let curve = Widget::Curve {
        id: "points".into(),
        points: vec![[0., 0.], [1., 1.]],
    };
    let group = Widget::Group {
        id: "controls".into(),
        title: "Controls".into(),
        children: vec![curve.clone()],
    };
    assert!(widgets(std::slice::from_ref(&group)).is_ok());
    assert!(widgets(&[group, curve]).is_err());
    assert!(
        widgets(&[Widget::Curve {
            id: "curve".into(),
            points: vec![[0., 1.], [f32::NAN, 0.]]
        }])
        .is_err()
    );
    assert!(
        widgets(&[Widget::Gradient {
            id: "gradient".into(),
            colors: vec![[0; 4]]
        }])
        .is_err()
    );
}

#[test]
fn action_rows_accept_only_one_or_two_distinct_buttons() {
    let button = |id: &str| Widget::Button {
        id: id.into(),
        text: id.into(),
        enabled: true,
    };
    let valid = |children| widgets(&[Widget::ActionRow { children }]).is_ok();
    assert!(valid(vec![button("left")]));
    assert!(valid(vec![button("left"), button("right")]));
    assert!(!valid(vec![]));
    assert!(!valid(vec![button("same"), button("same")]));
    assert!(!valid(vec![button("a"), button("b"), button("c")]));
    assert!(!valid(vec![Widget::Label {
        text: "Label".into()
    }]));
}
