use super::*;
use crate::{form::Form, i18n::tr};
use phistudio_core::tools::Mirror;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum Mode {
    #[default]
    X,
    Y,
    Rotation,
    Horizontal,
    Vertical,
    Custom,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Channels {
    x: bool,
    y: bool,
    rotation: bool,
    flip_side: bool,
}

impl Default for Channels {
    fn default() -> Self {
        Self {
            x: true,
            y: false,
            rotation: false,
            flip_side: false,
        }
    }
}

impl ToolsState {
    pub(crate) fn mirror_options(&self) -> Mirror {
        let custom = &self.mirror_custom;
        let mode = self.mirror_mode;
        if mode == Mode::Custom {
            return Mirror {
                x: custom.x.then_some(self.mirror),
                y: custom.y.then_some(self.mirror_y),
                rotation: custom.rotation,
                flip_side: custom.flip_side,
            };
        }
        Mirror {
            x: matches!(mode, Mode::X | Mode::Horizontal).then_some(self.mirror),
            y: matches!(mode, Mode::Y | Mode::Vertical).then_some(self.mirror_y),
            rotation: matches!(mode, Mode::Rotation | Mode::Horizontal | Mode::Vertical),
            flip_side: false,
        }
    }
}

impl Workbench {
    pub(crate) fn mirror_controls(&mut self, ui: &mut egui::Ui, region: &str) {
        self.ui_region(ui, region, |app, ui, id| {
            let tools = &mut app.tools;
            match id.rsplit('.').next() {
                Some("mode") => {
                    ui.strong(tr("Mirror options"));
                    choice(
                        ui,
                        "mirror-mode",
                        &mut tools.mirror_mode,
                        &[
                            (Mode::X, "Mirror X"),
                            (Mode::Y, "Mirror Y"),
                            (Mode::Rotation, "Mirror rotation"),
                            (Mode::Horizontal, "Horizontal (X + rotation)"),
                            (Mode::Vertical, "Vertical (Y + rotation)"),
                            (Mode::Custom, "Custom mirror"),
                        ],
                    );
                }
                Some("channels") if tools.mirror_mode == Mode::Custom => {
                    let custom = &mut tools.mirror_custom;
                    checkbox(ui, &mut custom.x, tr("Note X / Move X"));
                    checkbox(ui, &mut custom.y, tr("Move Y"));
                    checkbox(ui, &mut custom.rotation, tr("Rotate"));
                    checkbox(ui, &mut custom.flip_side, tr("Flip above / below"));
                    if tools.mirror_options().is_empty() {
                        ui.small(tr("Choose at least one mirror option"));
                    }
                }
                Some("centers") => {
                    let mirror = tools.mirror_options();
                    let form = Form::new(ui, &["Mirror center X", "Mirror center Y"]);
                    if mirror.x.is_some() {
                        form.number(ui, "Mirror center X", &mut tools.mirror, 1., 5);
                    }
                    if mirror.y.is_some() {
                        form.number(ui, "Mirror center Y", &mut tools.mirror_y, 1., 5);
                    }
                }
                _ => {}
            }
        });
        let options = self.tools.mirror_options();
        let mut summary = vec![];
        if let Some(x) = options.x {
            summary.push(format!("{} {x}", tr("Mirror center X")));
        }
        if let Some(y) = options.y {
            summary.push(format!("{} {y}", tr("Mirror center Y")));
        }
        if options.rotation {
            summary.push(tr("Mirror rotation"));
        }
        if options.flip_side {
            summary.push(tr("Flip above / below"));
        }
        if !summary.is_empty() {
            ui.small(summary.join(" · "));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phistudio_core::ChartDocument;
    use serde_json::json;

    #[test]
    fn legacy_center_and_custom_settings_round_trip() {
        let mut state: ToolsState = serde_json::from_value(json!({"mirror":12.})).unwrap();
        assert_eq!(state.mirror_options(), Mirror::x(12.));
        state.mirror_y = -4.;
        for (mode, x, y, rotation) in [
            (Mode::X, Some(12.), None, false),
            (Mode::Y, None, Some(-4.), false),
            (Mode::Rotation, None, None, true),
            (Mode::Horizontal, Some(12.), None, true),
            (Mode::Vertical, None, Some(-4.), true),
        ] {
            state.mirror_mode = mode;
            assert_eq!(
                state.mirror_options(),
                Mirror {
                    x,
                    y,
                    rotation,
                    flip_side: false
                }
            );
        }
        state.mirror_mode = Mode::Custom;
        state.mirror_custom.y = true;
        state.mirror_custom.flip_side = true;
        let restored: ToolsState =
            serde_json::from_value(serde_json::to_value(state).unwrap()).unwrap();
        assert_eq!(
            restored.mirror_options(),
            Mirror {
                x: Some(12.),
                y: Some(-4.),
                rotation: false,
                flip_side: true
            }
        );
    }

    #[test]
    fn mirrored_paste_shortcut_uses_vertical_preset_and_plain_paste_stays_unchanged() {
        let mut raw = ChartDocument::empty("Mirror", 120.)
            .unwrap()
            .as_json()
            .clone();
        let mut selection = Selection::default();
        for kind in [EventType::MoveX, EventType::MoveY, EventType::Rotate] {
            raw["judgeLineList"][0]["eventLayers"][0][kind.key()] = json!([LineEvent {
                start: 5.,
                end: 15.,
                end_time: Beat::ONE,
                ..Default::default()
            }]);
            selection.events.push(EventId {
                line: 0,
                layer: 0,
                kind,
                index: 0,
            });
        }
        let mut app = Workbench::new(ChartDocument::from_value(raw.clone()).unwrap(), None);
        app.options.auto_copy_selection = false;
        app.set_selection(selection);
        app.copy_selection(false);
        app.tools.mirror_mode = Mode::Vertical;
        app.transport.beat = 8.;
        for mirrored in [true, false] {
            let mut keys = egui::Modifiers::COMMAND;
            keys.shift = mirrored;
            assert!(app.default_tool_key(egui::Key::V, keys));
            assert!(app.error.is_none(), "{:?}", app.error);
            let pasted = app.selection();
            assert_eq!(pasted.len(), 3);
            for id in pasted.events {
                let event = app.editor.document().event(id).unwrap();
                assert_eq!(event.start_time.as_f64(), 8.);
                let sign = if mirrored && id.kind != EventType::MoveX {
                    -1.
                } else {
                    1.
                };
                assert_eq!([event.start, event.end], [5. * sign, 15. * sign]);
            }
            app.history_step(false);
            assert_eq!(app.editor.document().as_json(), &raw);
        }
    }

    #[test]
    fn custom_mirror_controls_fit_each_panel_at_compact_and_wide_widths() {
        let mut app = Workbench::new(ChartDocument::empty("Mirror", 120.).unwrap(), None);
        app.tools.mirror_mode = Mode::Custom;
        app.tools.mirror_custom.y = true;
        let ctx = egui::Context::default();
        ctx.set_global_style(crate::theme::style());
        for width in [220., 480.] {
            for region in [
                "editor.tools.mirror",
                "editor.paste.mirror",
                "editor.patterns.mirror",
            ] {
                for _ in 0..3 {
                    let _ = crate::gui::run_headless(ctx.clone(), Default::default(), |ctx| {
                        app.plugins.composition.begin_frame(ctx, false);
                        egui::Area::new(egui::Id::unique(region))
                            .fixed_pos(egui::Pos2::ZERO)
                            .show(ctx, |ui| {
                                ui.set_width(width);
                                app.mirror_controls(ui, region);
                                assert!(ui.min_rect().width() <= width + 1.);
                            });
                    });
                }
                let nodes = &app.plugins.composition.frame.nodes;
                for name in ["mode", "channels", "centers"] {
                    assert!(
                        nodes
                            .iter()
                            .any(|n| n.id == format!("{region}.{name}") && n.rect[3] > 0.),
                        "{region}.{name}"
                    );
                }
            }
        }
        assert!(!app.editor.is_dirty());
    }
}
