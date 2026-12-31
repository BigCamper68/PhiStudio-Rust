//! Gameplay HUD from the supplied Phigros 4.1.0 Level scene.
use crate::scene_font::{REGULAR_FONT_ID, SceneFace, scene_face};
use anyhow::{Context, Result};
use macroquad::prelude::*;
use prpr::{
    core::{Chart, Resource, UIElement},
    ext::{SafeTexture, ScaleType},
    judge::Judge,
    ui::{TextPainter, Ui},
};
use serde::Deserialize;
use std::sync::OnceLock;

const LAYOUT: &[u8] = include_bytes!("../../../assets/video/hud/layout.json");
const PAUSE: &[u8] = include_bytes!("../../../assets/video/hud/pause.png");
const PROGRESS: &[u8] = include_bytes!("../../../assets/video/hud/progress.png");

#[derive(Deserialize)]
struct Layout {
    canvas_height: f32,
    max_aspect: f32,
    pause: Slot,
    score: Slot,
    combo: Slot,
    combo_text: Slot,
    progress: Slot,
    name: Slot,
    level: Slot,
}

#[derive(Deserialize)]
struct Slot {
    // The corner slots use an offset from the runtime playfield edge.
    position: [f32; 2],
    size: [f32; 2],
    pivot: [f32; 2],
    color: [f32; 4],
    #[serde(default)]
    font_size: f32,
    #[serde(default)]
    alignment: u8,
    min_size: Option<f32>,
}

impl Slot {
    fn rect(&self, unit: f32, origin: f32) -> Rect {
        let [w, h] = self.size;
        Rect::new(
            (origin + self.position[0] - w * self.pivot[0]) * unit,
            (-self.position[1] - h * (1. - self.pivot[1])) * unit,
            w * unit,
            h * unit,
        )
    }

    fn color(&self, tint: Color, alpha: f32) -> Color {
        Color::new(
            self.color[0] * tint.r,
            self.color[1] * tint.g,
            self.color[2] * tint.b,
            self.color[3] * tint.a * alpha,
        )
    }
}

impl Layout {
    fn unit(&self, aspect: f32) -> f32 {
        2. / (self.canvas_height * aspect)
    }

    fn side(&self, aspect: f32) -> f32 {
        self.canvas_height / 2. * aspect.min(self.max_aspect)
    }

    fn progress_rect(&self, aspect: f32, progress: f32) -> (Rect, Rect) {
        let side = self.side(aspect);
        let unit = self.unit(aspect);
        let sprite = self.progress.rect(unit, (2. * progress - 1.) * side);
        let left = sprite.x.max(-side * unit);
        let visible = Rect::new(left, sprite.y, (sprite.right() - left).max(0.), sprite.h);
        (sprite, visible)
    }
}

fn layout() -> Result<&'static Layout> {
    static SOURCE: OnceLock<Result<Layout, serde_json::Error>> = OnceLock::new();
    SOURCE
        .get_or_init(|| serde_json::from_slice(LAYOUT))
        .as_ref()
        .map_err(|error| anyhow::anyhow!("Could not load the bundled Phigros HUD: {error}"))
}

pub(crate) struct PhigrosHud {
    layout: &'static Layout,
    face: &'static SceneFace,
    text: TextPainter,
    pause: SafeTexture,
    progress: SafeTexture,
}

impl PhigrosHud {
    pub fn new() -> Result<Self> {
        let layout = layout()?;
        let load = |bytes| {
            image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                .map(SafeTexture::from)
                .context("Could not load a bundled Phigros HUD sprite")
        };
        let pause = load(PAUSE)?;
        let progress = load(PROGRESS)?;
        let face = scene_face(REGULAR_FONT_ID)?;
        Ok(Self {
            layout,
            face,
            text: face.painter(None),
            pause,
            progress,
        })
    }

    pub fn pause_bounds(&self, aspect: f32) -> [f32; 4] {
        let rect = self
            .layout
            .pause
            .rect(self.layout.unit(aspect), -self.layout.side(aspect));
        [
            (1. + rect.x) / 2.,
            (1. + rect.y * aspect) / 2.,
            (1. + rect.right()) / 2.,
            (1. + rect.bottom() * aspect) / 2.,
        ]
    }

