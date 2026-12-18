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
