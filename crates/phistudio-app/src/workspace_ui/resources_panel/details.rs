use super::*;
use resources::Usage;

#[derive(Default)]
pub(super) enum Page {
    #[default]
    Preview,
    Actions,
    Uses(usize),
    Rename(String),
}
impl Page {
    pub(super) fn back(&mut self) -> bool {
        if matches!(self, Self::Preview) {
            return false;
        }
        *self = Self::Preview;
        true
    }
}

impl Workbench {
    pub(super) fn resource_page(&mut self, ui: &mut Ui, state: &mut Browser, file: &Resource) {
        let page = std::mem::take(&mut state.page);
        let skip = if let Page::Uses(n) = &page { *n } else { 0 };
        let id = (
            "resource-page",
            &file.name,
            std::mem::discriminant(&page),
            skip,
        );
        let next = ScrollArea::vertical()
            .id_salt(id)
            .min_scrolled_height(0.)
            .max_height(ui.available_height())
            .touch_show_y(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let back = ui
                    .horizontal(|ui| {
                        let back = !state.compact_detail
                            && ButtonKind::Ghost
                                .sized(ui, "Back", vec2(78., 36.), true)
                                .clicked();
                        let title = match page {
                            Page::Uses(_) => "Where used",
                            Page::Rename(_) => "Rename",
                            _ => "Resource actions",
                        };
                        ui.colored_label(theme::accent(), tr(title));
                        back
                    })
                    .inner;
                if back {
                    return Page::Preview;
                }
                ui.label(RichText::new(&file.name).size(15.));
                match page {
                    Page::Preview => Page::Preview,
                    Page::Actions => self.resource_menu(ui, file),
                    Page::Rename(filename) => {
                        self.resource_rename_form(ui, file, &state.usages, filename)
                    }
                    Page::Uses(start) => self.resource_usages(ui, state, file, start),
                }
            })
            .inner;
        state.page = next;
    }

    fn resource_menu(&mut self, ui: &mut Ui, file: &Resource) -> Page {
        if rows::enabled_row(ui, "Where used", file.references > 0).clicked() {
            return Page::Uses(0);
        }
        let editable = !file.saved_only && !self.editor.read_only() && !self.multiplayer.active();
        if rows::enabled_row(ui, "Rename", editable).clicked() {
            return Page::Rename(file.name.rsplit('/').next().unwrap_or(&file.name).into());
        }
        if rows::enabled_row(ui, "Export…", self.multiplayer.copies_allowed()).clicked() {
            self.workspace_request(WorkspaceJob::ExportResource(file.name.clone()));
        }
        Page::Actions
    }

    fn resource_rename_form(
        &mut self,
        ui: &mut Ui,
        file: &Resource,
        usages: &[Usage],
        mut filename: String,
    ) -> Page {
        let original = file.name.rsplit('/').next().unwrap_or(&file.name);
        let managed = usages
            .iter()
            .any(|u| matches!(u, Usage::PackageMusic | Usage::PackageIllustration));
        let editable = !managed && (file.unreferenced() || !usages.is_empty());
        if editable {
            ui.add(crate::form::text_field(ui, &mut filename).desired_width(ui.available_width()));
            if file.references > 0 {
                ui.small(tr("Links in this chart will change. The original file stays available for Undo and saved charts."));
            }
        } else {
            ui.label(tr(if managed {
                "This file is managed by the package manifest"
            } else {
                "No editable references in this chart"
            }));
        }
        let valid = editable && !filename.trim().is_empty() && filename.trim() != original;
        let [apply, cancel] = rows::pair(ui, ("Rename", valid), ("Cancel", true));
        if apply.clicked() {
            self.error = None;
            self.workspace_request(WorkspaceJob::RenameResource {
                name: file.name.clone(),
                filename: filename.clone(),
            });
        }
        if cancel.clicked() {
            Page::Preview
        } else {
            Page::Rename(filename)
        }
    }

    fn resource_usages(
        &mut self,
        ui: &mut Ui,
        state: &mut Browser,
        file: &Resource,
        start: usize,
    ) -> Page {
        const PER_PAGE: usize = 32;
        let count = state.usages.len();
        let mut next = Page::Uses(start);
        if file.references > count {
            ui.small(translate(
                "Other matches in project data: {0}",
                &[(file.references - count).to_string()],
            ));
        }
        if count > PER_PAGE {
            ui.horizontal(|ui| {
                if ui.add_enabled(start > 0, egui::Button::new("◀")).clicked() {
                    next = Page::Uses(start.saturating_sub(PER_PAGE));
                }
                ui.label(format!(
                    "{}–{} / {count}",
                    start + 1,
                    (start + PER_PAGE).min(count)
                ));
                if ui
                    .add_enabled(start + PER_PAGE < count, egui::Button::new("▶"))
                    .clicked()
                {
                    next = Page::Uses(start + PER_PAGE);
                }
            });
        }
        for &usage in state.usages.iter().skip(start).take(PER_PAGE) {
            let label = usage_label(self.editor.document(), usage);
            if matches!(
                usage,
                Usage::Music | Usage::Background | Usage::PackageMusic | Usage::PackageIllustration
            ) {
                ui.label(label);
            } else if ui
                .add_sized([ui.available_width(), 36.], egui::Button::new(label).wrap())
                .clicked()
            {
                self.open_resource_usage(usage);
                state.close();
                return Page::Preview;
            }
        }
        next
    }

    pub(super) fn open_resource_usage(&mut self, usage: Usage) {
        self.workspace.audition = Some(None);
        self.workspace.view = None;
        self.transport.playing = false;
        self.windows.sidebar = true;
        match usage {
            Usage::Texture(line) => {
                self.close_expanded_preview();
                self.line = line;
                self.select(None);
                self.line_draft = None;
                self.windows.line_properties = true;
            }
            Usage::Hitsound(id) | Usage::GainSource(id) | Usage::GainRendered(id) => {
                self.advanced.right_mode = crate::advanced_ui::RightMode::Events;
                self.go_to_note(id);
            }
            _ => {}
        }
    }
}

