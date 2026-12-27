//! Local editor inspection. Picking consumes the gesture before any tool sees it.
use super::*;
use crate::{
    i18n::tr,
    scroll::{TouchCombo as _, TouchScroll as _},
    theme::{self, rows},
};
mod actions;
mod appearance;
mod conditions;
mod designer;
mod hierarchy;
mod profiles;
use phistudio_sdk::{Backend, UiEdit, UiPatch, UiPlacement, UiStyle};

#[cfg(any(target_os = "android", target_os = "ios"))]
type Export = phistudio_core::ProjectExport;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
type Export = PathBuf;
#[derive(Default)]
pub(crate) struct DevTools {
    pub open: bool,
    profiles: profiles::Store,
    pub picking: bool,
    arranging: bool,
    drag: Option<(String, egui::Pos2)>,
    redo: Vec<UiPatch>,
    conditions: Option<(phistudio_sdk::Conditions, phistudio_sdk::Conditions)>,
    tab: usize,
    builder: designer::Builder,
    actions: Option<phistudio_sdk::Gestures>,
    commands: Vec<(String, String)>,
    appearance: Option<UiStyle>,
    copied_style: Option<UiStyle>,
    pub(super) selected: String,
    reveal: bool,
    diagnostics: String,
    filter: String,
    caption: String,
    placement: designer::Builder,
    log: VecDeque<String>,
    json: String,
    error: String,
    history: VecDeque<UiPatch>,
    consent: bool,
    package_id: String,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    folder: String,
    export_job: Option<std::sync::mpsc::Receiver<Result<Export, String>>>,
}
impl DevTools {
    pub fn close(&mut self) {
        self.open = false;
        self.arranging = false;
        self.drag = None;
        self.picking = false;
        self.consent = false;
    }
    pub(super) fn log(&mut self, message: String) {
        if self.log.len() >= 128 {
            self.log.pop_front();
        }
        self.log.push_back(message.chars().take(1024).collect());
    }
    pub(crate) fn select(&mut self, id: String) {
        self.selected = id;
        self.actions = None;
        self.appearance = None;
        self.conditions = None;
        self.reveal = true;
        self.caption.clear();
        self.placement = Default::default();
    }
    fn apply(&mut self, composition: &mut tree::Composition, patch: UiPatch) {
        if let Err(error) = patch.validate() {
            self.error = error;
            return;
        }
        if self.history.len() >= 32 {
            self.history.pop_front();
        }
        self.actions = None;
        self.redo.clear();
        self.appearance = None;
        self.conditions = None;
        self.history.push_back(composition.draft.clone());
        composition.set_draft(patch);
        self.json.clear();
        self.error.clear();
    }
    fn add(&mut self, composition: &mut tree::Composition, edit: UiEdit) {
        let mut patch = composition.draft.clone();
        patch.edits.push(edit);
        self.apply(composition, patch);
    }

    fn navigation(&mut self, ui: &mut egui::Ui) {
        let pages = [
            "UI Tree",
            "JSON",
            "Log",
            "Diagnostics",
            "Reload plugins",
            "Create",
            "Profiles",
        ];
        egui::ComboBox::from_id_salt("devtools-page")
            .width(ui.available_width())
            .selected_text(rows::combo(ui, tr(pages[self.tab])))
            .touch_show_ui(ui, |ui| {
                for (i, title) in pages.iter().enumerate() {
                    ui.selectable_value(&mut self.tab, i, tr(title));
                }
            });
        if self.tab == 0 {
            let [pick, arrange] = rows::pair(ui, ("Pick element", true), ("Rearrange", true));
            if pick.clicked() || arrange.clicked() {
                self.picking = true;
                self.arranging = arrange.clicked();
            }
        }
        ui.separator();
    }

