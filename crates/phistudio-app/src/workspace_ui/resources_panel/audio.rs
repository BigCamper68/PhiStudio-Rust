//! Decoded resource playback is independent of the chart transport.
use super::*;
use phistudio_prpr::ResourceAudioClip;

#[derive(Default)]
pub(super) struct Player {
    seconds: f64,
    playing: bool,
    drag: Option<(f64, bool)>,
}

impl Browser {
    pub(crate) fn resource_clock(&mut self, clock: Option<(f64, bool)>) {
        if let Some(Ok(preview)) = &mut self.preview {
            preview.update_clock(clock);
        }
    }
}

impl Player {
    pub(super) fn observe(&mut self, length: f64, clock: Option<(f64, bool)>) {
        if !self.playing {
            return;
        }
        let Some((position, paused)) = clock else {
            self.playing = false;
            return;
        };
        // A newly queued voice reports zero until its first buffer is mixed.
        if position > 0. {
            // The final sample index and clip duration may round differently.
            self.seconds = if length - position < 1e-9 {
                length
            } else {
                position
            };
            self.playing = !paused && self.seconds < length;
        }
    }

    fn seek(&mut self, seconds: f64, clip: &ResourceAudioClip, request: &mut Audition) {
        self.seconds = seconds.clamp(0., clip.length());
        self.playing &= self.seconds < clip.length();
        *request = Some(self.playing.then(|| (clip.clone(), self.seconds)));
    }

    fn toggle(&mut self, clip: &ResourceAudioClip, request: &mut Audition) {
        self.playing = !self.playing;
        if self.playing && self.seconds >= clip.length() {
            self.seconds = 0.;
        }
        self.seek(self.seconds, clip, request);
    }

