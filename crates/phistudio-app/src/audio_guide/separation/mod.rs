//! Owns the current project's local separation and audition requests.
mod worker;

use super::worker::Source;
use crate::{
    i18n::{format, tr},
    scroll::TouchCombo as _,
};
use phistudio_audio::{
    Control,
    stems::{Profile, Stem},
};
use phistudio_core::StemSeparation;
use phistudio_prpr::ResourceAudioClip;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::TryRecvError,
    },
    time::Duration,
};
use worker::{Outcome, Request, ResultSet, Task, Worker};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Owner {
    session: u64,
    assets: u64,
    pcm: usize,
}

#[derive(Default)]
pub(super) struct Separation {
    owner: Option<Owner>,
    source: Option<Source>,
    root: Option<PathBuf>,
    mode: StemSeparation,
    worker: Option<Worker>,
    serial: u64,
    pending: bool,
    control: Control,
    separating: Option<Arc<AtomicBool>>,
    result: Option<Arc<ResultSet>>,
    selected: Option<(Stem, ResourceAudioClip)>,
    error: Option<String>,
    canceled: bool,
}

impl Separation {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn report(&self) -> serde_json::Value {
        serde_json::json!({
            "pending": self.pending,
            "error": self.error,
            "canceled": self.canceled,
            "available": self.result.as_ref().map_or(0, |result| result.profile.stems().len()),
            "selected": source_name(self.selected.as_ref().map(|(stem, _)| *stem)),
        })
    }

    pub fn set_root(&mut self, root: Option<PathBuf>) {
        self.root = root.map(|path| path.join("audio-stems-v1"));
    }

    pub fn clear(&mut self) {
        self.cancel();
        self.source = None;
        self.owner = None;
        self.selected = None;
        self.result = None;
        self.error = None;
        self.canceled = false;
    }

    fn cancel(&mut self) {
        self.control.cancel();
        self.serial = self.serial.wrapping_add(1);
        self.pending = false;
        self.separating = None;
    }

    pub fn audition_error(&mut self, error: anyhow::Error) {
        self.selected = None;
        self.error = Some(error.to_string());
    }

    pub fn update(
        &mut self,
        session: u64,
        assets: u64,
        clip: Option<&ResourceAudioClip>,
        mode: StemSeparation,
    ) -> Option<ResourceAudioClip> {
        let owner = clip.map(|c| Owner {
            session,
            assets,
            pcm: c.frames().as_ptr() as usize,
        });
        if owner != self.owner || mode != self.mode {
            self.clear();
            self.owner = owner;
            self.source = clip.cloned().map(Source);
            self.mode = mode;
        }
        while let Some(worker) = &self.worker {
            let (serial, result) = match worker.replies.try_recv() {
                Ok(reply) => reply,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    if self.pending {
                        self.cancel();
                        self.error = Some("Stem separation worker stopped".into());
                    }
                    break;
                }
            };
            if serial != self.serial {
                continue;
            }
            self.pending = false;
            self.separating = None;
            match result {
                Ok(Outcome::Separated(stems)) => {
                    self.result = Some(stems);
                    self.selected = None;
                }
                Ok(Outcome::Opened(stem, clip)) => self.selected = Some((stem, clip)),
                Err(error) => self.error = Some(error.to_string()),
            }
        }
        self.selected.as_ref().map(|(_, clip)| clip.clone())
    }

    fn launch(&mut self, task: Task) -> bool {
        self.error = None;
        self.canceled = false;
        if self.worker.is_none() {
            match Worker::spawn() {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => {
                    self.error = Some(error.to_string());
                    return false;
                }
            }
        }
        self.control = Control::default();
        self.serial = self.serial.wrapping_add(1);
        let request = Request {
            serial: self.serial,
            control: self.control.clone(),
            task,
        };
        if self
            .worker
            .as_ref()
            .unwrap()
            .requests
            .try_send(request)
            .is_err()
        {
            self.error = Some("Wait for the previous audio job to finish".into());
            return false;
        }
        self.pending = true;
        true
    }

    pub fn controls(&mut self, ui: &mut egui::Ui, mode: &mut StemSeparation) {
        ui.style_mut().wrap = Some(true);
        ui.strong(tr("Stem separation"));
        let old_mode = *mode;
        let model = egui::ComboBox::from_id_source("stem-separation-model")
            .width(ui.available_width())
            .selected_text(tr(model_name(*mode)))
            .touch_show_ui(ui, |ui| {
                for entry in [
                    StemSeparation::Off,
                    StemSeparation::Vocals,
                    StemSeparation::FourStems,
                ] {
                    let name = model_name(entry);
                    let choice = ui.selectable_value(mode, entry, tr(name));
                    widget_rect(ui, name, choice.rect);
                }
            });
        widget_rect(ui, "stem-model", model.response.rect);
        if *mode != old_mode {
            return;
        }
        let profile = match mode {
            StemSeparation::Off => return,
            StemSeparation::Vocals => Profile::Vocals,
            StemSeparation::FourStems => Profile::FourStems,
        };
        let bytes = profile
            .checkpoints()
            .iter()
            .map(|model| model.bytes)
            .sum::<usize>();
        ui.small(format(
            "Local processing · first download {0} MB",
            &[bytes.div_ceil(1_000_000).to_string()],
        ));
        if let (Some(source), Some(root)) = (self.source.clone(), self.root.clone()) {
            let separate = ui.add_enabled(!self.pending, egui::Button::new(tr("Separate music")));
            widget_rect(ui, "stem-separate", separate.rect);
            if separate.clicked() {
                let preparing = Arc::new(AtomicBool::new(true));
                if self.launch(Task::Separate {
                    source,
                    profile,
                    root,
                    preparing: Arc::clone(&preparing),
                }) {
                    self.separating = Some(preparing);
                }
            }
        } else {
            ui.small(tr(if self.root.is_none() {
                "Open a local project to separate music."
            } else {
                "Load music to see audio guides."
            }));
        }
        if self.pending {
            if let Some(preparing) = &self.separating {
                let phase = if preparing.load(Ordering::Acquire) {
                    "Preparing separation models…"
                } else {
                    "Separating music…"
                };
                let progress = self.control.progress.load(Ordering::Relaxed) as f32 / 1000.;
                ui.add(egui::ProgressBar::new(progress).text(tr(phase)));
            } else {
                ui.small(tr("Preparing stem preview…"));
            }
            let cancel = ui.button(tr("Cancel"));
            widget_rect(ui, "stem-cancel", cancel.rect);
            if cancel.clicked() {
                self.cancel();
                self.canceled = true;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, tr(error));
        } else if self.canceled {
            ui.small(tr("Audio job canceled"));
        }
        if let Some(result) = self.result.clone() {
            self.sources(ui, result);
        }
    }

    fn sources(&mut self, ui: &mut egui::Ui, result: Arc<ResultSet>) {
        ui.label(tr("Playback and guide source"));
        let current = self.selected.as_ref().map(|(stem, _)| *stem);
        let mut selected = current;
        ui.add_enabled_ui(!self.pending, |ui| {
            let source = egui::ComboBox::from_id_source("stem-playback-source")
                .width(ui.available_width())
                .selected_text(tr(source_name(current)))
                .touch_show_ui(ui, |ui| {
                    let original = ui.selectable_value(&mut selected, None, tr(source_name(None)));
                    widget_rect(ui, source_name(None), original.rect);
                    for &stem in result.profile.stems() {
                        let name = source_name(Some(stem));
                        let choice = ui.selectable_value(&mut selected, Some(stem), tr(name));
                        widget_rect(ui, name, choice.rect);
                    }
                });
            widget_rect(ui, "stem-source", source.response.rect);
        });
        if selected != current {
            if let Some(stem) = selected {
                self.launch(Task::Open { result, stem });
            } else {
                self.selected = None;
            }
        }
    }
}