    fn inspector(&mut self, ui: &mut egui::Ui, c: &mut tree::Composition) {
        if (self.selected.is_empty() || ui.clip_rect().height() >= 360.)
            && std::mem::take(&mut self.reveal)
        {
            ui.scroll_to_cursor(Some(egui::Align::Min));
        }
        let [undo, reset] = rows::pair(
            ui,
            ("Undo", !self.history.is_empty()),
            ("Reset", !c.draft.edits.is_empty()),
        );
        if undo.clicked()
            && let Some(previous) = self.history.pop_back()
        {
            self.actions = None;
            self.redo.push(c.draft.clone());
            self.appearance = None;
            self.conditions = None;
            c.set_draft(previous);
            self.json.clear();
            self.error.clear();
        }
        if reset.clicked() {
            self.apply(c, UiPatch::default());
        }
        let [redo, create] = rows::pair(ui, ("Redo", !self.redo.is_empty()), ("Create", true));
        if redo.clicked()
            && let Some(next) = self.redo.pop()
        {
            self.actions = None;
            self.history.push_back(c.draft.clone());
            c.set_draft(next);
            self.appearance = None;
            self.conditions = None;
            self.json.clear();
            self.error.clear();
        }
        if create.clicked() {
            self.begin_create(c, false);
        }
        let tree = c.tree.clone();
        if let Some(node) = tree.get(&self.selected) {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::Min));
            }
            let id = node.id.clone();
            ui.separator();
            ui.colored_label(theme::accent(), egui::RichText::new(&id).strong());
            let owner = node.owner.as_deref().unwrap_or("PhiStudio");
            let mut entries = c.frame.nodes.iter().filter(|n| n.id == id).peekable();
            if entries.peek().is_none() {
                ui.small(format!("{owner}  ·  {}", tr("Off screen")));
            }
            for entry in entries {
                let [x, y, w, h] = entry.rect;
                ui.small(format!(
                    "{owner}  ·  ({x:.1}, {y:.1})  ·  {w:.1} × {h:.1} pt"
                ));
                ui.small(&entry.parent);
            }
            self.presentation(ui, c, node);
            self.style_editor(ui, c, node);
            self.condition_editor(ui, c, node);
            self.actions_editor(ui, c, node);
            if designer::action(node) && rows::row(ui, "Duplicate").clicked() {
                self.begin_create(c, true);
            }
            let hidden = node.style.hidden.unwrap_or(false);
            let disabled = node.style.disabled.unwrap_or(false);
            let [visibility, toggle] = rows::pair(
                ui,
                (if hidden { "Show" } else { "Hide" }, true),
                (if disabled { "Enable" } else { "Disable" }, true),
            );
            if visibility.clicked() || toggle.clicked() {
                self.add(
                    c,
                    UiEdit::Style {
                        id: designer::reference(&id),
                        style: UiStyle {
                            hidden: visibility.clicked().then_some(!hidden),
                            disabled: toggle.clicked().then_some(!disabled),
                            ..Default::default()
                        },
                    },
                );
            }
            let [copy, back] = rows::pair(ui, ("Copy ID", true), ("Back", true));
            if back.clicked() {
                self.select(String::new());
                ui.ctx().request_repaint();
                return;
            }
            if copy.clicked() {
                ui.ctx().copy_text(id.clone());
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.caption)
                    .hint_text(tr("Name"))
                    .desired_width(ui.available_width()),
            );
            if rows::enabled_row(ui, "Rename", !self.caption.trim().is_empty()).clicked() {
                self.add(
                    c,
                    UiEdit::Style {
                        id: designer::reference(&id),
                        style: UiStyle {
                            title: Some(self.caption.trim().into()),
                            ..Default::default()
                        },
                    },
                );
            }
            self.position_editor(ui, c, &id);
            ui.collapsing(tr("Properties"), |ui| {
                ui.monospace(serde_json::to_string_pretty(node).unwrap_or_default());
            });
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text(tr("Search"))
                .desired_width(ui.available_width()),
        );
        let query = self.filter.trim().to_lowercase();
        self.hierarchy(ui, &tree, &query);
    }

    fn pack(&mut self) {
        let id = self.package_id.trim().to_owned();
        let data = self.json.clone();
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let folder = if self.folder.trim().is_empty() {
            PathBuf::from(".")
        } else {
            PathBuf::from(self.folder.trim())
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        self.export_job = Some(receiver);
        self.error.clear();
        std::thread::spawn(move || {
            let result = (|| -> Result<Export, String> {
                let patch = serde_json::from_str::<UiPatch>(&data).map_err(|e| e.to_string())?;
                let bytes = phistudio_plugins::json_mod_zip(&id, &patch)?;
                let name = format!("{id}.zip");
                #[cfg(any(target_os = "android", target_os = "ios"))]
                {
                    phistudio_core::ProjectExport::from_bytes(name, &bytes)
                        .map_err(|e| e.to_string())
                }
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    use std::io::Write;
                    let dest = folder.join(name);
                    let mut temp =
                        tempfile::NamedTempFile::new_in(&folder).map_err(|e| e.to_string())?;
                    temp.write_all(&bytes).map_err(|e| e.to_string())?;
                    temp.persist_noclobber(&dest).map_err(|e| e.to_string())?;
                    Ok(dest)
                }
            })();
            let _ = sender.send(result);
        });
    }

    fn export(&mut self, ui: &mut egui::Ui, c: &mut tree::Composition) {
        if self.json.is_empty() {
            self.json = serde_json::to_string_pretty(&c.draft).unwrap_or_default();
        }
        let [copy_json, copy_rust] = rows::pair(ui, ("Copy JSON", true), ("Copy Rust", true));
        if copy_json.clicked() {
            ui.ctx().copy_text(self.json.clone());
        }
        if copy_rust.clicked() {
            let snippet = format!(
                "let patch: phistudio_sdk::UiPatch = serde_json::from_str({:?}).map_err(|e| e.to_string())?;",
                self.json
            );
            ui.ctx().copy_text(snippet);
        }
        ui.add(
            egui::TextEdit::multiline(&mut self.json)
                .code_editor()
                .desired_rows(7)
                .desired_width(ui.available_width()),
        );
        if rows::row(ui, "Apply").clicked() {
            match serde_json::from_str::<UiPatch>(&self.json) {
                Ok(patch) => self.apply(c, patch),
                Err(e) => self.error = e.to_string(),
            }
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut self.package_id)
                .desired_width(ui.available_width())
                .hint_text("local.my-mod"),
        );
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        ui.add(
            egui::TextEdit::singleline(&mut self.folder)
                .desired_width(ui.available_width())
                .hint_text(tr("Folder")),
        );
        if rows::enabled_row(
            ui,
            "Export ZIP",
            self.export_job.is_none() && !self.package_id.trim().is_empty(),
        )
        .clicked()
        {
            self.pack();
        }
    }
}