    fn scrub(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        clip: &ResourceAudioClip,
        request: &mut Audition,
    ) {
        let canceled = ui.input(|input| {
            !input.raw.focused
                || input.multi_touch().is_some()
                || input.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Touch {
                            phase: egui::TouchPhase::Cancel,
                            ..
                        }
                    )
                })
        });
        if canceled || !ui.is_enabled() {
            if let Some((start, _)) = self.drag.take() {
                self.seconds = start;
            }
            return;
        }
        let down = response.is_pointer_button_down_on();
        let released = response.clicked() || response.drag_stopped();
        if (down || released)
            && let Some(pos) = response.interact_pointer_pos()
        {
            if self.drag.is_none() {
                self.drag = Some((self.seconds, self.playing));
                self.playing = false;
                *request = Some(None);
            }
            let t = (pos.x - response.rect.left()) / response.rect.width().max(1.);
            self.seconds = f64::from(t.clamp(0., 1.)) * clip.length();
        }
        if (!down || released)
            && let Some((_, resume)) = self.drag.take()
        {
            self.playing = resume && released;
            self.seek(self.seconds, clip, request);
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        clip: &ResourceAudioClip,
        peaks: &[f32],
        height: f32,
        request: &mut Audition,
    ) -> Rect {
        let compact = height < preview::COMPACT_HEIGHT;
        let wave_height = if compact {
            (height - 40.).max(32.)
        } else {
            (height - 106.).clamp(44., 144.)
        };
        let area = vec2(ui.available_width().max(3.), wave_height);
        let (rect, response) = ui.allocate_exact_size(area, egui::Sense::click_and_drag());
        self.scrub(ui, &response, clip, request);
        self.waveform(ui, rect, peaks, clip.length());
        if compact {
            let paint = ui.painter_at(rect);
            let time = paint.layout_no_wrap(
                self.time(clip.length()),
                FontId::proportional(11.),
                theme::text(),
            );
            let pos = rect.right_top() + vec2(-time.size().x - 4., 1.);
            paint.rect_filled(
                Rect::from_min_size(pos, time.size()).expand(2.),
                2.,
                theme::base().linear_multiply(0.85),
            );
            paint.galley(pos, time, egui::Color32::WHITE);
        }
        ui.horizontal(|ui| {
            let width = ((ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.).max(1.);
            let mut button = |symbol: &str, primary: bool| {
                ui.add_sized(
                    [width, if compact { 34. } else { 38. }],
                    egui::Button::new(RichText::new(symbol).size(16.).color(if primary {
                        theme::accent()
                    } else {
                        theme::text()
                    })),
                )
            };
            if button(&translate("{0} s", &["−10".into()]), false).clicked() {
                self.seek(self.seconds - 10., clip, request);
            }
            if button(if self.playing { "Ⅱ" } else { "▶" }, true)
                .on_hover_text(tr(if self.playing { "Pause" } else { "Play" }))
                .clicked()
            {
                self.toggle(clip, request);
            }
            if button(&translate("{0} s", &["+10".into()]), false).clicked() {
                self.seek(self.seconds + 10., clip, request);
            }
        });
        if self.playing {
            ui.ctx().request_repaint();
        }
        rect
    }

    pub(super) fn time(&self, length: f64) -> String {
        fn stamp(seconds: f64) -> String {
            let ticks = (seconds * 100.).floor() as u64;
            format!(
                "{}:{:02}.{:02}",
                ticks / 6000,
                ticks / 100 % 60,
                ticks % 100
            )
        }
        format!("{} / {}", stamp(self.seconds), stamp(length))
    }

    fn waveform(&self, ui: &Ui, rect: Rect, peaks: &[f32], length: f64) {
        let paint = ui.painter_at(rect);
        paint.rect_filled(rect, 4., theme::base());
        let cursor = rect.left() + rect.width() * (self.seconds / length) as f32;
        let y = rect.center().y;
        let step = rect.width() / peaks.len().max(1) as f32;
        for (i, peak) in peaks.iter().enumerate() {
            let x = rect.left() + (i as f32 + 0.5) * step;
            let h = (peak * (rect.height() - 12.) * 0.5).max(0.7);
            paint.line_segment(
                [pos2(x, y - h), pos2(x, y + h)],
                egui::Stroke::new(
                    (step * 0.66).clamp(1., 4.),
                    if x < cursor {
                        theme::accent()
                    } else {
                        theme::muted()
                    },
                ),
            );
        }
        let x = cursor.clamp(rect.left() + 1., rect.right() - 1.);
        paint.vline(x, rect.y_range(), egui::Stroke::new(2_f32, theme::text()));
        paint.circle_filled(
            pos2(x, rect.top() + 4.),
            if self.drag.is_some() { 6. } else { 4. },
            theme::text(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::TouchPhase::*;

    fn clip() -> ResourceAudioClip {
        ResourceAudioClip::from_raw(
            vec![phistudio_prpr::ResourceAudioFrame::default(); 30000],
            1000,
        )
    }

    #[test]
    fn pause_resume_skip_and_end_use_the_sample_clock() {
        let clip = clip();
        let mut player = Player::default();
        let mut request = None;
        player.toggle(&clip, &mut request);
        player.observe(30., Some((12.25, false)));
        player.toggle(&clip, &mut request);
        assert!(matches!(request, Some(None)));
        player.observe(30., None);
        player.toggle(&clip, &mut request);
        assert_eq!(request.take().unwrap().unwrap().1, 12.25);
        player.observe(30., Some((0., true)));
        assert!(player.playing);
        player.seek(player.seconds + 10., &clip, &mut request);
        assert_eq!(request.take().unwrap().unwrap().1, 22.25);
        player.seek(player.seconds + 10., &clip, &mut request);
        assert_eq!(player.seconds, 30.);
        assert!(!player.playing);
        player.toggle(&clip, &mut request);
        assert_eq!(request.take().unwrap().unwrap().1, 0.);
        player.observe(30., Some((30. - f64::EPSILON * 16., false)));
        assert!(!player.playing);
        player.seek(2. - 10., &clip, &mut request);
        assert_eq!(player.seconds, 0.);
        assert!(matches!(request, Some(None)));
    }

    #[test]
    fn waveform_uses_release_position_and_preserves_play_state() {
        for playing in [true, false] {
            let clip = clip();
            let mut player = Player {
                playing,
                ..Default::default()
            };
            let mut screen = super::super::tests::Surface::default();
            let mut draw = |touch| {
                let mut request = None;
                let rect = screen.draw(touch, |ui| {
                    player.show(ui, &clip, &[0.5; 96], 160., &mut request)
                });
                (rect, player.seconds, request)
            };
            for _ in 0..15 {
                draw(None);
            }
            let area = draw(None).0;
            let at = |t, y| pos2(area.left() + area.width() * t, area.center().y + y);
            assert!(matches!(draw(Some((Start, 1, at(0.25, 0.)))).2, Some(None)));
            let (_, seconds, request) = draw(Some((Move, 1, at(0.5, -32.))));
            assert!((seconds - 15.).abs() < 0.001, "{seconds}");
            assert!(request.is_none());
            let (_, seconds, request) = draw(Some((End, 1, at(0.75, -32.))));
            assert!((seconds - 22.5).abs() < 0.001, "{seconds}");
            assert_eq!(
                request.unwrap().map(|(_, from)| from),
                playing.then_some(seconds)
            );
        }
    }
}
