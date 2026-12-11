use crate::{ChartDocument, ChartError, Editor};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DEFAULT_BACKGROUND_DIM: f32 = 0.6;

/// Package display/playback options are separate from authored RPE META.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectOptions {
    pub music: Option<String>,
    pub illustration: Option<String>,
    pub display: BTreeMap<String, String>,
    pub authored: BTreeMap<String, String>,
    pub manifest_offset_ms: i64,
    pub background_dim: Option<f64>,
    pub use_rpe_170_speed: bool,
    pub note_uniform_scale: bool,
    pub hold_partial_cover: bool,
    pub force_aspect_ratio: bool,
    pub use_attach_ui_fix: Option<bool>,
    pub aspect_ratio: Option<f32>,
}
impl ProjectOptions {
    pub fn rpe_speed_enabled(&self, document: &ChartDocument) -> bool {
        document.as_json()["META"]["phiStudioModernSpeed"]
            .as_bool()
            .unwrap_or(self.use_rpe_170_speed)
    }

    pub fn modern_speed(&self, document: &ChartDocument) -> bool {
        self.rpe_speed_enabled(document) && version(document) >= 170
    }

    pub fn display_field<'a>(&'a self, document: &'a ChartDocument, key: &str) -> &'a str {
        let authored = document.as_json()["META"]
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or(if key == "name" { "Untitled" } else { "" });
        let meta = &document.as_json()["META"];
        let edited = match key {
            "name" | "composer" | "charter" | "level" => &meta["phiStudioMetadataEdited"],
            "illustrator" => &meta["phiStudioIllustratorEdited"],
            _ => &serde_json::Value::Null,
        };
        if edited.as_bool() == Some(true) {
            return authored;
        }
        if self.authored.get(key).is_some_and(|v| v == authored) {
            self.display.get(key).map_or(authored, String::as_str)
        } else {
            authored
        }
    }
    pub fn background_dim(&self, document: &ChartDocument) -> f32 {
        let value = match document.as_json()["META"].get("backgroundDim") {
            Some(value) => value.as_f64(),
            None => self.background_dim,
        };
        value
            .filter(|v| v.is_finite() && (0. ..=1.).contains(v))
            .map_or(DEFAULT_BACKGROUND_DIM, |v| v as f32)
    }

    pub fn aspect_ratio(&self, document: &ChartDocument) -> Option<f32> {
        document.as_json()["META"]["aspectRatio"]
            .as_f64()
            .map(|value| value as f32)
            .filter(|value| value.is_finite() && *value > 0.)
            .or(self.aspect_ratio)
    }

    pub fn force_aspect_ratio(&self, document: &ChartDocument) -> bool {
        document.as_json()["META"]["forceAspectRatio"]
            .as_bool()
            .unwrap_or(self.force_aspect_ratio)
    }
    pub fn music_offset_seconds(&self, document: &ChartDocument) -> f64 {
        document.offset_seconds() + self.manifest_offset_ms as f64 / 1000.
    }
}

fn version(doc: &ChartDocument) -> i64 {
    let value = &doc.as_json()["META"]["RPEVersion"];
    value
        .as_i64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or_default()
}

impl Editor {
    /// Activate modern integration explicitly because the mode affects the whole chart.
    pub fn set_modern_speed(&mut self, enabled: bool) -> Result<bool, ChartError> {
        use phistudio_sdk::PatchOperation;
        use serde_json::json;
        let mut operations = vec![PatchOperation::Add {
            path: "/META/phiStudioModernSpeed".into(),
            value: json!(enabled),
        }];
        if enabled && version(self.document()) < 170 {
            operations.push(PatchOperation::Add {
                path: "/META/RPEVersion".into(),
                value: json!(170),
            });
        }
        self.apply_patch(
            self.revision(),
            "Change speed playback mode".into(),
            operations,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Read};

    #[test]
    fn speed_playback_mode_is_undoable_and_export_uses_the_effective_override() {
        let doc = ChartDocument::empty("Speed", 120.).unwrap();
        let mut editor = Editor::new(doc.clone());
        let options = ProjectOptions::default();
        assert!(!options.modern_speed(editor.document()));
        assert!(editor.set_modern_speed(true).unwrap());
        assert!(options.modern_speed(editor.document()));
        assert_eq!(editor.document().as_json()["META"]["RPEVersion"], 170);
        let exported =
            crate::export::prepare_project_export(editor.document(), &options, None, None).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(exported.path()).unwrap()).unwrap();
        let mut manifest = String::new();
        zip.by_name("info.yml")
            .unwrap()
            .read_to_string(&mut manifest)
            .unwrap();
        let manifest: serde_yaml::Value = serde_yaml::from_str(&manifest).unwrap();
        assert_eq!(manifest["useRpe170Speed"].as_bool(), Some(true));
        assert!(editor.undo());
        assert_eq!(editor.document().as_json(), doc.as_json());
        assert!(editor.redo());
        assert!(options.modern_speed(editor.document()));
    }

    #[test]
    fn portable_speed_bezier_export_round_trips_the_editable_event() {
        use crate::{EventType, LineEvent};
        use serde_json::json;
        let mut raw = ChartDocument::empty("Speed Bézier", 120.)
            .unwrap()
            .as_json()
            .clone();
        raw["judgeLineList"][0]["eventLayers"][0][EventType::Speed.key()] = json!([LineEvent {
            end_time: crate::Beat::new(4, 0, 1).unwrap(),
            start: 5.,
            end: 15.,
            easing_type: 2,
            bezier: 1,
            bezier_points: [0.2, 0.1, 0.8, 0.95],
            ..Default::default()
        }]);
        let mut editor = Editor::new(ChartDocument::from_value(raw).unwrap());
        editor.set_modern_speed(true).unwrap();
        let mut portable = editor.document().as_json().clone();
        crate::custom_easing::projection::expand_portable(
            &mut portable,
            editor.document().tempo(),
            true,
            || false,
        )
        .unwrap();
        let events = portable["judgeLineList"][0]["eventLayers"][0]["speedEvents"]
            .as_array()
            .unwrap();
        assert!(events.len() > 1);
        assert!(
            events
                .iter()
                .all(|event| event["bezier"].as_u64().unwrap_or(0) == 0)
        );
        let reopened = ChartDocument::from_value(portable).unwrap();
        assert_eq!(reopened.as_json(), editor.document().as_json());
    }
}
