use super::*;
use crate::media::{MediaFile, MediaKind};
use phistudio_core::video::{
    ChallengeColor, OPENING_SECONDS, PresentationSettings, RESULTS_SECONDS,
};
use std::path::Path;

pub(super) fn controls(
    ui: &mut egui::Ui,
    presentation: &mut PresentationSettings,
) -> Option<MediaKind> {
    let opening = &mut presentation.opening;
    ui.separator();
    ui.checkbox(&mut opening.enabled, tr("Opening animation"));
    if opening.enabled {
        duration(ui, &mut opening.seconds, OPENING_SECONDS);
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
    let results = &mut presentation.results;
    ui.separator();
    ui.checkbox(&mut results.enabled, tr("Results animation"));
    if !results.enabled {
        return None;
    }
    duration(ui, &mut results.seconds, RESULTS_SECONDS);
    text(ui, "Player name", &mut results.player_name, "", 64);
    let avatar = media(ui, MediaKind::MovieAvatar, &mut results.avatar);
    ui.horizontal_wrapped(|ui| {
        ui.label("RKS");
        ui.add(
            crate::numeric::Value::new(&mut results.rks)
                .clamp_range(0. ..=100.)
                .speed(0.01)
                .max_decimals(2),
        );
    });
    ui.checkbox(&mut results.show_challenge, tr("Challenge Mode plate"));
    if results.show_challenge {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Challenge number"));
            ui.add(
                crate::numeric::Value::new(&mut results.challenge_number)
                    .clamp_range(0..=999)
                    .speed(1.),
            );
            egui::ComboBox::from_id_source("mp4-challenge-color")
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
                });
        });
    }
    text(ui, "Score caption", &mut results.score_caption, "", 160);
    ui.checkbox(&mut results.show_collection, tr("Collection unlocked"));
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
    let music = media(ui, MediaKind::MovieMusic, &mut results.music);
    avatar.or(music)
}

fn duration(ui: &mut egui::Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Display duration (seconds)"));
        ui.add(
            crate::numeric::Value::new(value)
                .clamp_range(range)
                .speed(0.1)
                .max_decimals(2),
        );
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

fn media(ui: &mut egui::Ui, kind: MediaKind, name: &mut Option<String>) -> Option<MediaKind> {
    ui.push_id(kind.movie_slot(), |ui| {
        ui.label(tr(kind.label()));
        ui.small(name.as_deref().map_or_else(
            || {
                tr(if kind == MediaKind::MovieMusic {
                    "None"
                } else {
                    "Default"
                })
            },
            str::to_owned,
        ));
        ui.horizontal_wrapped(|ui| {
            let choose = ui.button(tr("Choose file…")).clicked();
            if ui
                .add_enabled(name.is_some(), egui::Button::new(tr("Reset")))
                .clicked()
            {
                *name = None;
            }
            choose.then_some(kind)
        })
        .inner
    })
    .inner
}

impl MediaKind {
    fn movie_slot(self) -> &'static str {
        match self {
            Self::MovieAvatar => "avatar",
            Self::MovieMusic => "results-music",
            _ => unreachable!("only results media has a movie slot"),
        }
    }

    fn movie_path(self, root: &Path) -> PathBuf {
        root.join("video-assets").join(self.movie_slot())
    }
}

pub(crate) fn import_movie_media(
    root: Option<&Path>,
    kind: MediaKind,
    source: MediaFile,
) -> Result<MediaFile, String> {
    let stage = || -> Result<MediaFile> {
        use std::{fs::File, io::Read};
        let path = kind.movie_path(root.context("Video media storage is unavailable")?);
        let folder = path
            .parent()
            .context("Video media storage is unavailable")?;
        std::fs::create_dir_all(folder)?;
        let mut staged = tempfile::NamedTempFile::new_in(folder)?;
        let limit = if kind == MediaKind::MovieAvatar {
            32
        } else {
            128
        } * 1024
            * 1024;
        let size = std::io::copy(&mut File::open(source.path())?.take(limit + 1), &mut staged)?;
        anyhow::ensure!(
            (1..=limit).contains(&size),
            "Video media is empty or exceeds its size limit"
        );
        let name: String = source.name().chars().take(120).collect();
        MediaFile::new(staged.path().into(), name.clone(), false)
            .validate(kind)
            .map_err(anyhow::Error::msg)?;
        staged.as_file().sync_all()?;
        staged.persist(&path).map_err(|error| error.error)?;
        Ok(MediaFile::new(path, name, false))
    };
    stage().map_err(|error| format!("{error:#}"))
}

impl VideoState {
    pub(super) fn results_media(&self, kind: MediaKind) -> Result<Option<PathBuf>> {
        let results = &self.settings.presentation.results;
        if !results.enabled {
            return Ok(None);
        }
        let custom = match kind {
            MediaKind::MovieAvatar => results.avatar.is_some(),
            MediaKind::MovieMusic => results.music.is_some(),
            _ => unreachable!("only results media is configurable"),
        };
        if custom {
            let root = self
                .media_root
                .as_deref()
                .context("Video media storage is unavailable")?;
            Ok(Some(kind.movie_path(root)))
        } else if kind == MediaKind::MovieAvatar {
            Ok(self
                .media_root
                .as_deref()
                .and_then(|root| phistudio_prpr::default_movie_avatar(&root.join("video-assets"))))
        } else {
            Ok(None)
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
    fn result_media_outlives_the_picker_and_invalid_replacements_keep_the_current_file() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("picker");
        let bytes = crate::media::tests::wav_bytes();
        std::fs::write(&source, &bytes).unwrap();
        let kind = MediaKind::MovieMusic;
        let result = import_movie_media(
            Some(root.path()),
            kind,
            MediaFile::new(source.clone(), "theme.wav".into(), true),
        )
        .unwrap();
        assert!(!source.exists());
        let target = result.path().to_owned();
        drop(result);
        assert_eq!(std::fs::read(&target).unwrap(), bytes);
        std::fs::write(&source, b"broken file").unwrap();
        assert!(
            import_movie_media(
                Some(root.path()),
                kind,
                MediaFile::new(source.clone(), "bad.wav".into(), true),
            )
            .is_err()
        );
        assert_eq!(std::fs::read(target).unwrap(), bytes);
    }
}