pub(super) fn usage_label(doc: &ChartDocument, usage: Usage) -> String {
    match usage {
        Usage::Texture(line) => {
            let name = doc.as_json()["judgeLineList"][line]["Name"]
                .as_str()
                .unwrap_or_default();
            format!("{} · {name}", translate("Line {0}", &[line.to_string()]))
        }
        Usage::Hitsound(id) | Usage::GainSource(id) | Usage::GainRendered(id) => {
            let title = translate(
                "Line {0} · Note {1}",
                &[id.line.to_string(), (id.index + 1).to_string()],
            );
            let role = tr(match usage {
                Usage::GainSource(_) => "Source",
                Usage::GainRendered(_) => "Rendered sound",
                _ => "Hitsound",
            });
            if let Ok(note) = doc.note(id.line, id.index) {
                format!("{title} · {} {} · {role}", tr("Beat"), note.start_time)
            } else {
                format!("{title} · {role}")
            }
        }
        Usage::Music => "META · song".into(),
        Usage::Background => "META · background".into(),
        Usage::PackageMusic => tr("Project music"),
        Usage::PackageIllustration => tr("Project illustration"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jump_to_usage_selects_the_source_and_seeks_without_editing() {
        let mut app = Workbench::new(ChartDocument::empty("Jump", 120.).unwrap(), None);
        let beat = Beat::new(9, 0, 1).unwrap();
        let note = core::Note {
            start_time: beat,
            end_time: beat,
            ..Default::default()
        };
        app.editor
            .execute(core::Command::AddNote { line: 0, note })
            .unwrap();
        let rev = app.editor.revision();
        let id = core::NoteId { line: 0, index: 0 };
        app.workspace.view = Some(View::Resources);
        app.open_resource_usage(Usage::Hitsound(id));
        assert_eq!(app.selected, Some(id));
        assert_eq!(app.transport.beat, 8.);
        assert!(app.workspace.view.is_none());
        app.open_resource_usage(Usage::Texture(0));
        assert!(app.windows.line_properties && app.selected.is_none());
        assert_eq!(app.editor.revision(), rev);
    }
}
