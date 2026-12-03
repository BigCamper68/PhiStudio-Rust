use super::bounded;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientFill {
    Radial,
    Conic,
    #[default]
    #[serde(other)]
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub position: f32,
    pub color: [u8; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeGradient {
    pub enabled: bool,
    pub fill: GradientFill,
    pub stops: Vec<GradientStop>,
    pub angle: f32,
    pub center: [f32; 2],
    pub reversed: bool,
    pub opacity: f32,
    pub animation: GradientAnimation,
}

impl Default for ThemeGradient {
    fn default() -> Self {
        Self {
            enabled: false,
            fill: GradientFill::Linear,
            stops: vec![
                GradientStop {
                    position: 0.,
                    color: [22, 38, 63, 255],
                },
                GradientStop {
                    position: 1.,
                    color: [53, 26, 65, 255],
                },
            ],
            angle: 35.,
            center: [0.5, 0.5],
            reversed: false,
            opacity: 1.,
            animation: GradientAnimation::default(),
        }
    }
}

impl ThemeGradient {
    pub const MAX_STOPS: usize = 12;

    pub(super) fn normalized(mut self) -> Self {
        self.stops.truncate(Self::MAX_STOPS);
        if self.stops.len() < 2 {
            self.stops = Self::default().stops;
        }
        for stop in &mut self.stops {
            stop.position = bounded(stop.position, 0., 1., 0.);
        }
        self.angle = bounded(self.angle, 0., 360., 35.);
        self.center = self.center.map(|axis| bounded(axis, 0., 1., 0.5));
        self.opacity = bounded(self.opacity, 0., 1., 1.);
        self.animation.seconds = bounded(self.animation.seconds, 1., 120., 12.);
        self.animation.hue_swing = bounded(self.animation.hue_swing, 0., 180., 90.);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradientAnimationMode {
    Oscillate,
    #[default]
    #[serde(other)]
    Cycle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradientAnimation {
    pub enabled: bool,
    pub mode: GradientAnimationMode,
    pub seconds: f32,
    pub hue_swing: f32,
    pub reversed: bool,
}

impl Default for GradientAnimation {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: GradientAnimationMode::Cycle,
            seconds: 12.,
            hue_swing: 90.,
            reversed: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EditorPreferences, load_editor_preferences, save_editor_preferences};

    #[test]
    fn old_preferences_keep_their_palette_and_explicit_sound_setting() {
        let colors = crate::ThemeColors::default();
        let preferences: EditorPreferences = serde_json::from_value(serde_json::json!({
            "options": {"theme": colors, "editor_sounds": {"enabled": true}}
        }))
        .unwrap();
        assert_eq!(preferences.options.theme, colors);
        assert!(!preferences.options.theme_gradient.enabled);
        assert!(preferences.options.editor_sounds.enabled);
        for saved in ["{}", r#"{"options":{"editor_sounds":{}}}"#] {
            let preferences: EditorPreferences = serde_json::from_str(saved).unwrap();
            assert!(!preferences.options.editor_sounds.enabled);
        }
    }

    #[test]
    fn saved_gradients_round_trip_with_bounded_controls_and_stop_counts() {
        let root = tempfile::tempdir().unwrap();
        let mut preferences = EditorPreferences::default();
        let gradient = &mut preferences.options.theme_gradient;
        gradient.enabled = true;
        gradient.fill = GradientFill::Conic;
        gradient.reversed = true;
        gradient.angle = 240.;
        gradient.opacity = 0.6;
        gradient.animation.enabled = true;
        gradient.animation.mode = GradientAnimationMode::Oscillate;
        gradient.animation.seconds = 8.5;
        gradient.animation.hue_swing = 40.;
        gradient.animation.reversed = true;
        gradient.stops.insert(
            1,
            GradientStop {
                position: 0.6,
                color: [72, 160, 120, 128],
            },
        );
        save_editor_preferences(root.path(), &preferences).unwrap();
        assert_eq!(load_editor_preferences(root.path()).unwrap(), preferences);

        let gradient = &mut preferences.options.theme_gradient;
        gradient.stops.resize(100, gradient.stops[0]);
        gradient.stops[0].position = -1.;
        gradient.animation.seconds = 0.;
        let mut gradient = preferences.normalized().options.theme_gradient;
        assert_eq!(gradient.stops.len(), ThemeGradient::MAX_STOPS);
        assert_eq!(gradient.stops[0].position, 0.);
        assert_eq!(gradient.animation.seconds, 1.);
        gradient.stops.clear();
        assert_eq!(gradient.normalized().stops, ThemeGradient::default().stops);
    }
}
