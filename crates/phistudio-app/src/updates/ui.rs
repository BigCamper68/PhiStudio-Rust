use super::*;
use crate::{
    i18n::{format, tr},
    workbench::Workbench,
};

impl Workbench {
    pub(crate) fn updates_ui(&mut self, ui: &mut egui::Ui) {
        crate::theme::checkbox(
            ui,
            &mut self.options.check_updates_on_start,
            tr("Check for updates on startup"),
        );
        ui.small(tr(
            "Checks stable GitHub releases in the background. Updates are installed manually.",
        ));
        if ui
            .add_enabled(
                self.updates.pending.is_none(),
                egui::Button::new(tr("Check for updates now")),
            )
            .clicked()
        {
            self.updates.start(false);
        }
        match &self.updates.status {
            Status::Idle => {}
            Status::Checking => {
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.label(tr("Checking for updates…"));
                });
            }
            Status::Current(release) => {
                ui.label(tr("Your version is up to date."));
                ui.small(format(
                    "Latest stable version: {0}",
                    &[release.version.to_string()],
                ));
            }
            Status::Available(release) => {
                ui.label(format(
                    "A new version is available: {0}",
                    &[release.version.to_string()],
                ));
                ui.hyperlink_to(tr("Open release"), &release.url);
            }
            Status::Failed(error) => {
                ui.label(tr(error.message()));
            }
        }
        ui.hyperlink_to(tr("All releases"), service::RELEASES);
    }
    pub(crate) fn update_banner(&mut self, ctx: &egui::Context) {
        let Some((version, url)) = self
            .updates
            .notification()
            .map(|r| (r.version.to_string(), r.url.clone()))
        else {
            return;
        };
        let enabled = !self.modal_open_except_projects();
        ctx.root_ui(|root| {
            egui::Panel::top("application-update")
                .frame(
                    egui::Frame::new()
                        .fill(crate::theme::panel())
                        .inner_margin(8.),
                )
                .show(root, |ui| {
                    if !enabled {
                        ui.disable()
                    };
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.label(format("A new version is available: {0}", &[version]));
                    ui.horizontal_wrapped(|ui| {
                        ui.hyperlink_to(tr("Open release"), &url);
                        if ui.button(tr("Later")).clicked() {
                            self.updates.dismissed = true;
                        }
                    });
                })
        });
    }
}
