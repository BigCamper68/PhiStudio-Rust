use super::*;

impl Workbench {
    pub(crate) fn workspace_window(&mut self, ctx: &egui::Context) {
        let Some(view) = self.workspace.view.clone() else {
            return;
        };
        let title = match view {
            View::Patterns => "Patterns",
            View::Resources => "Project resources",
            View::Versions(_) => "Project versions",
            View::Project(_) => "Manage project",
        };
        let mut open = true;
        let (id, default_size) = match &view {
            View::Resources => ("resources-window", [860., 500.]),
            View::Versions(_) => ("repository-window", [860., 500.]),
            View::Patterns => ("patterns-window", [458., 664.]),
            _ => ("workspace-window", [560., 360.]),
        };
        let is_resources = view == View::Resources;
        let patterns = view == View::Patterns;
        let screen = ctx.viewport_rect();
        let margin = if patterns {
            egui::vec2(24., 20.)
        } else {
            egui::vec2(40., 90.)
        };
        let limit = (screen.size() - margin).max(egui::vec2(240., 100.));
        let size = egui::Vec2::from(default_size);
        let pos = if patterns {
            screen.center() - size.min(limit) * 0.5
        } else {
            egui::pos2(24., 48.)
        };
        let window = crate::i18n::window(title)
            .id(egui::Id::unique(id))
            .open(&mut open)
            .default_pos(pos)
            .default_size(size)
            .min_width(240.)
            .resize(|r|r.max_size(limit))
            .show(ctx,|ui| {
                if self.files.busy { ui.disable() };
                if let View::Versions(workspace)=view.clone() {
                    self.versions_ui(ui,workspace);
                    return;
                }
                if is_resources {
                    self.resources_ui(ui);
                    return;
                }
                if patterns {self.patterns_ui(ui);return;}
                egui::ScrollArea::vertical().id_salt("workspace-content")
                    .max_width(ui.available_width()).max_height((ctx.viewport_rect().height()-110.).max(40.))
                    .touch_show_y(ui,|ui| {
                        if self.workspace.loading {ui.spinner();return;}
                        match view.clone() {
                            View::Patterns | View::Resources | View::Versions(_)=>unreachable!(),
                            View::Project(workspace)=>{
                                ui.label(crate::i18n::tr("Project name in Projects"));
                                ui.text_edit_singleline(&mut self.workspace.name);
                                crate::theme::rows::strip(ui,|ui| {
                                    if ui.button(crate::i18n::tr("Rename")).clicked(){self.workspace_request(WorkspaceJob::Rename{workspace:workspace.clone(),name:self.workspace.name.clone()});}
                                    if ui.button(crate::i18n::tr("Duplicate project")).clicked(){self.workspace_request(WorkspaceJob::Duplicate{workspace:workspace.clone(),name:self.workspace.name.clone()});}
                                    if ui.button(crate::i18n::tr("Versions…")).clicked(){self.open_workspace(View::Versions(workspace.clone()));}
                                });
                                ui.label(crate::i18n::tr("Duplicating includes the current unsaved chart and project resources."));
                            }
                        }
                        if let Some(error)=&self.error {ui.colored_label(crate::theme::flick(),crate::i18n::tr(error));}
                    });
            });
        #[cfg(test)]
        if let Some(window) = &window {
            self.workspace.rect = window.response.rect;
        }
        #[cfg(not(test))]
        let _ = window;
        if !open {
            if is_resources {
                self.workspace.browser.close();
            }
            self.workspace.view = None;
            self.workspace.audition = Some(None);
        }
    }
}
