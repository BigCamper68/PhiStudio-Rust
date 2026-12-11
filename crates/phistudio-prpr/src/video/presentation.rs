//! Offline compositing of chart data on the imported scene geometry.
mod stage;

use crate::{CoverImage, Preview};
use anyhow::Result;
use glyph_brush::ab_glyph::Font;
use macroquad::prelude::*;
use phistudio_core::video::{ChallengeColor, PresentationSettings, VideoFrame, VideoPlan};
use prpr::{
    ext::{SafeTexture, ScaleType},
    ui::{FontArc, IntoShading, TextPainter, Ui},
};
use stage::{Pose, Stage, Style};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const INK: Color = Color::new(0.033, 0.041, 0.064, 1.);

pub struct MovieCredits {
    pub title: String,
    pub difficulty: String,
    pub level: String,
    pub composer: String,
    pub charter: String,
    pub illustrator: String,
    pub credit_labels: [String; 2],
    pub loading: String,
    pub collection_heading: String,
    pub combo_label: String,
    pub accuracy_label: String,
    pub timing_labels: [String; 2],
    pub judgment_labels: [String; 4],
}

pub struct MoviePresentation {
    settings: PresentationSettings,
    credits: MovieCredits,
    opening: Option<Stage>,
    results: Option<ResultsScene>,
    artwork: SafeTexture,
    background: Option<SafeTexture>,
    regular_font: RefCell<TextPainter>,
    hot_font: Option<RefCell<TextPainter>>,
}

struct ResultsScene {
    stage: Stage,
    avatar: SafeTexture,
    rank: SafeTexture,
    challenge: Option<SafeTexture>,
    collection: Option<SafeTexture>,
    retry: SafeTexture,
    proceed: SafeTexture,
    combo: usize,
}

const DEFAULT_AVATAR: &[u8] = include_bytes!("../../../../assets/video/results/default-avatar.png");
const PERFECT_RANK: &[u8] = include_bytes!("../../../../assets/video/results/perfect-rank.png");
const COLLECTION_FILE: &[u8] =
    include_bytes!("../../../../assets/video/results/collection-file.png");
const RETRY: &[u8] = include_bytes!("../../../../assets/video/results/retry.png");
const CONTINUE: &[u8] = include_bytes!("../../../../assets/video/results/continue.png");
const REGULAR_FONT: &[u8] = include_bytes!("../../../../assets/video/fonts/scene-regular.ttf");
const HOT_FONT: &[u8] = include_bytes!("../../../../assets/video/fonts/scene-hot.ttf");
const HOT_FONT_ID: u8 = 40;
const REGULAR_FONT_ID: u8 = 50;

struct SceneFace {
    font: FontArc,
    em_to_height: f32,
}

fn scene_face(id: u8) -> Result<&'static SceneFace> {
    static REGULAR: OnceLock<Result<SceneFace, String>> = OnceLock::new();
    static HOT: OnceLock<Result<SceneFace, String>> = OnceLock::new();
    let (cache, bytes) = if id == HOT_FONT_ID {
        (&HOT, HOT_FONT)
    } else {
        (&REGULAR, REGULAR_FONT)
    };
    cache
        .get_or_init(|| {
            let font = FontArc::try_from_slice(bytes).map_err(|error| error.to_string())?;
            let em = font.units_per_em().ok_or("Missing font units per em")?;
            let em_to_height = font.height_unscaled() / em;
            Ok(SceneFace { font, em_to_height })
        })
        .as_ref()
        .map_err(|error| anyhow::anyhow!("Could not load a Scene PH font: {error}"))
}

fn text_scale(style: Style, scale: f32) -> f32 {
    // Unity sizes the em in canvas pixels. The glyph brush sizes the font height.
    let face = scene_face(style.font_id).expect("scene font was loaded");
    scale * face.em_to_height / 0.08
}

