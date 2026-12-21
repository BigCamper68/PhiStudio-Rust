use super::*;
use designer::{choice, reference};
use phistudio_sdk::{ButtonWidth, CaptionAlign, UiAnimation, UiNode};

fn appearance(s: &UiStyle) -> UiStyle {
    UiStyle {
        reset_appearance: Some(true),
        presentation: s.presentation,
        width: s.width,
        align: s.align,
        margin: s.margin,
        pressed: s.pressed,
        symbol: s.symbol.clone(),
        color: s.color,
        background: s.background,
        font_size: s.font_size,
        min_size: s.min_size,
        spacing: s.spacing,
        padding: s.padding,
        rounding: s.rounding,
        opacity: s.opacity,
        animation: s.animation.clone(),
        ..Default::default()
    }
}

fn slider(ui: &mut egui::Ui, key: &str, v: &mut Option<f32>, default: f32, min: f32, max: f32) {
    let mut x = v.unwrap_or(default);
    ui.label(tr(key));
    if ui.add(egui::Slider::new(&mut x, min..=max)).changed() {
        *v = Some(x);
    }
}

impl DevTools {
    pub(super) fn style_editor(
        &mut self,
        ui: &mut egui::Ui,
        c: &mut tree::Composition,
        n: &UiNode,
    ) {
        egui::CollapsingHeader::new(tr("Appearance"))
            .id_source(("appearance", &n.id))
            .show(ui, |ui| {
                let s = self.appearance.get_or_insert_with(|| appearance(&n.style));
                let [copy, paste] = rows::pair(
                    ui,
                    ("Copy style", true),
                    ("Paste style", self.copied_style.is_some()),
                );
                if copy.clicked() {
                    self.copied_style = Some(s.clone());
                }
                if paste.clicked()
                    && let Some(v) = &self.copied_style
                {
                    *s = v.clone();
                }
                let mut mode = match s.width {
                    None => 0,
                    Some(ButtonWidth::Content) => 1,
                    Some(ButtonWidth::Fill) => 2,
                    Some(ButtonWidth::Fixed(_)) => 3,
                };
                if choice(
                    ui,
                    "Width",
                    &mut mode,
                    &[(0, "Automatic"), (1, "Content"), (2, "Fill"), (3, "Fixed")],
                ) {
                    s.width = match mode {
                        1 => Some(ButtonWidth::Content),
                        2 => Some(ButtonWidth::Fill),
                        3 => Some(ButtonWidth::Fixed(140.)),
                        _ => None,
                    };
                }
                if let Some(ButtonWidth::Fixed(w)) = &mut s.width {
                    ui.add(egui::Slider::new(w, 24.0..=1024.0));
                }
                choice(
                    ui,
                    "Alignment",
                    &mut s.align,
                    &[
                        (None, "Automatic"),
                        (Some(CaptionAlign::Left), "Left"),
                        (Some(CaptionAlign::Center), "Center"),
                        (Some(CaptionAlign::Right), "Right"),
                    ],
                );
                let mut symbol = s.symbol.clone().unwrap_or_else(|| "Highlight".into());
                if choice(
                    ui,
                    "Icon",
                    &mut symbol,
                    &[
                        "Highlight",
                        "Cut",
                        "Reset",
                        "Undo",
                        "Copy",
                        "Paste at cursor",
                        "Delete",
                        "Apply",
                        "Append keyframe",
                    ]
                    .map(|k| (k.into(), k)),
                ) {
                    s.symbol = Some(symbol);
                    if !matches!(
                        s.presentation,
                        Some(
                            phistudio_sdk::Presentation::Icon | phistudio_sdk::Presentation::Round
                        )
                    ) {
                        s.presentation = Some(phistudio_sdk::Presentation::IconText);
                    }
                }
                for (key, v, base) in [
                    ("Text color", &mut s.color, theme::text()),
                    ("Background", &mut s.background, theme::panel()),
                    ("Pressed color", &mut s.pressed, theme::accent()),
                ] {
                    ui.horizontal(|ui| {
                        let mut rgba = v.unwrap_or(base.to_srgba_unmultiplied());
                        if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                            *v = Some(rgba);
                        }
                        ui.label(tr(key));
                    });
                }
                slider(ui, "Font size", &mut s.font_size, 14., 8., 48.);
                slider(ui, "Rounding", &mut s.rounding, 4., 0., 64.);
                slider(ui, "Opacity", &mut s.opacity, 1., 0., 1.);
                slider(ui, "Margin", &mut s.margin, 0., 0., 48.);
                slider(ui, "Spacing", &mut s.spacing, 4., 0., 64.);
                let mut pad = s.padding.unwrap_or([8., 4.]);
                for (i, key) in ["Padding X", "Padding Y"].iter().enumerate() {
                    ui.label(tr(key));
                    if ui.add(egui::Slider::new(&mut pad[i], 0.0..=48.)).changed() {
                        s.padding = Some(pad);
                    }
                }
                choice(
                    ui,
                    "Animation",
                    &mut s.animation,
                    &[
                        (None, "None"),
                        (
                            Some(UiAnimation::Pulse {
                                seconds: 1.5,
                                minimum: 0.5,
                            }),
                            "Pulse",
                        ),
                        (
                            Some(UiAnimation::Hover {
                                seconds: 0.2,
                                idle: 0.6,
                            }),
                            "Hover",
                        ),
                    ],
                );
                let [reset, apply] = rows::pair(ui, ("Reset", true), ("Apply", true));
                if reset.clicked() {
                    *s = appearance(&UiStyle::default());
                }
                if reset.clicked() || apply.clicked() {
                    let style = s.clone();
                    self.add(
                        c,
                        UiEdit::Style {
                            id: reference(&n.id),
                            style,
                        },
                    );
                    self.appearance = None;
                }
            });
    }
}
