use super::*;
use crate::media::{MediaFile, MediaKind};
use crate::{form::Form, theme};
use egui::RichText;
use phistudio_core::video::{
    ChallengeColor, OPENING_MIN_SECONDS, OpeningSettings, RESULTS_MIN_SECONDS, ResultsMusic,
    ResultsSettings,
};
use std::path::Path;

pub(super) fn opening(ui: &mut egui::Ui, form: &Form, opening: &mut OpeningSettings) {
    ui.separator();
    theme::checkbox(
        ui,
        &mut opening.enabled,
        RichText::new(tr("Opening animation")).strong(),
    );
    if opening.enabled {
        duration(ui, form, &mut opening.seconds, OPENING_MIN_SECONDS);
        text(
            ui,
            form,
            "Loading tip",
            &mut opening.tip,
            "“Tip:” is added automatically",
            160,
        );
    }
}

pub(super) fn results(ui: &mut egui::Ui, form: &Form, r: &mut ResultsSettings) -> bool {
    ui.separator();
    theme::checkbox(
        ui,
        &mut r.enabled,
        RichText::new(tr("Results animation")).strong(),
    );
    if !r.enabled {
        return false;
    }
    duration(ui, form, &mut r.seconds, RESULTS_MIN_SECONDS);
    form.field(ui, "Result music", |ui| {
        TouchCombo::from_id_salt("mp4-results-music")
            .width(ui.available_width())
            .selected_text(theme::rows::combo(ui, r.music_track.label()))
            .touch_show_ui(ui, |ui| {
                for track in ResultsMusic::ALL {
                    ui.selectable_value(&mut r.music_track, track, track.label());
                }
            });
    });
    text(ui, form, "Player name", &mut r.player_name, "", 64);
    let pick = form.field(ui, MediaKind::MovieAvatar.label(), |ui| {
        ui.horizontal(|ui| {
            let width = ui.available_width() - ui.spacing().item_spacing.x;
            let reset_width = if width < 255. { 36. } else { 110. };
            let choose = theme::rows::caption_button(
                ui,
                "Choose file…",
                r.avatar.clone().unwrap_or_else(|| tr("Choose file…")),
                true,
                false,
                width - reset_width,
            );
            let reset = if reset_width == 36. {
                theme::rows::icon(ui, "Reset", r.avatar.is_some(), reset_width)
            } else {
                theme::rows::caption_button(
                    ui,
                    "Reset",
                    tr("Reset"),
                    r.avatar.is_some(),
                    false,
                    reset_width,
                )
            };
            if reset.clicked() {
                r.avatar = None;
            }
            choose.clicked()
        })
        .inner
    });
    form.field(ui, "RKS", |ui| {
        ui.add(
            crate::numeric::Value::field(&mut r.rks)
                .range(0. ..=100.)
                .speed(0.01)
                .max_decimals(2),
        )
    });
    text(ui, form, "Score caption", &mut r.score_caption, "", 160);
    ui.separator();
    theme::checkbox(ui, &mut r.show_challenge, tr("Challenge Mode plate"));
    if r.show_challenge {
        form.field(ui, "Challenge number", |ui| {
            ui.add(
                crate::numeric::Value::field(&mut r.challenge_number)
                    .range(0..=999)
                    .speed(1.),
            )
        });
        form.field(ui, "Color", |ui| {
            TouchCombo::from_id_salt("mp4-challenge-color")
                .width(ui.available_width())
                .selected_text(tr(color_name(r.challenge_color)))
                .touch_show_ui(ui, |ui| {
                    for color in [
                        ChallengeColor::Green,
                        ChallengeColor::Blue,
                        ChallengeColor::Yellow,
                        ChallengeColor::Red,
                        ChallengeColor::Rainbow,
                    ] {
                        ui.selectable_value(&mut r.challenge_color, color, tr(color_name(color)));
                    }
                });
        });
    }
    theme::checkbox(ui, &mut r.show_collection, tr("Collection unlocked"));
    if r.show_collection {
        text(
            ui,
            form,
            "Collection subject",
            &mut r.collection_subject,
            "",
            80,
        );
        text(
            ui,
            form,
            "Collection content",
            &mut r.collection_content,
            "",
            160,
        );
    }
    pick
}

fn duration(ui: &mut egui::Ui, form: &Form, value: &mut f64, minimum: f64) {
    form.field(ui, "Display duration (seconds)", |ui| {
        ui.add(
            crate::numeric::Value::field(value)
                .range(minimum..=f64::INFINITY)
                .speed(0.1)
                .max_decimals(2),
        )
    });
}

