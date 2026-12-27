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
use worker::{Outcome, Request, ResultSet, Task, Track, Worker};

const MAX_IMPORTED: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrackId {
    Separated(Stem),
    Imported(u64),
}

struct ImportedStem {
    id: u64,
    name: String,
    track: Arc<Track>,
}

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
    imported: Vec<ImportedStem>,
    selected: Option<(Vec<TrackId>, ResourceAudioClip)>,
    pending_mix: Vec<TrackId>,
    show_spectrum: bool,
    spectra_requested: bool,
    spectra: Vec<worker::Spectrum>,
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
            "selected": self.selection_label(),
            "selected_count": self.selected.as_ref().map_or(0, |(tracks, _)| tracks.len()),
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
        self.clear_spectra();
        self.result = None;
        self.imported.clear();
        self.error = None;
        self.canceled = false;
    }

    fn cancel(&mut self) {
        self.control.cancel();
        self.serial = self.serial.wrapping_add(1);
        self.pending = false;
        self.pending_mix.clear();
        self.separating = None;
    }

    pub fn audition_error(&mut self, error: anyhow::Error) {
        self.selected = None;
        self.clear_spectra();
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
        if owner != self.owner {
            self.clear();
            self.owner = owner;
            self.source = clip.cloned().map(Source);
        }
        if mode != self.mode {
            self.cancel();
            self.result = None;
            self.mode = mode;
            self.keep_imported_mix();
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
                    self.keep_imported_mix();
                }
                Ok(Outcome::Imported(name, track)) => self.imported.push(ImportedStem {
                    id: serial,
                    name,
                    track,
                }),
                Ok(Outcome::Mixed(clip)) => {
                    self.selected = Some((std::mem::take(&mut self.pending_mix), clip));
                    self.clear_spectra();
                }
                Ok(Outcome::Spectra(spectra)) => self.spectra = spectra,
                Err(error) => self.error = Some(error.to_string()),
            }
        }
        if self.show_spectrum
            && !self.pending
            && !self.spectra_requested
            && let Some((ids, _)) = &self.selected
            && !ids.is_empty()
        {
            let tracks = self.tracks(ids);
            self.spectra_requested = true;
            self.launch(Task::Spectra { tracks });
        }
        self.selected.as_ref().map(|(_, clip)| clip.clone())
    }

    fn clear_spectra(&mut self) {
        self.spectra_requested = false;
        self.spectra.clear();
    }

    pub(super) fn spectra(&self) -> &[worker::Spectrum] {
        if self.show_spectrum {
            &self.spectra
        } else {
            &[]
        }
    }

    fn keep_imported_mix(&mut self) {
        if let Some((tracks, _)) = &self.selected
            && tracks.iter().any(|id| matches!(id, TrackId::Separated(_)))
        {
            let imported = tracks
                .iter()
                .copied()
                .filter(|id| matches!(id, TrackId::Imported(_)))
                .collect();
            self.selected = None;
            self.mix(imported);
        }
    }

    fn can_import(&self) -> bool {
        !self.pending
            && self.imported.len() < MAX_IMPORTED
            && self
                .source
                .as_ref()
                .is_some_and(|s| s.0.length() <= phistudio_audio::stems::MAX_SECONDS as f64)
    }

    pub fn import(&mut self, file: crate::media::MediaFile) -> bool {
        if !self.can_import() {
            return false;
        }
        let duration = self.source.as_ref().map_or(0., |s| s.0.length());
        self.launch(Task::Import { file, duration })
    }

    fn mix(&mut self, ids: Vec<TrackId>) {
        self.clear_spectra();
        if ids.is_empty() {
            self.selected = None;
            return;
        }
        let tracks = self.tracks(&ids);
        let Some(source) = &self.source else { return };
        let frames = worker::frames_for(source.0.length());
        if tracks.len() == ids.len() && self.launch(Task::Mix { tracks, frames }) {
            self.pending_mix = ids;
        }
    }

    fn tracks(&self, ids: &[TrackId]) -> Vec<Arc<Track>> {
        ids.iter()
            .filter_map(|id| match *id {
                TrackId::Separated(stem) => {
                    let result = self.result.as_ref()?;
                    let index = result.profile.stems().iter().position(|v| *v == stem)?;
                    Some(Arc::clone(&result.tracks[index]))
                }
                TrackId::Imported(id) => self
                    .imported
                    .iter()
                    .find(|stem| stem.id == id)
                    .map(|stem| Arc::clone(&stem.track)),
            })
            .collect()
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

    pub fn controls(&mut self, ui: &mut egui::Ui, mode: &mut StemSeparation) -> bool {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        ui.strong(tr("Stem separation"));
        let old_mode = *mode;
        let model = egui::ComboBox::from_id_salt("stem-separation-model")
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
            return false;
        }
        let profile = match mode {
            StemSeparation::Off => None,
            StemSeparation::Vocals => Some(Profile::Vocals),
            StemSeparation::FourStems => Some(Profile::FourStems),
        };
        if let Some(profile) = profile {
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
                let separate =
                    ui.add_enabled(!self.pending, egui::Button::new(tr("Separate music")));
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
        if self.result.is_some() || !self.imported.is_empty() {
            self.sources(ui);
            if ui
                .checkbox(&mut self.show_spectrum, tr("Show stem spectrograms"))
                .changed()
            {
                self.clear_spectra();
            }
        }
        ui.add_enabled(self.can_import(), egui::Button::new(tr("Import stem…")))
            .clicked()
    }

    fn selection_label(&self) -> &str {
        match self.selected.as_ref().map(|(ids, _)| ids.as_slice()) {
            Some([TrackId::Separated(stem)]) => source_name(Some(*stem)),
            Some([TrackId::Imported(id)]) => self
                .imported
                .iter()
                .find(|stem| stem.id == *id)
                .map_or("Original music", |stem| stem.name.as_str()),
            Some([_, _, ..]) => "Mixed stems",
            _ => "Original music",
        }
    }

    fn sources(&mut self, ui: &mut egui::Ui) {
        ui.label(tr("Playback and guide source"));
        let current = self
            .selected
            .as_ref()
            .map_or(&[][..], |(ids, _)| ids.as_slice());
        let mut selected = current.to_vec();
        let mut remove = None;
        ui.add_enabled_ui(!self.pending, |ui| {
            let source = egui::ComboBox::from_id_salt("stem-playback-source")
                .width(ui.available_width())
                .selected_text(tr(self.selection_label()))
                .touch_show_ui(ui, |ui| {
                    let original = ui.selectable_label(selected.is_empty(), tr(source_name(None)));
                    if original.clicked() {
                        selected.clear();
                    }
                    widget_rect(ui, source_name(None), original.rect);
                    if let Some(result) = &self.result {
                        for &stem in result.profile.stems() {
                            let name = source_name(Some(stem));
                            let choice = stem_checkbox(
                                ui,
                                &mut selected,
                                TrackId::Separated(stem),
                                &tr(name),
                            );
                            widget_rect(ui, name, choice.rect);
                        }
                    }
                    for stem in &self.imported {
                        ui.horizontal_wrapped(|ui| {
                            stem_checkbox(
                                ui,
                                &mut selected,
                                TrackId::Imported(stem.id),
                                &stem.name,
                            );
                            if ui.small_button(tr("Remove")).clicked() {
                                remove = Some(stem.id);
                            }
                        });
                    }
                });
            widget_rect(ui, "stem-source", source.response.rect);
        });
        if let Some(id) = remove {
            selected.retain(|entry| *entry != TrackId::Imported(id));
        }
        let changed = selected != current;
        if let Some(id) = remove {
            self.imported.retain(|stem| stem.id != id);
            if changed {
                self.selected = None;
            }
        }
        if changed {
            self.mix(selected);
        }
    }
}

fn stem_checkbox(
    ui: &mut egui::Ui,
    selected: &mut Vec<TrackId>,
    id: TrackId,
    name: &str,
) -> egui::Response {
    let mut on = selected.contains(&id);
    let response = ui.checkbox(&mut on, name);
    if response.changed() {
        if on {
            selected.push(id);
        } else {
            selected.retain(|entry| *entry != id);
        }
    }
    response
}

fn widget_rect(_ui: &egui::Ui, _name: &'static str, _rect: egui::Rect) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    _ui.data_mut(|data| {
        data.insert_temp(egui::Id::unique(_name), _rect.intersect(_ui.clip_rect()))
    });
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
                .send((serial, Ok(Outcome::Mixed(source.clone()))))
                .unwrap()
        };

        reply(stems.serial);
        assert!(stems.update(11, 0, Some(&source), mode).is_none());
        reply(stems.serial);
        stems.cancel();
        assert!(stems.update(11, 0, Some(&source), mode).is_none());
        stems.pending_mix = vec![TrackId::Separated(Stem::Vocals)];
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
