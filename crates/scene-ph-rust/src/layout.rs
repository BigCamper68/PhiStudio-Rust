use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub struct ObjectId {
    pub file: String,
    pub id: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Record {
    #[serde(flatten)]
    pub key: ObjectId,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub references: Vec<Reference>,
    #[serde(default)]
    pub data: Value,
    pub game_object: Option<ObjectId>,
    pub script: Option<String>,
    pub ui_fields: Option<Graphic>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Reference {
    pub field: String,
    #[serde(flatten)]
    pub target: ObjectId,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Graphic {
    pub color: Option<[f64; 4]>,
    pub text: Option<String>,
    pub font_size: Option<f64>,
    #[serde(default)]
    pub polygon_points: Vec<PolygonVertex>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct PolygonVertex {
    pub position: [f64; 2],
    pub offset: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
struct XY {
    x: f64,
    y: f64,
}

impl XY {
    fn array(self) -> [f64; 2] {
        [self.x, self.y]
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Xyz {
    x: f64,
    y: f64,
    z: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Quaternion {
    x: f64,
    y: f64,
    z: f64,
    w: f64,
}

#[derive(Debug, Deserialize)]
struct Pointer {
    #[serde(rename = "m_FileID")]
    file: i32,
    #[serde(rename = "m_PathID")]
    id: i64,
}

#[derive(Debug, Deserialize)]
struct Rect {
    #[serde(rename = "m_Father")]
    parent: Pointer,
    #[serde(rename = "m_GameObject")]
    object: Pointer,
    #[serde(rename = "m_AnchorMin")]
    anchor_min: XY,
    #[serde(rename = "m_AnchorMax")]
    anchor_max: XY,
    #[serde(rename = "m_AnchoredPosition")]
    offset: XY,
    #[serde(rename = "m_SizeDelta")]
    size: XY,
    #[serde(rename = "m_Pivot")]
    pivot: XY,
    #[serde(rename = "m_LocalRotation")]
    rotation: Quaternion,
    #[serde(rename = "m_LocalScale")]
    scale: Xyz,
    #[serde(rename = "m_LocalPosition")]
    position: Xyz,
}

#[derive(Clone, Copy, Debug)]
struct Matrix([[f64; 3]; 3], [f64; 3]);

impl Matrix {
    fn identity_at(x: f64, y: f64) -> Self {
        Self([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], [x, y, 0.])
    }
    fn local(rotation: Quaternion, scale: Xyz, offset: [f64; 3]) -> Result<Self> {
        let Quaternion {
            mut x,
            mut y,
            mut z,
            mut w,
        } = rotation;
        let n = (x * x + y * y + z * z + w * w).sqrt();
        if n == 0. || !n.is_finite() {
            return Err(Error::new("invalid quaternion"));
        }
        (x, y, z, w) = (x / n, y / n, z / n, w / n);
        let Xyz {
            x: sx,
            y: sy,
            z: sz,
        } = scale;
        Ok(Self(
            [
                [
                    (1. - 2. * (y * y + z * z)) * sx,
                    2. * (x * y - z * w) * sy,
                    2. * (x * z + y * w) * sz,
                ],
                [
                    2. * (x * y + z * w) * sx,
                    (1. - 2. * (x * x + z * z)) * sy,
                    2. * (y * z - x * w) * sz,
                ],
                [
                    2. * (x * z - y * w) * sx,
                    2. * (y * z + x * w) * sy,
                    (1. - 2. * (x * x + y * y)) * sz,
                ],
            ],
            offset,
        ))
    }
    fn point(self, v: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| self.1[i] + (0..3).map(|k| self.0[i][k] * v[k]).sum::<f64>())
    }
    fn then(self, child: Self) -> Self {
        Self(
            std::array::from_fn(|i| {
                std::array::from_fn(|j| (0..3).map(|k| self.0[i][k] * child.0[k][j]).sum())
            }),
            self.point(child.1),
        )
    }
}

#[derive(Clone, Copy)]
struct Frame {
    size: [f64; 2],
    pivot: [f64; 2],
    matrix: Matrix,
}

impl Frame {
    fn screen(self, point: [f64; 2], height: f64) -> [f64; 2] {
        let p = self.matrix.point([point[0], point[1], 0.]);
        [p[0], height - p[1]]
    }

    fn at_fraction(self, uv: [f64; 2], delta: [f64; 2], height: f64) -> [f64; 2] {
        self.screen(
            std::array::from_fn(|i| (uv[i] - self.pivot[i]) * self.size[i] + delta[i]),
            height,
        )
    }
}

#[derive(Debug, Serialize)]
pub struct Node {
    pub transform: ObjectId,
    pub object: ObjectId,
    pub name: String,
    pub parent: Option<ObjectId>,
    pub sibling_index: Option<usize>,
    pub active: bool,
    pub size: [f64; 2],
    pub corners: [[f64; 2]; 4],
    pub polygons: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug, Serialize)]
pub struct Layout {
    pub viewport: [f64; 2],
    pub nodes: Vec<Node>,
}

fn target(record: &Record, pointer: &Pointer, field: &str) -> Option<ObjectId> {
    if pointer.id == 0 {
        return None;
    }
    let found = record
        .references
        .iter()
        .find(|r| r.field == field && r.target.id == pointer.id);
    if let Some(found) = found {
        return Some(found.target.clone());
    }
    (pointer.file == 0).then(|| ObjectId {
        file: record.key.file.clone(),
        id: pointer.id,
    })
}

impl Layout {
    pub fn solve(records: &[Record], viewport: [f64; 2]) -> Result<Self> {
        Self::solve_records(records.iter(), viewport)
    }

    pub(crate) fn solve_records<'a>(
        records: impl Iterator<Item = &'a Record>,
        viewport: [f64; 2],
    ) -> Result<Self> {
        if viewport.iter().any(|v| !v.is_finite() || *v <= 0.) {
            return Err(Error::new(
                "viewport width and height must be positive finite numbers",
            ));
        }
        let mut objects = BTreeMap::new();
        let mut rects = BTreeMap::new();
        let mut polygons = BTreeMap::<_, Vec<_>>::new();
        let mut screen_canvases = BTreeSet::new();
        for r in records {
            if objects.insert(r.key.clone(), r).is_some() {
                return Err(Error::new(format!(
                    "duplicate object: {}#{}",
                    r.key.file, r.key.id
                )));
            }
            if r.kind == "Canvas"
                && matches!(
                    r.data.get("m_RenderMode").and_then(Value::as_u64),
                    Some(0 | 1)
                )
                && let Some(ptr) = r.data.get("m_GameObject")
                && let Ok(ptr) = Pointer::deserialize(ptr)
                && let Some(object) = target(r, &ptr, "m_GameObject")
            {
                screen_canvases.insert(object);
            }
            if r.kind == "RectTransform" {
                let rect: Rect = Rect::deserialize(&r.data).map_err(|e| {
                    Error::new(format!("rectangle {}#{}: {e}", r.key.file, r.key.id))
                })?;
                rects.insert(r.key.clone(), (r, rect));
            }
            if r.data.get("m_Enabled").and_then(Value::as_i64) != Some(0)
                && let (Some(key), Some(graphic)) = (&r.game_object, &r.ui_fields)
                && !graphic.polygon_points.is_empty()
            {
                polygons
                    .entry(key.clone())
                    .or_default()
                    .push(graphic.polygon_points.as_slice());
            }
        }
        let canvas = Frame {
            size: viewport,
            pivot: [0.5; 2],
            matrix: Matrix::identity_at(viewport[0] / 2., viewport[1] / 2.),
        };
        let mut solved = BTreeMap::<ObjectId, (Frame, bool)>::new();
        let mut nodes = Vec::with_capacity(rects.len());
        for key in rects.keys() {
            if solved.contains_key(key) {
                continue;
            }
            let mut checking = BTreeSet::new();
            let mut chain = Vec::new();
            let mut next = key.clone();
            while let Some((r, rect)) = rects.get(&next) {
                if solved.contains_key(&next) {
                    break;
                }
                if !checking.insert(next.clone()) {
                    return Err(Error::new(format!(
                        "parent cycle at {}#{}",
                        next.file, next.id
                    )));
                }
                let parent = target(r, &rect.parent, "m_Father");
                if rect.parent.id != 0 && parent.is_none() {
                    return Err(Error::new(format!(
                        "unresolved cross-file parent at {}#{}",
                        next.file, next.id
                    )));
                }
                chain.push((next, r, rect, parent.clone()));
                let Some(parent) = parent else {
                    break;
                };
                next = parent;
            }
            for (key, r, rect, parent) in chain.into_iter().rev() {
                let (p, inherited) = parent
                    .as_ref()
                    .and_then(|k| solved.get(k))
                    .copied()
                    .unwrap_or((canvas, true));
                let pivot = rect.pivot.array();
                let min = rect.anchor_min.array();
                let max = rect.anchor_max.array();
                let delta = rect.size.array();
                let offset = rect.offset.array();
                let size = std::array::from_fn(|i| p.size[i] * (max[i] - min[i]) + delta[i]);
                let position = |i: usize| {
                    p.size[i] * (min[i] + (max[i] - min[i]) * pivot[i] - p.pivot[i]) + offset[i]
                };
                let local = || -> Result<Frame> {
                    Ok(Frame {
                        size,
                        pivot,
                        matrix: p.matrix.then(Matrix::local(
                            rect.rotation,
                            rect.scale,
                            [position(0), position(1), rect.position.z],
                        )?),
                    })
                };
                let object = target(r, &rect.object, "m_GameObject").ok_or_else(|| {
                    Error::new(format!("missing game object for {}#{}", key.file, key.id))
                })?;
                let frame = if screen_canvases.contains(&object)
                    && rect.scale.x == 0.
                    && rect.scale.y == 0.
                {
                    canvas
                } else {
                    local()?
                };
                let record = objects.get(&object);
                let name = record.map_or(String::new(), |r| r.name.clone());
                let active = inherited
                    && record
                        .and_then(|r| r.data.get("m_IsActive"))
                        .and_then(|v| v.as_bool().or_else(|| v.as_i64().map(|n| n != 0)))
                        .unwrap_or(true);
                let corners = [[0., 1.], [1., 1.], [1., 0.], [0., 0.]]
                    .map(|p| frame.at_fraction(p, [0.; 2], viewport[1]));
                let polygons = polygons
                    .get(&object)
                    .into_iter()
                    .flatten()
                    .map(|points| {
                        points
                            .iter()
                            .map(|v| frame.at_fraction(v.offset, v.position, viewport[1]))
                            .collect()
                    })
                    .collect();
                solved.insert(key.clone(), (frame, active));
                let sibling_index = parent
                    .as_ref()
                    .and_then(|id| objects.get(id))
                    .and_then(|p| {
                        p.references
                            .iter()
                            .find(|r| r.target == key && r.field.starts_with("m_Children["))
                    })
                    .and_then(|r| {
                        r.field
                            .strip_prefix("m_Children[")?
                            .strip_suffix(']')?
                            .parse()
                            .ok()
                    });
                nodes.push(Node {
                    transform: key,
                    object,
                    name,
                    parent,
                    sibling_index,
                    active,
                    size: frame.size,
                    corners,
                    polygons,
                });
            }
        }
        Ok(Self { viewport, nodes })
    }

    pub fn wireframe(&self, root: Option<&str>, include_inactive: bool) -> Result<String> {
        let mut selected = BTreeSet::new();
        if let Some(root) = root {
            selected.extend(
                self.nodes
                    .iter()
                    .filter(|n| n.name == root)
                    .map(|n| n.transform.clone()),
            );
            if selected.len() != 1 {
                return Err(Error::new(format!(
                    "expected one root named {root:?}, found {}",
                    selected.len()
                )));
            }
            for node in &self.nodes {
                if node.parent.as_ref().is_some_and(|p| selected.contains(p)) {
                    selected.insert(node.transform.clone());
                }
            }
        }
        let [w, h] = self.viewport;
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\"><rect width=\"100%\" height=\"100%\" fill=\"#0d1624\"/>\n"
        );
        use std::fmt::Write as _;
        for node in &self.nodes {
            if (root.is_some() && !selected.contains(&node.transform))
                || (!include_inactive && !node.active)
            {
                continue;
            }
            let sets: Vec<&[[f64; 2]]> = if node.polygons.is_empty() {
                vec![&node.corners]
            } else {
                node.polygons.iter().map(Vec::as_slice).collect()
            };
            for set in sets {
                let coords = set
                    .iter()
                    .map(|[x, y]| format!("{x:.4},{y:.4}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                let stroke = if node.polygons.is_empty() {
                    "#5383ab"
                } else {
                    "#4dd5b4"
                };
                writeln!(svg,"<polygon points=\"{coords}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"1\"><title>{}</title></polygon>",escape(&node.name)).unwrap();
            }
        }
        svg.push_str("</svg>\n");
        Ok(svg)
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
