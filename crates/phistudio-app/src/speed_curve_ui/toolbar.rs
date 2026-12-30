//! Keep the tools and transport reachable without scrolling on phone screens.
use super::*;
use crate::{
    i18n::tr,
    theme::{self, curve::tool, rows},
};
use egui::{Ui, vec2};

impl Workbench {
    pub(super) fn toggle_curve_playback(&mut self, state: &State) {
        if !self.transport.playing
            && (self.transport.beat < state.play_range[0].as_f64()
                || self.transport.beat >= state.play_range[1].as_f64())
        {
            self.transport.beat = state.play_range[0].as_f64();
        }
        self.transport.playing = !self.transport.playing;
    }

    pub(super) fn curve_toolbar(
        &mut self,
        ui: &mut Ui,
        state: &mut State,
        inline: bool,
    ) -> Option<bool> {
        let width = ui.available_width();
        let gap = if width < 336. { 2. } else { 5. };
        let font = egui::TextStyle::Button.resolve(ui.style());
        let measure = |label: &str| {
            ui.painter()
                .layout_no_wrap(tr(label), font.clone(), theme::text())
                .size()
                .x
                .ceil()
        };
        let labels = [
            "Edit point",
            "Add point",
            "Erase",
            "Fit graph",
            "Loop range",
        ];
        let mut widths = labels.map(|key| measure(key) + 38.);
        // Reserve history, play/pause and inspector first. Keep groups together.
        let mut space = width - 9. * 32. - 8. * gap - 2.;
        for group in [0..3, 3..4, 4..5] {
            let extra = widths[group.clone()].iter().sum::<f32>() - 32. * group.len() as f32;
            if space >= extra {
                space -= extra;
            } else {
                widths[group].fill(32.);
            }
        }
        let mut history = None;
        let mut draw = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (i, mode) in [Mode::Edit, Mode::Add, Mode::Delete]
                .into_iter()
                .enumerate()
            {
                if tool(ui, labels[i], widths[i], state.mode == mode).clicked() {
                    if !state.commit_pending {
                        state.cancel();
                    }
                    state.mode = mode;
                }
            }
            if tool(ui, labels[3], widths[3], false).clicked() {
                state.fit_graph();
            }
            if space > 0. {
                ui.add_space(space);
            }
            for (redo, enabled) in [
                (false, self.editor.can_undo()),
                (true, self.editor.can_redo()),
            ] {
                if theme::history_button(ui, redo, enabled && !state.commit_pending).clicked() {
                    state.cancel();
                    history = Some(redo);
                }
            }
            let play = if self.transport.playing {
                "Pause"
            } else {
                "Play"
            };
            if tool(ui, play, 32., false).clicked() {
                self.toggle_curve_playback(state);
            }
            if tool(ui, labels[4], widths[4], state.looping).clicked() {
                state.looping = !state.looping;
            }
            let active = if inline {
                !state.inspector_hidden
            } else {
                state.context.is_some()
            };
            let response = theme::Action::Sidebar.button(ui, vec2(32., 32.), active, true);
            if response.clicked() {
                if inline {
                    state.inspector_hidden = !state.inspector_hidden;
                } else if !state.dismiss_context() {
                    state.context = Some(response.rect.left_bottom());
                }
            }
        };
        if width < 304. {
            rows::strip(ui, draw);
        } else {
            ui.horizontal(&mut draw);
        }
        history
    }
}
