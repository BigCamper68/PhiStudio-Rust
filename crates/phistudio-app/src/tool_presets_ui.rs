//! Parameter snapshots are loaded into forms; applying remains an explicit action.
use crate::{scroll::TouchCombo, toolkit::Page, workbench::Workbench};
use phistudio_core::tool_presets::Library;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};
enum Job {
    Save(String, Value),
    Remove(u64),
    Recent(Value),
    Flush(mpsc::Sender<()>),
}
#[derive(Default)]
pub(crate) struct PresetsState {
    root: Option<PathBuf>,
    send: Option<mpsc::Sender<Job>>,
    receive: Option<mpsc::Receiver<Result<Library, String>>>,
    library: Option<Library>,
    name: String,
    selected: Option<u64>,
    pending: Vec<Job>,
}
impl PresetsState {
    fn send(&mut self, job: Job) {
        if let Some(send) = &self.send {
            let _ = send.send(job);
        } else {
            self.pending.push(job);
        }
    }
    pub fn update(&mut self, root: &Path) -> Option<String> {
        if self.root.as_deref() != Some(root) {
            let root = root.to_owned();
            self.root = Some(root.clone());
            let (tx, rx) = mpsc::channel();
            let (out, input) = mpsc::channel();
            self.send = Some(tx);
            self.receive = Some(input);
            std::thread::spawn(move || {
                let mut library = match Library::load(&root) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = out.send(Err(e.to_string()));
                        return;
                    }
                };
                let _ = out.send(Ok(library.clone()));
                while let Ok(job) = rx.recv() {
                    let result = match job {
                        Job::Save(n, v) => library.save(&root, &n, v),
                        Job::Remove(id) => library.remove(&root, id),
                        Job::Recent(v) => library.remember(&root, v),
                        Job::Flush(ack) => {
                            let _ = ack.send(());
                            continue;
                        }
                    };
                    let _ = out.send(result.map(|()| library.clone()).map_err(|e| e.to_string()));
                }
            });
            for job in self.pending.drain(..) {
                let _ = self.send.as_ref().unwrap().send(job);
            }
        }
        let mut error = None;
        if let Some(rx) = &self.receive {
            while let Ok(result) = rx.try_recv() {
                match result {
                    Ok(v) => self.library = Some(v),
                    Err(e) => error = Some(e),
                }
            }
        }
        error
    }
    pub fn flush(&self) -> Result<(), String> {
        if let Some(send) = &self.send {
            let (tx, rx) = mpsc::channel();
            if send.send(Job::Flush(tx)).is_err() {
                return Ok(());
            }
            rx.recv_timeout(std::time::Duration::from_secs(10))
                .map_err(|_| "Tool configuration write interrupted".to_owned())?;
        }
        Ok(())
    }
}
// Only these persisted fields can be changed by a single-tool configuration.
// Transient selection, handles, clipboard and document state are never serialized.
fn fields(page: Page) -> &'static [&'static str] {
    match page {
        Page::Selection => &[
            "selection_range",
            "scope",
            "filter_kind",
            "filter_side",
            "filter_fake",
            "filter_track",
            "x_range",
            "note_selection_step",
            "event_selection_step",
        ],
        Page::Transform => &[
            "shift",
            "shift_x",
            "factor",
            "mirror",
            "mirror_y",
            "mirror_mode",
            "mirror_custom",
            "target_line",
            "target_layer",
            "repeat_count",
            "repeat_spacing",
            "arrange_x",
            "convert_kind",
            "convert_length",
        ],
        Page::Notes => &[
            "start",
            "end",
            "step",
            "pattern",
            "pattern_x",
            "controls",
            "note_kind",
            "hold_length",
            "include_ends",
            "generator_easing",
            "generator_cycles",
            "generator_seed",
        ],
        Page::Events => &[
            "parts",
            "curve_window",
            "curve_points",
            "curve_bezier",
            "event_easing",
        ],
        Page::Values => &[
            "field",
            "mode",
            "profile",
            "values",
            "sequence",
            "cycles",
            "seed",
            "disturbance",
            "easing",
            "multiply_sequence",
            "chain_multiply_sequence",
        ],
        _ => &[],
    }
}

fn page_caption(page: Page) -> String {
    crate::i18n::tr(match page {
        Page::Transform => "Transform / arrange",
        Page::Values => "Batch values",
        Page::Notes => "Note generator",
        Page::Events => "Event tools",
        Page::Motion => "Motion generator",
        Page::Text => "Text from notes / lines",
        Page::Story => "Storyboard tools",
        Page::Selection => "Selection",
        Page::Configurations | Page::Clipboard => "All tools",
    })
}

