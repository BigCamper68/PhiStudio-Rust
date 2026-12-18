use super::*;
use crate::scroll::TouchScroll as _;
use phistudio_plugins::{Action, Status};
use phistudio_sdk::{Backend, Contribution};

impl Workbench {
    pub(crate) fn plugin_windows(&mut self, ctx: &egui::Context) {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        self.poll_plugin_reload(ctx);
        if self
            .plugins
            .runtime
            .as_ref()
            .is_some_and(|r| r.has_background_work())
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if !self.show_projects {
            self.plugins.open = false;
        }
        if self.plugins.open {
            self.start_plugins(self.workspace.root.clone());
            let mut open = true;
            crate::i18n::window("Plugins")
                .id(egui::Id::new("plugins-manager"))
                .open(&mut open)
                .default_width(430.)
                .default_pos([42., 52.])
                .resize(|r| {
                    r.max_size([
                        (ctx.screen_rect().width() - 32.).max(180.),
                        (ctx.screen_rect().height() - 100.).max(120.),
                    ])
                })
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .id_source("plugins-manager-scroll")
                        .max_height((ctx.screen_rect().height() - 130.).max(100.))
                        .touch_show(ui, |ui| {
                            let enabled = self.plugins.permission_review.is_none();
                            ui.add_enabled_ui(enabled, |ui| self.plugins_manager(ui));
                        });
                });
            self.plugins.open = open;
        }
        self.plugin_permission_window(ctx);
        self.plugin_edit_preview(ctx);
        let panels: Vec<_> = self
            .plugins
            .registry
            .plugins
            .iter()
            .filter(|_| !self.show_projects)
            .flat_map(|p| {
                p.contributions.iter().filter_map(move |c| match c {
                    Contribution::Panel {
                        id,
                        title,
                        location: PanelLocation::Window,
                        ..
                    } => Some((p.manifest.id.clone(), id.clone(), title.clone())),
                    _ => None,
                })
            })
            .collect();
        let busy = self.plugins.busy() || self.modal_open();
        let mut events = vec![];
        for (plugin, id, title) in panels {
            if self
                .plugins
                .dialog
                .as_ref()
                .is_some_and(|d| d.origin.plugin == plugin && d.panel == id)
            {
                continue;
            }
            let Some(panel) = self.plugins.panels.get_mut(&(plugin.clone(), id.clone())) else {
                continue;
            };
            if !panel.open {
                continue;
            }
            let images = self
                .plugins
                .runtime
                .as_ref()
                .map(|runtime| {
                    self.plugins
                        .images
                        .widgets(ctx, runtime, &panel.origin, &panel.widgets)
                })
                .unwrap_or_default();
            let mut open = true;
            let mut dock = false;
            let mut workspace = false;
            crate::i18n::window(&title)
                .id(egui::Id::new(("plugin-panel", &plugin, &id)))
                .open(&mut open)
                .default_width(360.)
                .default_pos([64., 72.])
                .resize(|r| {
                    r.max_size([
                        (ctx.screen_rect().width() - 32.).max(180.),
                        (ctx.screen_rect().height() - 100.).max(120.),
                    ])
                })
                .show(ctx, |ui| {
                    ui.set_enabled(!busy);
                    egui::ScrollArea::vertical()
                        .id_source(("plugin-scroll", &plugin, &id))
                        .max_height((ctx.screen_rect().height() - 130.).max(100.))
                        .touch_show(ui, |ui| {
                            widgets::show(ui, &id, &mut panel.widgets, &mut events, &images);
                            ui.separator();
                            dock = crate::theme::rows::row(ui, "Dock in sidebar").clicked();
                            workspace = crate::theme::rows::row(ui, "Open workspace").clicked();
                        });
                });
            panel.open = open && !workspace;
            if workspace {
                self.plugins.workspace_panel = Some((plugin.clone(), id.clone()));
                self.timeline.drag = None;
                self.draft = None;
            }
            if dock {
                self.dock_plugin_panel(plugin.clone(), id);
            }
            for (event, document) in events.drain(..) {
                self.plugin_ui_event(plugin.clone(), event, document);
            }
        }
        if !self.show_projects {
            self.plugin_track_windows(ctx);
        }
        self.plugin_dialog_window(ctx);
        self.plugin_provider_windows(ctx);
        self.plugin_file_hook_window(ctx);
        self.plugin_editor_action_window(ctx);
    }
    pub(crate) fn plugin_panels(&mut self, ui: &mut egui::Ui, location: PanelLocation) {
        let panels: Vec<_> = self
            .plugins
            .registry
            .plugins
            .iter()
            .flat_map(|p| {
                p.contributions.iter().filter_map(move |c| match c {
                    Contribution::Panel {
                        id,
                        title,
                        location: l,
                        ..
                    } if *l == location => Some((p.manifest.id.clone(), id.clone(), title.clone())),
                    _ => None,
                })
            })
            .collect();
        let busy = self.plugins.busy() || self.modal_open();
        for (plugin, id, title) in panels {
            let Some(panel) = self.plugins.panels.get_mut(&(plugin.clone(), id.clone())) else {
                continue;
            };
            let mut events = vec![];
            let images = self
                .plugins
                .runtime
                .as_ref()
                .map(|runtime| {
                    self.plugins
                        .images
                        .widgets(ui.ctx(), runtime, &panel.origin, &panel.widgets)
                })
                .unwrap_or_default();
            ui.push_id((&plugin, &id), |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    ui.separator();
                    ui.strong(crate::i18n::tr(&title));
                    widgets::show(ui, &id, &mut panel.widgets, &mut events, &images);
                });
            });
            for (event, document) in events {
                self.plugin_ui_event(plugin.clone(), event, document);
            }
        }
    }
    fn plugins_manager(&mut self, ui: &mut egui::Ui) {
        let busy = self.plugins.busy();
        if busy {
            ui.label(crate::i18n::tr("Working…"));
            ui.ctx().request_repaint();
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new(crate::i18n::tr("Reload plugins")))
                .clicked()
            {
                self.plugins.settings.clear();
                self.plugin_action(Action::Reload);
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            if ui.button(crate::i18n::tr("Install plugin")).clicked() {
                self.files.request = Some(crate::files::FileRequest::PluginPackage);
            }
        });
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::i18n::tr("Plugin package path"));
            ui.add(egui::TextEdit::singleline(&mut self.plugins.import_path).desired_width(220.));
            if ui
                .add_enabled(
                    !busy && !self.plugins.import_path.trim().is_empty(),
                    egui::Button::new(crate::i18n::tr("Install plugin")),
                )
                .clicked()
            {
                let path = PathBuf::from(self.plugins.import_path.trim());
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.install_plugin(MediaFile::new(path, name, false));
            }
        });
        for (key, error) in &self.plugins.effect_errors {
            if let Some(info) = self
                .plugins
                .registry
                .plugins
                .iter()
                .find(|p| p.manifest.id == key.plugin)
                && info
                    .origin
                    .as_ref()
                    .is_some_and(|o| o.generation == key.generation)
            {
                ui.small(crate::i18n::tr("Preview effect error"));
                ui.colored_label(
                    crate::theme::flick(),
                    format!(
                        "{} · {} / {}: {error}",
                        key.plugin, key.contribution, key.pass
                    ),
                );
            }
        }
        self.catalog_ui(ui);
        ui.collapsing(crate::i18n::tr("Plugin diagnostics"), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.plugins.filter)
                    .hint_text(crate::i18n::tr("Search"))
                    .desired_width(ui.available_width()),
            );
            let filter = self.plugins.filter.to_lowercase();
            for entry in &self.plugins.registry.plugins {
                let d = &entry.diagnostics;
                let id = &entry.manifest.id;
                ui.strong(id);
                ui.small(format!(
                    "{} × · Σ {} µs · max {} µs · ⚠ {}",
                    d.calls, d.total_microseconds, d.maximum_microseconds, d.failures
                ));
                for call in d.recent.iter().rev().filter(|c| {
                    format!("{id} {}", c.callback)
                        .to_lowercase()
                        .contains(&filter)
                }) {
                    let marker = if call.failed { "⚠" } else { "✓" };
                    ui.monospace(format!(
                        "{marker} {} · {} µs",
                        call.callback, call.microseconds
                    ));
                    if let Some(bytes) = call.execution.memory_bytes {
                        ui.small(format!("{} KiB", bytes / 1024));
                    }
                }
            }
        });
        let diagnostics = self.plugins.registry.diagnostics.clone();
        for error in diagnostics {
            ui.colored_label(crate::theme::flick(), error);
        }
        if self.plugins.registry.plugins.is_empty() && !busy {
            ui.label(crate::i18n::tr("No plugins installed"));
        }
        let plugins = self.plugins.registry.plugins.clone();
        for info in plugins {
            let id = &info.manifest.id;
            ui.push_id(id, |ui| {
                ui.separator();
                ui.strong(&info.manifest.name);
                ui.small(format!("{} · {}", id, info.manifest.version));
                ui.small(crate::i18n::tr(match info.manifest.backend {
                    Backend::Builtin => "Built-in plugin",
                    Backend::Wasm { .. } => "Wasm plugin",
                    Backend::Native { .. } => "Native plugin",
                }));
                if !info.manifest.description.is_empty() {
                    ui.label(&info.manifest.description);
                }
                if let Status::Failed(error) = &info.status {
                    ui.colored_label(crate::theme::flick(), error);
                }
                ui.horizontal_wrapped(|ui| {
                    if info.status == Status::Enabled {
                        if ui.button(crate::i18n::tr("Disable plugin")).clicked() {
                            self.plugin_action(Action::Disable(id.clone()));
                        }
                    } else if ui
                        .add_enabled(!busy, egui::Button::new(crate::i18n::tr("Enable plugin")))
                        .clicked()
                    {
                        let approved = matches!(info.manifest.backend, Backend::Builtin)
                            || self.plugins.registry.permissions.get(id).is_some_and(|p| {
                                p.validate(&info.manifest).is_ok()
                                    && (!matches!(info.manifest.backend, Backend::Native { .. })
                                        || p.granted.native)
                            });
                        if approved {
                            self.plugin_action(Action::Enable(id.clone()));
                        } else {
                            self.review_plugin_permissions(&info);
                        }
                    }
                    if !matches!(info.manifest.backend, Backend::Builtin)
                        && ui
                            .add_enabled(
                                !busy,
                                egui::Button::new(crate::i18n::tr("Plugin permissions")),
                            )
                            .clicked()
                    {
                        self.review_plugin_permissions(&info);
                    }
                    if !matches!(info.manifest.backend, Backend::Builtin)
                        && ui
                            .add_enabled(!busy, egui::Button::new(crate::i18n::tr("Remove plugin")))
                            .clicked()
                    {
                        self.plugin_action(Action::Remove(id.clone()));
                    }
                });
            });
        }
    }
}