fn challenge_sprite(color: ChallengeColor) -> &'static [u8] {
    match color {
        ChallengeColor::Green => {
            include_bytes!("../../../../assets/video/results/challenge-green.png")
        }
        ChallengeColor::Blue => {
            include_bytes!("../../../../assets/video/results/challenge-blue.png")
        }
        ChallengeColor::Yellow => {
            include_bytes!("../../../../assets/video/results/challenge-yellow.png")
        }
        ChallengeColor::Red => include_bytes!("../../../../assets/video/results/challenge-red.png"),
        ChallengeColor::Rainbow => {
            include_bytes!("../../../../assets/video/results/challenge-rainbow.png")
        }
    }
}

fn png(bytes: &[u8]) -> SafeTexture {
    Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png)).into()
}

pub fn default_movie_avatar(root: &Path) -> Option<PathBuf> {
    use scene_ph_rust::manifest;
    let manifest = manifest::embedded().ok()?;
    let asset = manifest::resolve(&manifest, "PhiStudio/Video/DefaultAvatar")?;
    manifest::candidates(root, asset)
        .into_iter()
        .find(|path| path.is_file())
}

impl Preview {
    pub fn movie_presentation(
        &self,
        settings: PresentationSettings,
        credits: MovieCredits,
        avatar: Option<CoverImage>,
        plan: VideoPlan,
    ) -> Result<MoviePresentation> {
        let height = 2. * plan.height as f32 / plan.width as f32;
        let opening = (plan.opening_frames > 0)
            .then(|| Stage::new(true, height, plan.opening_frames, plan.fps))
            .transpose()?;
        let artwork = if self.has_background {
            self.resource.illustration.clone()
        } else {
            png(include_bytes!("../../../../assets/icons/phistudio-256.png"))
        };
        let background = self
            .has_background
            .then(|| self.resource.background.clone());
        let results = if plan.results_frames > 0 {
            let stage = Stage::new(false, height, plan.results_frames, plan.fps)?;
            let settings = &settings.results;
            let avatar = avatar.map_or_else(
                || png(DEFAULT_AVATAR),
                |image| {
                    Texture2D::from_rgba8(image.size[0] as u16, image.size[1] as u16, &image.rgba)
                        .into()
                },
            );
            let last = plan.time(plan.gameplay_frames().saturating_sub(1));
            let combo = self
                .chart
                .lines
                .iter()
                .flat_map(|line| &line.notes)
                .filter(|note| !note.fake && (plan.start..=last).contains(&note.time))
                .count();
            Some(ResultsScene {
                stage,
                avatar,
                rank: png(PERFECT_RANK),
                challenge: settings
                    .show_challenge
                    .then(|| png(challenge_sprite(settings.challenge_color))),
                collection: settings.show_collection.then(|| png(COLLECTION_FILE)),
                retry: png(RETRY),
                proceed: png(CONTINUE),
                combo,
            })
        } else {
            None
        };
        let fallback = FontArc::try_from_slice(crate::TEXT_FONT_BYTES).ok();
        let load_font = |id| {
            let face = scene_face(id)?;
            Ok::<_, anyhow::Error>(RefCell::new(TextPainter::new(
                face.font.clone(),
                fallback.clone(),
            )))
        };
        let hot_font = opening
            .as_ref()
            .map(|_| load_font(HOT_FONT_ID))
            .transpose()?;
        Ok(MoviePresentation {
            settings,
            credits,
            opening,
            results,
            artwork,
            background,
            regular_font: load_font(REGULAR_FONT_ID)?,
            hot_font,
        })
    }

