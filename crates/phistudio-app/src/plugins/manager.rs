//! Full-page plugin management in Projects.
use super::*;
use crate::{i18n::tr, scroll::TouchScroll as _, theme};
use phistudio_plugins::{PluginInfo, Status};
use phistudio_sdk::{Backend, Manifest};

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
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
    pub(crate) page: Option<String>,
    category: usize,
    removing: bool,
}

impl Manager {
    pub(super) fn back(&mut self) -> bool {
        std::mem::take(&mut self.removing) || self.page.take().is_some()
    }
}
mod icons;
mod page;
mod rows;

pub(super) fn card(ui: &mut egui::Ui, id: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.push_id(id, |ui| {
        egui::Frame::group(ui.style())
            .fill(theme::panel())
            .inner_margin(egui::Margin::symmetric(12, 8))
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
        if self.managed_storage {
            self.plugins.community.check(
                self.workspace.root.as_deref(),
                self.plugins.manager.tab == Tab::Catalog,
                false,
            );
        }
        if self.plugins.community.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let background = ctx.content_rect();
        let short = background.height() < 400.;
        let gradient = &self.options.theme_gradient;
        let fill = if gradient.enabled {
            egui::Color32::TRANSPARENT
        } else {
            theme::base()
        };
        ctx.root_ui(|root| {
            egui::CentralPanel::default_margins()
                .frame(
                    egui::Frame::new()
                        .fill(fill)
                        .inner_margin(egui::Margin::symmetric(
                            if background.width() < 550. { 8 } else { 20 },
                            if short { 8 } else { 20 },
                        )),
                )
                .show(root, |ui| {
                    if self.options.theme_gradient.enabled {
                        theme::gradient::paint(
                            ui.painter(),
                            background,
                            &self.options.theme_gradient,
                        );
                    }
                    if self.modal_open_except_projects() {
                        ui.disable()
                    };
                    let gutter = ui.spacing().scroll.bar_width
                        + ui.spacing().scroll.bar_inner_margin
                        + ui.spacing().scroll.bar_outer_margin;
                    let width = (ui.available_width() - gutter).max(1.);
                    let page = self.plugins.manager.page.clone();
                    if let Some(id) = page {
                        self.plugin_profile(ui, &id);
                    } else {
                        let mut reset = false;
                        ui.scope(|ui| {
                            ui.set_width(width);
                            reset = self.manager_header(ui, short);
                        });
                        let tab = self.plugins.manager.tab;
                        let filter = self.plugins.manager.search.trim().to_lowercase();
                        let mut list = egui::ScrollArea::vertical()
                            .id_salt(("plugin-page", tab))
                            .min_scrolled_height(0.);
                        if reset {
                            list = list.vertical_scroll_offset(0.);
                        }
                        list.touch_show(ui, |ui| {
                            ui.set_width(width);
                            self.manager_errors(ui);
                            match tab {
                                Tab::Installed | Tab::Catalog => self.plugin_list(ui, tab, &filter),
                                Tab::Diagnostics => self.plugin_diagnostics(ui, &filter),
                            }
                        });
                    }
                    if self.plugins.permissions_open() {
                        ui.painter().rect_filled(
                            background,
                            0.,
                            egui::Color32::from_black_alpha(88),
                        );
                    }
                })
        });
    }

    fn manager_errors(&mut self, ui: &mut egui::Ui) {
        if let Some(error) = self.error.clone() {
            ui.horizontal_wrapped(|ui| {
                if close_button(ui) {
                    self.error = None;
                }
                ui.colored_label(theme::flick(), tr(error));
            });
        }
        for error in &self.plugins.registry.diagnostics {
            ui.colored_label(theme::flick(), error);
        }
    }

    fn manager_header(&mut self, ui: &mut egui::Ui, short: bool) -> bool {
        let busy = self.plugins.busy();
        if busy {
            ui.ctx().request_repaint();
        }
        let gap = ui.spacing().item_spacing.x;
        let width = ui.available_width();
        let tools = ["Import…", "Reload plugins"].map(|s| button_width(ui, s).max(76.));
        let actions = tools.iter().sum::<f32>() + gap * 2.;
        let title = tr("Plugins");
        let heading = ui
            .painter()
            .layout_no_wrap(
                title.clone(),
                egui::TextStyle::Heading.resolve(ui.style()),
                theme::text(),
            )
            .size()
            .x;
        let inline = width - heading - 36. - 2. * gap - actions >= 130.;
        let mut reset = false;
        ui.horizontal(|ui| {
            ui.heading(title);
            let search = (ui.available_width() - 36. - gap - if inline { actions } else { 0. })
                .clamp(50., 380.);
            reset = crate::form::search(
                ui,
                "plugin-search",
                &mut self.plugins.manager.search,
                "Search plugins…",
                search,
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if close_button(ui) {
                    self.plugins.open = false;
                }
                if inline {
                    self.manager_tools(ui, tools, busy);
                }
            });
        });
        if !inline {
            ui.allocate_ui_with_layout(
                egui::vec2(width, 32.),
                egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
                |ui| {
                    self.manager_tools(ui, tools, busy);
                },
            );
        }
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
        ui.add_space(if short { 2. } else { 12. });
        let manager = &mut self.plugins.manager;
        let labels = [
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
                if self.plugins.community.entries.is_empty() {
                    tr("Catalog")
                } else {
                    format!(
                        "{}  {}",
                        tr("Catalog"),
                        self.plugins.community.entries.len()
                    )
                },
            ),
            (Tab::Diagnostics, tr("Diagnostics")),
        ];
        ui.horizontal(|ui| {
            let cell = (width - 2. * gap) / 3.;
            for (tab, label) in labels {
                let active = manager.tab == tab;
                let button = egui::Button::new(label)
                    .wrap()
                    .fill(if active {
                        ui.visuals().selection.bg_fill
                    } else {
                        theme::raised()
                    })
                    .stroke(if active {
                        ui.visuals().selection.stroke
                    } else {
                        ui.visuals().widgets.inactive.bg_stroke
                    });
                if ui.add_sized([cell, 32.], button).clicked() && !active {
                    manager.tab = tab;
                    manager.search.clear();
                    reset = true;
                }
            }
        });
        if manager.tab == Tab::Catalog {
            ui.horizontal_wrapped(|ui| {
                for (i, key) in CATEGORIES.iter().enumerate() {
                    reset |= ui
                        .selectable_value(&mut manager.category, i, tr(key))
                        .changed();
                }
            });
        }
        ui.add_space(if short { 2. } else { 12. });
        ui.separator();
        reset
    }

    fn manager_tools(&mut self, ui: &mut egui::Ui, widths: [f32; 2], busy: bool) {
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(tr("Reload plugins")).min_size(egui::vec2(widths[1], 32.)),
            )
            .clicked()
        {
            self.plugins.settings.clear();
            self.plugin_action(Action::Reload);
        }
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(tr("Import…")).min_size(egui::vec2(widths[0], 32.)),
            )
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
    }

    fn plugin_list(&mut self, ui: &mut egui::Ui, tab: Tab, filter: &str) {
        let mut found = false;
        if tab == Tab::Catalog {
            ui.horizontal_wrapped(|ui| {
                let community = &mut self.plugins.community;
                if ui
                    .add_enabled(!community.busy(), egui::Button::new(tr("Refresh")))
                    .clicked()
                {
                    community.check(self.workspace.root.as_deref(), true, true);
                }
                if community.busy() {
                    ui.spinner();
                } else if community.offline {
                    ui.colored_label(theme::flick(), tr("Catalog offline"));
                }
                ui.add_space(ui.spacing().item_spacing.x);
                ui.hyperlink_to(tr("Submit a plugin"), SUBMIT_URL);
            });
            let category = self.plugins.manager.category;
            for entry in self.plugins.community.entries.clone() {
                let manifest = &entry.manifest;
                if (category != 0 && CATEGORIES[category] != entry.category)
                    || !(matches_filter(manifest, filter) || entry.search.contains(filter))
                {
                    continue;
                }
                let info = self
                    .plugins
                    .registry
                    .plugins
                    .iter()
                    .find(|p| p.manifest.id == manifest.id)
                    .cloned();
                self.plugin_row(ui, manifest, info.as_ref());
                found = true;
            }
        } else {
            for info in self.plugins.registry.plugins.clone() {
                if !matches_filter(&info.manifest, filter) {
                    continue;
                }
                self.plugin_row(ui, &info.manifest, Some(&info));
                found = true;
            }
        }
        let loading = self.plugins.busy() || (tab == Tab::Catalog && self.plugins.community.busy());
        if !found && !loading {
            ui.label(tr(if tab == Tab::Installed && filter.is_empty() {
                "No plugins installed"
            } else {
                "No matching plugins"
            }));
            if tab == Tab::Installed && ui.button(tr("Plugin catalog")).clicked() {
                self.plugins.manager.tab = Tab::Catalog;
                self.plugins.manager.search.clear();
            }
        }
    }

    fn toggle_plugin(&mut self, info: &PluginInfo) {
        let m = &info.manifest;
        if info.status == Status::Enabled {
            self.plugin_action(Action::Disable(m.id.clone()));
        } else if matches!(m.backend, Backend::Builtin)
            || self
                .plugins
                .registry
                .permissions
                .get(&m.id)
                .is_some_and(|p| {
                    p.validate(m).is_ok()
                        && (!matches!(m.backend, Backend::Native { .. }) || p.granted.native)
                })
        {
            self.plugin_action(Action::Enable(m.id.clone()));
        } else {
            self.review_plugin_permissions(info);
        }
    }
    pub(super) fn plugin_diagnostics(&self, ui: &mut egui::Ui, filter: &str) {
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
                .id_salt(("calls", filter))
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

const SUBMIT_URL: &str =
    "https://github.com/BigCamper68/PhiStudio-Plugins/issues/new?template=plugin.yml";

const CATEGORIES: [&str; 5] = [
    "All categories",
    "Analysis",
    "Generation",
    "Maintenance",
    "Other",
];

fn button_width(ui: &egui::Ui, key: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            tr(key),
            egui::TextStyle::Button.resolve(ui.style()),
            theme::text(),
        )
        .size()
        .x
        .ceil()
        + 2. * ui.spacing().button_padding.x
}

pub(super) fn close_button(ui: &mut egui::Ui) -> bool {
    ui.add_sized([36., 32.], egui::Button::new("×"))
        .on_hover_text(tr("Close"))
        .clicked()
}
