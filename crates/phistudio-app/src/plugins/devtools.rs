//! Local editor inspection. Picking consumes the gesture before any tool sees it.
use super::*;
use crate::{i18n::tr, scroll::TouchScroll as _, theme};
use phistudio_sdk::{Backend, UiEdit, UiPatch, UiPlacement, UiStyle};

#[cfg(any(target_os = "android", target_os = "ios"))]
type Export = phistudio_core::ProjectExport;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
type Export = PathBuf;
#[derive(Default)]
pub(crate) struct DevTools {
    pub open: bool,
    pub picking: bool,
    tab: usize,
    selected: String,
    filter: String,
    caption: String,
    destination: String,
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
        self.picking = false;
        self.consent = false;
    }
    pub(super) fn log(&mut self, message: String) {
        if self.log.len() >= 128 {
            self.log.pop_front();
        }
        self.log.push_back(message.chars().take(1024).collect());
    }
    fn select(&mut self, id: String) {
        self.selected = id;
        self.caption.clear();
    }
    fn apply(&mut self, composition: &mut tree::Composition, patch: UiPatch) {
        if let Err(error) = patch.validate() {
            self.error = error;
            return;
        }
        if self.history.len() >= 32 {
            self.history.pop_front();
        }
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

    fn inspector(&mut self, ui: &mut egui::Ui, c: &mut tree::Composition) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Pick element")).clicked() {
                self.picking = true;
            }
            if ui.button(tr("Undo")).clicked()
                && let Some(previous) = self.history.pop_back()
            {
                c.set_draft(previous);
                self.json.clear();
                self.error.clear();
            }
            if ui.button(tr("Reset")).clicked() {
                self.apply(c, UiPatch::default());
            }
        });
        let tree = c.tree.clone();
        if let Some(node) = tree.get(&self.selected) {
            let id = node.id.clone();
            ui.strong(&id);
            ui.small(node.owner.as_deref().unwrap_or("PhiStudio"));
            for entry in c.frame.nodes.iter().filter(|n| n.id == id) {
                let [x, y, w, h] = entry.rect;
                ui.label(format!(
                    "{} · ({x:.1}, {y:.1}) · {w:.1} × {h:.1} pt",
                    entry.parent
                ));
            }
            if !c.frame.nodes.iter().any(|n| n.id == id) {
                ui.small(tr("Off screen"));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Copy ID")).clicked() {
                    ui.output_mut(|o| o.copied_text = id.clone());
                }
                let hidden = node.style.hidden.unwrap_or(false);
                if ui
                    .button(tr(if hidden { "Show" } else { "Hide" }))
                    .clicked()
                {
                    self.add(
                        c,
                        UiEdit::Style {
                            id: id.clone(),
                            style: UiStyle {
                                hidden: Some(!hidden),
                                ..Default::default()
                            },
                        },
                    );
                }
                let disabled = node.style.disabled.unwrap_or(false);
                if ui
                    .button(tr(if disabled { "Enable" } else { "Disable" }))
                    .clicked()
                {
                    self.add(
                        c,
                        UiEdit::Style {
                            id: id.clone(),
                            style: UiStyle {
                                disabled: Some(!disabled),
                                ..Default::default()
                            },
                        },
                    );
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.caption).desired_width(125.));
                if ui.button(tr("Rename")).clicked() {
                    self.add(
                        c,
                        UiEdit::Style {
                            id: id.clone(),
                            style: UiStyle {
                                title: Some(self.caption.clone()),
                                ..Default::default()
                            },
                        },
                    );
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.destination)
                        .hint_text("editor.sidebar.preview")
                        .desired_width(175.),
                );
                if ui.button(tr("Move after")).clicked() {
                    self.add(
                        c,
                        UiEdit::Move {
                            id: id.clone(),
                            at: UiPlacement::After(self.destination.clone()),
                        },
                    );
                }
            });
            ui.collapsing(tr("Properties"), |ui| {
                ui.monospace(serde_json::to_string_pretty(node).unwrap_or_default());
            });
        }
        ui.separator();
        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(tr("Search")));
        let query = self.filter.to_lowercase();
        for (root, list) in &tree.children {
            let hits = |node: &&phistudio_sdk::UiNode| {
                root.to_lowercase().contains(&query) || node.id.to_lowercase().contains(&query)
            };
            if !list.iter().any(|n| hits(&n)) {
                continue;
            }
            egui::CollapsingHeader::new(root)
                .id_source(("dev", root, &query))
                .default_open(!query.is_empty())
                .show(ui, |ui| {
                    for node in list.iter().filter(hits) {
                        if ui
                            .selectable_label(node.id == self.selected, &node.id)
                            .clicked()
                        {
                            self.select(node.id.clone());
                            ui.scroll_to_cursor(Some(egui::Align::Max));
                        }
                    }
                });
        }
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
        ui.horizontal_wrapped(|ui|{
            if ui.button(tr("Apply")).clicked(){
                match serde_json::from_str::<UiPatch>(&self.json){
                    Ok(patch)=>self.apply(c,patch),
                    Err(e)=>self.error=e.to_string()
                }
            }
            if ui.button(tr("Copy JSON")).clicked(){ui.output_mut(|o|o.copied_text=self.json.clone());}
            if ui.button(tr("Copy Rust")).clicked(){
                ui.output_mut(|o|o.copied_text=format!("let patch: phistudio_sdk::UiPatch = serde_json::from_str({:?}).map_err(|e| e.to_string())?;",self.json));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.package_id)
                    .desired_width(145.)
                    .hint_text("local.my-mod"),
            );
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            ui.add(
                egui::TextEdit::singleline(&mut self.folder)
                    .desired_width(110.)
                    .hint_text(tr("Folder")),
            );
            if ui
                .add_enabled(
                    self.export_job.is_none(),
                    egui::Button::new(tr("Export ZIP")),
                )
                .clicked()
            {
                self.pack();
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.json)
                .code_editor()
                .desired_rows(10)
                .desired_width(ui.available_width()),
        );
    }
}

