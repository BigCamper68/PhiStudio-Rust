//! Resource inventory and selection. Decoding stays on the workspace and thumbnail workers.
mod audio;
mod cleanup;
mod details;
mod image_view;
mod preview;
pub(crate) use preview::Preview;

use super::*;
use crate::{
    i18n::{format as translate, tr},
    scroll::TouchCombo,
    theme::{self, rows},
};
use egui::{Color32, FontId, Rect, ScrollArea, Ui, pos2, vec2};
use resources::{Resource, ResourceKind};

const ROW: f32 = 52.;
const FILTERS: [&str; 6] = [
    "All files",
    "Image",
    "GIF",
    "Audio",
    "Font",
    "No references",
];
const SORTS: [&str; 3] = ["Name", "Size", "References"];

#[derive(Default)]
pub(crate) struct Browser {
    query: String,
    filter: usize,
    sort: usize,
    visible: Vec<usize>,
    selected: Option<String>,
    compact_detail: bool,
    reveal: bool,
    pub(super) reveal_name: Option<String>,
    inspect: bool,
    preview: Option<Result<Preview, String>>,
    background: preview::Background,
    usages: Vec<resources::Usage>,
    revision: Option<u64>,
    page: details::Page,
    review: Option<cleanup::Panel>,
}

impl Browser {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(crate) fn probe_page(&mut self, stage: &str) {
        self.select(
            match stage {
                "audio" => "drag.ogg",
                "zoom" => "hit_fx.png",
                _ => "click.png",
            },
            true,
        );
        self.page = match stage {
            "uses" => details::Page::Uses(0),
            "actions" => details::Page::Actions,
            "rename" => details::Page::Rename("glow.png".into()),
            _ => details::Page::Preview,
        };
    }
    pub(super) fn refresh(&mut self, entries: &[Resource], changed: Option<&str>) {
        self.dismiss_review();
        let imported = changed.and_then(|name| entries.iter().find(|r| r.name == name));
        if let Some(file) = imported {
            self.selected = Some(file.name.clone());
            self.compact_detail = true;
            if !self.matches(file, &self.query.trim().to_lowercase()) {
                self.query.clear();
                self.filter = 0;
            }
        }
        self.rebuild(entries);
        self.clear_details();
        self.inspect = self.selected.is_some();
        self.reveal = true;
    }

    fn matches(&self, file: &Resource, query: &str) -> bool {
        let kind = match self.filter {
            1 => file.kind == ResourceKind::Image,
            2 => file.kind == ResourceKind::Gif,
            3 => file.kind == ResourceKind::Audio,
            4 => file.kind == ResourceKind::Font,
            5 => file.unreferenced(),
            _ => true,
        };
        kind && (query.is_empty() || file.name.to_lowercase().contains(query))
    }

    fn rebuild(&mut self, entries: &[Resource]) {
        let query = self.query.trim().to_lowercase();
        self.visible = entries
            .iter()
            .enumerate()
            .filter(|(_, r)| self.matches(r, &query))
            .map(|(i, _)| i)
            .collect();
        // Inventory arrives in path order, which also breaks ties for the stable sorts.
        match self.sort {
            1 => self
                .visible
                .sort_by_key(|&i| std::cmp::Reverse(entries[i].bytes)),
            2 => self
                .visible
                .sort_by_key(|&i| std::cmp::Reverse(entries[i].references)),
            _ => {}
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|s| !self.visible.iter().any(|&i| entries[i].name == *s))
        {
            self.selected = None;
            self.compact_detail = false;
            self.inspect = false;
            self.clear_details();
        }
    }

    fn select(&mut self, name: &str, compact: bool) {
        self.compact_detail = compact;
        if self.selected.as_deref() != Some(name) || !matches!(self.preview, Some(Ok(_))) {
            self.selected = Some(name.into());
            self.clear_details();
            self.inspect = true;
        }
    }

    fn clear_details(&mut self) {
        self.preview = None;
        self.usages.clear();
        self.revision = None;
        self.page = Default::default();
    }
    pub(super) fn accept(
        &mut self,
        name: &str,
        revision: u64,
        usages: Vec<resources::Usage>,
        preview: Result<Preview, String>,
    ) {
        if self.selected.as_deref() == Some(name) && !self.inspect {
            self.revision = Some(revision);
            self.usages = usages;
            self.preview = Some(preview);
        }
    }

    pub(super) fn close(&mut self) {
        self.dismiss_review();
        self.compact_detail = false;
        self.clear_details();
        self.inspect = false;
    }
}

impl Workbench {
    pub(crate) fn resource_back(&mut self) -> bool {
        if self.workspace.confirm_delete.take().is_some() {
            return true;
        }
        let browser = &mut self.workspace.browser;
        if browser.review_back() || browser.page.back() {
            return true;
        }
        let detail = std::mem::take(&mut browser.compact_detail);
        if !detail {
            browser.close();
        }
        self.workspace.audition = Some(None);
        detail
    }