fn caption(value: &Value) -> String {
    if value["version"] == 1 {
        return crate::i18n::tr("All tools");
    }
    page_caption(serde_json::from_value(value["tools"]["page"].clone()).unwrap_or_default())
}

impl Workbench {
    fn preset_page(&self) -> Page {
        match self.tools.page() {
            Page::Configurations | Page::Clipboard => self.tools.last_page,
            page => page,
        }
    }

    pub(crate) fn parameter_snapshot(&self) -> Result<Value, serde_json::Error> {
        let page = self.preset_page();
        let mut tools = serde_json::to_value(&self.tools)?;
        if let Some(map) = tools.as_object_mut() {
            map.retain(|key, _| fields(page).contains(&key.as_str()));
        }
        tools["page"] = serde_json::to_value(page)?;
        let mut snapshot = json!({"version":2,"tools":tools});
        match page {
            Page::Story => snapshot["story"] = serde_json::to_value(&self.story_tools)?,
            Page::Motion => {
                snapshot["trajectory"] = serde_json::to_value(&self.trajectory.spec)?;
                snapshot["trajectory_name"] = json!(self.trajectory.name);
            }
            Page::Text => {
                snapshot["text_composition"] = serde_json::to_value(&self.text_composition.spec)?
            }
            _ => {}
        }
        Ok(snapshot)
    }