    pub fn movie_scene_frame(
        &mut self,
        scene: &MoviePresentation,
        frame: VideoFrame,
    ) -> Result<()> {
        let (stage, index, results) = match frame {
            VideoFrame::Opening(i) => (scene.opening.as_ref().expect("planned opening"), i, None),
            VideoFrame::Results(i) => {
                let results = scene.results.as_ref().expect("planned results");
                (&results.stage, i, Some(results))
            }
            VideoFrame::Gameplay(_) => return Ok(()),
        };
        let viewport = self.target_viewport();
        let mut font = scene.regular_font.borrow_mut();
        let mut ui = Ui::new(&mut font, Some(viewport));
        stage.draw_pose(index, |pose| {
            set_camera(&Camera2D {
                render_target: Some(self.target),
                ..ui.camera()
            });
            clear_background(INK);
            if let Some(texture) = &scene.background {
                let screen = Rect::new(-1., -ui.top, 2., 2. * ui.top);
                ui.fill_rect(
                    screen,
                    (
                        **texture,
                        screen,
                        ScaleType::CropCenter,
                        Color::new(0.29, 0.29, 0.37, 1.),
                    ),
                );
            }
            if let Some(results) = results {
                scene.draw_results(&mut ui, pose, results);
            } else {
                scene.draw_opening(&mut ui, pose);
            }
            unsafe { get_internal_gl() }.flush();
            set_default_camera();
        })?;
        Ok(())
    }
}

impl MoviePresentation {
    fn draw_opening(&self, ui: &mut Ui<'_>, pose: &Pose) {
        panel(ui, pose, 67);
        cover(ui, pose, 157, *self.artwork);
        panel(ui, pose, 139);
        let mut hot_font = self.hot_font.as_ref().expect("opening font").borrow_mut();
        for (node, value) in [(207, &self.credits.title), (14, &self.credits.composer)] {
            let style = pose.style(node);
            let painter = (style.font_id == HOT_FONT_ID).then_some(&mut *hot_font);
            text(ui, value, pose.rect(node), style, pose.scale, painter);
        }

        if !self.credits.level.is_empty() || !self.credits.difficulty.is_empty() {
            panel(ui, pose, 36);
            label(ui, pose, 47, &self.credits.level);
            label(ui, pose, 112, &self.credits.difficulty);
        }

        // These metadata groups are activated by the source game-start flow.
        for (root, value_box, caption, value) in [
            (
                152,
                59,
                &self.credits.credit_labels[0],
                &self.credits.charter,
            ),
            (
                33,
                163,
                &self.credits.credit_labels[1],
                &self.credits.illustrator,
            ),
        ] {
            if !value.is_empty() {
                ui.alpha(pose.opacity(root), |ui| {
                    label(ui, pose, root, caption);
                    label(ui, pose, value_box, value);
                });
            }
        }

        ui.alpha(pose.opacity(201), |ui| {
            ui.alpha(pose.fill_alpha(174), |ui| {
                label(ui, pose, 174, &self.credits.loading)
            });
            let fill = pose.loading_rect();
            let opacity = pose.fill_alpha(84);
            if fill.w > 0. && opacity > 0. {
                ui.fill_rect(
                    fill,
                    Color {
                        a: opacity,
                        ..WHITE
                    },
                );
                // The movie target can have a different size from the editor window.
                let (_, _, w, h) = prpr::ext::get_viewport();
                let scale = w as f32 / 2.;
                let x = |v: f32| ((v + 1.) * scale).round().clamp(0., w as f32) as i32;
                let y = |v: f32| (v * scale + h as f32 / 2.).round().clamp(0., h as f32) as i32;
                let (left, top, right, bottom) =
                    (x(fill.x), y(fill.y), x(fill.right()), y(fill.bottom()));
                if left < right && top < bottom {
                    unsafe { get_internal_gl() }.quad_gl.scissor(Some((
                        left,
                        top,
                        right - left,
                        bottom - top,
                    )));
                    ui.alpha(pose.fill_alpha(63), |ui| {
                        label(ui, pose, 63, &self.credits.loading)
                    });
                    unsafe { get_internal_gl() }.quad_gl.scissor(None);
                }
            }
        });
    }

