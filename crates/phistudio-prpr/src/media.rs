//! Resource inspection decodes on the file worker; playback uses the native mixer.
use anyhow::{Result, ensure};
pub use sasa::{AudioClip as ResourceAudioClip, Frame as ResourceAudioFrame};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::{Arc, Mutex, Weak},
};
pub struct MediaInspection {
    pub image: Option<crate::CoverImage>,
    pub audio: Option<ResourceAudioClip>,
    pub details: String,
}
pub fn inspect_media(path: &Path, name: &str) -> Result<MediaInspection> {
    inspect(path, name, None)
}

/// Only the resource browser needs animation frames and a rendered font sample.
pub fn inspect_resource(
    path: &Path,
    name: &str,
    frames: &mut Vec<(crate::CoverImage, u32)>,
) -> Result<MediaInspection> {
    frames.clear();
    inspect(path, name, Some(frames))
}

fn inspect(
    path: &Path,
    name: &str,
    preview: Option<&mut Vec<(crate::CoverImage, u32)>>,
) -> Result<MediaInspection> {
    let kind = phistudio_core::resources::ResourceKind::from_name(name)
        .ok_or_else(|| anyhow::anyhow!("Unsupported media format"))?;
    let mut bytes = vec![];
    File::open(path)?
        .take(128 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        !bytes.is_empty() && bytes.len() <= 128 * 1024 * 1024,
        "Media must contain 1 byte–128 MiB"
    );
    let mut result = MediaInspection {
        image: None,
        audio: None,
        details: String::new(),
    };
    use phistudio_core::resources::ResourceKind;
    match kind {
        ResourceKind::Image | ResourceKind::Gif => {
            let mut reader = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?;
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(16384);
            limits.max_image_height = Some(16384);
            limits.max_alloc = Some(128 * 1024 * 1024);
            reader.limits(limits);
            let image = reader.decode()?;
            let inspector = preview.is_some();
            result.details = format!(
                "{} × {}{}",
                image.width(),
                image.height(),
                if kind == ResourceKind::Gif {
                    " · GIF first frame"
                } else {
                    ""
                }
            );
            if kind == ResourceKind::Gif
                && let Some(frames) = preview
            {
                let dimensions = (image.width(), image.height());
                if let Some(animation) = animation(&bytes, dimensions) {
                    result.details = format!("{} × {} · GIF", dimensions.0, dimensions.1);
                    *frames = animation;
                    return Ok(result);
                }
            }
            // Keep enough detail for zoom while bounding a still texture to 16 MiB.
            let (w, h) = if inspector { (2048, 2048) } else { (640, 360) };
            let image = if image.width() > w || image.height() > h {
                image.resize(w, h, image::imageops::FilterType::Triangle)
            } else {
                image
            }
            .into_rgba8();
            result.image = Some(crate::CoverImage {
                size: [image.width() as usize, image.height() as usize],
                rgba: image.into_raw(),
            });
        }
        ResourceKind::Audio => {
            let clip = sasa::AudioClip::new(bytes)?;
            ensure!(
                clip.length().is_finite() && clip.length() > 0.,
                "Audio has no playable samples"
            );
            result.details = format!("{:.3} seconds", clip.length());
            result.audio = Some(clip);
        }
        ResourceKind::Font => {
            let font = glyph_brush::ab_glyph::FontArc::try_from_vec(bytes)?;
            if preview.is_some() {
                result.image = font_sample(&font);
            }
            result.details = "Valid OpenType / TrueType font".into();
        }
    }
    Ok(result)
}
static ACTIVE: Mutex<Weak<Mutex<sasa::Music>>> = Mutex::new(Weak::new());
pub(crate) fn suspend() {
    if let Some(music) = ACTIVE.lock().ok().and_then(|m| m.upgrade())
        && let Ok(mut music) = music.lock()
    {
        let _ = music.pause();
    }
}
impl crate::Preview {
    /// The rendered sample clock excludes time spent paused or waiting for the device.
    pub fn resource_playback(&self) -> Option<(f64, bool)> {
        let mut music = self.resource_music.as_ref()?.lock().ok()?;
        Some((music.position(), music.paused()))
    }

    pub fn audition_resource(&mut self, request: Option<(ResourceAudioClip, f64)>) -> Result<()> {
        if let Some(music) = self.resource_music.take() {
            music
                .lock()
                .map_err(|_| anyhow::anyhow!("Resource audio lock failed"))?
                .pause()?;
        }
        if let Some((clip, from)) = request {
            ensure!(self.audio_available, "Audio output unavailable");
            ensure!(
                from.is_finite() && from >= 0. && from < clip.length(),
                "Invalid audio position"
            );
            let mut music = self
                .resource
                .audio
                .create_music(clip, sasa::MusicParams::default())?;
            music.seek_to(from)?;
            music.play()?;
            let music = Arc::new(Mutex::new(music));
            *ACTIVE
                .lock()
                .map_err(|_| anyhow::anyhow!("Resource audio lock failed"))? =
                Arc::downgrade(&music);
            self.resource_music = Some(music);
        }
        Ok(())
    }
}