impl Workbench {
    pub(crate) fn dock_plugin_panel(&mut self, plugin: String, id: String) {
        let key = (plugin, id);
        let Some(view) = self.plugins.panels.get_mut(&key) else {
            return;
        };
        view.open = false;
        self.plugins.docked.insert(format!("{}/{}", key.0, key.1));
        if self.plugins.workspace_panel.as_ref() == Some(&key) {
            self.plugins.workspace_panel = None;
        }
        self.plugins.active_panel = Some(key);
        self.open_panel(crate::workbench::Panel::Plugin);
    }
    pub(crate) fn float_plugin_panel(&mut self) {
        if let Some(key) = self.plugins.active_panel.take() {
            self.plugins.docked.remove(&format!("{}/{}", key.0, key.1));
            if let Some(panel) = self.plugins.panels.get_mut(&key) {
                panel.open = true;
            }
        }
    }
    pub(crate) fn docked_plugin_ui(&mut self, ui: &mut egui::Ui) {
        let Some(key) = self.plugins.active_panel.clone() else {
            self.panel_back();
            return;
        };
        if !self.plugin_page(ui, key) {
            self.panel_back();
        }
    }
    pub(crate) fn plugin_workspace_ui(&mut self, ui: &mut egui::Ui) {
        let Some(key) = self.plugins.workspace_panel.clone() else {
            return;
        };
        self.timeline.area = egui::Rect::NOTHING;
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::i18n::tr("Back to timeline")).clicked() {
                self.plugins.workspace_panel = None;
            }
            if ui.button(crate::i18n::tr("Dock in sidebar")).clicked() {
                self.dock_plugin_panel(key.0.clone(), key.1.clone());
            }
        });
        egui::ScrollArea::vertical()
            .id_source(("plugin-workspace", &key))
            .touch_show_y(ui, |ui| {
                if !self.plugin_page(ui, key.clone()) {
                    self.plugins.workspace_panel = None;
                }
            });
    }
    fn plugin_page(&mut self, ui: &mut egui::Ui, key: (String, String)) -> bool {
        let Some(title) = self
            .plugins
            .registry
            .plugins
            .iter()
            .filter(|p| p.manifest.id == key.0)
            .flat_map(|p| &p.contributions)
            .find_map(|c| match c {
                Contribution::Panel { id, title, .. } if id == &key.1 => Some(title.clone()),
                _ => None,
            })
        else {
            return false;
        };
        let enabled = !self.plugins.busy() && !self.modal_open();
        let Some(panel) = self.plugins.panels.get_mut(&key) else {
            return false;
        };
        if panel.open {
            return true;
        }
        let images = self
            .plugins
            .runtime
            .as_ref()
            .map(|r| {
                self.plugins
                    .images
                    .widgets(ui.ctx(), r, &panel.origin, &panel.widgets)
            })
            .unwrap_or_default();
        let mut events = vec![];
        ui.push_id(&key, |ui| {
            ui.strong(crate::i18n::tr(title));
            ui.add_enabled_ui(enabled, |ui| {
                widgets::show(ui, &key.1, &mut panel.widgets, &mut events, &images)
            });
        });
        for (event, document) in events {
            self.plugin_ui_event(key.0.clone(), event, document);
        }
        true
    }

    pub(crate) fn plugin_tools(&mut self, ui: &mut egui::Ui) {
        let mut entries = vec![];
        for info in &self.plugins.registry.plugins {
            let Some(origin) = &info.origin else { continue };
            for c in &info.contributions {
                if let Contribution::Panel {
                    id,
                    title,
                    location: PanelLocation::Window,
                    ..
                } = c
                    && self
                        .plugins
                        .panels
                        .contains_key(&(origin.plugin.clone(), id.clone()))
                {
                    entries.push((origin.clone(), id.clone(), title.clone()));
                }
            }
        }
        if !entries.is_empty() {
            ui.collapsing(crate::i18n::tr("Plugins"), |ui| {
                for (origin, id, title) in entries {
                    ui.push_id((&origin.plugin, &id), |ui| {
                        if crate::theme::rows::row(ui, &title).clicked() {
                            self.dock_plugin_panel(origin.plugin.clone(), id.clone());
                        }
                    });
                }
            });
        }
    }
}
