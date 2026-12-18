//! The bundled index is part of the editor build. Installation uses the same
//! worker, package limits and permission review as user-selected Wasm ZIPs.
use super::*;
use phistudio_sdk::Manifest;
use std::sync::OnceLock;
const TOOLS: &[u8] = include_bytes!("../../../../assets/plugin-catalog/tools.wasm");
const LINTER: &[u8] = include_bytes!("../../../../assets/plugin-catalog/linter.wasm");
pub(crate) struct Entry {
    pub(super) category: String,
    pub(crate) manifest: Manifest,
    pub(crate) module: &'static [u8],
}
impl Entry {
    pub(super) fn instructions(&self) -> &'static str {
        match self.manifest.id.as_str() {
            "studio.hands" => {
                "Select a line and run the analysis. Each warning shows the beat and horizontal position of a difficult reach or chord."
            }
            "studio.difficulty" => {
                "Select a line and run the analysis. Compare note counts across four-beat groups. Fake notes are excluded."
            }
            "studio.beat" => {
                "Start analysis with music loaded. Refresh when it finishes to see timestamps and frequency bands."
            }
            "studio.optimizer" => {
                "Choose a line and check the proposed removals. Keep any intentional stacks by canceling the operation."
            }
            "studio.pattern" => {
                "Place the cursor on the first beat and set the number of taps. Each tap is a quarter beat apart."
            }
            "studio.motion" => {
                "Find four empty beats on the Move X track. Set the number of steps to control the smoothness of the wave."
            }
            "studio.easing" => {
                "Find four empty beats on the Move X track. Drag the curve points and choose the number of steps."
            }
            "studio.image" => {
                "Enter a grid of zeros and ones with / between rows, or paste a P1 bitmap up to 64 × 64 pixels."
            }
            "studio.particles" => {
                "Choose the start beat, particle count and gradient. The generated notes are decorative."
            }
            "phistudio.chart-linter" => {
                "Run a scan, select a warning and jump to the affected object before making changes."
            }
            _ => "",
        }
    }
}
pub(crate) fn entries() -> &'static [Entry] {
    static DATA: OnceLock<Vec<Entry>> = OnceLock::new();
    DATA.get_or_init(|| {
        let list: Vec<Value> =
            serde_json::from_str(include_str!("../../../../assets/plugin-catalog/index.json"))
                .expect("bundled catalog");
        let mut items = vec![Entry {
            category: "Maintenance".into(),
            manifest: serde_json::from_str(include_str!(
                "../../../../plugins/chart-linter/manifest.json"
            ))
            .expect("bundled Chart Linter"),
            module: LINTER,
        }];
        for value in list {
            items.push(Entry {
                category: value["category"].as_str().expect("catalog category").into(),
                manifest: serde_json::from_value(value["manifest"].clone())
                    .expect("bundled plugin manifest"),
                module: TOOLS,
            });
        }
        items
    })
}
pub(super) fn find(id: &str) -> Option<&'static Entry> {
    entries().iter().find(|e| e.manifest.id == id)
}

pub(super) fn update_for(installed: &Manifest) -> Option<&'static Entry> {
    entries().iter().find(|entry| {
        let m = &entry.manifest;
        installed.id == m.id
            && matches!(installed.backend, phistudio_sdk::Backend::Wasm { .. })
            && (installed.version < m.version
                || (installed.version == m.version
                    && (installed.minimum_editor != m.minimum_editor
                        || installed.capabilities != m.capabilities)))
    })
}

impl Workbench {
    pub(super) fn install_catalog_entry(
        &mut self,
        entry: &Entry,
        installed: Option<&phistudio_plugins::PluginInfo>,
    ) {
        self.install_catalog_package(&entry.manifest, entry.module.into(), installed);
    }