fn widget_rect(_ui: &egui::Ui, _name: &'static str, _rect: egui::Rect) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    _ui.data_mut(|data| data.insert_temp(egui::Id::new(_name), _rect.intersect(_ui.clip_rect())));
}

impl Drop for Separation {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

fn model_name(mode: StemSeparation) -> &'static str {
    match mode {
        StemSeparation::Off => "Separation off",
        StemSeparation::Vocals => "UMX · Vocals and accompaniment",
        StemSeparation::FourStems => "UMX-HQ · Four stems",
    }
}

fn source_name(stem: Option<Stem>) -> &'static str {
    match stem {
        None => "Original music",
        Some(Stem::Vocals) => "Vocals",
        Some(Stem::Accompaniment) => "Accompaniment",
        Some(Stem::Drums) => "Drums",
        Some(Stem::Bass) => "Bass",
        Some(Stem::Other) => "Other instruments",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phistudio_prpr::ResourceAudioFrame;
    use std::sync::mpsc;

    #[test]
    fn late_audition_replies_cannot_cross_cancellation_projects_or_disabled_mode() {
        let mut stems = Separation::default();
        let (requests, _requests) = mpsc::sync_channel(1);
        let (sender, replies) = mpsc::channel();
        stems.worker = Some(Worker { requests, replies });
        let source = ResourceAudioClip::from_raw(vec![ResourceAudioFrame(0.5, 0.); 2400], 24_000);
        let mode = StemSeparation::Vocals;
        stems.update(10, 0, Some(&source), mode);
        let reply = |serial| {
            sender
                .send((serial, Ok(Outcome::Opened(Stem::Vocals, source.clone()))))
                .unwrap()
        };

        reply(stems.serial);
        assert!(stems.update(11, 0, Some(&source), mode).is_none());
        reply(stems.serial);
        stems.cancel();
        assert!(stems.update(11, 0, Some(&source), mode).is_none());
        reply(stems.serial);
        assert!(stems.update(11, 0, Some(&source), mode).is_some());
        reply(stems.serial);
        assert!(
            stems
                .update(11, 0, Some(&source), StemSeparation::Off)
                .is_none()
        );
    }
}
