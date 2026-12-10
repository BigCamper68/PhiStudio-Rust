use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationSettings {
    pub opening: OpeningSettings,
    pub results: ResultsSettings,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpeningSettings {
    pub enabled: bool,
    pub seconds: f64,
    pub difficulty: String,
    pub level: String,
}

impl Default for OpeningSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            seconds: 5.,
            difficulty: String::new(),
            level: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResultsSettings {
    pub enabled: bool,
    pub seconds: f64,
    pub player_name: String,
    pub avatar: Option<String>,
    pub music: Option<String>,
    pub rks: f64,
    pub show_challenge: bool,
    pub challenge_number: u16,
    pub challenge_color: ChallengeColor,
    pub score_caption: String,
    pub show_collection: bool,
    pub collection_subject: String,
    pub collection_content: String,
}

impl Default for ResultsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            seconds: 8.,
            player_name: String::new(),
            avatar: None,
            music: None,
            rks: 0.,
            show_challenge: false,
            challenge_number: 0,
            challenge_color: ChallengeColor::Green,
            score_caption: String::new(),
            show_collection: false,
            collection_subject: String::new(),
            collection_content: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChallengeColor {
    #[default]
    Green,
    Blue,
    Yellow,
    Red,
    Rainbow,
}

pub const OPENING_SECONDS: std::ops::RangeInclusive<f64> = 0.25..=60.;
pub const RESULTS_SECONDS: std::ops::RangeInclusive<f64> = 0.25..=120.;

impl PresentationSettings {
    pub(crate) fn normalize(&mut self) {
        if !OPENING_SECONDS.contains(&self.opening.seconds) {
            self.opening.seconds = OpeningSettings::default().seconds;
        }
        if !RESULTS_SECONDS.contains(&self.results.seconds) {
            self.results.seconds = ResultsSettings::default().seconds;
        }
        self.results.rks = if self.results.rks.is_finite() {
            self.results.rks.clamp(0., 100.)
        } else {
            0.
        };
        self.results.challenge_number = self.results.challenge_number.min(999);
    }
}