    pub(super) fn install_catalog_package(
        &mut self,
        manifest: &Manifest,
        module: std::borrow::Cow<'static, [u8]>,
        installed: Option<&phistudio_plugins::PluginInfo>,
    ) {
        if let Some(info) = installed
            && info.status != phistudio_plugins::Status::Disabled
        {
            self.plugin_action(Action::Disable(info.manifest.id.clone()));
        }
        self.plugin_action(Action::Catalog {
            manifest: Box::new(manifest.clone()),
            module,
            update: installed.is_some(),
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn analyzers_read_only_the_active_line_in_bounded_pages() {
        let root = tempfile::tempdir().unwrap();
        let mut chart = phistudio_core::ChartDocument::empty("Large", 120.)
            .unwrap()
            .as_json()
            .clone();
        let mut other = chart["judgeLineList"][0].clone();
        other["notes"] = json!(vec![
            json!({"type":1,"startTime":[0,0,1],"endTime":[0,0,1],"positionX":10,"above":1,"isFake":0,"alpha":255,"size":1.0,"speed":1.0,"visibleTime":999999.0,"yOffset":0.0});
            32000
        ]);
        chart["judgeLineList"].as_array_mut().unwrap().push(other);
        let mut notes = vec![json!({"startTime":[1,0,1],"positionX":10}); 1025];
        notes.push(json!({"startTime":[1,0,1],"isFake":1}));
        chart["judgeLineList"][0]["notes"] = json!(notes);
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::from_value(chart).unwrap(),
            None,
        );
        app.workspace.root = Some(root.path().into());
        app.start_plugins(app.workspace.root.clone());
        super::super::tests::settle(&mut app);
        for (id, result) in [
            ("studio.hands", "1023 rapid"),
            ("studio.difficulty", "1025 notes"),
        ] {
            let entry = entries().iter().find(|e| e.manifest.id == id).unwrap();
            app.plugin_action(Action::Catalog {
                manifest: Box::new(entry.manifest.clone()),
                module: entry.module.into(),
                update: false,
            });
            super::super::tests::settle(&mut app);
            app.enable_test_plugin(id.into());
            super::super::tests::settle(&mut app);
            app.plugin_ui_event(
                id.into(),
                UiEvent {
                    panel: "tool".into(),
                    widget: "run".into(),
                    value: Value::Null,
                },
                true,
            );
            super::super::tests::settle(&mut app);
            let panel = &app.plugins.panels[&(id.into(), "tool".into())];
            assert!(
                panel.widgets.iter().any(
                    |w| matches!(w,phistudio_sdk::Widget::Label{text} if text.contains(result))
                ),
                "{:?}",
                panel.widgets
            );
        }
        app.plugins.shutdown().unwrap();
    }
    #[test]
    fn catalog_packages_install_disabled_and_can_be_replaced() {
        let root = tempfile::tempdir().unwrap();
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Catalog", 120.).unwrap(),
            None,
        );
        app.workspace.root = Some(root.path().into());
        app.start_plugins(app.workspace.root.clone());
        super::super::tests::settle(&mut app);
        for entry in entries().iter().chain(entries().iter().take(1)) {
            let update = app.plugins.registry.plugins.len() == entries().len();
            app.plugin_action(Action::Catalog {
                manifest: Box::new(entry.manifest.clone()),
                module: entry.module.into(),
                update,
            });
            super::super::tests::settle(&mut app);
            let info = app
                .plugins
                .registry
                .plugins
                .iter()
                .find(|p| p.manifest.id == entry.manifest.id)
                .unwrap();
            assert_eq!(info.status, phistudio_plugins::Status::Disabled);
            app.enable_test_plugin(entry.manifest.id.clone());
            super::super::tests::settle(&mut app);
            assert!(app.plugins.panels.keys().any(|k| k.0 == entry.manifest.id));
            let id = &entry.manifest.id;
            if id.starts_with("studio.") {
                if id == "studio.beat" {
                    app.audio_guide.seed_generation_test(
                        app.session,
                        app.asset_revision,
                        app.project_options.music.as_deref(),
                        &app.options.audio_guide,
                    );
                }
                app.transport.beat = 8.;
                app.plugin_ui_event(
                    id.clone(),
                    UiEvent {
                        panel: "tool".into(),
                        widget: "run".into(),
                        value: Value::Null,
                    },
                    true,
                );
                super::super::tests::settle(&mut app);
                if id == "studio.beat" {
                    let panel = &app.plugins.panels[&(id.clone(), "tool".into())];
                    assert!(
                        panel.widgets.iter().any(
                            |w| matches!(w,Widget::Label{text} if text.contains("candidates"))
                        ),
                        "{:?}",
                        panel.widgets
                    );
                }
                if entry
                    .manifest
                    .capabilities
                    .contains(&Capability::DocumentEdit)
                    && id != "studio.optimizer"
                {
                    assert!(
                        app.plugins.staged.is_some(),
                        "{id}: {:?}",
                        app.plugins.panels[&(id.clone(), "tool".into())].widgets
                    );
                    let ctx = egui::Context::default();
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    while !app.plugins.staged.as_ref().is_some_and(|p| p.ready()) {
                        assert!(
                            app.error.is_none() && std::time::Instant::now() < deadline,
                            "{id}: {:?}",
                            app.error
                        );
                        let _ = ctx.run(Default::default(), |ctx| app.plugin_edit_preview(ctx));
                    }
                    let preview = app.plugins.staged.take().unwrap();
                    app.confirm_preview(preview);
                    assert!(app.editor.undo(), "{id}: {:?}", app.error);
                    assert!(!app.editor.is_dirty());
                }
            }
            app.plugin_action(Action::Disable(entry.manifest.id.clone()));
            super::super::tests::settle(&mut app);
        }
        app.plugins.shutdown().unwrap();
    }
}
