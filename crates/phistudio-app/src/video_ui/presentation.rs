use super::settings::{card, checkbox_row, setting_row};
use super::*;
use crate::media::{MediaFile, MediaKind};
use egui::RichText;
use phistudio_core::video::{
    ChallengeColor, OPENING_MIN_SECONDS, OpeningSettings, RESULTS_MIN_SECONDS, ResultsMusic,
    ResultsSettings,
};
use std::path::Path;

pub(super) fn opening(ui: &mut egui::Ui, opening: &mut OpeningSettings) {
    card(ui, |ui| {
        checkbox_row(
            ui,
            RichText::new(tr("Opening animation")).strong(),
            &mut opening.enabled,
        );
        if opening.enabled {
            duration(ui, &mut opening.seconds, OPENING_MIN_SECONDS);
            text(
                ui,
                "Difficulty name",
                &mut opening.difficulty,
                "Use chart metadata",
                48,
            );
            text(
                ui,
                "Difficulty level",
                &mut opening.level,
                "Use chart metadata",
                32,
            );
        }
    });
}

pub(super) fn results(ui: &mut egui::Ui, results: &mut ResultsSettings) -> bool {
    card(ui, |ui| {
        checkbox_row(
            ui,
            RichText::new(tr("Results animation")).strong(),
            &mut results.enabled,
        );
        if !results.enabled {
            return false;
        }
        duration(ui, &mut results.seconds, RESULTS_MIN_SECONDS);
        let label = ui.label(tr("Result music"));
        egui::ComboBox::from_id_source("mp4-results-music")
            .width(ui.available_width())
            .selected_text(results.music_track.label())
            .touch_show_ui(ui, |ui| {
                for track in ResultsMusic::ALL {
                    ui.selectable_value(&mut results.music_track, track, track.label());
                }
            })
            .response
            .labelled_by(label.id);
        text(ui, "Player name", &mut results.player_name, "", 64);
        let pick_avatar = avatar(ui, &mut results.avatar);
        number(
            ui,
            "RKS",
            crate::numeric::Value::new(&mut results.rks)
                .clamp_range(0. ..=100.)
                .speed(0.01)
                .max_decimals(2),
        );
        text(ui, "Score caption", &mut results.score_caption, "", 160);
        ui.separator();
        checkbox_row(
            ui,
            RichText::new(tr("Challenge Mode plate")),
            &mut results.show_challenge,
        );
        if results.show_challenge {
            number(
                ui,
                "Challenge number",
                crate::numeric::Value::new(&mut results.challenge_number)
                    .clamp_range(0..=999)
                    .speed(1.),
            );
            let label = ui.label(tr("Color"));
            egui::ComboBox::from_id_source("mp4-challenge-color")
                .width(ui.available_width())
                .selected_text(tr(color_name(results.challenge_color)))
                .touch_show_ui(ui, |ui| {
                    for color in [
                        ChallengeColor::Green,
                        ChallengeColor::Blue,
                        ChallengeColor::Yellow,
                        ChallengeColor::Red,
                        ChallengeColor::Rainbow,
                    ] {
                        ui.selectable_value(
                            &mut results.challenge_color,
                            color,
                            tr(color_name(color)),
                        );
                    }
                })
                .response
                .labelled_by(label.id);
        }
        ui.separator();
        checkbox_row(
            ui,
            RichText::new(tr("Collection unlocked")),
            &mut results.show_collection,
        );
        if results.show_collection {
            text(
                ui,
                "Collection subject",
                &mut results.collection_subject,
                "",
                80,
            );
            text(
                ui,
                "Collection content",
                &mut results.collection_content,
                "",
                160,
            );
        }
        pick_avatar
    })
}

fn duration(ui: &mut egui::Ui, value: &mut f64, minimum: f64) {
    number(
        ui,
        "Display duration (seconds)",
        crate::numeric::Value::new(value)
            .clamp_range(minimum..=f64::INFINITY)
            .speed(0.1)
            .max_decimals(2),
    );
}

fn number(ui: &mut egui::Ui, label: &str, value: crate::numeric::Value<'_>) {
    setting_row(ui, RichText::new(tr(label)), 58., |ui| {
        ui.add_sized([58., ui.spacing().interact_size.y], value)
    });
}

fn text(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str, limit: usize) {
    let label = ui.label(tr(label));
    let response = ui
        .add(
            egui::TextEdit::singleline(value)
                .hint_text(tr(hint))
                .desired_width(ui.available_width()),
        )
        .labelled_by(label.id);
    if response.changed()
        && let Some((end, _)) = value.char_indices().nth(limit)
    {
        value.truncate(end);
    }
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

fn avatar(ui: &mut egui::Ui, name: &mut Option<String>) -> bool {
    ui.label(tr(MediaKind::MovieAvatar.label()));
    ui.small(name.as_deref().map_or_else(|| tr("Default"), str::to_owned));
    ui.horizontal_wrapped(|ui| {
        let choose = ui.button(tr("Choose file…")).clicked();
        if ui
            .add_enabled(name.is_some(), egui::Button::new(tr("Reset")))
            .clicked()
        {
            *name = None;
        }
        choose
    })
    .inner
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
        let opening = &self.video.settings.presentation.opening;
        let difficulty = field("difficulty");
        let level = field("level");
        let (name, level) = if difficulty.is_empty() {
            split_difficulty(level)
        } else {
            (difficulty, level)
        };
        let choose = |custom: &str, default: &str| {
            let custom = custom.trim();
            if custom.is_empty() {
                default.to_owned()
            } else {
                custom.to_owned()
            }
        };
        phistudio_prpr::MovieCredits {
            title: field("name").to_owned(),
            difficulty: choose(&opening.difficulty, name),
            level: choose(&opening.level, level),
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

fn split_difficulty(value: &str) -> (&str, &str) {
    let numeric = |word: &str| word.chars().next().is_some_and(|c| c.is_ascii_digit());
    if let Some((name, level)) = value.rsplit_once(char::is_whitespace) {
        let name = name.trim_end();
        if let Some(name) = name
            .strip_suffix(" Lv.")
            .or_else(|| name.strip_suffix(" lv."))
            && numeric(level)
        {
            return (name.trim_end(), level);
        }
        if numeric(level) || level.starts_with("Lv.") || level.starts_with("lv.") {
            return (name, level);
        }
    }
    if numeric(value) || value.starts_with("Lv.") || value.starts_with("lv.") {
        ("", value)
    } else {
        (value, "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_difficulty_metadata_can_be_overridden_independently() {
        assert_eq!(split_difficulty("AT 17"), ("AT", "17"));
        assert_eq!(split_difficulty("IN Lv.15"), ("IN", "Lv.15"));
        assert_eq!(split_difficulty("IN Lv. 15"), ("IN", "15"));
        assert_eq!(split_difficulty("Custom Expert"), ("Custom Expert", ""));
        assert_eq!(split_difficulty("15+"), ("", "15+"));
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
