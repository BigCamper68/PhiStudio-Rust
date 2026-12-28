//! Window controls are painted independently of the content's clip and enabled state.
use super::*;
use egui::{Sense, Stroke, vec2};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Minimize,
    Maximize,
    Close,
}

pub(super) struct TitleBar {
    pub title: egui::WidgetText,
    pub minimized: bool,
    pub expanded: bool,
    pub closable: bool,
}

impl TitleBar {
    pub fn show(&self, body: &Ui, rect: Rect) -> Option<Action> {
        let ctx = body.ctx();
        let id = body.scope_id().with("window-title");
        let mut ui = Ui::new(
            ctx.clone(),
            id,
            egui::UiBuilder::new()
                .layer_id(body.layer_id())
                .max_rect(rect),
        );
        ui.set_clip_rect(rect.intersect(ctx.viewport_rect()));
        let mut right = rect.right();
        let side = rect.height();
        let mut action = None;
        for button in [Action::Close, Action::Maximize, Action::Minimize] {
            if button == Action::Close && !self.closable {
                continue;
            }
            let target =
                Rect::from_min_size(egui::pos2(right - side, rect.top()), Vec2::splat(side));
            if self.button(&ui, target, button) {
                action = Some(button);
            }
            right -= side + ui.spacing().item_spacing.x;
        }
        let label = Rect::from_min_max(rect.min, egui::pos2(right.max(rect.left()), rect.bottom()));
        if label.width() > 0. {
            let color = ui.visuals().text_color();
            let text = self.title.text();
            let galley = crate::theme::rows::single_line(
                &ui,
                text,
                label.width(),
                egui::TextStyle::Heading.resolve(ui.style()),
                color,
            );
            let pos = label.left_center() - vec2(0., galley.size().y * 0.5);
            let clipped = galley
                .rows
                .last()
                .and_then(|row| row.glyphs.last())
                .is_some_and(|g| g.chr == '…');
            ui.painter_at(label)
                .galley(pos, galley, egui::Color32::WHITE);
            let response = ui.interact(label, id.with("caption"), Sense::click());
            if response.double_clicked() {
                action = Some(Action::Minimize);
            }
            if clipped {
                response.on_hover_text(text);
            }
        }
        action
    }

    fn button(&self, ui: &Ui, rect: Rect, button: Action) -> bool {
        let label = crate::i18n::tr(match button {
            Action::Minimize if self.minimized => "Restore window",
            Action::Minimize => "Minimize window",
            Action::Maximize if self.expanded => "Restore window",
            Action::Maximize => "Expand window",
            Action::Close => "Close",
        });
        let response = ui.interact(rect, ui.scope_id().with(button as u8), Sense::click());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
        let hot =
            response.hovered() || response.has_focus() || response.is_pointer_button_down_on();
        let color = if hot && button == Action::Close {
            crate::theme::ButtonKind::Danger.paint(ui, &response)
        } else if hot {
            crate::theme::ButtonKind::Ghost.paint(ui, &response)
        } else {
            crate::theme::caption()
        };
        let stroke = Stroke::new(1.5_f32, color);
        let painter = ui.painter();
        let icon = Rect::from_center_size(rect.center(), Vec2::splat(12.));
        match button {
            Action::Minimize => {
                painter.line_segment([icon.left_center(), icon.right_center()], stroke);
                if self.minimized {
                    painter.line_segment([icon.center_top(), icon.center_bottom()], stroke);
                }
            }
            Action::Maximize if self.expanded => {
                let back = Rect::from_min_max(icon.min + vec2(3., 0.), icon.max - vec2(0., 3.));
                let front = back.translate(vec2(-3., 3.));
                painter.rect_stroke(front, 1., stroke, egui::StrokeKind::Middle);
                painter.add(egui::Shape::line(
                    vec![
                        egui::pos2(back.left(), front.top()),
                        back.left_top(),
                        back.right_top(),
                        back.right_bottom(),
                        egui::pos2(front.right(), back.bottom()),
                    ],
                    stroke,
                ));
            }
            Action::Maximize => {
                painter.rect_stroke(icon, 1., stroke, egui::StrokeKind::Middle);
            }
            Action::Close => {
                painter.line_segment([icon.left_top(), icon.right_bottom()], stroke);
                painter.line_segment([icon.left_bottom(), icon.right_top()], stroke);
            }
        }
        response.on_hover_text(label).clicked()
    }
}
