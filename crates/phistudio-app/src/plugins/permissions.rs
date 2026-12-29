use super::*;
use crate::i18n::tr;
use crate::scroll::TouchScroll as _;
use phistudio_sdk::{Manifest, PermissionDecision, PermissionRequest};

pub(super) struct Review {
    manifest: Manifest,
    decision: PermissionDecision,
}

impl Workbench {
    pub(crate) fn review_plugin_permissions(&mut self, info: &phistudio_plugins::PluginInfo) {
        let requested = PermissionRequest::from_manifest(&info.manifest);
        let granted = self
            .plugins
            .registry
            .permissions
            .get(&info.manifest.id)
            .map_or_else(
                || PermissionRequest {
                    capabilities: requested.capabilities.clone(),
                    network: phistudio_sdk::NetworkPermissions {
                        origins: requested.network.origins.clone(),
                        local_network: false,
                    },
                    native: false,
                },
                |previous| PermissionRequest {
                    capabilities: previous.effective(&info.manifest),
                    network: phistudio_sdk::NetworkPermissions {
                        origins: previous
                            .granted
                            .network
                            .origins
                            .intersection(&requested.network.origins)
                            .cloned()
                            .collect(),
                        local_network: previous.granted.network.local_network
                            && requested.network.local_network,
                    },
                    native: previous.granted.native && requested.native,
                },
            );
        self.plugins.permission_review = Some(Review {
            manifest: info.manifest.clone(),
            decision: PermissionDecision { requested, granted },
        });
    }

    pub(super) fn plugin_permission_window(&mut self, ctx: &egui::Context) {
        let Some(review) = &mut self.plugins.permission_review else {
            return;
        };
        let mut open = true;
        let mut apply = None;
        let mut revoke = false;
        let screen = ctx.viewport_rect();
        let width = (screen.width() - 48.).clamp(120., 528.);
        egui::Area::new(egui::Id::unique("plugin-permissions-modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::window(ui.style())
                    .inner_margin(10.)
                    .show(ui, |ui| {
                        ui.set_width(width);
                        let (header, _) =
                            ui.allocate_exact_size(egui::vec2(width, 32.), egui::Sense::hover());
                        ui.painter().text(
                            header.center(),
                            egui::Align2::CENTER_CENTER,
                            tr("Plugin permissions"),
                            egui::TextStyle::Heading.resolve(ui.style()),
                            crate::theme::text(),
                        );
                        let close = egui::Rect::from_center_size(
                            header.right_center() - egui::vec2(16., 0.),
                            egui::Vec2::splat(32.),
                        );
                        if ui
                            .put(
                                close,
                                egui::Button::new(egui::RichText::new("×").size(21.)).frame(false),
                            )
                            .on_hover_text(tr("Close"))
                            .clicked()
                        {
                            open = false;
                        }
                        ui.separator();
                        let reserve = if width < 460. { 170. } else { 136. };
                        egui::ScrollArea::vertical()
                            .id_salt(("permission-list", &review.manifest.id))
                            .max_height((screen.height() - reserve).max(44.))
                            .touch_show(ui, |ui| review.fields(ui));
                        ui.separator();
                        let trusted =
                            !review.decision.requested.native || review.decision.granted.native;
                        ui.columns(3, |columns| {
                            let labels = [
                                "Apply and enable",
                                "Apply permissions",
                                "Revoke permissions",
                            ];
                            for (i, column) in columns.iter_mut().enumerate() {
                                let color = match i {
                                    0 => crate::theme::accent(),
                                    1 => crate::theme::text(),
                                    _ => crate::theme::flick(),
                                };
                                let text = egui::RichText::new(tr(labels[i])).color(color);
                                let button = egui::Button::new(text).wrap().min_size(egui::vec2(
                                    column.available_width(),
                                    if width < 510. { 42. } else { 32. },
                                ));
                                if column.add_enabled(i != 0 || trusted, button).clicked() {
                                    if i == 2 {
                                        revoke = true;
                                    } else {
                                        apply = Some(i == 0);
                                    }
                                }
                            }
                        });
                    });
            });
        if apply.is_some() || revoke {
            let Some(mut review) = self.plugins.permission_review.take() else {
                return;
            };
            if !review
                .decision
                .granted
                .capabilities
                .contains(&Capability::Network)
            {
                review.decision.granted.network = Default::default();
            }
            if !review.decision.granted.network.local_network {
                review.decision.granted.network.origins.retain(|origin| {
                    origin.starts_with("https://") || origin.starts_with("wss://")
                });
            }
            let id = review.manifest.id;
            self.plugin_action(Action::Permissions {
                plugin: id.clone(),
                decision: (!revoke).then_some(review.decision),
            });
            if apply == Some(true) {
                self.plugin_action(Action::Enable(id));
            }
        } else if !open {
            self.plugins.permission_review = None;
        }
    }
}

impl Review {
    fn fields(&mut self, ui: &mut egui::Ui) {
        ui.strong(&self.manifest.name);
        ui.small(&self.manifest.id);
        for capability in &self.decision.requested.capabilities {
            let mut granted = self.decision.granted.capabilities.contains(capability);
            if crate::theme::checkbox(ui, &mut granted, tr(capability.title())).changed() {
                if granted {
                    self.decision
                        .granted
                        .capabilities
                        .insert(capability.clone());
                } else {
                    self.decision.granted.capabilities.remove(capability);
                }
            }
        }
        if self
            .decision
            .requested
            .capabilities
            .contains(&Capability::Network)
        {
            ui.separator();
            ui.label(tr("Allowed servers"));
            ui.small(tr("Network requests can send data read by the plugin."));
            for origin in &self.decision.requested.network.origins {
                let mut allowed = self.decision.granted.network.origins.contains(origin);
                if crate::theme::checkbox(ui, &mut allowed, origin).changed() {
                    if allowed {
                        self.decision.granted.network.origins.insert(origin.clone());
                    } else {
                        self.decision.granted.network.origins.remove(origin);
                    }
                }
            }
            if self.decision.requested.network.local_network {
                crate::theme::checkbox(
                    ui,
                    &mut self.decision.granted.network.local_network,
                    tr("Allow local network"),
                );
            }
        }
        if self.decision.requested.native {
            ui.separator();
            ui.label(tr(
                "Native code can access the editor process. SDK permissions do not sandbox it.",
            ));
            crate::theme::checkbox(
                ui,
                &mut self.decision.granted.native,
                tr("Trust this native plugin"),
            );
        }
    }
}
