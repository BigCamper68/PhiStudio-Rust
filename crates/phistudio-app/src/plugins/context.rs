//! Context entries are attached to native note/selection/line properties.
use super::*;
use phistudio_sdk::{ContextArguments, ContextNote, ContextTarget};

#[derive(Clone)]
struct Snapshot {
    arguments: ContextArguments,
    entries: Vec<(Origin, String, String)>,
}

impl Workbench {
    pub(crate) fn plugin_context_menu(&mut self, ui: &mut egui::Ui, target: ContextTarget) {
        let region = match target {
            ContextTarget::Note => "editor.context.note",
            ContextTarget::Selection => "editor.context.selection",
            ContextTarget::Line => "editor.context.line",
            ContextTarget::Event => "editor.context.event",
            ContextTarget::EventLayer => "editor.context.event-layer",
            ContextTarget::Bpm => "editor.context.bpm",
            ContextTarget::Storyboard => "editor.context.storyboard",
            ContextTarget::Shader => "editor.context.shader",
            ContextTarget::NoiseField => "editor.context.noise-field",
            ContextTarget::CustomEasing => "editor.context.custom-easing",
            ContextTarget::Timeline => "editor.context.timeline",
            ContextTarget::Preview => "editor.context.preview",
        };
        self.ui_region(ui, region, |app, ui, _| app.context_actions(ui, target));
    }
    fn context_actions(&mut self, ui: &mut egui::Ui, target: ContextTarget) {
        let entries: Vec<_> = self
            .plugins
            .registry
            .plugins
            .iter()
            .flat_map(|p| {
                p.contributions.iter().filter_map(move |c| match c {
                    Contribution::ContextMenu {
                        title,
                        target: wanted,
                        command,
                        ..
                    } if *wanted == target => {
                        Some((p.origin.clone()?, title.clone(), command.clone()))
                    }
                    _ => None,
                })
            })
            .collect();
        if entries.is_empty() {
            return;
        }
        let version = self.plugin_version();
        let line = self.line;
        let notes = self
            .selection()
            .notes
            .iter()
            .take(4096)
            .map(|id| ContextNote {
                line: id.line,
                index: id.index,
            })
            .collect::<Vec<_>>();
        let key = ui
            .scope_id()
            .with(("plugin-context", format!("{target:?}")));
        let snapshot = ui.data_mut(|data| {
            data.get_temp::<Snapshot>(key).unwrap_or_else(|| {
                let snapshot = Snapshot {
                    arguments: ContextArguments {
                        version,
                        target,
                        line,
                        notes,
                    },
                    entries,
                };
                data.insert_temp(key, snapshot.clone());
                snapshot
            })
        });
        let response = ui
            .push_id(key, |ui| {
                crate::scroll::menu(
                    ui,
                    crate::i18n::tr("Plugin actions…"),
                    200.,
                    egui::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        for (origin, title, command) in &snapshot.entries {
                            let current = self
                                .plugins
                                .runtime
                                .as_ref()
                                .is_some_and(|r| r.is_current(origin));
                            if ui
                                .add_enabled(
                                    current
                                        && snapshot.arguments.version == self.plugin_version()
                                        && !self.plugins.busy(),
                                    egui::Button::new(self.plugin_caption(origin, title)),
                                )
                                .clicked()
                            {
                                if snapshot.arguments.version == self.plugin_version() {
                                    self.plugin_command(
                                        &origin.plugin,
                                        command,
                                        json!(snapshot.arguments),
                                    );
                                }
                                ui.close();
                            }
                        }
                    },
                )
            })
            .inner;
        if response.inner.is_none() {
            ui.data_mut(|data| data.remove::<Snapshot>(key));
        }
    }
}

impl Workbench {
    pub(super) fn plugin_workspace(&self) -> phistudio_sdk::WorkspaceContext {
        use crate::advanced_ui::RightMode;
        let mode = match self.advanced.right_mode {
            RightMode::Events => "events",
            RightMode::Shaders => "shaders",
            RightMode::Storyboard => "storyboard",
            RightMode::NoiseFields => "noise_fields",
        };
        let visible_beats = self.timeline.area.is_positive().then(|| {
            let grid = crate::grid_input::geometry(self.timeline.area, self);
            [
                grid.raw_beat(grid.rect.bottom()),
                grid.raw_beat(grid.rect.top()),
            ]
        });
        phistudio_sdk::WorkspaceContext {
            mode: mode.into(),
            layer: self.events.layer,
            zoom: self.timeline.zoom,
            visible_beats,
            division: self.timeline.division,
            lanes: self.timeline.lanes,
            snap_time: self.options.snap_time,
            snap_x: self.options.snap_x,
            language: json!(self.options.language).as_str().unwrap_or("en").into(),
            palette: self.options.theme.colors,
        }
    }
}
#[test]
fn command_workspace_is_available_without_a_chart_snapshot() {
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Workspace", 120.).unwrap(),
        None,
    );
    app.advanced.right_mode = crate::advanced_ui::RightMode::NoiseFields;
    app.noise.selected = Some(3);
    let ctx = app.plugin_context(false);
    assert_eq!(ctx.workspace().unwrap().mode, "noise_fields");
    assert_eq!(ctx.selection["noise_field"], 3);
    assert!(ctx.chart.is_none());
}