impl Workbench {
    pub(crate) fn devtools_input(&mut self, ctx: &egui::Context, canceled: bool) {
        if !self.plugins.devtools.picking {
            return;
        }
        if canceled || self.modal_open() || !ctx.input(|i| i.raw.has_focus) {
            self.plugins.devtools.picking = false;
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
            if let Some(node) = self
                .plugins
                .composition
                .frame
                .nodes
                .iter()
                .filter(|n| tree::bounds(n).contains(pos))
                .min_by(|a, b| tree::bounds(a).area().total_cmp(&tree::bounds(b).area()))
            {
                dev.select(node.id.clone());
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
        if dev.picking {
            ctx.debug_painter().text(
                ctx.screen_rect().center_top(),
                egui::Align2::CENTER_TOP,
                tr("Pick element"),
                egui::FontId::proportional(16.),
                theme::accent(),
            );
        } else {
            let mut open = true;
            egui::Window::new(tr("DevTools"))
                .open(&mut open)
                .min_width(220.)
                .default_width(335.)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (n, title) in
                            ["UI Tree", "JSON", "Log", "Diagnostics", "Reload plugins"]
                                .iter()
                                .enumerate()
                        {
                            ui.selectable_value(&mut dev.tab, n, tr(title));
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_source(("devtools", dev.tab))
                        .max_height((ctx.screen_rect().height() - 152.).max(80.))
                        .touch_show_y(ui, |ui| {
                            match dev.tab {
                                0 => dev.inspector(ui, &mut self.plugins.composition),
                                1 => dev.export(ui, &mut self.plugins.composition),
                                2 => {
                                    if ui.button(tr("Clear")).clicked() {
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
                                3 => self.plugin_diagnostics(ui, ""),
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
                    ctx.debug_painter()
                        .rect_stroke(tree::bounds(n), 3., (2., theme::accent()));
                }
            }
        }
        self.plugins.devtools = dev;
    }

    fn devtools_reload(&mut self, ui: &mut egui::Ui, dev: &mut DevTools) {
        let available = !self.plugins.busy();
        if ui
            .add_enabled(available, egui::Button::new(tr("Reload plugins")))
            .clicked()
        {
            self.plugins.settings.clear();
            self.plugin_action(Action::Reload);
            dev.consent = false;
        }
        ui.checkbox(
            &mut dev.consent,
            tr("Trust this temporary build with the installed plugin’s permissions"),
        );
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        ui.text_edit_singleline(&mut self.plugins.import_path);
        let mut preview = None;
        for info in &self.plugins.registry.plugins {
            if info.origin.is_some()
                && matches!(
                    info.manifest.backend,
                    Backend::Wasm { .. } | Backend::Json { .. }
                )
            {
                ui.label(&info.manifest.id);
                if ui
                    .add_enabled(
                        dev.consent && available,
                        egui::Button::new(tr("Preview ZIP")),
                    )
                    .clicked()
                {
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
