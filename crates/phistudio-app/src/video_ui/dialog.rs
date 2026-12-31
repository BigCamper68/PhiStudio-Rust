use super::*;
use crate::theme::ButtonKind;

impl Workbench {
    pub(crate) fn open_video(&mut self) {
        self.transport.playing = false;
        self.timeline.cancel_gesture();
        self.transport.scrubbing = false;
        let name = self
            .project_options
            .display_field(self.editor.document(), "name");
        self.video.name = movie_name(name);
        self.video.destination = self.video.name.clone();
        self.video.settings.end = self.movie_range_end();
        self.video.open = true;
        self.video.combo_label = self.options.combo_label;
        self.video.error = None;
        self.video.message = None;
    }

    pub(crate) fn video_window(&mut self, ctx: &egui::Context) {
        if !self.video.open {
            return;
        }
        let mut open = true;
        let busy = self.video.job.is_some();
        let configuring = !busy && self.video.completed.is_none();
        let screen = ctx.viewport_rect();
        let width = (screen.width() - 24.).clamp(1., if configuring { 568. } else { 480. });
        let content_height = (screen.height() - 58.).clamp(1., 700.);
        crate::i18n::window("Export MP4")
            .open(&mut open)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
            .default_width(width)
            .default_height(content_height)
            .resize(|resize| resize.max_size(egui::vec2(width, content_height)))
            .show(ctx, |ui| {
                let width = ui.available_width();
                let compact_footer = width < 500.;
                ui.set_width(width);
                let footer = if compact_footer { 100. } else { 60. };
                let room = content_height - footer;
                let notice_height = (room - 28. - ui.spacing().item_spacing.y).clamp(20., 64.);
                if let Some(job) = &self.video.job {
                    let phase = job.phase.load(Ordering::Acquire);
                    let warming = job.next >= job.plan.opening_frames
                        && (job.warm as f64 / f64::from(job.plan.fps)) < job.plan.start;
                    let label = if job.cancel.load(Ordering::Relaxed) {
                        "Canceling export…"
                    } else if phase == 0 {
                        "Preparing audio and encoder…"
                    } else if phase == 2 {
                        "Finishing MP4…"
                    } else if warming {
                        "Preparing chart at range start…"
                    } else {
                        "Rendering video…"
                    };
                    ui.label(tr(label));
                    let done = job.encoded.load(Ordering::Relaxed);
                    let progress = if phase == 1 && warming {
                        (job.warm as f64 / (job.plan.start * f64::from(job.plan.fps))) as f32
                    } else {
                        done as f32 / job.plan.frames as f32
                    };
                    ui.add(egui::ProgressBar::new(progress).show_percentage());
                    ui.label(fmt(
                        "Frames: {0} / {1}",
                        &[done.to_string(), job.plan.frames.to_string()],
                    ));
                } else if self.video.completed.is_none() {
                    let available = !self.files.modal_open();
                    let notice = if self.video.error.is_some() || self.video.message.is_some() {
                        notice_height + ui.spacing().item_spacing.y
                    } else {
                        0.
                    };
                    let body_height = (room - notice).max(1.);
                    // Keep the footer independent of the settings' measured width,
                    // including fractional changes while the scrollbar appears.
                    let mut body = ui.new_child(egui::UiBuilder::new());
                    let pick_avatar = egui::ScrollArea::vertical()
                        .id_salt("mp4-settings-scroll")
                        .min_scrolled_height(0.)
                        .max_height(body_height)
                        .touch_show_y(&mut body, |ui| {
                            ui.add_enabled_ui(available, |ui| video_settings(ui, &mut self.video))
                                .inner
                        })
                        .inner;
                    ui.allocate_space(egui::vec2(width, body_height));
                    if pick_avatar {
                        self.video.error = None;
                        self.open_media_picker(crate::media::MediaKind::MovieAvatar);
                    }
                }
                if let Some(file) = &self.video.completed {
                    ui.add(egui::Label::new(egui::RichText::new(&file.name).strong()).truncate())
                        .on_hover_text(&file.name);
                }
                if let Some(message) = self.video.message
                    && self.video.error.is_none()
                {
                    ui.colored_label(crate::theme::accent(), tr(message));
                }
                if let Some(error) = &self.video.error {
                    let text = if let Some(detail) = error.strip_prefix("Could not export MP4: ") {
                        fmt(
                            "Could not export MP4: {0}",
                            &[tr(detail
                                .strip_prefix("java.io.IOException: ")
                                .unwrap_or(detail))],
                        )
                    } else {
                        tr(error)
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("mp4-error-scroll")
                        .min_scrolled_height(0.)
                        .max_height(notice_height)
                        .touch_show(ui, |ui| {
                            ui.colored_label(crate::theme::flick(), text);
                        });
                }
                ui.separator();
                if configuring {
                    if compact_footer {
                        video_summary(ui, &self.video.settings, self.transport.music_duration);
                        self.video_settings_actions(ui);
                    } else {
                        ui.horizontal(|ui| {
                            let summary_width =
                                ui.available_width() - 262. - ui.spacing().item_spacing.x;
                            ui.allocate_ui_with_layout(
                                egui::vec2(summary_width, 36.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    video_summary(
                                        ui,
                                        &self.video.settings,
                                        self.transport.music_duration,
                                    );
                                },
                            );
                            self.video_settings_actions(ui);
                        });
                    }
                    return;
                }
                if let Some(job) = &self.video.job {
                    if ButtonKind::Secondary
                        .sized(
                            ui,
                            "Cancel",
                            egui::vec2(width, 36.),
                            !job.cancel.load(Ordering::Relaxed),
                        )
                        .clicked()
                    {
                        self.video_back();
                    }
                } else if self.video.completed.is_some() {
                    let [close, save] = self.video_actions(ui, "Close", "Save MP4…");
                    if save.clicked() {
                        #[cfg(any(target_os = "android", target_os = "ios"))]
                        {
                            self.files.request = Some(crate::files::FileRequest::SaveMovie);
                        }
                        #[cfg(not(any(target_os = "android", target_os = "ios")))]
                        {
                            match self
                                .video
                                .completed
                                .as_ref()
                                .unwrap()
                                .save(Path::new(&self.video.destination))
                            {
                                Ok(()) => {
                                    self.video.completed = None;
                                    self.video.open = false;
                                    self.status = "MP4 exported".into();
                                }
                                Err(e) => {
                                    self.video.error = Some(format!("Could not save MP4: {e:#}"))
                                }
                            }
                        }
                    }
                    if close.clicked() {
                        self.video.completed = None;
                        self.video.open = false;
                    }
                }
            });
        if !open {
            self.video_back();
        }
    }

    fn video_settings_actions(&mut self, ui: &mut egui::Ui) {
        let [cancel, export] = self.video_actions(ui, "Cancel", "Export MP4");
        if export.clicked() {
            self.video.start = true;
            self.video.message = None;
        }
        if cancel.clicked() {
            self.video_back();
        }
    }

    fn video_actions(&self, ui: &mut egui::Ui, back: &str, primary: &str) -> [egui::Response; 2] {
        ui.horizontal(|ui| {
            let width = ui.available_width() - ui.spacing().item_spacing.x;
            let back_width = width * 0.38;
            [
                ButtonKind::Ghost.sized(ui, back, egui::vec2(back_width, 36.), true),
                ButtonKind::Primary.sized(
                    ui,
                    primary,
                    egui::vec2(width - back_width, 36.),
                    !self.files.modal_open(),
                ),
            ]
        })
        .inner
    }
}