    pub(super) fn resources_ui(&mut self, ui: &mut Ui) {
        if self.workspace.browser.review.is_some() {
            self.review_ui(ui);
            return;
        }
        let compact = ui.available_width() < 530.;
        let mut state = std::mem::take(&mut self.workspace.browser);
        let entries = std::mem::take(&mut self.workspace.resources);
        if state.revision.is_some_and(|r| r != self.editor.revision()) {
            self.workspace.audition = Some(None);
            state.clear_details();
            state.inspect = true;
            self.workspace.confirm_delete = None;
        }
        if !compact {
            state.compact_detail = false;
        }
        let detail = state.compact_detail;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        if !(!self.files.busy && self.files.media.is_none() && self.files.export_package.is_none())
        {
            ui.disable()
        };
        if detail {
            rows::strip(ui, |ui| {
                if ui.button(tr("Back")).clicked() {
                    if !state.page.back() {
                        state.compact_detail = false;
                    }
                    self.workspace.confirm_delete = None;
                    self.workspace.audition = Some(None);
                }
                self.resource_actions(ui);
            });
        } else if self.resource_toolbar(ui, &mut state) {
            state.rebuild(&entries);
            state.reveal = true;
            self.workspace.confirm_delete = None;
            if state.selected.is_none() {
                self.workspace.audition = Some(None);
            }
        }
        ui.separator();
        if let Some(error) = &self.error {
            ui.colored_label(theme::flick(), tr(error));
        }
        if !self.multiplayer.may_upload() {
            ui.small(tr("Resource uploads are disabled"));
        }
        if entries.is_empty() && self.workspace.loading {
            ui.spinner();
        } else if state.visible.is_empty() {
            ui.label(tr(if entries.is_empty() {
                "No project resources."
            } else {
                "No matching resources"
            }));
        } else {
            if !compact
                && state.selected.is_none()
                && !self.workspace.loading
                && let Some(&first) = state.visible.first()
                && matches!(entries[first].kind, ResourceKind::Image | ResourceKind::Gif)
            {
                state.select(&entries[first].name, false);
            }
            if !detail {
                let root = self.asset_root().map(Path::to_owned);
                self.line_tools.sync_thumbnails(
                    ui.ctx(),
                    self.session,
                    self.asset_revision,
                    root,
                    Some(&entries),
                );
            }
            if !compact {
                ui.columns(2, |cols| {
                    self.resource_list(&mut cols[0], &mut state, &entries, false);
                    self.resource_details(&mut cols[1], &mut state, &entries);
                });
            } else if detail {
                self.resource_details(ui, &mut state, &entries);
            } else {
                self.resource_list(ui, &mut state, &entries, true);
            }
            if (!compact || state.compact_detail)
                && state.review.is_none()
                && state.inspect
                && !self.workspace.loading
                && !self.files.busy
                && self.files.request.is_none()
                && self.files.media.is_none()
                && let Some(name) = &state.selected
            {
                self.workspace_request(WorkspaceJob::InspectResource(name.clone()));
                state.inspect = false;
            }
        }
        self.workspace.resources = entries;
        self.workspace.browser = state;
    }

    fn resource_actions(&mut self, ui: &mut Ui) {
        let ready = !self.workspace.loading;
        let rename = self.workspace.renamed_state == Some(self.editor.current_state_id());
        if ui
            .add_enabled(
                ready && (rename || self.workspace.resource_undo.is_some()),
                egui::Button::new(tr("Undo resource change")).truncate(),
            )
            .on_hover_text(tr("Undo resource change"))
            .clicked()
        {
            if rename {
                self.history_step_now(false);
                self.workspace.renamed_state = None;
                self.workspace_request(WorkspaceJob::Resources);
            } else if let Some(change) = self.workspace.resource_undo.clone() {
                self.workspace_request(WorkspaceJob::UndoResource(change));
            }
        }
        if ui
            .add_enabled(ready, egui::Button::new("↻"))
            .on_hover_text(tr("Reload list"))
            .clicked()
        {
            self.workspace.audition = Some(None);
            self.workspace_request(WorkspaceJob::Resources);
        }
    }

    fn resource_toolbar(&mut self, ui: &mut Ui, state: &mut Browser) -> bool {
        let width = ui.available_width();
        let mut changed = false;
        // Reserve space for the localized undo action and the search/filter controls.
        let wide = width >= 660.;
        let mut actions = |ui: &mut Ui, state: &mut Browser| {
            if ui
                .add_enabled(
                    !self.workspace.loading && self.multiplayer.may_upload(),
                    egui::Button::new(RichText::new(tr("Import…")).color(theme::accent())),
                )
                .clicked()
            {
                self.workspace.resource_target = None;
                self.workspace.audition = Some(None);
                self.open_media_picker(MediaKind::Resource);
            }
            self.resource_actions(ui);
            if ui
                .add_enabled(!self.workspace.loading, egui::Button::new(tr("Scan")))
                .clicked()
            {
                self.begin_review(state);
            }
        };
        if wide {
            ui.horizontal(|ui| {
                actions(ui, state);
                changed |= controls(ui, state);
            });
        } else {
            rows::strip(ui, |ui| actions(ui, state));

            if width < 325. {
                changed |= search(ui, state, ui.available_width());
                ui.horizontal(|ui| changed |= choices(ui, state));
            } else {
                ui.horizontal(|ui| changed |= controls(ui, state));
            }
        }
        changed
    }