    fn load_parameters(&mut self, value: Value) -> Result<(), String> {
        let legacy = value["version"] == 1;
        if !legacy && value["version"] != 2 {
            return Err("Unsupported tool configuration".into());
        }
        let parse_error = |e: serde_json::Error| e.to_string();
        let data = &value["tools"];
        let mut tools: crate::toolkit::ToolsState = if legacy {
            let mut tools: crate::toolkit::ToolsState =
                serde_json::from_value(data.clone()).map_err(parse_error)?;
            // Later v1 presets already have independent inputs for each tool.
            if data.get("selection_range").is_none() {
                tools.migrate_shared_fields();
            }
            tools
        } else {
            let page: Page = serde_json::from_value(data["page"].clone()).map_err(parse_error)?;
            // Merge only the declared tool. Never let a foreign key overwrite another page.
            let mut merged = serde_json::to_value(&self.tools).map_err(parse_error)?;
            for &key in fields(page) {
                if let Some(v) = data.get(key) {
                    merged[key] = v.clone();
                }
            }
            merged["page"] = data["page"].clone();
            merged["last_page"] = data["page"].clone();
            serde_json::from_value(merged).map_err(parse_error)?
        };
        let page = tools.page();
        let story = (legacy || page == Page::Story)
            .then(|| serde_json::from_value(value["story"].clone()))
            .transpose()
            .map_err(parse_error)?;
        let spec: Option<phistudio_core::trajectories::Spec> = (legacy || page == Page::Motion)
            .then(|| serde_json::from_value(value["trajectory"].clone()))
            .transpose()
            .map_err(parse_error)?;
        if page == Page::Motion
            && let Some(s) = &spec
        {
            s.compile().map_err(|e| e.to_string())?;
        }
        let text_spec = (legacy || page == Page::Text)
            .then(|| {
                value
                    .get("text_composition")
                    .cloned()
                    .map(serde_json::from_value)
                    .transpose()
            })
            .transpose()
            .map_err(parse_error)?
            .flatten();
        tools.sanitize();
        tools.restore_context(
            crate::story_grid::active(self)
                && (tools.scope == crate::toolkit::Scope::Events
                    || !self.story_selection().is_empty()),
        );
        tools.selection = std::mem::take(&mut self.tools.selection);
        tools.clipboard = self.tools.clipboard.take();
        tools.axes = std::mem::take(&mut self.tools.axes);
        tools.show = self.tools.show;
        tools.additive = self.tools.additive;
        self.tools = tools;
        if let Some(spec) = text_spec {
            self.text_composition.load(spec);
        }
        if let Some(story) = story {
            self.story_tools = story;
        }
        if let Some(spec) = spec {
            self.trajectory.load_configuration(
                spec,
                value["trajectory_name"]
                    .as_str()
                    .unwrap_or("Trajectory")
                    .to_owned(),
            );
        }
        self.status = "Tool configuration loaded; apply the operation when ready".into();
        Ok(())
    }
    pub(crate) fn remember_trajectory_parameters(
        &mut self,
        spec: &phistudio_core::trajectories::Spec,
        name: &str,
    ) {
        if let Ok(mut v) = self.parameter_snapshot() {
            v["trajectory"] = serde_json::to_value(spec).unwrap();
            v["trajectory_name"] = Value::String(name.into());
            self.presets.remember(v);
        }
    }
    pub(crate) fn remember_tool_parameters(&mut self) {
        if !self.tools_visible()
            || matches!(
                self.tools.page(),
                crate::toolkit::Page::Selection
                    | crate::toolkit::Page::Configurations
                    | crate::toolkit::Page::Clipboard
            )
        {
            return;
        }
        if let Ok(value) = self.parameter_snapshot() {
            self.presets.remember(value);
        }
    }
    pub(crate) fn tool_presets_ui(&mut self, ui: &mut egui::Ui) {
        let mut state = std::mem::take(&mut self.presets);
        let mut load = None;
        const PRESETS_HINT: &str = "Loading parameters does not edit the chart. A matching name replaces the saved configuration.";
        self.ui_region(ui, "editor.tools.presets", |app, ui, id| match id {
            "editor.tools.presets.save" => app
                .tool_section(id, "New configuration")
                .summary(page_caption(app.preset_page()))
                .show(ui, |ui| {
                    ui.small(crate::i18n::tr(PRESETS_HINT));
                    ui.add(
                        crate::form::text_field(ui, &mut state.name)
                            .desired_width(ui.available_width())
                            .hint_text(crate::i18n::tr("Name")),
                    );
                    ui.small(crate::i18n::format(
                        "Save parameters for {0}",
                        &[page_caption(app.preset_page())],
                    ));
                    if crate::toolkit::primary(ui, "Save parameters", state.library.is_some())
                        .clicked()
                    {
                        match app.parameter_snapshot() {
                            Ok(v) => state.send(Job::Save(state.name.clone(), v)),
                            Err(e) => app.error = Some(e.to_string()),
                        }
                    }
                }),
            "editor.tools.presets.load" => app.tool_section(id, "Load parameters").show(ui, |ui| {
                let entries = state
                    .library
                    .as_ref()
                    .map(|l| l.presets.as_slice())
                    .unwrap_or_default();
                let selected_name = entries
                    .iter()
                    .find(|p| Some(p.id) == state.selected)
                    .map_or_else(|| crate::i18n::tr("Choose"), |p| p.name.clone());
                TouchCombo::from_id_salt("saved-tool-configurations")
                    .width(ui.available_width())
                    .selected_text(crate::theme::rows::combo(ui, selected_name))
                    .touch_show_ui(ui, |ui| {
                        for entry in entries {
                            if ui
                                .selectable_label(
                                    state.selected == Some(entry.id),
                                    format!("{} · {}", entry.name, caption(&entry.parameters)),
                                )
                                .clicked()
                            {
                                state.selected = Some(entry.id);
                                state.name = entry.name.clone();
                                load = Some(entry.parameters.clone());
                            }
                        }
                    });
                if let Some(id) = state.selected
                    && crate::theme::rows::row(ui, "Delete configuration").clicked()
                {
                    state.send(Job::Remove(id));
                    state.selected = None;
                }
                TouchCombo::from_id_salt("recent-tool-configurations")
                    .width(ui.available_width())
                    .selected_text(crate::theme::rows::combo(
                        ui,
                        crate::i18n::tr("Recent parameters"),
                    ))
                    .touch_show_ui(ui, |ui| {
                        if let Some(library) = &state.library {
                            for (i, value) in library.recent.iter().enumerate() {
                                if ui
                                    .selectable_label(
                                        false,
                                        format!("{} · {}", i + 1, caption(value)),
                                    )
                                    .clicked()
                                {
                                    load = Some(value.clone());
                                }
                            }
                        }
                    });
            }),
            _ => {}
        });
        self.presets = state;
        if let Some(value) = load
            && let Err(error) = self.load_parameters(value)
        {
            self.error = Some(error);
        }
    }
}
impl PresetsState {
    pub(crate) fn remember(&mut self, value: Value) {
        self.send(Job::Recent(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phistudio_core::{ChartDocument, NoteId, tools::Selection};
    #[test]
    fn split_v1_fields_survive_loading_and_resaving_individual_tools() {
        let mut app = Workbench::new(ChartDocument::empty("Split", 120.).unwrap(), None);
        let v1 = json!({
            "version": 1,
            "tools": {
                "start":"15", "end":"17", "selection_range":["7","9"],
                "generator_cycles":4., "cycles":1., "event_easing":3,
                "easing":11, "convert_length":"2", "hold_length":"1"
            },
            "story": app.story_tools, "trajectory": app.trajectory.spec,
        });
        app.load_parameters(v1).unwrap();
        for (page, key, expected) in [
            (Page::Selection, "selection_range", json!(["7", "9"])),
            (Page::Notes, "generator_cycles", json!(4.)),
            (Page::Events, "event_easing", json!(3)),
            (Page::Transform, "convert_length", json!("2")),
        ] {
            app.tools.page = page;
            let snapshot = app.parameter_snapshot().unwrap();
            assert_eq!(snapshot["version"], 2);
            assert_eq!(snapshot["tools"][key], expected);
            app.load_parameters(snapshot.clone()).unwrap();
            assert_eq!(app.parameter_snapshot().unwrap(), snapshot);
        }
    }

    #[test]
    fn legacy_snapshot_seeds_the_new_independent_forms() {
        let mut app = Workbench::new(ChartDocument::empty("Legacy", 120.).unwrap(), None);
        let value = json!({"version":1,"tools":{"page":"Notes","start":"7","end":"9","cycles":4.,"easing":11,"hold_length":"2"},"story":{"count":7},"trajectory":app.trajectory.spec});
        app.load_parameters(value).unwrap();
        let tools = serde_json::to_value(&app.tools).unwrap();
        assert_eq!(tools["selection_range"], json!(["7", "9"]));
        assert_eq!(tools["convert_length"], "2");
        assert_eq!(tools["generator_cycles"], 4.);
        assert_eq!(tools["event_easing"], 11);
        assert_eq!(serde_json::to_value(&app.story_tools).unwrap()["count"], 7);
    }

    #[test]
    fn loading_parameters_keeps_chart_selection_clipboard_and_history() {
        let mut app = Workbench::new(ChartDocument::empty("Parameters", 120.).unwrap(), None);
        app.transport.beat = 5.75;
        app.transport.playing = true;
        app.tools.selection = Selection {
            notes: vec![NoteId { line: 0, index: 0 }],
            events: vec![],
        };
        let before = app.editor.document().as_json().clone();
        let revision = app.editor.revision();
        app.tools.page = Page::Transform;
        let mut value = app.parameter_snapshot().unwrap();
        assert!(value["tools"].get("selection").is_none());
        assert!(value["tools"].get("clipboard").is_none());
        value["tools"]["shift_x"] = json!(222.);
        value["tools"]["page"] = json!("Transform");
        assert!(value.get("story").is_none());
        assert!(value["tools"].get("cycles").is_none());
        let mut injected = value.clone();
        injected["story"] = json!({"count":7});
        injected["tools"]["cycles"] = json!(123.);
        let original = serde_json::to_value(&app.story_tools).unwrap();
        app.load_parameters(injected).unwrap();
        assert_eq!(original, serde_json::to_value(&app.story_tools).unwrap());
        assert_eq!(serde_json::to_value(&app.tools).unwrap()["cycles"], 1.);
        app.load_parameters(value.clone()).unwrap();
        assert_eq!(app.parameter_snapshot().unwrap(), value);
        assert_eq!(app.selection().notes.len(), 1);
        assert_eq!(*app.editor.document().as_json(), before);
        assert_eq!(app.editor.revision(), revision);
        assert_eq!(app.transport.beat, 5.75);
        assert!(app.transport.playing);
        let saved = app.parameter_snapshot().unwrap();
        value["tools"]["page"] = json!("Motion");
        value["trajectory"]["trim"] = json!([1., 0.]);
        assert!(app.load_parameters(value).is_err());
        assert_eq!(app.parameter_snapshot().unwrap(), saved);
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    #[test]
    fn library_page_saves_the_last_tool_and_restore_keeps_the_requested_form() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Forms", 120.).unwrap(),
            None,
        );
        app.tools =
            serde_json::from_value(json!({"page":"Configurations","last_page":"Motion"})).unwrap();
        app.tools.show = true;
        let value = app.parameter_snapshot().unwrap();
        assert_eq!(value["tools"]["page"], "Motion");
        app.load_parameters(value).unwrap();
        assert_eq!(app.tools.page(), crate::toolkit::Page::Motion);
        let mut value = app.parameter_snapshot().unwrap();
        value["tools"]["page"] = json!("Story");
        value["story"] = serde_json::to_value(&app.story_tools).unwrap();
        let revision = app.editor.revision();
        app.load_parameters(value).unwrap();
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let _ = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(873., 393.),
                    )),
                    ..Default::default()
                },
                |ctx| app.ui(ctx, false),
            );
        }
        assert_eq!(app.tools.page(), crate::toolkit::Page::Story);
        assert_eq!(revision, app.editor.revision());
    }
}
