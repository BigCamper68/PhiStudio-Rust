//! The bundled index is part of the editor build. Installation uses the same
//! worker, package limits and permission review as user-selected Wasm ZIPs.
use super::*;
use crate::i18n::tr;
use phistudio_sdk::Manifest;
use std::sync::OnceLock;
const TOOLS: &[u8] = include_bytes!("../../../../assets/plugin-catalog/tools.wasm");
const LINTER: &[u8] = include_bytes!("../../../../assets/plugin-catalog/linter.wasm");
pub(crate) struct Entry {
    category: String,
    pub(crate) manifest: Manifest,
    pub(crate) module: &'static [u8],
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
#[derive(Default)]
pub(super) struct Catalog {
    category: usize,
    screenshots: BTreeMap<String, egui::TextureHandle>,
    loading: Option<std::sync::mpsc::Receiver<(String, egui::ColorImage)>>,
}
impl Catalog {
    fn preview(&mut self, ui: &mut egui::Ui, id: &str) {
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok((key, img)) => {
                    self.screenshots.insert(
                        key,
                        ui.ctx().load_texture(
                            "plugin-screenshot",
                            img,
                            egui::TextureOptions::LINEAR,
                        ),
                    );
                    self.loading = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loading = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(texture) = self.screenshots.get(id) {
            let size = texture.size_vec2();
            ui.image(
                texture.id(),
                size * (ui.available_width() / size.x).clamp(0., 1.),
            );
            return;
        }
        if self.loading.is_none() {
            let bytes: &[u8] = match id {
                "phistudio.chart-linter" => include_bytes!(
                    "../../../../assets/plugin-catalog/screens/phistudio.chart-linter.png"
                ),
                "studio.beat" => {
                    include_bytes!("../../../../assets/plugin-catalog/screens/studio.beat.png")
                }
                "studio.difficulty" => include_bytes!(
                    "../../../../assets/plugin-catalog/screens/studio.difficulty.png"
                ),
                "studio.easing" => {
                    include_bytes!("../../../../assets/plugin-catalog/screens/studio.easing.png")
                }
                "studio.hands" => {
                    include_bytes!("../../../../assets/plugin-catalog/screens/studio.hands.png")
                }
                "studio.image" => {
                    include_bytes!("../../../../assets/plugin-catalog/screens/studio.image.png")
                }
                "studio.motion" => {
                    include_bytes!("../../../../assets/plugin-catalog/screens/studio.motion.png")
                }
                "studio.optimizer" => {
                    include_bytes!("../../../../assets/plugin-catalog/screens/studio.optimizer.png")
                }
                "studio.particles" => {
                    include_bytes!("../../../../assets/plugin-catalog/screens/studio.particles.png")
                }
                "studio.pattern" => {
                    include_bytes!("../../../../assets/plugin-catalog/screens/studio.pattern.png")
                }

                _ => return,
            };
            let key = id.to_owned();
            let (tx, rx) = std::sync::mpsc::channel();
            self.loading = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                if let Ok(img) = image::load_from_memory(bytes) {
                    let rgba = img.to_rgba8();
                    let _ = tx.send((
                        key,
                        egui::ColorImage::from_rgba_unmultiplied(
                            [rgba.width() as usize, rgba.height() as usize],
                            rgba.as_raw(),
                        ),
                    ));
                }
                ctx.request_repaint();
            });
        }
        ui.spinner();
    }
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
        if let Some(info) = installed
            && info.status != phistudio_plugins::Status::Disabled
        {
            self.plugin_action(Action::Disable(info.manifest.id.clone()));
        }
        self.plugin_action(Action::Catalog {
            manifest: Box::new(entry.manifest.clone()),
            module: entry.module,
            update: installed.is_some(),
        });
    }

    pub(super) fn catalog_ui(&mut self, ui: &mut egui::Ui, filter: &str) {
        let busy = self.plugins.busy();
        let state = &mut self.plugins.catalog;
        let categories = ["All categories", "Analysis", "Generation", "Maintenance"];
        ui.horizontal_wrapped(|ui| {
            for (i, name) in categories.iter().enumerate() {
                ui.selectable_value(&mut state.category, i, tr(name));
            }
        });
        let category = state.category;
        let mut found = false;
        for entry in entries() {
            let m = &entry.manifest;
            if category != 0 && categories[category] != entry.category
                || !super::manager::matches_filter(m, filter)
            {
                continue;
            }
            found = true;
            let existing = self
                .plugins
                .registry
                .plugins
                .iter()
                .find(|p| p.manifest.id == m.id)
                .cloned();
            let update = existing
                .as_ref()
                .and_then(|p| update_for(&p.manifest))
                .is_some();
            super::manager::card(ui, &m.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&m.name);
                    ui.colored_label(crate::theme::tap(), tr(&entry.category));
                    ui.small(m.version.to_string());
                    if existing.is_some() && !update {
                        ui.colored_label(crate::theme::accent(), tr("Installed"));
                    } else if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(tr(if update {
                                "Update plugin"
                            } else {
                                "Install plugin"
                            })),
                        )
                        .clicked()
                    {
                        self.install_catalog_entry(entry, existing.as_ref());
                    }
                });
                ui.label(tr(&m.description));
                ui.small(
                    m.capabilities
                        .iter()
                        .map(|c| tr(c.title()))
                        .collect::<Vec<_>>()
                        .join(" · "),
                );
                ui.collapsing(tr("Preview"), |ui| self.plugins.catalog.preview(ui, &m.id));
            });
        }
        if !found {
            ui.label(tr("No matching plugins"));
        }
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
                module: entry.module,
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
                module: entry.module,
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