    pub fn render(
        &mut self,
        ui: &mut Ui<'_>,
        chart: &Chart,
        judge: &Judge,
        res: &Resource,
        progress: f64,
        (label, combo_alpha): (phistudio_core::ComboLabel, f32),
    ) {
        let layout = self.layout;
        let aspect = res.aspect_ratio;
        let unit = layout.unit(aspect);
        let side = layout.side(aspect);
        let progress = if progress.is_finite() {
            progress.clamp(0., 1.) as f32
        } else {
            0.
        };
        let (sprite, visible) = layout.progress_rect(aspect, progress);
        let pause = layout.pause.rect(unit, -side);
        let score = format!("{:07}", judge.score());
        let combo = judge.combo().to_string();
        let show_combo = judge.combo() >= 3;
        ui.alpha(res.alpha, |ui| {
            let labels = [
                (UIElement::Score, &layout.score, side, score.as_str(), 1.),
                (
                    UIElement::ComboNumber,
                    &layout.combo,
                    0.,
                    if show_combo { &combo } else { "" },
                    1.,
                ),
                (
                    UIElement::Combo,
                    &layout.combo_text,
                    0.,
                    if !show_combo {
                        ""
                    } else if res.config.autoplay() {
                        label.text()
                    } else {
                        "COMBO"
                    },
                    combo_alpha,
                ),
                (
                    UIElement::Name,
                    &layout.name,
                    -side,
                    res.info.name.as_str(),
                    1.,
                ),
                (
                    UIElement::Level,
                    &layout.level,
                    side,
                    res.info.level.as_str(),
                    1.,
                ),
            ];
            let font_scale = self.face.text_scale(unit);
            for (element, slot, origin, label, alpha) in labels {
                if label.is_empty() || alpha <= 0. {
                    continue;
                }
                let rect = slot.rect(unit, origin);
                let ax = f32::from(slot.alignment % 3) / 2.;
                let ay = f32::from(slot.alignment / 3) / 2.;
                let anchor = (rect.x + rect.w * ax, rect.y + rect.h * ay);
                chart.with_element(ui, res, element, None, anchor, |ui, tint| {
                    let mut text = ui
                        .text(label)
                        .size(slot.font_size * font_scale)
                        .no_baseline();
                    if let Some(min_size) = slot.min_size {
                        let bounds = text.measure_with_font(Some(&mut self.text));
                        let fit = (rect.w / bounds.w).min(rect.h / bounds.h).min(1.);
                        let size = (slot.font_size * fit).floor().max(min_size.max(1.));
                        text = text.size(size * font_scale);
                    }
                    text.pos(anchor.0, anchor.1)
                        .anchor(ax, ay)
                        .max_width(rect.w)
                        .color(slot.color(tint, alpha))
                        .draw_with_font(Some(&mut self.text));
                });
            }
            if visible.w > 0. {
                let origin = (-side * unit, sprite.y);
                chart.with_element(ui, res, UIElement::Bar, None, origin, |ui, tint| {
                    ui.fill_rect(
                        visible,
                        (
                            *self.progress,
                            sprite,
                            ScaleType::Fit,
                            layout.progress.color(tint, 1.),
                        ),
                    );
                });
            }
            let center = pause.center();
            chart.with_element(
                ui,
                res,
                UIElement::Pause,
                None,
                (center.x, center.y),
                |ui, tint| {
                    ui.fill_rect(
                        pause,
                        (
                            *self.pause,
                            pause,
                            ScaleType::Fit,
                            layout.pause.color(tint, 1.),
                        ),
                    );
                },
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_uses_the_world_canvas_and_the_games_horizontal_limit() {
        let layout = layout().unwrap();
        assert_eq!(layout.canvas_height, 1000.);
        assert_eq!(layout.score.font_size, 50.);
        assert_eq!(layout.combo.font_size, 70.);
        for aspect in [4. / 3., 16. / 9., 21. / 9., 9. / 16.] {
            let side = layout.side(aspect);
            let unit = layout.unit(aspect);
            let pause = layout.pause.rect(unit, -side);
            assert!((pause.center().x / unit + side - 50.5888).abs() < 0.001);
            assert!((pause.center().y / unit + 444.3).abs() < 0.001);
            let (_, empty) = layout.progress_rect(aspect, 0.);
            let (_, half) = layout.progress_rect(aspect, 0.5);
            let (_, full) = layout.progress_rect(aspect, 1.);
            assert!(empty.w < 1e-6);
            assert!((half.w - side * unit).abs() < 1e-6);
            assert!((full.w - 2. * side * unit).abs() < 1e-6);
        }
    }
}