// Keep at most 48 small frames (~11 MiB) and bound compositing work even for
// highly compressed GIFs. Longer clips retain the normal still preview.
fn animation(bytes: &[u8], (w, h): (u32, u32)) -> Option<Vec<(crate::CoverImage, u32)>> {
    use image::{AnimationDecoder, codecs::gif::GifDecoder};
    let limit = (32_000_000usize.checked_div(w as usize * h as usize)?).min(48);
    if limit < 2 {
        return None;
    }
    let mut frames = Vec::new();
    let decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
    for frame in decoder.into_frames() {
        if frames.len() >= limit {
            return None;
        }
        let frame = frame.ok()?;
        let (ms, divisor) = frame.delay().numer_denom_ms();
        let image = image::DynamicImage::ImageRgba8(frame.into_buffer())
            .thumbnail(320, 180)
            .into_rgba8();
        frames.push((
            crate::CoverImage {
                size: [image.width() as usize, image.height() as usize],
                rgba: image.into_raw(),
            },
            (ms / divisor).max(20),
        ));
    }
    (frames.len() > 1).then_some(frames)
}

fn font_sample(font: &glyph_brush::ab_glyph::FontArc) -> Option<crate::CoverImage> {
    use glyph_brush::ab_glyph::{Font, ScaleFont, point};
    let scaled = font.as_scaled(64.);
    let mut pixels = image::RgbaImage::new(640, 96);
    let mut x = 8.;
    let mut drawn = false;
    for ch in "PhiStudio Aa 123 音 あ 한".chars() {
        let id = font.glyph_id(ch);
        if id.0 == 0 {
            continue;
        }
        let glyph = id.with_scale_and_position(64., point(x, 72.));
        if let Some(outline) = font.outline_glyph(glyph) {
            let rect = outline.px_bounds();
            if rect.width() > 640. || rect.height() > 192. {
                continue;
            }
            outline.draw(|u, v, a| {
                let px = (rect.min.x + u as f32) as i32;
                let py = (rect.min.y + v as f32) as i32;
                if let Some(pixel) = pixels.get_pixel_mut_checked(px as u32, py as u32) {
                    *pixel = image::Rgba([255, 255, 255, (a * 255.) as u8]);
                    drawn = true;
                }
            });
        }
        x += scaled.h_advance(id);
        if x >= 620. {
            break;
        }
    }
    drawn.then(|| crate::CoverImage {
        size: [640, 96],
        rgba: pixels.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Frame, RgbaImage, codecs::gif::GifEncoder};

    #[test]
    fn still_preview_keeps_zoom_detail_without_upscaling_or_growing_thumbnails() {
        for (width, expected) in [(12, 12), (1024, 1024), (4096, 2048)] {
            let path = tempfile::NamedTempFile::new().unwrap();
            RgbaImage::new(width, 64)
                .write_to(&mut path.reopen().unwrap(), image::ImageFormat::Png)
                .unwrap();
            let preview = inspect_resource(path.path(), "line.png", &mut vec![]).unwrap();
            assert_eq!(preview.image.unwrap().size[0], expected);
            let thumbnail = inspect_media(path.path(), "line.png").unwrap();
            assert!(thumbnail.image.unwrap().size[0] <= 640);
        }
    }

    #[test]
    fn short_gif_animates_but_over_budget_gif_preserves_the_first_frame() {
        for count in [2, 49] {
            let path = tempfile::NamedTempFile::new().unwrap();
            let mut encoder = GifEncoder::new(path.reopen().unwrap());
            for _ in 0..count {
                encoder
                    .encode_frame(Frame::new(RgbaImage::new(12, 10)))
                    .unwrap();
            }
            drop(encoder);
            let mut frames = vec![];
            let preview = inspect_resource(path.path(), "loop.gif", &mut frames).unwrap();
            assert_eq!(preview.image.is_some(), count > 48);
            assert_eq!(frames.len(), if count > 48 { 0 } else { count });
            assert!(frames.iter().all(|(image, delay)| *delay >= 20
                && image.size[0] <= 320
                && image.size[1] <= 180));
            assert!(
                inspect_media(path.path(), "loop.gif")
                    .unwrap()
                    .image
                    .is_some()
            );
        }
    }

    #[test]
    fn font_sample_is_only_rendered_for_the_browser() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/phigros.ttf");
        let preview = inspect_resource(&path, "sample.ttf", &mut vec![]).unwrap();
        assert!(
            preview
                .image
                .unwrap()
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] != 0)
        );
        assert!(inspect_media(&path, "sample.ttf").unwrap().image.is_none());
    }
}
