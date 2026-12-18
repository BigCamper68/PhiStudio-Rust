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
    search: String,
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
impl Workbench {
    pub(super) fn catalog_ui(&mut self, ui: &mut egui::Ui) {
        let busy = self.plugins.busy();
        ui.collapsing(tr("Plugin catalog"), |ui| {
            let state = &mut self.plugins.catalog;
            ui.add(
                egui::TextEdit::singleline(&mut state.search)
                    .desired_width(ui.available_width())
                    .hint_text(tr("Search")),
            );
            let categories = ["All categories", "Analysis", "Generation", "Maintenance"];
            ui.horizontal_wrapped(|ui| {
                for (i, name) in categories.iter().enumerate() {
                    ui.selectable_value(&mut state.category, i, tr(name));
                }
            });
            let search = state.search.to_lowercase();
            let category = state.category;
            for entry in entries() {
                let m = &entry.manifest;
                if category != 0 && categories[category] != entry.category
                    || !format!("{} {} {}", m.id, m.name, m.description)
                        .to_lowercase()
                        .contains(&search)
                {
                    continue;
                }
                let existing = self
                    .plugins
                    .registry
                    .plugins
                    .iter()
                    .find(|p| p.manifest.id == m.id);
                let update = existing.is_some_and(|p| {
                    p.manifest.version < m.version
                        || (p.manifest.version == m.version
                            && p.manifest.minimum_editor != m.minimum_editor)
                });
                let installed = existing.is_some();
                let enabled =
                    existing.is_some_and(|p| p.status != phistudio_plugins::Status::Disabled);
                ui.push_id(&m.id, |ui| {
                    ui.separator();
                    ui.strong(&m.name);
                    ui.small(format!(
                        "{} · {} · {}",
                        tr(&entry.category),
                        m.version,
                        m.minimum_editor
                    ));
                    ui.label(&m.description);
                    ui.collapsing(tr("Preview"), |ui| self.plugins.catalog.preview(ui, &m.id));
                    ui.small(
                        m.capabilities
                            .iter()
                            .map(|c| tr(c.title()))
                            .collect::<Vec<_>>()
                            .join(" · "),
                    );
                    if installed && !update {
                        ui.label(tr("Installed"));
                    } else if update && enabled {
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr("Disable plugin")))
                            .clicked()
                        {
                            self.plugin_action(Action::Disable(m.id.clone()));
                        }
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
                        self.plugin_action(Action::Catalog {
                            manifest: Box::new(m.clone()),
                            module: entry.module,
                            update,
                        });
                    }
                });
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
            if id.starts_with("studio.") && id != "studio.beat" {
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
