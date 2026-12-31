use super::*;

impl Preview {
    /// `viewport` uses physical GL pixels, with its origin at the bottom left.
    /// `chart_seconds` is the chart cursor; the transport applies audio offsets.
    pub fn render(&mut self, chart_seconds: f64, viewport: (i32, i32, i32, i32)) {
        if viewport.2 <= 0 || viewport.3 <= 0 || !chart_seconds.is_finite() {
            return;
        }
        let seeking = self.offline_step.is_none()
            && self.playtest.is_none()
            && (self.needs_seek
                || chart_seconds < self.last_time
                || (!self.transport.playing() && chart_seconds != self.last_time));
        if self.playtest.is_some() {
            self.needs_seek = false;
        }
        if seeking {
            self.seek_sound_schedule(chart_seconds);
            autoplay::seek(&mut self.chart, &mut self.judge, chart_seconds);
            self.clear_particles = true;
            self.needs_seek = false;
        }
        self.last_time = chart_seconds;
        let now = get_time();
        let dt = if let Some(step) = self.offline_step {
            step
        } else if self.transport.playing() && !seeking {
            (now - self.last_render_wall).max(0.) as f32
        } else {
            0.
        };
        self.last_render_wall = now;
        self.resource.update_size(viewport);
        self.resource.camera.zoom.y = -self.resource.aspect_ratio;
        self.resource.camera.render_target = Some(self.effect_target());
        self.resource.time = chart_seconds;
        set_camera(&self.resource.camera);
        if self.clear_particles {
            self.resource
                .emitter
                .draw(self.resource.res_pack.info.hit_fx_duration + 1.);
            self.clear_particles = false;
        }
        self.resource.config.particle = self.editor_options.preview_particles
            && (self.transport.playing() || self.offline_step.is_some())
            && !seeking;
        let delay_sounds =
            self.playtest.is_none() && self.editor_options.hitsound_delays_ms() != [0.; 4];
        let sound_volume = self.resource.config.volume_sfx;
        if delay_sounds {
            self.resource.config.volume_sfx = 0.;
        }
        if (self.transport.playing() || self.offline_step.is_some()) && !seeking {
            let old = unsafe { get_internal_gl() }.quad_gl.get_viewport();
            if self.playtest.is_some() {
                unsafe { get_internal_gl() }
                    .quad_gl
                    .viewport(self.playtest_viewport);
            }
            let filter_touches = self.playtest.is_some() && self.noise_fields.enabled();
            let mut unused = vec![];
            let bad_notes = match &mut self.playtest {
                Some(session) => &mut session.bad_notes,
                None => &mut unused,
            };
            if filter_touches {
                let aspect = self.resource.aspect_ratio;
                self.judge.update_with_touch_filter(
                    &mut self.resource,
                    &mut self.chart,
                    bad_notes,
                    |touches| {
                        self.noise_fields
                            .filter_touches(touches, chart_seconds, aspect, dt)
                    },
                );
                self.judge
                    .trackers
                    .retain(|id, _| !self.noise_fields.suppressed(*id));
            } else {
                self.judge
                    .update(&mut self.resource, &mut self.chart, bad_notes);
            }
            unsafe { get_internal_gl() }.quad_gl.viewport(old);
        }
        if let Err(error) = self
            .transport
            .update_noise_filter(self.playtest.is_some() && self.noise_fields.touching(), dt)
        {
            self.audio_warning = Some(format!("Noise Field audio filter failed: {error:#}"));
        }
        self.resource.config.volume_sfx = sound_volume;
        if delay_sounds && self.offline_step.is_none() && self.transport.playing() && !seeking {
            editor_audio::play_due(
                &mut self.sound_schedule,
                &self.chart,
                &mut self.resource,
                chart_seconds,
            );
        }
        self.resource.config.particle = self.editor_options.preview_particles
            && (self.transport.playing() || self.offline_step.is_some())
            && !seeking;
        if self.playtest.is_some() {
            self.update_playtest_line_color();
        }
        self.chart.update(&mut self.resource);
        self.resource.config.particle = self.editor_options.preview_particles;
        self.draw_frame(viewport, dt, true);
    }

    pub(crate) fn draw_frame(
        &mut self,
        viewport: (i32, i32, i32, i32),
        dt: f32,
        show_line_guides: bool,
    ) {
        self.draw_scaled_frame(viewport, dt, show_line_guides, 1.);
    }

