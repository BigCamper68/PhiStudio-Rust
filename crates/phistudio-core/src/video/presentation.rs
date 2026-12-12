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
    pub tip: String,
}

impl OpeningSettings {
    /// Match ShowTips.Start, including when a full caption is pasted into the editor.
    pub fn tip_caption(&self) -> String {
        let tip = self.tip.trim();
        let body = tip.strip_prefix("Tip:").unwrap_or(tip).trim();
        if body.is_empty() {
            String::new()
        } else {
            format!("Tip: {body}")
        }
    }
}

impl Default for OpeningSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            seconds: 5.,
            tip: String::new(),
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
    pub music_track: ResultsMusic,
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
            music_track: ResultsMusic::default(),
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
#[serde(rename_all = "UPPERCASE")]
pub enum ResultsMusic {
    #[default]
    Ez,
    Hd,
    In,
    At,
}

impl ResultsMusic {
    pub const ALL: [Self; 4] = [Self::Ez, Self::Hd, Self::In, Self::At];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ez => "EZ",
            Self::Hd => "HD",
            Self::In => "IN",
            Self::At => "AT",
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

pub const OPENING_MIN_SECONDS: f64 = 1.;
pub const RESULTS_MIN_SECONDS: f64 = 5.;

impl PresentationSettings {
    pub(crate) fn normalize(&mut self) {
        let duration = |seconds: f64, minimum: f64, default| {
            if seconds.is_finite() {
                seconds.max(minimum)
            } else {
                default
            }
        };
        self.opening.seconds = duration(
            self.opening.seconds,
            OPENING_MIN_SECONDS,
            OpeningSettings::default().seconds,
        );
        self.results.seconds = duration(
            self.results.seconds,
            RESULTS_MIN_SECONDS,
            ResultsSettings::default().seconds,
        );
        self.results.rks = if self.results.rks.is_finite() {
            self.results.rks.clamp(0., 100.)
        } else {
            0.
        };
        self.results.challenge_number = self.results.challenge_number.min(999);
    }
}