    fn resource_list(
        &mut self,
        ui: &mut Ui,
        state: &mut Browser,
        entries: &[Resource],
        compact: bool,
    ) {
        let mut list = ScrollArea::vertical()
            .id_salt("resource-list")
            .min_scrolled_height(0.)
            .max_height(ui.available_height().max(1.));
        if std::mem::take(&mut state.reveal) {
            let at = state
                .visible
                .iter()
                .position(|&i| Some(&entries[i].name) == state.selected.as_ref())
                .unwrap_or_default();
            list = list.vertical_scroll_offset(at as f32 * ROW);
        }
        list.touch_show_y(ui, |ui| {
            let start = ui.cursor().min;
            let clip = ui.clip_rect();
            let width = ui.available_width();
            ui.set_min_height(ROW * state.visible.len() as f32);
            let first = ((clip.top() - start.y) / ROW).floor() as usize;
            for row in first..state.visible.len() {
                let top = start + vec2(0., row as f32 * ROW);
                if top.y > clip.bottom() {
                    break;
                }
                let r = &entries[state.visible[row]];
                let rect = Rect::from_min_size(top, vec2(width, ROW - 3.));
                let response = ui.interact(rect, ui.scope_id().with(&r.name), egui::Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::ListBoxOption, ui.is_enabled(), &r.name)
                });
                if response.clicked() {
                    state.page = Default::default();
                    state.select(&r.name, compact);
                    self.workspace.confirm_delete = None;
                    self.workspace.audition = Some(None);
                }
                let selected = state.selected.as_ref() == Some(&r.name);
                let paint = ui.painter_at(rect);
                if selected {
                    paint.rect_filled(rect, 4., ui.visuals().selection.bg_fill);
                    paint.rect_filled(
                        Rect::from_min_size(top, vec2(3., rect.height())),
                        2.,
                        theme::accent(),
                    );
                } else if response.hovered() {
                    paint.rect_filled(rect, 4., ui.visuals().widgets.hovered.weak_bg_fill);
                }
                let tile = Rect::from_min_size(top + vec2(9., 5.), vec2(54., 39.));
                paint.rect_filled(tile, 3., theme::base());
                let image = matches!(r.kind, ResourceKind::Image | ResourceKind::Gif)
                    .then(|| self.line_tools.image(ui.ctx(), &r.name))
                    .flatten();
                if let Some(texture) = image {
                    preview::paint_texture(&paint, tile.shrink(2.), &texture);
                } else {
                    let label = match r.kind {
                        ResourceKind::Font => "Aa".to_owned(),
                        _ => r.name.rsplit('.').next().unwrap_or("").to_ascii_uppercase(),
                    };
                    paint.text(
                        tile.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(14.),
                        theme::accent(),
                    );
                }
                let path = r.name.rsplit('/').next().unwrap_or(&r.name);
                let info = format!("{} · {}", size(r.bytes), references(r));
                for (text, y, font, color) in [
                    (path, 5., 15., theme::text()),
                    (
                        &info,
                        26.,
                        12.,
                        if selected {
                            theme::text()
                        } else {
                            theme::muted()
                        },
                    ),
                ] {
                    let line =
                        rows::single_line(ui, text, width - 80., FontId::proportional(font), color);
                    paint.galley(top + vec2(71., y), line, egui::Color32::WHITE);
                }
                response.on_hover_text(&r.name);
            }
        });
    }
}

fn references(r: &Resource) -> String {
    if r.saved_only {
        tr("Used in saved or imported chart")
    } else if r.references == 0 {
        tr("No references")
    } else {
        translate("References: {0}", &[r.references.to_string()])
    }
}

fn search(ui: &mut Ui, state: &mut Browser, width: f32) -> bool {
    ui.add_sized(
        [width.max(48.), 32.],
        egui::TextEdit::singleline(&mut state.query).hint_text(tr("Search")),
    )
    .changed()
}
fn controls(ui: &mut Ui, state: &mut Browser) -> bool {
    let search = search(ui, state, (ui.available_width() - 248.).max(60.));
    choices(ui, state) || search
}
fn choices(ui: &mut Ui, state: &mut Browser) -> bool {
    let mut changed = false;
    // A wrapping egui combo takes the entire remaining toolbar width.
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    let width = ((ui.available_width() - 6.) * 0.5).clamp(72., 120.);
    for (id, values, selection) in [
        ("resource-filter", FILTERS.as_slice(), &mut state.filter),
        ("resource-sort", SORTS.as_slice(), &mut state.sort),
    ] {
        let text = rows::single_line(
            ui,
            &tr(values[*selection]),
            width - 33.,
            FontId::proportional(13.),
            theme::text(),
        );
        TouchCombo::from_id_salt(id)
            .width(width)
            .selected_text(text)
            .touch_show_ui(ui, |ui| {
                for (i, key) in values.iter().enumerate() {
                    changed |= ui.selectable_value(selection, i, tr(key)).changed();
                }
            });
    }
    changed
}

#[cfg(test)]
mod tests;