fn text(ui: &mut egui::Ui, form: &Form, label: &str, value: &mut String, hint: &str, limit: usize) {
    form.field(ui, label, |ui| {
        ui.add(
            crate::form::text_field(ui, value)
                .hint_text(tr(hint))
                .char_limit(limit)
                .desired_width(ui.available_width()),
        )
    });
}

fn color_name(color: ChallengeColor) -> &'static str {
    match color {
        ChallengeColor::Green => "Green",
        ChallengeColor::Blue => "Blue",
        ChallengeColor::Yellow => "Yellow",
        ChallengeColor::Red => "Red",
        ChallengeColor::Rainbow => "Rainbow",
    }
}

pub(crate) fn import_movie_avatar(
    root: Option<&Path>,
    source: MediaFile,
) -> Result<MediaFile, String> {
    let stage = || -> Result<MediaFile> {
        use std::{fs::File, io::Read};
        let folder = root
            .context("Video media storage is unavailable")?
            .join("video-assets");
        let path = folder.join("avatar");
        std::fs::create_dir_all(&folder)?;
        let mut staged = tempfile::NamedTempFile::new_in(&folder)?;
        let limit = 32 * 1024 * 1024;
        let size = std::io::copy(&mut File::open(source.path())?.take(limit + 1), &mut staged)?;
        anyhow::ensure!(
            (1..=limit).contains(&size),
            "Video media is empty or exceeds its size limit"
        );
        let name: String = source.name().chars().take(120).collect();
        MediaFile::new(staged.path().into(), name.clone(), false)
            .validate(MediaKind::MovieAvatar)
            .map_err(anyhow::Error::msg)?;
        staged.as_file().sync_all()?;
        staged.persist(&path).map_err(|error| error.error)?;
        Ok(MediaFile::new(path, name, false))
    };
    stage().map_err(|error| format!("{error:#}"))
}

impl VideoState {
    pub(super) fn results_avatar(&self) -> Result<Option<PathBuf>> {
        let results = &self.settings.presentation.results;
        if !results.enabled {
            return Ok(None);
        }
        if results.avatar.is_some() {
            let root = self
                .media_root
                .as_deref()
                .context("Video media storage is unavailable")?;
            Ok(Some(root.join("video-assets").join("avatar")))
        } else {
            Ok(self
                .media_root
                .as_deref()
                .and_then(|root| phistudio_prpr::default_movie_avatar(&root.join("video-assets"))))
        }
    }
}

impl Workbench {
    pub(super) fn movie_credits(&self) -> phistudio_prpr::MovieCredits {
        let document = self.editor.document();
        let field = |key| self.project_options.display_field(document, key).trim();
        phistudio_prpr::MovieCredits {
            title: field("name").to_owned(),
            difficulty: field("level").to_owned(),
            composer: field("composer").to_owned(),
            charter: field("charter").to_owned(),
            illustrator: field("illustrator").to_owned(),
            credit_labels: ["Chart", "Illustration"].map(tr),
            loading: tr("Loading…"),
            collection_heading: tr("Collection unlocked"),
            combo_label: tr("Max combo"),
            accuracy_label: tr("Accuracy"),
            timing_labels: ["Early", "Late"].map(tr),
            judgment_labels: ["Perfect", "Good", "Bad", "Miss"].map(tr),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_uses_the_difficulty_string_from_chart_properties() {
        let mut source = phistudio_core::ChartDocument::empty("Chart", 120.)
            .unwrap()
            .as_json()
            .clone();
        source["META"]["level"] = "IN Lv. 16.6".into();
        source["META"]["difficulty"] = "16.6".into();
        let document = phistudio_core::ChartDocument::from_value(source).unwrap();
        let app = Workbench::new(document, None);
        assert_eq!(app.movie_credits().difficulty, "IN Lv. 16.6");
    }

    #[test]
    fn result_avatar_outlives_the_picker_and_invalid_replacements_keep_the_current_file() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("picker");
        let bytes = include_bytes!("../../../../assets/video/results/default-avatar.png");
        std::fs::write(&source, bytes).unwrap();
        let result = import_movie_avatar(
            Some(root.path()),
            MediaFile::new(source.clone(), "avatar.png".into(), true),
        )
        .unwrap();
        assert!(!source.exists());
        let target = result.path().to_owned();
        drop(result);
        assert_eq!(std::fs::read(&target).unwrap(), bytes);
        std::fs::write(&source, b"broken file").unwrap();
        assert!(
            import_movie_avatar(
                Some(root.path()),
                MediaFile::new(source, "bad.png".into(), true),
            )
            .is_err()
        );
        assert_eq!(std::fs::read(target).unwrap(), bytes);
    }
}
