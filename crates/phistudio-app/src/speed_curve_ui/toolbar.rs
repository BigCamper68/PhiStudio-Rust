//! Keep the tools and transport reachable without scrolling on phone screens.
use super::*;
use crate::{
    i18n::tr,
    theme::{self, ButtonKind, rows},
};
use egui::{Align2, Response, Shape, Stroke, Ui, vec2};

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

fn tool(ui: &mut Ui, key: &str, width: f32, active: bool) -> Response {
    let label = tr(key);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, &label)
    });
    let kind = if matches!(key, "Play" | "Pause") {
        ButtonKind::Primary
    } else if active {
        ButtonKind::Toggle
    } else {
        ButtonKind::Ghost
    };
    let fg = kind.paint(ui, &response);
    let ink = if active {
        if key == "Erase" {
            theme::flick()
        } else {
            theme::accent()
        }
    } else {
        fg
    };
    let painter = ui.painter_at(rect);
    let mut center = rect.center();
    if width > 32. {
        center.x = rect.left() + 15.;
        painter.text(
            center + vec2(13., 0.),
            Align2::LEFT_CENTER,
            &label,
            egui::TextStyle::Button.resolve(ui.style()),
            ink,
        );
    }
    let p = |x, y| center + vec2(x, y);
    let stroke = Stroke::new(1.6, ink);
    let line = |v| {
        painter.add(Shape::line(v, stroke));
    };
    match key {
        "Edit point" => {
            line(vec![p(-8., 5.), p(-2., -3.), p(8., 3.)]);
            painter.circle_filled(p(-2., -3.), 3.8, theme::base());
            painter.circle_stroke(p(-2., -3.), 3., stroke);
        }
        "Erase" => {
            painter.add(Shape::closed_line(
                vec![p(-7., 2.), p(2., -7.), p(7., -2.), p(-1., 6.), p(-3., 6.)],
                stroke,
            ));
            painter.line_segment([p(-3., -2.), p(2., 3.)], stroke);
            painter.line_segment([p(-1., 6.), p(7., 6.)], stroke);
        }
        "Fit graph" => {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    line(vec![
                        p(x * 3., y * 7.),
                        p(x * 7., y * 7.),
                        p(x * 7., y * 3.),
                    ]);
                }
            }
        }
        "Play" => {
            painter.add(Shape::convex_polygon(
                vec![p(-5., -7.), p(7., 0.), p(-5., 7.)],
                ink,
                Stroke::NONE,
            ));
        }
        "Pause" => {
            for x in [-3., 3.] {
                painter.line_segment([p(x, -6.), p(x, 6.)], Stroke::new(3., ink));
            }
        }
        "Loop range" => {
            for s in [-1., 1.] {
                line(vec![
                    p(-7. * s, 2. * s),
                    p(-7. * s, -2. * s),
                    p(-4. * s, -5. * s),
                    p(6. * s, -5. * s),
                ]);
                line(vec![
                    p(3. * s, -8. * s),
                    p(6. * s, -5. * s),
                    p(3. * s, -2. * s),
                ]);
            }
        }
        _ => {
            rows::glyph(&painter, center, key, ink);
        }
    }
    response.on_hover_text(label)
}
