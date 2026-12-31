//! Movie settings and a bounded offline producer/encoder pipeline.
mod settings;
use settings::{video_settings, video_summary};
mod files;
use files::movie_name;
mod dialog;
mod generation;
mod presentation;
use crate::{
    i18n::{format as fmt, tr},
    scroll::{TouchCombo, TouchScroll as _},
    workbench::Workbench,
};
use anyhow::{Context, Result};
use phistudio_core::video::{VideoFrame, VideoPlan, VideoSettings};
pub(crate) use presentation::import_movie_avatar;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::path::Path;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    time::Instant,
};

pub(crate) struct MovieFile {
    pub directory: tempfile::TempDir,
    pub name: String,
}
impl MovieFile {
    pub fn path(&self) -> PathBuf {
        self.directory.path().join("movie.mp4")
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub(crate) fn save(&self, path: &Path) -> Result<()> {
        use std::io;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        io::copy(&mut std::fs::File::open(self.path())?, &mut staged)?;
        staged.as_file().sync_all()?;
        staged.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}
#[derive(Default)]
pub(crate) struct VideoState {
    pub open: bool,
    pub media_root: Option<PathBuf>,
    pub start: bool,
    pub settings: VideoSettings,
    pub combo_label: phistudio_core::ComboLabel,
    pub(crate) name: String,
    pub(crate) destination: String,
    pub job: Option<MovieJob>,
    pub completed: Option<MovieFile>,
    pub(crate) error: Option<String>,
    pub message: Option<&'static str>,
}
struct RenderedFrame {
    pixels: Vec<u8>,
    count: u64,
}

pub(crate) struct MovieJob {
    renderer: MovieRenderer,
    presentation: Option<phistudio_prpr::MoviePresentation>,
    plan: VideoPlan,
    warm: u64,
    next: u64,
    last_time: Option<f64>,
    pending: Option<RenderedFrame>,
    sender: Option<SyncSender<RenderedFrame>>,
    receiver: Receiver<Result<MovieFile, String>>,
    pub cancel: Arc<AtomicBool>,
    encoded: Arc<AtomicU64>,
    phase: Arc<AtomicU8>,
}
struct MovieRenderer(phistudio_prpr::Preview);
impl std::ops::Deref for MovieRenderer {
    type Target = phistudio_prpr::Preview;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for MovieRenderer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Drop for MovieRenderer {
    fn drop(&mut self) {
        self.0.dispose_movie();
    }
}
impl Drop for MovieJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.sender.take();
    }
}
impl MovieJob {
    fn update(&mut self) -> Option<Result<MovieFile, String>> {
        match self.receiver.try_recv() {
            Ok(result) => return Some(result),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Some(Err("Video export worker interrupted".into()));
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if self.cancel.load(Ordering::Relaxed) {
            self.sender.take();
            return None;
        }
        if self.phase.load(Ordering::Acquire) != 1 {
            return None;
        }
        let budget = Instant::now();
        while budget.elapsed().as_millis() < 8 {
            let warm_time = self.warm as f64 / f64::from(self.plan.fps);
            if self.next >= self.plan.opening_frames && warm_time < self.plan.start {
                let dt = self.last_time.map_or(0., |t| (warm_time - t) as f32);
                self.renderer.movie_frame(warm_time, dt);
                self.last_time = Some(warm_time);
                self.warm += 1;
                continue;
            }
            if self.next >= self.plan.frames {
                self.sender.take();
                break;
            }
            let frame = match self.pending.take() {
                Some(frame) => frame,
                None => match self.render_frame() {
                    Ok(frame) => frame,
                    Err(error) => return Some(Err(format!("{error:#}"))),
                },
            };
            let count = frame.count;
            match self.sender.as_ref()?.try_send(frame) {
                Ok(()) => self.next += count,
                Err(TrySendError::Full(frame)) => {
                    self.pending = Some(frame);
                    break;
                }
                Err(TrySendError::Disconnected(_)) => break,
            }
        }
        None
    }

    fn render_frame(&mut self) -> Result<RenderedFrame> {
        let frame = self.plan.frame(self.next);
        let count = match frame {
            VideoFrame::LeadIn(index) => {
                self.renderer.movie_lead_in(self.plan, index)?;
                1
            }
            VideoFrame::Outro(index) => self.renderer.movie_outro(self.plan, index)?,
            VideoFrame::Gameplay(index) => {
                let time = self.plan.time(index);
                let dt = self.last_time.map_or(0., |t| (time - t) as f32);
                self.renderer.movie_frame(time, dt);
                self.last_time = Some(time);
                1
            }
            VideoFrame::Opening(_) | VideoFrame::Results(_) => {
                let scene = self
                    .presentation
                    .as_ref()
                    .context("Missing movie presentation")?;
                self.renderer.movie_scene_frame(scene, frame)?;
                if scene.remaining_frames_identical(frame) {
                    self.plan.frames - self.next
                } else {
                    1
                }
            }
        };
        let image = self.renderer.snapshot();
        #[cfg(all(debug_assertions, not(any(target_os = "android", target_os = "ios"))))]
        if let Some(root) = std::env::var_os("PHISTUDIO_TEST_MOVIE_FRAMES") {
            // Reference captures must evaluate each frame independently.
            let filename = match frame {
                VideoFrame::LeadIn(i) => format!("lead-in-{i:06}.png"),
                VideoFrame::Outro(i) => format!("outro-{i:06}.png"),
                VideoFrame::Gameplay(i) if self.plan.opening_frames > 0 => {
                    format!("chart-{i:06}.png")
                }
                VideoFrame::Gameplay(i) => format!("{:.6}-{i:06}.png", self.plan.start),
                VideoFrame::Opening(i) => format!("opening-{i:06}.png"),
                VideoFrame::Results(i) => format!("results-{i:06}.png"),
            };
            let path = PathBuf::from(root).join(filename);
            image.export_png(path.to_str().context("Invalid movie frame capture path")?);
            return Ok(RenderedFrame {
                pixels: image.bytes,
                count: 1,
            });
        }
        Ok(RenderedFrame {
            pixels: image.bytes,
            count,
        })
    }
}
#[cfg(test)]
mod tests;
