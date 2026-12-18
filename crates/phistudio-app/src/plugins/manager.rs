//! Full-page plugin management in Projects.
use super::*;
use crate::{i18n::tr, scroll::TouchScroll as _, theme};
use phistudio_plugins::{PluginInfo, Status};
use phistudio_sdk::{Backend, Manifest};

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Tab {
    #[default]
    Installed,
    Catalog,
    Diagnostics,
}

#[derive(Default)]
pub(crate) struct Manager {
    pub(crate) tab: Tab,
    search: String,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    import: bool,
    remove: Option<String>,
    details: Option<String>,
}

pub(super) fn card(ui: &mut egui::Ui, id: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.push_id(id, |ui| {
        egui::Frame::group(ui.style())
            .fill(theme::panel())
            .inner_margin(egui::Margin::symmetric(12., 8.))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui);
            });
    });
    ui.add_space(3.);
}

pub(super) fn matches_filter(m: &Manifest, filter: &str) -> bool {
    filter.is_empty()
        || tr(&m.description).to_lowercase().contains(filter)
        || [&m.name, &m.id, &m.description]
            .iter()
            .any(|s| s.to_lowercase().contains(filter))
}

impl Workbench {
    pub(crate) fn plugin_manager_page(&mut self, ctx: &egui::Context) {
        self.start_plugins(self.workspace.root.clone());
        let background = ctx.available_rect();
        let short = background.height() < 400.;
        let gradient = &self.options.theme_gradient;
        let fill = if gradient.enabled {
            egui::Color32::TRANSPARENT
        } else {
            theme::base()
        };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(
                        if background.width() < 550. { 8. } else { 20. },
                        if short { 8. } else { 16. },
                    )),
            )
            .show(ctx, |ui| {
                if self.options.theme_gradient.enabled {
                    theme::gradient::paint(ui.painter(), background, &self.options.theme_gradient);
                }
                ui.set_enabled(!self.modal_open_except_projects());
                self.manager_header(ui);
                let tab = self.plugins.manager.tab;
                let filter = self.plugins.manager.search.trim().to_lowercase();
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_source(("plugin-page", tab))
                    .auto_shrink([false, false])
                    .touch_show(ui, |ui| {
                        if let Some(error) = self.error.clone() {
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("×").clicked() {
                                    self.error = None;
                                }
                                ui.colored_label(theme::flick(), error);
                            });
                        }
                        for error in &self.plugins.registry.diagnostics {
                            ui.colored_label(theme::flick(), error);
                        }
                        match tab {
                            Tab::Installed => self.installed_plugins(ui, &filter),
                            Tab::Catalog => self.catalog_ui(ui, &filter),
                            Tab::Diagnostics => self.plugin_diagnostics(ui, &filter),
                        }
                    });
                if self.plugins.permissions_open() {
                    ui.painter()
                        .rect_filled(background, 0., egui::Color32::from_black_alpha(88));
                }
            });
    }

    fn manager_header(&mut self, ui: &mut egui::Ui) {
        let busy = self.plugins.busy();
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("←  {}", tr("Projects"))).clicked() {
                self.plugins.open = false;
            }
            ui.heading(tr("Plugins"));
            if busy {
                ui.spinner();
                ui.ctx().request_repaint();
            }
            let actions = ["Import…", "Reload plugins"]
                .iter()
                .map(|label| {
                    ui.painter()
                        .layout_no_wrap(
                            tr(label),
                            egui::TextStyle::Button.resolve(ui.style()),
                            theme::text(),
                        )
                        .size()
                        .x
                        + 2. * ui.spacing().button_padding.x
                })
                .sum::<f32>();
            let space =
                ui.available_size_before_wrap().x - actions - 3. * ui.spacing().item_spacing.x;
            if space > 0. {
                ui.add_space(space);
            }
            if ui
                .add_enabled(!busy, egui::Button::new(tr("Import…")))
                .clicked()
            {
                #[cfg(any(target_os = "android", target_os = "ios"))]
                {
                    self.files.request = Some(crate::files::FileRequest::PluginPackage);
                }
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    self.plugins.manager.import = !self.plugins.manager.import;
                }
            }
            if ui
                .add_enabled(!busy, egui::Button::new(tr("Reload plugins")))
                .clicked()
            {
                self.plugins.settings.clear();
                self.plugin_action(Action::Reload);
            }
        });
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if self.plugins.manager.import {
            ui.horizontal_wrapped(|ui| {
                let width = (ui.available_width() - 185.).max(100.);
                ui.add(
                    crate::form::text_field(ui, &mut self.plugins.import_path)
                        .desired_width(width)
                        .hint_text(tr("Plugin package path")),
                );
                if ui
                    .add_enabled(
                        !busy && !self.plugins.import_path.trim().is_empty(),
                        egui::Button::new(tr("Install plugin")),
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
                    self.plugins.manager.import = false;
                    self.plugins.manager.tab = Tab::Installed;
                }
            });
        }
        let manager = &mut self.plugins.manager;
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in [
                (
                    Tab::Installed,
                    format!(
                        "{}  {}",
                        tr("Installed"),
                        self.plugins.registry.plugins.len()
                    ),
                ),
                (
                    Tab::Catalog,
                    format!("{}  {}", tr("Catalog"), catalog::entries().len()),
                ),
                (Tab::Diagnostics, tr("Diagnostics")),
            ] {
                if ui.selectable_value(&mut manager.tab, tab, label).changed() {
                    manager.remove = None;
                    manager.search.clear();
                }
            }
            if ui.available_size_before_wrap().x < 145. {
                ui.end_row();
            }
            crate::form::search(
                ui,
                "plugin-search",
                &mut manager.search,
                "Search",
                ui.available_size_before_wrap().x.min(360.),
            );
        });
    }

    fn installed_plugins(&mut self, ui: &mut egui::Ui, filter: &str) {
        let mut found = false;
        for info in self.plugins.registry.plugins.clone() {
            if !matches_filter(&info.manifest, filter) {
                continue;
            }
            found = true;
            let m = &info.manifest;
            let id = &m.id;
            card(ui, id, |ui| {
                self.installed_actions(ui, &info);
                if let Status::Failed(error) = &info.status {
                    ui.colored_label(theme::flick(), error);
                }
                for (key, error) in &self.plugins.effect_errors {
                    if key.plugin == *id
                        && info
                            .origin
                            .as_ref()
                            .is_some_and(|o| o.generation == key.generation)
                    {
                        ui.colored_label(
                            theme::flick(),
                            format!(
                                "{} · {} / {}: {error}",
                                tr("Preview effect error"),
                                key.contribution,
                                key.pass
                            ),
                        );
                    }
                }
                if let Some(entry) = catalog::update_for(m) {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !self.plugins.busy(),
                                egui::Button::new(tr("Update plugin")),
                            )
                            .clicked()
                        {
                            self.install_catalog_entry(entry, Some(&info));
                        }
                        ui.small(tr("Review permissions after updating."));
                    });
                }
            });
        }
        if !found && !self.plugins.busy() {
            ui.label(tr(if filter.is_empty() {
                "No plugins installed"
            } else {
                "No matching plugins"
            }));
            if ui.button(tr("Plugin catalog")).clicked() {
                self.plugins.manager.search.clear();
                self.plugins.manager.tab = Tab::Catalog;
            }
        }
    }

    fn installed_actions(&mut self, ui: &mut egui::Ui, info: &PluginInfo) {
        let m = &info.manifest;
        let id = &m.id;
        let builtin = matches!(m.backend, Backend::Builtin);
        let busy = self.plugins.busy();
        ui.horizontal_wrapped(|ui| {
            let width = (ui.available_width() - 405.)
                .max(156.)
                .min(ui.available_width());
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.strong(&m.name);
                ui.horizontal_wrapped(|ui| {
                    ui.small(m.version.to_string());
                    if info.status == Status::Enabled {
                        ui.colored_label(theme::accent(), tr("Enabled"));
                    } else {
                        ui.colored_label(theme::muted(), tr("Disabled"));
                    }
                });
            });
            if info.status == Status::Enabled {
                if ui.button(tr("Disable plugin")).clicked() {
                    self.plugin_action(Action::Disable(id.clone()));
                }
            } else if ui
                .add_enabled(!busy, egui::Button::new(tr("Enable plugin")))
                .clicked()
            {
                let approved = builtin
                    || self.plugins.registry.permissions.get(id).is_some_and(|p| {
                        p.validate(m).is_ok()
                            && (!matches!(m.backend, Backend::Native { .. }) || p.granted.native)
                    });
                if approved {
                    self.plugin_action(Action::Enable(id.clone()));
                } else {
                    self.review_plugin_permissions(info);
                }
            }
            if !builtin
                && ui
                    .add_enabled(!busy, egui::Button::new(tr("Plugin permissions")))
                    .clicked()
            {
                self.review_plugin_permissions(info);
            }
            let expanded = self.plugins.manager.details.as_ref() == Some(id);
            if ui.selectable_label(expanded, tr("Details")).clicked() {
                self.plugins.manager.details = (!expanded).then(|| id.clone());
                self.plugins.manager.remove = None;
            }
        });
        if self.plugins.manager.details.as_ref() != Some(id) {
            return;
        }
        ui.separator();
        ui.small(format!(
            "{} · {}",
            id,
            tr(match m.backend {
                Backend::Builtin => "Built-in plugin",
                Backend::Wasm { .. } => "Wasm plugin",
                Backend::Native { .. } => "Native plugin",
            })
        ));
        if !m.description.is_empty() {
            ui.label(tr(&m.description));
        }
        if !builtin
            && self.plugins.manager.remove.as_ref() != Some(id)
            && ui
                .add_enabled(
                    !busy,
                    egui::Button::new(
                        egui::RichText::new(tr("Remove plugin")).color(theme::flick()),
                    ),
                )
                .clicked()
        {
            self.plugins.manager.remove = Some(id.clone());
        }
        if self.plugins.manager.remove.as_ref() == Some(id) {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    theme::flick(),
                    format!("{} · {}?", tr("Remove plugin"), m.name),
                );
                if ui
                    .add_enabled(!busy, egui::Button::new(tr("Confirm")))
                    .clicked()
                {
                    self.plugin_action(Action::Remove(id.clone()));
                    self.plugins.manager.remove = None;
                }
                if ui.button(tr("Cancel")).clicked() {
                    self.plugins.manager.remove = None;
                }
            });
        }
    }

    fn plugin_diagnostics(&self, ui: &mut egui::Ui, filter: &str) {
        let mut found = false;
        for p in &self.plugins.registry.plugins {
            let d = &p.diagnostics;
            let all = matches_filter(&p.manifest, filter);
            let matches = |callback: &str| all || callback.to_lowercase().contains(filter);
            if !all && !d.recent.iter().any(|c| matches(&c.callback)) {
                continue;
            }
            found = true;
            card(ui, &p.manifest.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&p.manifest.name);
                    ui.small(&p.manifest.id);
                    ui.colored_label(
                        if d.failures == 0 {
                            theme::accent()
                        } else {
                            theme::flick()
                        },
                        format!("{}  {}", tr("Errors"), d.failures),
                    );
                });
                egui::CollapsingHeader::new(format!(
                    "{}  {}  ·  Σ {:.2} ms  ·  {}  {:.2} ms",
                    tr("Calls"),
                    d.calls,
                    d.total_microseconds as f64 / 1000.,
                    tr("Peak"),
                    d.maximum_microseconds as f64 / 1000.
                ))
                .default_open(!all || d.failures > 0)
                .id_source(("calls", filter))
                .show(ui, |ui| {
                    if let Status::Failed(error) = &p.status {
                        ui.colored_label(theme::flick(), error);
                    }
                    for c in d.recent.iter().rev().filter(|c| matches(&c.callback)) {
                        let memory = c
                            .execution
                            .memory_bytes
                            .map(|n| format!("  ·  {:.1} MiB", n as f64 / 1048576.))
                            .unwrap_or_default();
                        ui.colored_label(
                            if c.failed {
                                theme::flick()
                            } else {
                                theme::muted()
                            },
                            format!(
                                "{}  {}  ·  {:.2} ms{memory}",
                                if c.failed { "⚠" } else { "✓" },
                                c.callback,
                                c.microseconds as f64 / 1000.
                            ),
                        );
                    }
                });
            });
        }
        if !found {
            ui.label(tr(if filter.is_empty() {
                "No plugins installed"
            } else {
                "No matching plugins"
            }));
        }
    }
}