    fn draw_results(&self, ui: &mut Ui<'_>, pose: &Pose, scene: &ResultsScene) {
        let results = &self.settings.results;
        let jacket = cover(ui, pose, 52, *self.artwork);
        let shadow_top = pose.rect(43).y.max(jacket.y);
        let bottom = jacket.bottom();
        if shadow_top < bottom {
            ui.fill_rect(
                Rect::new(jacket.x, shadow_top, jacket.w, bottom - shadow_top),
                (
                    BLANK,
                    (jacket.x, shadow_top),
                    Color::new(0., 0., 0., 0.9),
                    (jacket.x, bottom),
                ),
            );
        }
        let mut title = pose.rect(23);
        if self.credits.level.is_empty() && self.credits.difficulty.is_empty() {
            title.w = pose.rect(52).right() - title.x;
        }
        text(
            ui,
            &self.credits.title,
            title,
            pose.style(23),
            pose.scale,
            None,
        );
        let level = &self.credits.level;
        if !level.is_empty() {
            let display_level = if level.to_ascii_lowercase().starts_with("lv.") {
                level.clone()
            } else {
                format!("Lv.{level}")
            };
            label(ui, pose, 50, &display_level);
        }
        label(ui, pose, 34, &self.credits.difficulty);

        panel(ui, pose, 60);
        ui.alpha(pose.opacity(64), |ui| {
            label(ui, pose, 36, "1000000");
            label(ui, pose, 1, &results.score_caption);
            ui.alpha(pose.opacity(79), |ui| sprite(ui, *scene.rank, pose.rect(4)));
        });

        panel(ui, pose, 17);
        ui.alpha(pose.opacity(73), |ui| {
            label(ui, pose, 83, &scene.combo.to_string());
            label(ui, pose, 38, &self.credits.combo_label);
            label(ui, pose, 80, "100.00%");
            label(ui, pose, 62, &self.credits.accuracy_label);
        });

        panel(ui, pose, 78);
        ui.alpha(pose.opacity(18), |ui| {
            for ((value_box, label_box), (caption, count)) in
                [(11, 6), (71, 55), (29, 25), (56, 65)].into_iter().zip(
                    self.credits
                        .judgment_labels
                        .iter()
                        .zip([scene.combo, 0, 0, 0]),
                )
            {
                label(ui, pose, value_box, &count.to_string());
                label(ui, pose, label_box, caption);
            }
            for ((value_box, label_box), caption) in [(42, 61), (35, 24)]
                .into_iter()
                .zip(&self.credits.timing_labels)
            {
                label(ui, pose, value_box, "0");
                label(ui, pose, label_box, caption);
            }
        });

        for (button, edge, image, texture) in
            [(48, 68, 81, *scene.retry), (66, 69, 5, *scene.proceed)]
        {
            let fade = pose.fill_alpha(button);
            ui.alpha(fade, |ui| {
                polygon(ui, pose.points(button), BLACK);
                panel(ui, pose, edge);
                sprite(ui, texture, pose.rect(image));
            });
        }

        ui.alpha(pose.opacity(87), |ui| {
            let avatar = pose.rect(90);
            let name = results.player_name.trim();
            if !name.is_empty() {
                player_name(ui, pose, name, avatar);
            }
            polygon(
                ui,
                pose.points(90),
                (*scene.avatar, avatar, ScaleType::CropCenter),
            );
            panel(ui, pose, 84);
            label(ui, pose, 86, &format!("{:.2}", results.rks));
            if let Some(plate) = &scene.challenge {
                sprite(ui, **plate, pose.rect(89));
                label(ui, pose, 91, &results.challenge_number.to_string());
            }
        });

        if let Some(icon) = &scene.collection {
            ui.alpha(pose.opacity(57), |ui| {
                for background in [74, 32, 76] {
                    panel(ui, pose, background);
                }
                ui.alpha(pose.fill_alpha(70), |ui| sprite(ui, **icon, pose.rect(70)));
                let subject = results.collection_subject.trim();
                let subject = if subject.is_empty() {
                    &self.credits.collection_heading
                } else {
                    subject
                };
                ui.alpha(pose.fill_alpha(3), |ui| label(ui, pose, 3, subject));
                ui.alpha(pose.fill_alpha(39), |ui| {
                    label(ui, pose, 39, &results.collection_content)
                });
            });
        }
    }
}

