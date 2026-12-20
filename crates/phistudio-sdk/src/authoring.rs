//! Convenience methods that emit ordinary API 1 transactions.
use crate::{ContextNote, EditorContext, MAX_PATCH_OPERATIONS, PatchOperation, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceContext {
    pub mode: String,
    pub layer: usize,
    pub zoom: f32,
    pub visible_beats: Option<[f64; 2]>,
    pub division: i32,
    pub lanes: usize,
    pub snap_time: bool,
    pub snap_x: bool,
    pub language: String,
    pub palette: [[u8; 4]; 11],
}

impl EditorContext {
    pub fn workspace(&self) -> Option<WorkspaceContext> {
        serde_json::from_value(self.selection.get("workspace")?.clone()).ok()
    }
    pub fn selected_notes(&self) -> impl Iterator<Item = ContextNote> + '_ {
        self.selection
            .get("notes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
    }
    /// Request a bounded projection of the active line for an editor surface.
    pub fn note_rows(&self, request_id: impl Into<String>, offset: usize) -> crate::Effect {
        crate::Effect::Call {
            call: crate::ServiceCall {
                request_id: request_id.into(),
                service: crate::ServiceRef {
                    provider: "host".into(),
                    id: "document".into(),
                    version: crate::VersionReq::STAR,
                },
                method: "rows".into(),
                arguments: json!(crate::DocumentRows {
                    version: self.version,
                    path: format!("/judgeLineList/{}/notes", self.line),
                    offset,
                    limit: 512,
                    fields: [
                        "type",
                        "positionX",
                        "startTime",
                        "endTime",
                        "above",
                        "isFake"
                    ]
                    .map(String::from)
                    .into()
                }),
            },
        }
    }
    pub fn transaction(
        &self,
        label: impl Into<String>,
        build: impl FnOnce(&mut ChartEdit) -> Result<(), String>,
    ) -> Result<Transaction, String> {
        let mut edit = ChartEdit(Vec::new());
        build(&mut edit)?;
        Ok(Transaction {
            version: self.version,
            label: label.into(),
            operations: edit.0,
        })
    }
}
pub struct ChartEdit(Vec<PatchOperation>);
impl ChartEdit {
    fn set(&mut self, path: String, value: Value) -> Result<(), String> {
        if self.0.len() >= MAX_PATCH_OPERATIONS {
            return Err("Transaction exceeds operation limit".into());
        }
        self.0.push(PatchOperation::Add { path, value });
        Ok(())
    }
    pub fn set_note_x(&mut self, note: ContextNote, x: f64) -> Result<(), String> {
        if !x.is_finite() {
            return Err("Expected finite note position".into());
        }
        self.set(
            format!(
                "/judgeLineList/{}/notes/{}/positionX",
                note.line, note.index
            ),
            json!(x),
        )
    }
    /// Append to an existing RPE note array. Use normalized exact beat triples.
    pub fn insert_tap(&mut self, line: usize, beat: [i32; 3], x: f64) -> Result<(), String> {
        if beat[1] < 0 || beat[1] >= beat[2] || !x.is_finite() {
            return Err("Invalid tap position".into());
        }
        self.insert_note(line,json!({"type":1,"startTime":beat,"endTime":beat,"positionX":x,
            "above":1,"isFake":0,"alpha":255,"size":1.0,"speed":1.0,"visibleTime":999999.0,"yOffset":0.0}))
    }
    /// When deleting multiple notes, remove higher source indices first.
    pub fn remove_note(&mut self, note: ContextNote) -> Result<(), String> {
        if self.0.len() >= MAX_PATCH_OPERATIONS {
            return Err("Transaction exceeds operation limit".into());
        }
        self.0.push(PatchOperation::Remove {
            path: format!("/judgeLineList/{}/notes/{}", note.line, note.index),
        });
        Ok(())
    }

    pub fn insert_note(&mut self, line: usize, note: Value) -> Result<(), String> {
        if !note.is_object() {
            return Err("Expected a note object".into());
        }
        self.set(format!("/judgeLineList/{line}/notes/-"), note)
    }
    /// Append to an existing native shader effect list.
    pub fn insert_shader(&mut self, effect: Value) -> Result<(), String> {
        if !effect.is_object() {
            return Err("Expected a shader effect".into());
        }
        self.set("/phiStudioExtra/effects/-".into(), effect)
    }
    pub fn insert_noise_field(&mut self, field: Value) -> Result<(), String> {
        if !field.is_object() {
            return Err("Expected a noise field".into());
        }
        self.set("/blockAreaList/-".into(), field)
    }
    pub fn rename_line(&mut self, line: usize, name: &str) -> Result<(), String> {
        self.set(format!("/judgeLineList/{line}/Name"), json!(name))
    }
    pub fn set_bpm(&mut self, index: usize, bpm: f64) -> Result<(), String> {
        if !bpm.is_finite() || bpm <= 0. {
            return Err("Expected positive tempo".into());
        }
        self.set(format!("/BPMList/{index}/bpm"), json!(bpm))
    }
    /// Supply an RPE track key. A missing layer selects the extended Storyboard tracks.
    pub fn insert_event(
        &mut self,
        line: usize,
        layer: Option<usize>,
        track: &str,
        event: Value,
    ) -> Result<(), String> {
        if !event.is_object()
            || !track.ends_with("Events")
            || !track.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return Err("Invalid event or track".into());
        }
        let group = layer.map_or_else(|| "extended".into(), |i| format!("eventLayers/{i}"));
        self.set(format!("/judgeLineList/{line}/{group}/{track}/-"), event)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builder_preserves_revision_and_rejects_bad_inputs() {
        let ctx = EditorContext {
            selection: json!({"notes":[{"line":2,"index":4}]}),
            ..Default::default()
        };
        let tx = ctx
            .transaction("Mirror", |edit| {
                edit.set_note_x(ctx.selected_notes().next().unwrap(), -12.)
            })
            .unwrap();
        assert_eq!(tx.version, ctx.version);
        assert_eq!(
            json!(tx.operations)[0]["path"],
            "/judgeLineList/2/notes/4/positionX"
        );
        assert!(ctx.transaction("Bad", |e| e.set_bpm(0, f64::NAN)).is_err());
        assert!(
            ctx.transaction("Bad", |e| e.insert_event(0, None, "../Events", json!({})))
                .is_err()
        );
        assert!(ctx.workspace().is_none());
    }
}

impl crate::Widget {
    /// Build a host-rendered resource selector from one authorized assets.list page.
    /// Return None for an empty page. The event value is a relative asset path.
    pub fn resource_picker(id: &str, title: &str, page: &crate::AssetPage) -> Option<Self> {
        let options: Vec<_> = page
            .entries
            .iter()
            .filter(|e| !e.directory)
            .map(|e| (e.path.clone(), e.path.clone()))
            .collect();
        Self::picker(id, title, options)
    }
    /// Offer raw source indices without sending chart data back in the event.
    pub fn object_picker(
        id: &str,
        title: &str,
        items: impl IntoIterator<Item = (usize, String)>,
    ) -> Option<Self> {
        Self::picker(
            id,
            title,
            items
                .into_iter()
                .take(1024)
                .map(|(index, name)| (index.to_string(), name))
                .collect(),
        )
    }
    fn picker(id: &str, title: &str, options: Vec<(String, String)>) -> Option<Self> {
        Some(Self::Choice {
            id: id.into(),
            text: title.into(),
            value: options.first()?.0.clone(),
            options,
        })
    }
    /// Render (beat, chart X) note heads with later beats above earlier beats.
    pub fn mini_timeline(
        range: [f64; 2],
        notes: impl IntoIterator<Item = (f64, f64)>,
    ) -> Result<Self, String> {
        use crate::{DrawColor, DrawLayer, DrawPrimitive, DrawSpace, ThemeColor};
        let [start, end] = range;
        if !start.is_finite() || !(end - start).is_finite() || end <= start {
            return Err("Invalid timeline range".into());
        }
        let primitives = notes
            .into_iter()
            .filter(|(beat, x)| x.is_finite() && (start..=end).contains(beat))
            .take(4096)
            .map(|(beat, x)| DrawPrimitive::Circle {
                center: [
                    (x / 1350. + 0.5).clamp(0., 1.),
                    (end - beat) / (end - start),
                ],
                radius: 3.,
                color: DrawColor::Theme(ThemeColor::Accent),
            })
            .collect();
        Ok(Self::Canvas {
            height: 144.,
            layers: vec![DrawLayer {
                space: DrawSpace::Normalized,
                primitives,
            }],
        })
    }
}

#[test]
fn empty_picker_and_invalid_mini_timeline_are_explicit() {
    assert!(crate::Widget::object_picker("line", "Line", []).is_none());
    assert!(crate::Widget::mini_timeline([2., 2.], []).is_err());
    assert!(crate::Widget::mini_timeline([0., 4.], [(1., 20.)]).is_ok());
}
