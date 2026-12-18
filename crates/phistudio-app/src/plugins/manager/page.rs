use super::*;
use egui::{RichText, Ui, vec2};

impl Workbench {
    pub(super) fn plugin_profile(&mut self, ui: &mut Ui, id: &str) {
        // Look up live metadata again after installation, replacement or revocation.
        let info = self
            .plugins
            .registry
            .plugins
            .iter()
            .find(|p| p.manifest.id == id)
            .cloned();
        let entry = catalog::find(id);
        let Some(m) = info
            .as_ref()
            .map(|p| &p.manifest)
            .or_else(|| entry.map(|e| &e.manifest))
        else {
            self.plugins.manager.page = None;
            self.plugins.manager.removing = false;
            ui.ctx().request_repaint();
            return;
        };
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(
                vec2(
                    ui.available_width() - 36. - ui.spacing().item_spacing.x,
                    64.,
                ),
                egui::Sense::hover(),
            );
            rows::identity(ui, rect, m, info.as_ref(), true);
            if close_button(ui) {
                self.plugins.manager.page = None;
                self.plugins.manager.removing = false;
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_source(("plugin-profile", id))
            .auto_shrink([false, false])
            .min_scrolled_height(0.)
            .touch_show(ui, |ui| {
                self.manager_errors(ui);
                let wide = ui.available_width() >= 508.;
                let actions = if wide {
                    (ui.available_width() * 0.29).clamp(194., 290.)
                } else {
                    ui.available_width()
                };
                let layout = if wide {
                    egui::Layout::left_to_right(egui::Align::Min)
                } else {
                    egui::Layout::top_down(egui::Align::Min)
                };
                ui.with_layout(layout, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(actions);
                        self.page_actions(ui, m, info.as_ref());
                    });
                    if wide {
                        ui.add_space(10.);
                    }
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        about(ui, m, entry);
                        if let Some(info) = &info {
                            self.plugin_errors(ui, info);
                            if !m.settings.is_empty() {
                                card(ui, "settings", |ui| {
                                    ui.heading(tr("Settings"));
                                    self.plugin_settings(ui, info);
                                });
                            }
                        }
                        if !m.capabilities.is_empty() {
                            card(ui, "access", |ui| {
                                ui.heading(tr("Requested permissions"));
                                ui.horizontal_wrapped(|ui| {
                                    for capability in &m.capabilities {
                                        let text = tr(capability.title());
                                        if info
                                            .as_ref()
                                            .is_some_and(|p| p.granted.contains(capability))
                                        {
                                            ui.colored_label(theme::accent(), format!("✓ {text}"));
                                        } else {
                                            ui.label(text);
                                        }
                                        ui.add_space(8.);
                                    }
                                });
                                for origin in &m.network.origins {
                                    ui.small(origin);
                                }
                            });
                        }
                    });
                });
            });
    }

    fn page_actions(&mut self, ui: &mut Ui, m: &Manifest, info: Option<&PluginInfo>) {
        let size = vec2(ui.available_width(), 38.);
        let busy = self.plugins.busy();
        if self.plugins.manager.removing {
            ui.label(format!("{} · {}?", tr("Remove plugin"), m.name));
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(RichText::new(tr("Confirm")).color(theme::flick()))
                        .min_size(size),
                )
                .clicked()
            {
                self.plugin_action(Action::Remove(m.id.clone()));
                self.plugins.manager.removing = false;
                self.plugins.manager.page = None;
            }
            if ui
                .add_sized(size, egui::Button::new(tr("Cancel")))
                .clicked()
            {
                self.plugins.manager.removing = false;
            }
            return;
        }
        self.plugin_primary(ui, m, info, size);
        if let Some(info) = info.filter(|p| !matches!(p.manifest.backend, Backend::Builtin)) {
            if catalog::update_for(m).is_some() {
                ui.small(tr("Review permissions after updating."));
                let label = if info.status == Status::Enabled {
                    "Disable plugin"
                } else {
                    "Enable plugin"
                };
                if ui
                    .add_enabled(!busy, egui::Button::new(tr(label)).min_size(size))
                    .clicked()
                {
                    self.toggle_plugin(info);
                }
            }
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(tr("Plugin permissions")).min_size(size),
                )
                .clicked()
            {
                self.review_plugin_permissions(info);
            }
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(RichText::new(tr("Remove plugin")).color(theme::flick()))
                        .min_size(size),
                )
                .clicked()
            {
                self.plugins.manager.removing = true;
            }
        }
    }
}

fn about(ui: &mut Ui, m: &Manifest, entry: Option<&catalog::Entry>) {
    card(ui, "about", |ui| {
        ui.heading(tr("About plugin"));
        if !m.description.is_empty() {
            ui.label(tr(&m.description));
        }
        if let Some(entry) = entry {
            ui.add_space(5.);
            ui.strong(tr("How to use"));
            ui.label(tr(
                "Open the plugin from Windows or Tools → Plugins in the editor.",
            ));
            ui.label(tr(entry.instructions()));
        }
        ui.separator();
        let kind = match m.backend {
            Backend::Builtin => "Built-in plugin",
            Backend::Wasm { .. } => "Wasm plugin",
            Backend::Native { .. } => "Native plugin",
        };
        ui.colored_label(
            theme::muted(),
            format!(
                "{}  ·  API {}  ·  PhiStudio {}",
                tr(kind),
                m.api,
                m.minimum_editor
            ),
        );
        if !m.authors.is_empty() {
            ui.label(format!("{}  ·  {}", tr("Author"), m.authors.join(", ")));
        }
        if !m.dependencies.is_empty() {
            ui.strong(tr("Dependencies"));
            for (name, version) in &m.dependencies {
                ui.label(format!("{name}  {version}"));
            }
        }
        if !m.conflicts.is_empty() {
            ui.strong(tr("Conflicts"));
            for name in &m.conflicts {
                ui.label(name);
            }
        }
    });
}