fn player_name(ui: &mut Ui<'_>, pose: &Pose, name: &str, avatar: Rect) {
    // The exported Unity slider has its editor value. In a movie the panel fits the name.
    let panel_rect = pose.rect(92);
    let name_rect = pose.rect(94);
    let style = pose.style(94);
    let font = style.font_size * text_scale(style, pose.scale);
    let padding = panel_rect.w - name_rect.w;
    let slant = pose.points(92).next().map_or(0., |p| p.x - panel_rect.x);
    let content = ui.text(name).size(font).measure().w.min(name_rect.w);
    let right = avatar.center().x;
    let left = avatar.x - content - 2. * padding;
    polygon(
        ui,
        [
            vec2(left + slant, panel_rect.y),
            vec2(right, panel_rect.y),
            vec2(right, panel_rect.bottom()),
            vec2(left, panel_rect.bottom()),
        ],
        BLACK,
    );
    text(
        ui,
        name,
        Rect::new(
            left + padding,
            name_rect.y,
            content + pose.scale,
            name_rect.h,
        ),
        style,
        pose.scale,
        None,
    );
}

fn cover(ui: &mut Ui<'_>, pose: &Pose, node: i64, texture: Texture2D) -> Rect {
    let area = pose.rect(node);
    polygon(ui, pose.points(node), INK);
    let size = area.h.min(area.w);
    let center = area.center();
    let square = Rect::new(center.x - size / 2., center.y - size / 2., size, size);
    ui.fill_rect(square, (texture, square, ScaleType::CropCenter));
    square
}

fn panel(ui: &mut Ui<'_>, pose: &Pose, node: i64) {
    let [r, g, b, _] = pose.style(node).color;
    polygon(
        ui,
        pose.points(node),
        Color::new(r, g, b, pose.fill_alpha(node)),
    );
}

fn polygon(ui: &Ui<'_>, points: impl IntoIterator<Item = Vec2>, shading: impl IntoShading) {
    let mut builder = ui.builder(shading);
    for (index, point) in points.into_iter().enumerate() {
        let index = index as u16;
        builder.add(point.x, point.y);
        if index >= 2 {
            builder.triangle(0, index - 1, index);
        }
    }
    builder.commit();
}

fn sprite(ui: &mut Ui<'_>, texture: Texture2D, slot: Rect) {
    if slot.w <= 0. || slot.h <= 0. {
        return;
    }
    let factor = (slot.w / texture.width()).min(slot.h / texture.height());
    let size = vec2(texture.width(), texture.height()) * factor;
    let pos = slot.center() - size / 2.;
    let area = Rect::new(pos.x, pos.y, size.x, size.y);
    ui.fill_rect(area, (texture, area, ScaleType::Fit));
}

fn label(ui: &mut Ui<'_>, pose: &Pose, node: i64, value: &str) {
    text(
        ui,
        value,
        pose.rect(node),
        pose.style(node),
        pose.scale,
        None,
    );
}

fn text(
    ui: &mut Ui<'_>,
    value: &str,
    rect: Rect,
    style: Style,
    scale: f32,
    mut painter: Option<&mut TextPainter>,
) {
    let value = value.trim();
    if value.is_empty() || rect.w <= 0. {
        return;
    }
    let scale = text_scale(style, scale);
    let size = style.font_size * scale;
    let x = f32::from(style.alignment % 3) / 2.;
    let y = f32::from(style.alignment / 3) / 2.;
    let mut text = ui.text(value).size(size);
    let fitted = style.best_fit_min_size.map_or(size, |min| {
        let bounds = text.measure_with_font(painter.as_deref_mut());
        let fit = (rect.w / bounds.w).min(rect.h / bounds.h).min(1.);
        (size * fit).max(min * scale)
    });
    text.size(fitted)
        .pos(rect.x + rect.w * x, rect.y + rect.h * y)
        .anchor(x, y)
        .max_width(rect.w)
        .color(style.color.into())
        .draw_with_font(painter);
}
