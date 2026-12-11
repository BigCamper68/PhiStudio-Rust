//! Offline frames retain the original parser, Judge, particles, Paint and FX.
use crate::Preview;
use anyhow::{Context, Result, ensure};
use macroquad::prelude::*;
use phistudio_core::video::{VideoPlan, VideoSettings};
use sasa::AudioClip;
use std::{
    io::{BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub(crate) mod hud_motion;
mod presentation;
use hud_motion::HudMotion;
pub use presentation::{MovieCredits, MoviePresentation, default_movie_avatar};

const SAMPLE_RATE: u64 = 48_000;

struct Cue {
    time: f64,
    clip: AudioClip,
}
pub struct MovieAudio {
    music: Option<AudioClip>,
    offset: f64,
    cues: Vec<Cue>,
    music_level: f32,
    sound_level: f32,
}
impl Preview {
    pub fn movie_audio(&self, settings: &VideoSettings) -> Result<MovieAudio> {
        ensure!(
            settings.music == 0.
                || self.music_key.as_ref().is_none_or(|k| k.1.is_none())
                || self.music_length.is_some(),
            "Could not decode music for video export"
        );
        let mut cues = Vec::new();
        for n in self
            .chart
            .lines
            .iter()
            .flat_map(|l| &l.notes)
            .filter(|n| !n.fake && settings.hitsounds > 0.)
        {
            use prpr::judge::HitSound;
            let clip = match &n.hitsound {
                HitSound::None => continue,
                HitSound::Click => &self.resource.res_pack.sfx_click,
                HitSound::Drag => &self.resource.res_pack.sfx_drag,
                HitSound::Flick => &self.resource.res_pack.sfx_flick,
                HitSound::Custom(name) => self
                    .chart
                    .hitsounds
                    .get(name)
                    .ok_or_else(|| anyhow::anyhow!("Missing video hitsound: {name}"))?,
            };
            cues.push(Cue {
                time: n.time + crate::editor_audio::hitsound_delay(&self.editor_options, &n.kind),
                clip: clip.clone(),
            });
        }
        cues.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(MovieAudio {
            music: self.music_length.map(|_| self.resource.music.clone()),
            offset: self.music_offset,
            cues,
            music_level: settings.music,
            sound_level: settings.hitsounds,
        })
    }
    /// Exact output size; display scaling and UI density never affect the movie.
    pub fn begin_movie(&mut self, plan: VideoPlan) -> Result<()> {
        ensure!(
            !self.movie_disposed,
            "Video renderer has already been disposed"
        );
        self.movie_hud = (self.editor_options.preview_hud
            && (plan.opening_frames > 0 || plan.results_frames > 0))
            .then(HudMotion::new)
            .transpose()?;
        self.hud_pose = Default::default();
        let mut maximum = 0;
        unsafe {
            macroquad::miniquad::gl::glGetIntegerv(
                macroquad::miniquad::gl::GL_MAX_TEXTURE_SIZE,
                &mut maximum,
            );
        }
        ensure!(
            maximum > 0 && plan.width <= maximum as u32 && plan.height <= maximum as u32,
            "Video resolution exceeds this GPU's texture limit"
        );
        unsafe { get_internal_gl() }.flush();
        let next = render_target(plan.width, plan.height);
        let retired = std::mem::replace(&mut self.target, next);
        retired.delete();
        self.resource.last_vp = (0, 0, 0, 0);
        self.chart.reset();
        self.judge.reset();
        self.needs_seek = false;
        self.clear_particles = true;
        self.last_time = f64::NEG_INFINITY;
        self.resource.config.volume_sfx = 0.;
        self.offline_step = Some(0.);
        Ok(())
    }
    pub fn movie_frame(&mut self, seconds: f64, step: f32) {
        self.offline_step = Some(step);
        self.render(seconds, self.target_viewport());
    }
    pub fn movie_gameplay_frame(&mut self, plan: VideoPlan, index: u64, step: f32) -> Result<()> {
        if let Some(motion) = &self.movie_hud {
            self.hud_pose = motion.pose(plan, index)?;
        }
        self.movie_frame(plan.time(index), step);
        Ok(())
    }
    pub fn dispose_movie(&mut self) {
        if std::mem::replace(&mut self.movie_disposed, true) {
            return;
        }
        unsafe { get_internal_gl() }.flush();
        set_default_camera();
        self.target.delete();
    }
}
impl MovieAudio {
    /// Stream PCM blocks to disk; memory does not grow with movie duration.
    pub fn write_wav(self, path: &Path, plan: VideoPlan, cancel: &AtomicBool) -> Result<()> {
        self.write_wav_with_results(path, plan, cancel, None)
    }

    pub fn write_wav_with_results(
        self,
        path: &Path,
        plan: VideoPlan,
        cancel: &AtomicBool,
        results_difficulty: Option<&str>,
    ) -> Result<()> {
        ensure!(!cancel.load(Ordering::Relaxed), "Video export canceled");
        let results_music = results_difficulty
            .filter(|_| plan.results_frames > 0)
            .map(|difficulty| AudioClip::new(results_track(difficulty).to_vec()))
            .transpose()
            .context("Could not load result music")?;
        let bytes = plan
            .audio_frames()
            .checked_mul(4)
            .filter(|n| *n <= u64::from(u32::MAX) - 36)
            .ok_or_else(|| anyhow::anyhow!("Video audio exceeds the WAV size limit"))?
            as u32;
        let mut out = BufWriter::new(std::fs::File::create(path)?);
        out.write_all(b"RIFF")?;
        out.write_all(&(bytes + 36).to_le_bytes())?;
        out.write_all(b"WAVEfmt ")?;
        out.write_all(&16_u32.to_le_bytes())?;
        out.write_all(&1_u16.to_le_bytes())?;
        out.write_all(&2_u16.to_le_bytes())?;
        out.write_all(&48000_u32.to_le_bytes())?;
        out.write_all(&192000_u32.to_le_bytes())?;
        out.write_all(&4_u16.to_le_bytes())?;
        out.write_all(&16_u16.to_le_bytes())?;
        out.write_all(b"data")?;
        out.write_all(&bytes.to_le_bytes())?;
        let mut active: Vec<&Cue> = Vec::new();
        let mut next = 0;
        let gameplay_start = plan.opening_frames * SAMPLE_RATE;
        let results_start = (plan.frames - plan.results_frames) * SAMPLE_RATE;
        let fps = u64::from(plan.fps);
        for index in 0..plan.audio_frames() {
            if index.is_multiple_of(4096) {
                ensure!(!cancel.load(Ordering::Relaxed), "Video export canceled");
            }
            // Compare integer sample and video-frame clocks before rounding either boundary.
            let ticks = index * fps;
            if ticks < gameplay_start || (ticks >= results_start && results_music.is_none()) {
                out.write_all(&[0; 4])?;
                continue;
            }
            if ticks >= results_start {
                let elapsed = (ticks - results_start) as f64 / (fps * SAMPLE_RATE) as f64;
                let sample = results_music
                    .as_ref()
                    .and_then(|clip| clip.sample(elapsed.rem_euclid(clip.length())))
                    .map_or([0.; 2], |frame| [frame.0, frame.1]);
                write_sample(&mut out, sample)?;
                continue;
            }
            let time = plan.start + (ticks - gameplay_start) as f64 / (fps * SAMPLE_RATE) as f64;
            while next < self.cues.len() && self.cues[next].time <= time {
                active.push(&self.cues[next]);
                next += 1;
            }
            let mut sample = [0_f32; 2];
            if time + self.offset >= 0.
                && let Some(frame) = self
                    .music
                    .as_ref()
                    .and_then(|c| c.sample(time + self.offset))
            {
                sample = [frame.0 * self.music_level, frame.1 * self.music_level];
            }
            active.retain(|cue| {
                if let Some(frame) = cue.clip.sample(time - cue.time) {
                    sample[0] += frame.0 * self.sound_level;
                    sample[1] += frame.1 * self.sound_level;
                    true
                } else {
                    false
                }
            });
            write_sample(&mut out, sample)?;
        }
        out.flush()?;
        out.get_ref().sync_all()?;
        Ok(())
    }
}

fn results_track(difficulty: &str) -> &'static [u8] {
    let code = difficulty.split_whitespace().next().unwrap_or_default();
    match code.to_ascii_uppercase().as_str() {
        "HD" => include_bytes!("../../../assets/video/audio/LevelOver1.wav"),
        "IN" => include_bytes!("../../../assets/video/audio/LevelOver2.wav"),
        "AT" => include_bytes!("../../../assets/video/audio/LevelOver3.wav"),
        // EZ is also the default for charts with missing or custom difficulty names.
        _ => include_bytes!("../../../assets/video/audio/LevelOver0.wav"),
    }
}

fn write_sample(out: &mut impl Write, sample: [f32; 2]) -> Result<()> {
    for value in sample {
        out.write_all(&((value.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sasa::Frame;
    #[test]
    fn pcm_starts_and_ends_each_section_at_its_video_frame_boundary() {
        let make_mix = |value| MovieAudio {
            music: Some(AudioClip::from_raw(
                vec![Frame(value, value); 48_000],
                48_000,
            )),
            offset: 0.,
            cues: Vec::new(),
            music_level: 1.,
            sound_level: 1.,
        };
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("video.wav");
        let plan = VideoPlan {
            width: 64,
            height: 64,
            fps: 29,
            frames: 31,
            start: 0.,
            opening_frames: 3,
            results_frames: 5,
        };
        let cancel = AtomicBool::new(false);
        make_mix(0.5)
            .write_wav_with_results(&output, plan, &cancel, Some("AT"))
            .unwrap();
        let pcm = std::fs::read(output).unwrap();
        let sample = |index: u64| {
            let at = 44 + 4 * index as usize;
            f64::from(i16::from_le_bytes([pcm[at], pcm[at + 1]])) / 32767.
        };
        let start = (plan.opening_frames * SAMPLE_RATE).div_ceil(29);
        let results = ((plan.frames - plan.results_frames) * SAMPLE_RATE).div_ceil(29);
        assert_eq!(sample(start - 1), 0.);
        assert!((sample(start) - 0.5).abs() < 0.0001);
        assert!((sample(results - 1) - 0.5).abs() < 0.0001);
        let elapsed = (results * 29 - (plan.frames - plan.results_frames) * SAMPLE_RATE) as f64
            / (29 * SAMPLE_RATE) as f64;
        let theme =
            AudioClip::new(include_bytes!("../../../assets/video/audio/LevelOver3.wav").to_vec())
                .unwrap();
        assert!((sample(results) - f64::from(theme.sample(elapsed).unwrap().0)).abs() < 0.0001);
        assert_eq!(pcm.len(), 44 + 4 * plan.audio_frames() as usize);

        let silent = directory.path().join("silent-results.wav");
        make_mix(0.5).write_wav(&silent, plan, &cancel).unwrap();
        let silent = std::fs::read(silent).unwrap();
        let boundary = 44 + 4 * results as usize;
        assert_ne!(&silent[boundary - 4..boundary], &[0; 4]);
        assert!(silent[boundary..].iter().all(|&byte| byte == 0));
    }

    #[test]
    fn results_tracks_follow_difficulty_and_default_to_ez() {
        let tracks: [&[u8]; 4] = [
            include_bytes!("../../../assets/video/audio/LevelOver0.wav"),
            include_bytes!("../../../assets/video/audio/LevelOver1.wav"),
            include_bytes!("../../../assets/video/audio/LevelOver2.wav"),
            include_bytes!("../../../assets/video/audio/LevelOver3.wav"),
        ];
        for (difficulty, index) in [
            ("EZ", 0),
            ("  hd ", 1),
            ("IN Lv.15", 2),
            ("AT", 3),
            ("", 0),
            ("Expert", 0),
        ] {
            assert!(results_track(difficulty) == tracks[index], "{difficulty:?}");
        }
    }

    #[test]
    fn pcm_mix_respects_offsets_range_overlaps_levels_and_cancellation() {
        let clip = |l, r| AudioClip::from_raw(vec![Frame(l, r); 4800], 48000);
        let mix = MovieAudio {
            music: Some(clip(0.5, -0.5)),
            offset: -0.102,
            cues: vec![
                Cue {
                    time: 0.099,
                    clip: clip(0.2, 0.4),
                },
                Cue {
                    time: 0.101,
                    clip: clip(0.4, 0.2),
                },
            ],
            music_level: 0.5,
            sound_level: 0.5,
        };
        let plan = VideoPlan {
            width: 64,
            height: 64,
            fps: 100,
            frames: 1,
            start: 0.1,
            opening_frames: 0,
            results_frames: 0,
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audio.wav");
        mix.write_wav(&path, plan, &AtomicBool::new(false)).unwrap();
        let wav = std::fs::read(&path).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len(), 44 + 480 * 4);
        assert_eq!(&wav[22..24], &2_u16.to_le_bytes());
        let sample = |index: usize, channel: usize| {
            i16::from_le_bytes(
                wav[44 + index * 4 + channel * 2..46 + index * 4 + channel * 2]
                    .try_into()
                    .unwrap(),
            ) as f32
                / 32767.
        };
        for (index, left, right) in [(0, 0.1, 0.2), (60, 0.3, 0.3), (120, 0.55, 0.05)] {
            assert!((sample(index, 0) - left).abs() < 0.0001);
            assert!((sample(index, 1) - right).abs() < 0.0001);
        }
        let empty = MovieAudio {
            music: None,
            offset: 0.,
            cues: vec![],
            music_level: 0.,
            sound_level: 0.,
        };
        assert!(
            empty
                .write_wav(&path, plan, &AtomicBool::new(true))
                .is_err()
        );
    }
}
