//! Shared painting rules. Keep the allocated hit rectangle independent of the ink.
use super::*;
use egui::{
    Response, StrokeKind, Ui,
    theme::{DefaultStyle, StyleProvider},
    widget_style::{AtomLayoutStyle, ButtonStyle, StyleArgs, TextEditStyle},
};

/// Inset the painted field by two points while preserving the 32-point hit target.
/// Native DragValue switches between a button and a text edit on focus.
pub(super) struct Fields;

fn field_frame(layout: &mut AtomLayoutStyle) {
    layout.min_size.y = 32.;
    let frame = &mut layout.frame;
    frame.outer_margin = egui::Margin::symmetric(0, 2);
    frame.inner_margin.top = 2;
    frame.inner_margin.bottom = 2;
}

impl StyleProvider<ButtonStyle> for Fields {
    fn style(&mut self, args: &StyleArgs<'_>) -> ButtonStyle {
        let mut style: ButtonStyle = DefaultStyle.style(args);
        if args.has_class(&egui::DragValue::CLASS) {
            let layout = &mut style.atom_layout;
            field_frame(layout);
            layout.frame.fill = field();
            layout.align2 = Some(egui::Align2::CENTER_CENTER);
        }
        style
    }
}

impl StyleProvider<TextEditStyle> for Fields {
    fn style(&mut self, args: &StyleArgs<'_>) -> TextEditStyle {
        let mut style: TextEditStyle = DefaultStyle.style(args);
        let layout = &mut style.atom_layout;
        field_frame(layout);
        // Use egui's single-line center and multiline top defaults.
        layout.align2 = None;
        if args.has_class(&egui::DragValue::CLASS) {
            // DragValue explicitly inherits the surrounding layout alignment,
            // including top/bottom in vertical panels. Center its line with padding.
            let font = args.style.drag_value_text_style.resolve(args.style);
            let line = args.ctx.fonts_mut(|fonts| fonts.row_height(&font));
            let height = layout.min_size.y - layout.frame.outer_margin.sum().y;
            let padding = ((height - line) * 0.5 - layout.frame.stroke.width)
                .max(0.)
                .floor() as i8;
            layout.frame.inner_margin.top = padding;
            layout.frame.inner_margin.bottom = padding;
        }
        style
    }
}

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
            "Discard changes" | "Remove" | "Remove guest" | "Confirm delete"
            | "Discard recovery" => Self::Danger,
            _ if key.starts_with("Delete") || key.starts_with("Discard and") => Self::Danger,
            "Apply" | "Save" | "Create" | "Export" => Self::Primary,
            _ if key.starts_with("Apply ") => Self::Primary,
            _ => Self::Secondary,
        }
    }

    /// Center a translated action in a fixed-width page or list cell.
    pub(crate) fn sized(self, ui: &mut Ui, key: &str, size: Vec2, enabled: bool) -> Response {
        let label = crate::i18n::tr(key);
        ui.add_enabled(enabled, |ui: &mut Ui| {
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label)
            });
            if ui.is_rect_visible(rect) {
                let color = self.paint(ui, &response);
                let font = TextStyle::Button.resolve(ui.style());
                let galley = rows::single_line(
                    ui,
                    &label,
                    size.x - 2. * ui.spacing().button_padding.x,
                    font,
                    color,
                );
                ui.painter_at(rect)
                    .galley(rect.center() - galley.size() * 0.5, galley, color);
            }
            response
        })
        .on_hover_text(label)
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

/// Shared selected-page marker for the plugin manager and room browser.
pub(crate) fn tab(ui: &mut Ui, label: String, width: f32, active: bool) -> Response {
    let button = egui::Button::selectable(active, label);
    let response = if width > 0. {
        ui.add_sized([width, 32.], button.wrap())
    } else {
        ui.add(button)
    };
    if active {
        let bar = response.rect.shrink2(egui::vec2(6., 2.));
        ui.painter().line_segment(
            [bar.left_bottom(), bar.right_bottom()],
            Stroke::new(2., accent()),
        );
    }
    response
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
