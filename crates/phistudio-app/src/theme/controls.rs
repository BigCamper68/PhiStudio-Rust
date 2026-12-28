//! Shared painting rules. Keep the allocated hit rectangle independent of the ink.
use super::*;
use egui::{Response, StrokeKind, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Toggle,
    Danger,
}

impl ButtonKind {
    pub(super) fn action(key: &str) -> Self {
        match key {
            "Remove" | "Confirm delete" | "Discard recovery" => Self::Danger,
            _ if key.starts_with("Delete") || key.starts_with("Discard and") => Self::Danger,
            "Apply" | "Save" | "Create" | "Export" => Self::Primary,
            _ if key.starts_with("Apply ") => Self::Primary,
            _ => Self::Secondary,
        }
    }

    /// Returns the foreground to use for both caption and symbol.
    pub(crate) fn paint(self, ui: &Ui, r: &Response) -> Color32 {
        let v = ui.style().interact(r);
        let down = r.is_pointer_button_down_on();
        let hot = r.hovered() || r.has_focus() || down;
        let (fill, stroke, fg) = match self {
            Self::Primary => {
                let t = if down {
                    0.28
                } else if hot {
                    0.14
                } else {
                    0.
                };
                (blend(text(), accent(), t), Stroke::NONE, base())
            }
            Self::Ghost if !hot => return text(),
            Self::Ghost => (v.weak_bg_fill, Stroke::NONE, text()),
            Self::Toggle => (
                blend(raised(), accent(), if hot { 0.23 } else { 0.12 }),
                Stroke::NONE,
                text(),
            ),
            Self::Danger => (
                blend(
                    raised(),
                    flick(),
                    if down {
                        0.24
                    } else if hot {
                        0.14
                    } else {
                        0.04
                    },
                ),
                Stroke::NONE,
                flick(),
            ),
            Self::Secondary => (v.weak_bg_fill, v.bg_stroke, v.text_color()),
        };
        let stroke = if r.has_focus() {
            Stroke::new(1., accent())
        } else {
            stroke
        };
        ui.painter()
            .rect(r.rect, v.corner_radius, fill, stroke, StrokeKind::Middle);
        fg
    }
}

/// Keep native keyboard, accessibility and hit handling. Only the box is tinted.
pub(crate) fn checkbox(
    ui: &mut Ui,
    checked: &mut bool,
    label: impl Into<egui::WidgetText>,
) -> Response {
    let saved = ui.visuals().widgets.clone();
    let widgets = &mut ui.visuals_mut().widgets;
    for v in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
    ] {
        v.corner_radius = CornerRadius::same(3);
        v.bg_fill = if *checked { accent() } else { field() };
        if *checked {
            v.bg_stroke = Stroke::new(1., accent());
            v.fg_stroke = Stroke::new(1.8, base());
        }
    }
    // Explicit caption color keeps the check mark independent of its label.
    let response = ui.checkbox(checked, label.into().color(text()));
    ui.visuals_mut().widgets = saved;
    response
}

pub(crate) fn chevron(size: f32, open: bool) -> egui::Atom<'static> {
    egui::Atom::paint(Vec2::splat(size), move |ui, args| {
        let c = args.rect.center();
        let y = if open { -2. } else { 2. };
        let color = if open { accent() } else { caption() };
        ui.painter().add(egui::Shape::line(
            vec![
                c + egui::vec2(-4., -y),
                c + egui::vec2(0., y),
                c + egui::vec2(4., -y),
            ],
            Stroke::new(1.5, color),
        ));
    })
}
