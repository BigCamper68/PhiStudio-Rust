//! A data-only UI package cannot register executable actions.
use crate::Package;
use phistudio_sdk::*;
use std::io::Write;

pub(crate) struct JsonMod(pub UiPatch);

impl Plugin for JsonMod {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut response = Response::default();
        if matches!(request, Request::Activate { .. }) {
            response.contributions.push(Contribution::Buttons {
                buttons: Vec::new(),
            });
            response.effects.push(Effect::UiPatch {
                version: None,
                patch: self.0.clone(),
            });
        }
        Ok(response)
    }
}

fn permissions(patch: &UiPatch) -> Result<std::collections::BTreeSet<Capability>, String> {
    patch.validate()?;
    let mut permissions = std::collections::BTreeSet::from([Capability::Ui, Capability::Layout]);
    for edit in &patch.edits {
        if matches!(edit, UiEdit::Copy { .. }) {
            permissions.insert(Capability::EditorControl);
        }
        if let UiEdit::Insert { content, .. } | UiEdit::Replace { content, .. } = edit {
            match content {
                UiContent::Macro { .. } | UiContent::Native { .. } => {
                    permissions.insert(Capability::EditorControl);
                }
                UiContent::Button { .. } | UiContent::Panel { .. } => {
                    return Err("JSON packages cannot register callbacks or panels".into());
                }
                _ => {}
            }
        }
    }
    Ok(permissions)
}
impl Package {
    pub(crate) fn json_mod(&self, entry: &str) -> Result<JsonMod, String> {
        let patch: UiPatch = serde_json::from_slice(&self.asset(entry, 256 * 1024)?)
            .map_err(|e| format!("{entry}: {e}"))?;
        if permissions(&patch)? != self.manifest.capabilities {
            return Err(
                "Declare UI and Layout, plus EditorControl for native controls, copies and macros"
                    .into(),
            );
        }
        self.prepare_patch_assets(&patch, &mut Default::default())?;
        Ok(JsonMod(patch))
    }
}

/// Encode a standalone two-file ZIP on a worker. Assets require a package directory.
pub fn json_mod_zip(id: &str, patch: &UiPatch) -> Result<Vec<u8>, String> {
    let capabilities = permissions(patch)?;
    if patch.edits.iter().any(
        |edit| matches!(edit,UiEdit::Style{style,..} if style.icon.is_some()||style.font.is_some()),
    ) {
        return Err("Use the package CLI to include font or icon files".into());
    }
    let manifest: Manifest = serde_json::from_value(serde_json::json!({
        "api":API_VERSION,"id":id,"name":id,"version":"1.0.0",
        "backend":{"kind":"json","entry":"ui.json"},"capabilities":capabilities
    }))
    .map_err(|e| e.to_string())?;
    manifest.validate()?;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in [
        ("manifest.json", serde_json::to_vec_pretty(&manifest)),
        ("ui.json", serde_json::to_vec_pretty(patch)),
    ] {
        let data = data.map_err(|e| e.to_string())?;
        if data.len() > 256 * 1024 {
            return Err("JSON package entry exceeds 256 KiB".into());
        }
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        zip.write_all(&data).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_callbacks_bad_ids_and_undeclared_asset_files() {
        let edit = |content| UiPatch {
            priority: 0,
            edits: vec![UiEdit::Insert {
                id: "test".into(),
                at: UiPlacement::First("editor.toolbar".into()),
                content,
            }],
        };
        assert!(json_mod_zip("../test", &UiPatch::default()).is_err());
        assert!(
            json_mod_zip(
                "local.try",
                &edit(UiContent::Button {
                    title: "Owned".into(),
                    target: ButtonTarget::Command {
                        id: "foreign".into()
                    }
                })
            )
            .is_err()
        );
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("manifest.json"),
            include_str!("../../../examples/plugins/json-tools/manifest.json"),
        )
        .unwrap();
        let package = Package::open(dir.path()).unwrap();
        for data in [
            r#"{"edits":[{"op":"style","id":"editor.toolbar.tools","style":{"icon":"missing.png"}}]}"#,
            r#"{"edits":[{"op":"move","id":"editor.toolbar.tools","at":{"first":"editor.sidebar"},"extra":true}]}"#,
        ] {
            std::fs::write(dir.path().join("ui.json"), data).unwrap();
            assert!(crate::validate_external_package(&package).is_err());
        }
        let native = edit(UiContent::Native {
            control: "editor.toolbar.tools".into(),
        });
        std::fs::write(
            dir.path().join("ui.json"),
            serde_json::to_vec(&native).unwrap(),
        )
        .unwrap();
        assert!(crate::validate_external_package(&package).is_err());
        assert!(
            permissions(&native)
                .unwrap()
                .contains(&Capability::EditorControl)
        );
    }
}

#[test]
fn documented_designer_patch_exports_with_editor_control() {
    let data = include_str!("../../../docs/UI-TREE.md")
        .split("## UI tree v3")
        .nth(1)
        .unwrap()
        .split("```json")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let patch: UiPatch = serde_json::from_str(data).unwrap();
    assert!(
        permissions(&patch)
            .unwrap()
            .contains(&Capability::EditorControl)
    );
    let mut tree = UiTree::editor();
    tree.apply("local.test", &patch);
    assert!(tree.skipped.is_empty());
    assert_eq!(tree.children["plugin:local.test/favorites"].len(), 2);
    json_mod_zip("local.test", &patch).unwrap();
}
