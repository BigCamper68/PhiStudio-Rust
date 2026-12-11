use crate::{
    Error, Result,
    animation::Sample,
    layout::{Layout, ObjectId, Record},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{borrow::Cow, collections::BTreeMap};

#[derive(Debug, Serialize)]
pub struct Frame {
    pub layout: Layout,
    pub applied_geometry_channels: usize,
    pub properties: Vec<AnimatedProperty>,
}

#[derive(Debug, Serialize)]
pub struct AnimatedProperty {
    pub path_hash: u32,
    pub attribute_hash: u32,
    pub object: Option<ObjectId>,
    pub property: Option<String>,
    pub values: Vec<f64>,
}

pub fn evaluate(
    input: &[Record],
    viewport: [f64; 2],
    animator: &ObjectId,
    sample: &Sample<'_>,
) -> Result<Frame> {
    let mut objects = BTreeMap::new();
    let mut hierarchy = BTreeMap::new();
    for r in input {
        if r.kind == "GameObject" {
            objects.insert(&r.key, r.name.as_str());
        }
        if matches!(r.kind.as_str(), "Transform" | "RectTransform")
            && let Some(object) = link(r, "m_GameObject")
        {
            hierarchy.insert(r.key.clone(), (object, link(r, "m_Father")));
        }
    }
    let mut roots = hierarchy
        .iter()
        .filter(|(_, (object, _))| object == animator);
    let Some((root, _)) = roots.next() else {
        return Err(Error::new("animator has no transform"));
    };
    if roots.next().is_some() {
        return Err(Error::new("animator has more than one transform"));
    }
    let mut children = BTreeMap::<_, Vec<_>>::new();
    for (transform, (object, parent)) in &hierarchy {
        if let (Some(parent), Some(name)) = (parent.as_ref(), objects.get(object)) {
            children.entry((parent, *name)).or_default().push(transform);
        }
    }
    // Only animated rectangles need an owned copy for this frame.
    let mut records: Vec<_> = input.iter().map(Cow::Borrowed).collect();
    let reverse = records
        .iter()
        .enumerate()
        .map(|(i, r)| (r.key.clone(), i))
        .collect::<BTreeMap<_, _>>();
    let mut applied = 0;
    let mut properties = Vec::new();
    for c in &sample.channels {
        let mut possible = BTreeMap::new();
        for path in c.object_paths {
            let mut cursor = Some(root);
            for name in path.split('/').filter(|p| !p.is_empty() && *p != ".") {
                cursor = cursor
                    .and_then(|this| children.get(&(this, name)))
                    .and_then(|items| {
                        if items.len() == 1 {
                            Some(items[0])
                        } else {
                            None
                        }
                    });
            }
            if let Some(n) = cursor {
                possible.insert(n, n);
            }
        }
        let target = if possible.len() == 1 {
            possible.values().next().copied()
        } else {
            None
        };
        if let (Some(node), Some(property)) = (target, c.property) {
            let r = &mut records[reverse[node]];
            if r.kind == "RectTransform" && update_rect(&mut r.to_mut().data, property, &c.values) {
                applied += 1;
                continue;
            }
        }
        properties.push(AnimatedProperty {
            path_hash: c.binding.path,
            attribute_hash: c.binding.attribute,
            object: target.map(|n| hierarchy[n].0.clone()),
            property: c.property.map(str::to_owned),
            values: c.values.clone(),
        });
    }
    Ok(Frame {
        layout: Layout::solve_records(records.iter().map(Cow::as_ref), viewport)?,
        applied_geometry_channels: applied,
        properties,
    })
}

fn update_rect(rect: &mut Value, property: &str, values: &[f64]) -> bool {
    if let Some((field, axis)) = property.split_once('.')
        && matches!(
            field,
            "m_AnchorMin"
                | "m_AnchorMax"
                | "m_AnchoredPosition"
                | "m_SizeDelta"
                | "m_Pivot"
                | "m_LocalScale"
                | "m_LocalRotation"
        )
        && matches!(axis, "x" | "y" | "z" | "w")
        && let [value] = values
        && let Some(slot) = rect.get_mut(field).and_then(|v| v.get_mut(axis))
    {
        *slot = json!(value);
        return true;
    }
    let field = match property {
        "localScale" => "m_LocalScale",
        "localRotation" => "m_LocalRotation",
        _ => return false,
    };
    let expected = if property == "localRotation" { 4 } else { 3 };
    if values.len() != expected {
        return false;
    }
    for (axis, value) in ["x", "y", "z", "w"].into_iter().zip(values) {
        rect[field][axis] = json!(value);
    }
    true
}

fn link(record: &Record, field: &str) -> Option<ObjectId> {
    let ptr = record.data.get(field)?;
    let id = ptr["m_PathID"].as_i64()?;
    if id == 0 {
        return None;
    }
    record
        .references
        .iter()
        .find(|r| r.field == field && r.target.id == id)
        .map(|r| r.target.clone())
        .or_else(|| {
            if ptr["m_FileID"].as_i64() == Some(0) {
                Some(ObjectId {
                    file: record.key.file.clone(),
                    id,
                })
            } else {
                None
            }
        })
}
