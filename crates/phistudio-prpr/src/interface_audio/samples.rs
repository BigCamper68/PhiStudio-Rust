//! Kenney samples mapped to the editor's seven existing tone slots.
use super::{Style, Tone};

macro_rules! bank {
    ($pack:literal) => {
        [
            include_bytes!(concat!(
                "../../../../assets/editor-sounds/",
                $pack,
                "/tick.wav"
            ))
            .as_slice(),
            include_bytes!(concat!(
                "../../../../assets/editor-sounds/",
                $pack,
                "/pop.wav"
            ))
            .as_slice(),
            include_bytes!(concat!(
                "../../../../assets/editor-sounds/",
                $pack,
                "/wood.wav"
            ))
            .as_slice(),
            include_bytes!(concat!(
                "../../../../assets/editor-sounds/",
                $pack,
                "/glass.wav"
            ))
            .as_slice(),
            include_bytes!(concat!(
                "../../../../assets/editor-sounds/",
                $pack,
                "/chime.wav"
            ))
            .as_slice(),
            include_bytes!(concat!(
                "../../../../assets/editor-sounds/",
                $pack,
                "/bass.wav"
            ))
            .as_slice(),
            include_bytes!(concat!(
                "../../../../assets/editor-sounds/",
                $pack,
                "/slide.wav"
            ))
            .as_slice(),
        ]
    };
}
const UI: [&[u8]; 7] = bank!("ui-audio");
const INTERFACE: [&[u8]; 7] = bank!("interface-sounds");
const DIGITAL: [&[u8]; 7] = bank!("digital-audio");
const SCI_FI: [&[u8]; 7] = bank!("sci-fi-sounds");

pub(super) fn source(style: Style, tone: Tone) -> Option<&'static [u8]> {
    let cues = match style {
        Style::KenneyUi => &UI,
        Style::KenneyInterface => &INTERFACE,
        Style::KenneyDigital => &DIGITAL,
        Style::KenneySciFi => &SCI_FI,
        Style::Soft | Style::Mechanical | Style::Arcade => return None,
    };
    Some(cues[tone as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface_audio::{AudioClip, interface_tone};

    #[test]
    fn bundled_cues_decode_and_play_without_the_synthesized_fallback() {
        for style in [
            Style::KenneyUi,
            Style::KenneyInterface,
            Style::KenneyDigital,
            Style::KenneySciFi,
        ] {
            for tone in Tone::ALL {
                let decoded = AudioClip::new(source(style, tone).unwrap().to_vec()).unwrap();
                let clip = interface_tone(style, tone);
                assert_eq!(clip.sample_rate(), decoded.sample_rate());
                assert_eq!(clip.frame_count(), decoded.frame_count());
                assert!((0.005..0.35).contains(&clip.length()), "{style:?} {tone:?}");
                let peak = clip.frames().iter().map(|f| f.0.abs()).fold(0., f32::max);
                assert!((0.10..0.31).contains(&peak), "{style:?} {tone:?}: {peak}");
                assert_eq!(clip.frames().last().unwrap().0, 0.);
            }
        }
    }
}
