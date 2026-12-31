use super::*;

impl Workbench {
    pub(crate) fn workspace_window(&mut self, ctx: &egui::Context) {
        let Some(view) = self.workspace.view.clone() else {
            return;
        };
        let title = match view {
            View::Patterns => "Patterns",
            View::Resources => "Project resources",
            View::Versions(_) => "Version history",
            View::Project(_) => "Manage project",
        };
        let mut open = true;
        let viewport = ctx.viewport_rect();
        let (id, size) = match &view {
            View::Resources => ("resources-window", [562., 590.]),
            View::Versions(_) => ("repository-window", [528., 496.]),
            View::Patterns => ("patterns-window", [458., 664.]),
            View::Project(_) => ("workspace-window", [560., 360.]),
        };
        let is_resources = view == View::Resources;
        let manage = matches!(view, View::Project(_));
        let margin = if manage {
            egui::vec2(40., 90.)
        } else {
            egui::vec2(24., 20.)
        };
        let limit = (viewport.size() - margin).max(egui::vec2(240., 100.));
        let size = egui::Vec2::from(size).min(limit);
        let pos = if manage {
            egui::pos2(24., 48.)
        } else {
            viewport.center() - size * 0.5
        };
        let window = crate::i18n::window(title)
            .id(egui::Id::unique(id))
            .open(&mut open)
            .default_pos(pos)
            .default_size(size)
            .min_width(240.)
            .resize(|r| r.max_size(limit))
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
                if view == View::Patterns {
                    self.patterns_ui(ui);
                    return;
                }
                let height = (ctx.viewport_rect().height()-110.).max(40.);
                egui::ScrollArea::vertical().id_salt("workspace-content")
                    .max_width(ui.available_width()).max_height(height)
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

// Version history and the pattern library share the same two-line list cell.
pub(super) fn entry_row(
    ui: &egui::Ui,
    response: &egui::Response,
    selected: bool,
    title: &str,
    detail: &str,
) {
    use crate::theme;
    use egui::{FontId, Rect, vec2};
    let rect = response.rect;
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 5., ui.visuals().selection.bg_fill);
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(3., rect.height())),
            2.,
            theme::accent(),
        );
    } else if response.hovered() {
        painter.rect_filled(rect, 5., ui.visuals().widgets.hovered.weak_bg_fill);
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::ListBoxOption, ui.is_enabled(), title)
    });
    for (text, y, size, color) in [
        (
            title,
            14.,
            15.,
            if selected {
                theme::accent()
            } else {
                theme::text()
            },
        ),
        (detail, 35., 13., theme::caption()),
    ] {
        let line = theme::rows::single_line(
            ui,
            text,
            rect.width() - 20.,
            FontId::proportional(size),
            color,
        );
        let pos = rect.min + vec2(12., y - line.size().y * 0.5);
        if line.elided {
            response.clone().on_hover_text(text);
        }
        painter.galley(pos, line, color);
    }
}