    pub(crate) fn draw_scaled_frame(
        &mut self,
        viewport: (i32, i32, i32, i32),
        dt: f32,
        show_line_guides: bool,
        field_width: f32,
    ) {
        let target = if field_width > 0. {
            self.effect_target()
        } else {
            self.target
        };
        self.resource.camera.render_target = Some(target);
        let mut clear_camera = self.resource.camera;
        clear_camera.viewport = None;
        set_camera(&clear_camera);
        clear_background(Color::from_rgba(10, 15, 27, 255));
        if self.has_background {
            let aspect = viewport.2 as f32 / viewport.3 as f32;
            set_camera(&Camera2D {
                zoom: vec2(1., -aspect),
                viewport: Some(viewport),
                render_target: Some(target),
                ..Default::default()
            });
            let h = 1. / aspect;
            prpr::ext::draw_image(
                *self.resource.background,
                Rect::new(-1., -h, 2., 2. * h),
                prpr::ext::ScaleType::CropCenter,
            );
            // Phira scene::draw_background applies this before ChartInfo dim.
            draw_rectangle(-1., -h, 2., 2. * h, Color::new(0., 0., 0., 0.3));
        }
        let actual = self.resource.camera.viewport.unwrap_or(viewport);
        // Storyboard Text uses the original Phira face without an emoji fallback.
        let mut ui = Ui::new(&mut self.chart_text, Some(actual));
        set_camera(&self.resource.camera);
        if self.has_background {
            let h = 1. / self.resource.aspect_ratio;
            draw_rectangle(
                -1.,
                -h,
                2.,
                2. * h,
                Color::new(0., 0., 0., self.resource.info.background_dim),
            );
        }
        let active_line = self.anchors.visual_line(self.active_line);
        let highlight = self.playtest.is_none() && self.editor_options.highlight_current_line;
        if field_width > 0. {
            if field_width < 1. {
                // Narrow the viewport so lines extending beyond the screen also close.
                let (x, y, w, h) = actual;
                let width = ((w as f32 * field_width).round() as i32).max(1);
                set_camera(&Camera2D {
                    viewport: Some((x + (w - width) / 2, y, width, h)),
                    ..self.resource.camera
                });
            }
            self.anchors
                .update(&mut self.chart, &self.resource, &mut ui);
            let old_color = if highlight {
                self.chart.lines.get_mut(active_line).map(|line| {
                    std::mem::replace(
                        &mut line.color,
                        prpr::core::Anim::fixed(line_guides::ACTIVE_COLOR),
                    )
                })
            } else {
                None
            };
            let no_effect = self.resource.no_effect;
            // Local post-processing needs a full-sized source viewport.
            self.resource.no_effect |= !self.editor_options.preview_shaders || field_width < 1.;
            self.chart.render(&mut ui, &mut self.resource);
            self.resource.no_effect = no_effect;
            if let Some(color) = old_color {
                self.chart.lines[active_line].color = color;
            }
            self.resource.camera.render_target = Some(
                self.resource
                    .chart_target
                    .as_ref()
                    .map_or(self.target, |t| t.output()),
            );
            set_camera(&self.resource.camera);
            if let Some(session) = &mut self.playtest {
                session
                    .bad_notes
                    .retain(|note| note.render(&mut self.resource));
            }
            if self.editor_options.preview_particles
                && (self.transport.playing()
                    || self.playtest.is_some()
                    || self.offline_step.is_some())
            {
                self.resource.emitter.draw(dt);
            }
        }
        self.pause_bounds = self.phigros_hud.as_ref().map_or_else(
            || hud::pause_bounds(&self.resource),
            |hud| hud.pause_bounds(self.resource.aspect_ratio),
        );
        if self.editor_options.preview_hud && !self.hud_pose.hidden {
            ui.text_painter = &mut self.text;
            let transform = prpr::core::Matrix::new_nonuniform_scaling(&prpr::core::Vector::new(
                1.,
                self.hud_pose.scale_y,
            ));
            ui.with(transform, |ui| {
                if let Some(hud) = &mut self.phigros_hud {
                    let progress =
                        (self.resource.time + self.music_offset) / self.resource.track_length;
                    hud.render(
                        ui,
                        &self.chart,
                        &self.judge,
                        &self.resource,
                        progress,
                        (self.editor_options.combo_label, self.hud_pose.combo_alpha),
                    );
                } else {
                    hud::render(
                        ui,
                        &self.chart,
                        &self.judge,
                        &self.resource,
                        self.editor_options.combo_label,
                        self.hud_pose.combo_alpha,
                    );
                }
            });
        }
        if field_width > 0. {
            // Noise Fields composite over the gameplay HUD before global shader passes.
            self.noise_fields.render(
                &mut self.resource,
                viewport,
                self.editor_options.lightweight_noise_fields,
            );
            self.finish_effects(viewport);
        }
        if show_line_guides && self.editor_options.mark_active_line_id {
            set_camera(&Camera2D {
                render_target: Some(self.target),
                ..self.resource.camera
            });
            let mut ui = Ui::new(&mut self.chart_text, Some(actual));
            line_guides::draw(
                &self.chart,
                &self.resource,
                &mut ui,
                self.anchors.source_lines,
                highlight.then_some(self.active_line),
            );
        }
        // prpr draws with ordinary alpha blending. Egui composites the finished
        // framebuffer as one opaque image; retain RGB and finish its alpha so
        // translucent notes/dimming do not blend against the editor a second time.
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        gl.quad_context.begin_pass(
            self.target.render_pass,
            macroquad::miniquad::PassAction::Nothing,
        );
        gl.quad_context.set_color_write((false, false, false, true));
        gl.quad_context.clear(Some((0., 0., 0., 1.)), None, None);
        gl.quad_context.set_color_write((true, true, true, true));
        gl.quad_context.end_render_pass();
        set_default_camera();
        prpr::ext::flush_pending_texture_deletions();
    }
}
