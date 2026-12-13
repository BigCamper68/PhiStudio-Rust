//! A movie uses an integer frame clock, independently of UI frame rate.
use crate::{ChartError, HudStyle};

mod presentation;
pub use presentation::{
    ChallengeColor, OPENING_MIN_SECONDS, OpeningSettings, PresentationSettings,
    RESULTS_MIN_SECONDS, ResultsMusic, ResultsSettings,
};

const AUDIO_SAMPLE_RATE: u64 = 48_000;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_mbps: u32,
    pub audio_bitrate_kbps: u32,
    pub whole_song: bool,
    pub start: f64,
    pub end: f64,
    pub audio: bool,
    pub music: f32,
    pub hitsounds: f32,
    pub hud: bool,
    pub hud_style: HudStyle,
    pub particles: bool,
    pub shaders: bool,
    pub presentation: PresentationSettings,
}
impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 60,
            bitrate_mbps: 12,
            audio_bitrate_kbps: 192,
            whole_song: true,
            start: 0.,
            end: 30.,
            audio: true,
            music: 1.,
            hitsounds: 0.8,
            hud: true,
            hud_style: HudStyle::default(),
            particles: true,
            shaders: true,
            presentation: PresentationSettings::default(),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct VideoPlan {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames: u64,
    pub start: f64,
    pub opening_frames: u64,
    pub lead_in_frames: u64,
    pub outro_frames: u64,
    pub results_frames: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VideoFrame {
    Opening(u64),
    LeadIn(u64),
    Gameplay(u64),
    Outro(u64),
    Results(u64),
}

impl VideoSettings {
    pub fn plan(&self, song_end: f64) -> Result<VideoPlan, ChartError> {
        let invalid = |s: &str| ChartError::Invalid(s.into());
        if self.width < 64
            || self.height < 64
            || self.width > 4096
            || self.height > 4096
            || !self.width.is_multiple_of(2)
            || !self.height.is_multiple_of(2)
            || u64::from(self.width) * u64::from(self.height) > 8_847_360
        {
            return Err(invalid(
                "Video dimensions must be even, between 64 and 4096, and at most 8.8 megapixels",
            ));
        }
        if !(1..=120).contains(&self.fps)
            || !(1..=100).contains(&self.bitrate_mbps)
            || !(64..=320).contains(&self.audio_bitrate_kbps)
        {
            return Err(invalid("Invalid video frame rate or bitrate"));
        }
        if !self.music.is_finite()
            || !(0. ..=1.).contains(&self.music)
            || !self.hitsounds.is_finite()
            || !(0. ..=1.).contains(&self.hitsounds)
        {
            return Err(invalid("Invalid export audio level"));
        }
        let (start, end) = if self.whole_song {
            (0., song_end)
        } else {
            (self.start, self.end)
        };
        if !start.is_finite() || !end.is_finite() || start < 0. || end <= start || end > 7200. {
            return Err(invalid(
                "Choose a video range between 0 and 7200 seconds, with end after start",
            ));
        }
        let frames = |seconds: f64| (seconds * f64::from(self.fps)).ceil() as u64;
        let section = |enabled: bool, seconds: f64, minimum| {
            if !enabled {
                Ok(0)
            } else if seconds.is_finite() && seconds >= minimum {
                Ok(frames(seconds))
            } else {
                Err(invalid("Invalid opening or results duration"))
            }
        };
        let opening = &self.presentation.opening;
        let results = &self.presentation.results;
        let opening_frames = section(opening.enabled, opening.seconds, OPENING_MIN_SECONDS)?;
        let results_frames = section(results.enabled, results.seconds, RESULTS_MIN_SECONDS)?;
        let lead_in_frames = if opening.enabled { frames(1.5) } else { 0 };
        let outro_frames = if results.enabled { frames(3.7) } else { 0 };
        let frames = (frames(end - start) + lead_in_frames + outro_frames)
            .checked_add(opening_frames)
            .and_then(|frames| frames.checked_add(results_frames))
            // The audio clock multiplies the total frame count by the sample rate.
            .filter(|frames| frames.checked_mul(AUDIO_SAMPLE_RATE).is_some())
            .ok_or_else(|| invalid("Invalid opening or results duration"))?;
        Ok(VideoPlan {
            width: self.width,
            height: self.height,
            fps: self.fps,
            frames,
            opening_frames,
            lead_in_frames,
            outro_frames,
            results_frames,
            start,
        })
    }
}
impl VideoPlan {
    pub fn time(&self, frame: u64) -> f64 {
        self.start + frame as f64 / f64::from(self.fps)
    }
    pub fn gameplay_start(&self) -> u64 {
        self.opening_frames + self.lead_in_frames
    }
    pub fn gameplay_end(&self) -> u64 {
        self.frames - self.results_frames - self.outro_frames
    }
    pub fn gameplay_frames(&self) -> u64 {
        self.gameplay_end() - self.gameplay_start()
    }
    pub fn frame(&self, index: u64) -> VideoFrame {
        if index < self.opening_frames {
            VideoFrame::Opening(index)
        } else if index < self.gameplay_start() {
            VideoFrame::LeadIn(index - self.opening_frames)
        } else if index < self.gameplay_end() {
            VideoFrame::Gameplay(index - self.gameplay_start())
        } else if index < self.frames - self.results_frames {
            VideoFrame::Outro(index - self.gameplay_end())
        } else {
            VideoFrame::Results(index - (self.frames - self.results_frames))
        }
    }
    pub fn duration(&self) -> f64 {
        self.frames as f64 / f64::from(self.fps)
    }
    pub fn audio_frames(&self) -> u64 {
        (self.frames * AUDIO_SAMPLE_RATE).div_ceil(u64::from(self.fps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_phase_boundaries_are_independent_of_the_chart_clock() {
        let mut settings = VideoSettings {
            fps: 29,
            whole_song: false,
            start: 4.25,
            end: 5.25,
            ..Default::default()
        };
        let chart = settings.plan(60.).unwrap();
        settings.presentation.opening.enabled = true;
        settings.presentation.opening.seconds = 1.05;
        let intro = settings.plan(60.).unwrap();
        assert_eq!(chart.frames, 29);
        assert_eq!(intro.frames, 31 + 44 + 29);
        assert_eq!(intro.frame(30), VideoFrame::Opening(30));
        assert_eq!(intro.frame(31), VideoFrame::LeadIn(0));
        assert_eq!(intro.frame(74), VideoFrame::LeadIn(43));
        assert_eq!(intro.frame(75), VideoFrame::Gameplay(0));

        settings.presentation.results.enabled = true;
        settings.presentation.results.seconds = 5.25;
        let full = settings.plan(60.).unwrap();
        assert_eq!(full.gameplay_frames(), chart.frames);
        assert_eq!(full.frames, intro.frames + 108 + 153);
        assert_eq!(full.frame(intro.frames - 1), VideoFrame::Gameplay(28));
        assert_eq!(full.frame(intro.frames), VideoFrame::Outro(0));
        assert_eq!(full.frame(intro.frames + 107), VideoFrame::Outro(107));
        assert_eq!(full.frame(intro.frames + 108), VideoFrame::Results(0));
        assert_eq!(full.time(chart.frames - 1), chart.time(chart.frames - 1));

        settings.presentation.opening.enabled = false;
        let ending = settings.plan(60.).unwrap();
        assert_eq!(ending.frame(0), VideoFrame::Gameplay(0));
        assert_eq!(ending.frame(chart.frames), VideoFrame::Outro(0));
        assert_eq!(ending.frame(chart.frames + 108), VideoFrame::Results(0));
        assert_eq!(ending.audio_frames(), (ending.frames * 48_000).div_ceil(29));
    }

    #[test]
    fn presentation_durations_have_minimums_and_accept_long_scenes() {
        let mut settings = VideoSettings::default();
        settings.presentation.opening.enabled = true;
        settings.presentation.results.enabled = true;
        settings.presentation.opening.seconds = 0.99;
        settings.presentation.results.seconds = 5.;
        assert!(settings.plan(10.).is_err());
        settings.presentation.opening.seconds = 1.;
        settings.presentation.results.seconds = 4.99;
        assert!(settings.plan(10.).is_err());
        settings.presentation.results.seconds = 5.;
        let plan = settings.plan(10.).unwrap();
        assert_eq!((plan.opening_frames, plan.results_frames), (60, 300));

        settings.presentation.opening.seconds = 90.;
        settings.presentation.results.seconds = 240.;
        settings.presentation.normalize();
        let plan = settings.plan(10.).unwrap();
        assert_eq!((plan.opening_frames, plan.results_frames), (5400, 14400));
        settings.presentation.results.seconds = f64::INFINITY;
        assert!(settings.plan(10.).is_err());
        settings.presentation.results.seconds = f64::MAX;
        assert!(settings.plan(10.).is_err());
    }

    #[test]
    fn opening_tip_is_optional_and_has_one_prefix() {
        let mut opening = OpeningSettings::default();
        for (input, expected) in [
            ("", ""),
            ("   ", ""),
            ("Tip: ", ""),
            ("  Ready?  ", "Tip: Ready?"),
            ("Tip: Geopelia: Ready?", "Tip: Geopelia: Ready?"),
        ] {
            opening.tip = input.into();
            assert_eq!(opening.tip_caption(), expected);
        }
    }

    #[test]
    fn presentation_preferences_survive_a_round_trip_and_invalid_legacy_video_size() {
        let mut preferences = crate::EditorPreferences::default();
        preferences.video.width = 3;
        preferences.video.presentation.opening.tip = "Привет, 世界!".into();
        let results = &mut preferences.video.presentation.results;
        results.player_name = "Player".into();
        results.avatar = Some("Avatar.png".into());
        results.music_track = ResultsMusic::At;
        results.rks = 12.34;
        results.show_challenge = true;
        results.challenge_color = ChallengeColor::Rainbow;
        results.show_collection = true;
        results.collection_subject = "Subject".into();
        results.collection_content = "Content".into();
        let expected = preferences.video.presentation.clone();
        let mut saved = serde_json::to_value(&preferences).unwrap();
        saved["video"]["presentation"]["results"]["music"] = serde_json::json!("Results.ogg");
        let preferences: crate::EditorPreferences = serde_json::from_value(saved).unwrap();
        assert_eq!(preferences.normalized().video.presentation, expected);
        let legacy: VideoSettings = serde_json::from_str(r#"{"fps":30,"tail":8.0}"#).unwrap();
        assert_eq!(legacy.presentation, PresentationSettings::default());
        assert_eq!(legacy.plan(1.).unwrap().frames, 30);
        let mut legacy: VideoSettings = serde_json::from_str(
            r#"{"presentation":{"opening":{"seconds":0.5,"difficulty":"IN","level":"16"},"results":{"seconds":1.0,"music":"Results.ogg"}}}"#,
        )
        .unwrap();
        legacy.presentation.normalize();
        assert_eq!(legacy.presentation.opening.seconds, 1.);
        assert!(legacy.presentation.opening.tip.is_empty());
        assert_eq!(legacy.presentation.results.seconds, 5.);
        assert_eq!(legacy.presentation.results.music_track, ResultsMusic::Ez);
    }

    #[test]
    fn song_boundary_and_custom_range_use_exact_frame_and_sample_counts() {
        let mut s = VideoSettings {
            fps: 30,
            ..Default::default()
        };
        let p = s.plan(100.125).unwrap();
        assert_eq!(p.frames, 3004);
        assert_eq!(p.audio_frames(), 4_806_400);
        s.whole_song = false;
        s.start = 4.25;
        s.end = 6.25;
        let p = s.plan(1000.).unwrap();
        assert_eq!(p.frames, 60);
        assert_eq!(p.time(59), 4.25 + 59. / 30.);
        assert_eq!(p.audio_frames(), 96000);
        for (w, h) in [(0, 720), (1919, 1080), (5000, 2160), (4096, 4096)] {
            s.width = w;
            s.height = h;
            assert!(s.plan(10.).is_err());
        }
        s.width = 3840;
        s.height = 2160;
        assert!(s.plan(10.).is_ok());
        s.end = f64::NAN;
        assert!(s.plan(10.).is_err());
    }
}
