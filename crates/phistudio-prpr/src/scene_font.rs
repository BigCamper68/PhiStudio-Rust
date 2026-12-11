use anyhow::Result;
use glyph_brush::ab_glyph::{Font, FontArc};
use prpr::ui::TextPainter;
use std::sync::OnceLock;

pub(crate) const HOT_FONT_ID: u8 = 40;
pub(crate) const REGULAR_FONT_ID: u8 = 50;

pub(crate) struct SceneFace {
    font: FontArc,
    em_to_height: f32,
}

impl SceneFace {
    pub fn painter(&self, fallback: Option<FontArc>) -> TextPainter {
        TextPainter::new(self.font.clone(), fallback)
    }

    pub fn text_scale(&self, canvas_scale: f32) -> f32 {
        // Unity sizes the em in canvas units. prpr sizes the font height.
        canvas_scale * self.em_to_height / 0.08
    }
}

pub(crate) fn scene_face(id: u8) -> Result<&'static SceneFace> {
    static REGULAR: OnceLock<Result<SceneFace, String>> = OnceLock::new();
    static HOT: OnceLock<Result<SceneFace, String>> = OnceLock::new();
    let (cache, bytes) = if id == HOT_FONT_ID {
        (
            &HOT,
            include_bytes!("../../../assets/video/fonts/scene-hot.ttf").as_slice(),
        )
    } else {
        (
            &REGULAR,
            include_bytes!("../../../assets/video/fonts/scene-regular.ttf").as_slice(),
        )
    };
    cache
        .get_or_init(|| {
            let font = FontArc::try_from_slice(bytes).map_err(|error| error.to_string())?;
            let em_to_height =
                font.height_unscaled() / font.units_per_em().ok_or("Missing font units per em")?;
            Ok(SceneFace { font, em_to_height })
        })
        .as_ref()
        .map_err(|error| anyhow::anyhow!("Could not load a Scene PH font: {error}"))
}
