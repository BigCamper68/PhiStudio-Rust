use super::*;
use crate::scroll::TouchScroll as _;
use phistudio_sdk::Contribution;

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
        let allow_docking = !self.shell_without_sidebar();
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
            let labels = widgets::Labels::new(&self.plugins.registry, &panel.origin);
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
            crate::window::Window::new(
                labels.tr(&title),
                egui::Id::unique(("plugin-panel", &plugin, &id)),
            )
            .open(&mut open)
            .default_width(360.)
            .default_pos([
                64.,
                if ctx.viewport_rect().height() < 500. {
                    36.
                } else {
                    72.
                },
            ])
            .resize(|r| {
                r.max_size([
                    (ctx.viewport_rect().width() - 32.).max(180.),
                    (ctx.viewport_rect().height() - 100.).max(120.),
                ])
            })
            .show(ctx, |ui| {
                if busy {
                    ui.disable()
                };
                egui::ScrollArea::vertical()
                    .id_salt(("plugin-scroll", &plugin, &id))
                    .max_height((ctx.viewport_rect().height() - 130.).max(100.))
                    .touch_show(ui, |ui| {
                        widgets::show(ui, &id, &mut panel.widgets, &mut events, &images, labels);
                        ui.separator();
                        dock = allow_docking
                            && crate::theme::rows::row(ui, "Dock in sidebar").clicked();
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
            let labels = widgets::Labels::new(&self.plugins.registry, &panel.origin);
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
                    ui.strong(labels.tr(&title));
                    widgets::show(ui, &id, &mut panel.widgets, &mut events, &images, labels);
                });
            });
            for (event, document) in events {
                self.plugin_ui_event(plugin.clone(), event, document);
            }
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
            .id_salt(("plugin-workspace", &key))
            .touch_show_y(ui, |ui| {
                if !self.plugin_page(ui, key.clone()) {
                    self.plugins.workspace_panel = None;
                }
            });
    }
    pub(crate) fn custom_editor_event(&mut self, owner: &Origin, id: &str, topic: &str) {
        if !self.plugins.registry.plugins.iter().any(|info| {
            info.origin.as_ref() == Some(owner)
                && info
                    .contributions
                    .iter()
                    .any(|c| matches!(c, Contribution::Event { topic: t } if t == topic))
        }) || self
            .plugins
            .runtime
            .as_ref()
            .is_none_or(|r| !r.is_current(owner))
        {
            return;
        }
        let context = self.plugin_context(false);
        let version = context.version;
        if let Err(error) = self.plugins.submit(
            Action::Notify {
                plugin: owner.plugin.clone(),
                topic: topic.into(),
                payload: json!({"editor":id}),
                context,
            },
            Some(version),
        ) {
            self.error = Some(error);
        }
    }

    pub(crate) fn editor_surface(&mut self, ui: &mut egui::Ui, owner: &Origin, id: &str) {
        let key = (owner.plugin.clone(), id.into());
        let Some(runtime) = self.plugins.runtime.as_ref() else {
            return;
        };
        let Some(panel) = self
            .plugins
            .panels
            .get_mut(&key)
            .filter(|p| &p.origin == owner)
        else {
            return;
        };
        if !runtime.is_current(owner) {
            return;
        }
        panel.open = false;
        let images = self
            .plugins
            .images
            .widgets(ui.ctx(), runtime, owner, &panel.widgets);
        let [
            Widget::InteractiveCanvas {
                id: widget,
                fps,
                transform,
                layers,
                ..
            },
        ] = panel.widgets.as_slice()
        else {
            ui.label(crate::i18n::tr("Expected an interactive canvas"));
            return;
        };
        let response = ui.push_id(&key, |ui| {
            widgets::surface(
                ui,
                widget,
                ui.available_height().max(1.),
                *fps,
                *transform,
                layers,
                &images,
            )
        });
        if let Some(value) = response.inner {
            let event = UiEvent {
                panel: key.1,
                widget: widget.clone(),
                value,
            };
            self.plugin_ui_event(key.0, event, false);
        }
    }

    pub(crate) fn plugin_page(&mut self, ui: &mut egui::Ui, key: (String, String)) -> bool {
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
        let labels = widgets::Labels::new(&self.plugins.registry, &panel.origin);
        ui.push_id(&key, |ui| {
            ui.strong(labels.tr(&title));
            ui.add_enabled_ui(enabled, |ui| {
                widgets::show(ui, &key.1, &mut panel.widgets, &mut events, &images, labels)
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
            if info.editor_buttons().is_some() {
                continue;
            }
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
                    entries.push((
                        origin.clone(),
                        id.clone(),
                        widgets::Labels::new(&self.plugins.registry, origin).tr(title),
                    ));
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