impl Workbench {
    pub(crate) fn devtools_input(&mut self, ctx: &egui::Context, canceled: bool) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F12))
            && !self.modal_open()
        {
            self.plugins.devtools.open = true;
            self.plugins.devtools.tab = 6;
            self.plugins.devtools.picking = false;
            self.plugins.devtools.arranging = false;
        }
        if !self.plugins.devtools.picking {
            return;
        }
        if canceled || self.modal_open() || !ctx.input(|i| i.raw.focused) {
            self.plugins.devtools.picking = false;
            self.plugins.devtools.arranging = false;
            self.plugins.devtools.drag = None;
            return;
        }
        if self.plugins.devtools.arranging {
            self.plugins
                .devtools
                .drag_input(ctx, &mut self.plugins.composition);
            return;
        }
        let release = ctx.input_mut(|i| {
            let pos = i.events.iter().find_map(|e| match e {
                egui::Event::PointerButton {
                    pressed: false,
                    pos,
                    ..
                } => Some(*pos),
                _ => None,
            });
            i.pointer = Default::default();
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::PointerButton { .. }
                        | egui::Event::PointerMoved(_)
                        | egui::Event::Touch { .. }
                )
            });
            pos
        });
        if let Some(pos) = release {
            let dev = &mut self.plugins.devtools;
            dev.picking = false;
            let selected = self
                .plugins
                .composition
                .frame
                .nodes
                .iter()
                .filter(|n| tree::bounds(n).contains(pos))
                .min_by(|a, b| tree::bounds(a).area().total_cmp(&tree::bounds(b).area()))
                .map(|node| node.id.clone())
                .unwrap_or_default();
            if dev.tab == 5 {
                dev.builder.source.clear();
                if self
                    .plugins
                    .composition
                    .tree
                    .get(&selected)
                    .is_some_and(designer::action)
                {
                    dev.builder.source = selected;
                }
            } else {
                dev.select(selected);
            }
        }
    }
    pub(crate) fn devtools_window(&mut self, ctx: &egui::Context) {
        if let Some(job) = &self.plugins.devtools.export_job
            && !self.files.busy
            && self.files.request.is_none()
            && !self.modal_open()
        {
            use std::sync::mpsc::TryRecvError;
            let result = match job.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err("Package worker stopped".into())),
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(32));
                    None
                }
            };
            if let Some(result) = result {
                self.plugins.devtools.export_job = None;
                match result {
                    Ok(package) => {
                        #[cfg(any(target_os = "android", target_os = "ios"))]
                        {
                            self.files.request =
                                Some(crate::files::FileRequest::ReadyFileExport(package));
                        }
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        {
                            self.status = package.display().to_string();
                        }
                    }
                    Err(error) => self.plugins.devtools.error = error,
                }
            }
        }
        if !self.plugins.devtools.open || self.modal_open() {
            return;
        }
        let mut dev = std::mem::take(&mut self.plugins.devtools);
        if dev.tab == 0 || dev.tab == 5 {
            dev.commands.clear();
            for p in &self.plugins.registry.plugins {
                if p.origin.is_some() {
                    for cmd in &p.contributions {
                        if let Contribution::Command { id, .. } = cmd {
                            dev.commands.push((p.manifest.id.clone(), id.clone()));
                        }
                    }
                }
            }
        }
        if dev.picking {
            ctx.debug_painter().text(
                ctx.viewport_rect().center_top(),
                egui::Align2::CENTER_TOP,
                if dev.arranging {
                    tr("Rearrange")
                } else {
                    tr("Pick element")
                },
                egui::FontId::proportional(16.),
                theme::accent(),
            );
        } else {
            let mut open = true;
            crate::i18n::window("DevTools")
                .open(&mut open)
                .min_width(220.)
                .default_pos([
                    ((ctx.viewport_rect().width() - 362.) * 0.55).max(0.),
                    if ctx.viewport_rect().height() < 500. {
                        36.
                    } else {
                        72.
                    },
                ])
                .default_size([
                    350.,
                    (ctx.viewport_rect().height() - 112.).clamp(170., 520.),
                ])
                .resize(|r| {
                    r.max_size([
                        (ctx.viewport_rect().width() - 32.).max(220.),
                        (ctx.viewport_rect().height() - 84.).max(145.),
                    ])
                })
                .show(ctx, |ui| {
                    dev.navigation(ui);
                    egui::ScrollArea::vertical()
                        .id_salt(("devtools", dev.tab))
                        .auto_shrink([false, false])
                        .max_height(ui.available_height().max(48.))
                        .touch_show_y(ui, |ui| {
                            match dev.tab {
                                0 => dev.inspector(ui, &mut self.plugins.composition),
                                1 => dev.export(ui, &mut self.plugins.composition),
                                2 => {
                                    if rows::row(ui, "Clear").clicked() {
                                        dev.log.clear();
                                    }
                                    for msg in self
                                        .plugins
                                        .registry
                                        .diagnostics
                                        .iter()
                                        .chain(dev.log.iter().rev())
                                    {
                                        ui.label(msg);
                                    }
                                }
                                3 => {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut dev.diagnostics)
                                            .hint_text(tr("Search"))
                                            .desired_width(ui.available_width()),
                                    );
                                    self.plugin_diagnostics(
                                        ui,
                                        &dev.diagnostics.trim().to_lowercase(),
                                    );
                                }
                                6 => dev.profile_ui(ui, &mut self.plugins.composition),
                                5 => dev.create(ui, &mut self.plugins.composition),
                                _ => self.devtools_reload(ui, &mut dev),
                            }
                            if !dev.error.is_empty() {
                                ui.colored_label(theme::flick(), &dev.error);
                            }
                            for error in &self.plugins.composition.tree.skipped {
                                ui.colored_label(theme::flick(), error);
                            }
                        });
                });
            if (!open || dev.tab != 6) && self.plugins.composition.original {
                self.plugins.composition.original = false;
                self.plugins.composition.refresh_layout();
            }
            if !open {
                dev.close();
            }
            if dev.tab == 0 && dev.open {
                for n in self
                    .plugins
                    .composition
                    .frame
                    .nodes
                    .iter()
                    .filter(|n| n.id == dev.selected)
                {
                    ctx.debug_painter().rect_stroke(
                        tree::bounds(n),
                        3.,
                        (2., theme::accent()),
                        egui::StrokeKind::Middle,
                    );
                }
            }
        }
        self.plugins.devtools = dev;
    }

    fn devtools_reload(&mut self, ui: &mut egui::Ui, dev: &mut DevTools) {
        let available = !self.plugins.busy();
        if rows::enabled_row(ui, "Reload plugins", available).clicked() {
            self.plugins.settings.clear();
            self.plugin_action(Action::Reload);
            dev.consent = false;
        }
        ui.checkbox(
            &mut dev.consent,
            tr("Trust this temporary build with the installed plugin’s permissions"),
        );
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        ui.add(
            egui::TextEdit::singleline(&mut self.plugins.import_path)
                .desired_width(ui.available_width())
                .hint_text("plugin.zip"),
        );
        let mut preview = None;
        for info in &self.plugins.registry.plugins {
            if info.origin.is_some()
                && matches!(
                    info.manifest.backend,
                    Backend::Wasm { .. } | Backend::Json { .. }
                )
            {
                ui.label(&info.manifest.id);
                if rows::enabled_row(ui, "Preview ZIP", dev.consent && available).clicked() {
                    preview = Some(info.manifest.id.clone());
                }
            }
        }
        if let Some(plugin) = preview {
            dev.consent = false;
            #[cfg(any(target_os = "android", target_os = "ios"))]
            {
                self.files.request = Some(crate::files::FileRequest::PreviewPlugin(plugin));
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            self.plugin_action(Action::PreviewPackage {
                plugin,
                source: Box::new(PathBuf::from(&self.plugins.import_path)),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspector_pairs_stay_side_by_side_as_width_and_language_change() {
        let ctx = egui::Context::default();
        ctx.set_global_style(theme::style());
        let mut dev = DevTools::default();
        dev.select("editor.toolbar.tap".into());
        let mut composition = tree::Composition::default();
        for language in phistudio_core::Language::ALL {
            let _scope = crate::i18n::Scope::enter(language);
            for width in [460., 220., 320.] {
                let out = crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width + 16., 900.),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        ctx.root_ui(|root| {
                            egui::CentralPanel::default_margins().show(root, |ui| {
                                ui.set_width(width);
                                dev.navigation(ui);
                                dev.inspector(ui, &mut composition);
                            })
                        });
                    },
                );
                let pos = |key: &str| {
                    let label = tr(key);
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.job.text == label => {
                                assert_eq!(t.galley.rows.len(), 1);
                                assert!(s.clip_rect.right() <= width + 16.);
                                Some(t.pos)
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("Missing {label} at {width}"))
                };
                for (a, b) in [("Undo", "Reset"), ("Hide", "Disable")] {
                    assert!(pos(a).x < pos(b).x && (pos(a).y - pos(b).y).abs() < 1.);
                }
            }
        }
    }
}
