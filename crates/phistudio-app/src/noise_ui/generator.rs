use super::*;
use crate::scroll::TouchScroll as _;
use crate::{
    i18n::{format as text, tr},
    media::{MediaFile, MediaKind},
};
use phistudio_core::noise_fields::generation::{self, Activation, Mask, Pattern, Pose, Reveal};
use phistudio_core::{LineSummary, NoteId};
use std::{io::Read, sync::mpsc};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Text,
    Image,
    Line,
    Note,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Pattern,
    Tracking,
}

impl Source {
    fn group(self) -> Group {
        match self {
            Self::Text | Self::Image => Group::Pattern,
            Self::Line | Self::Note => Group::Tracking,
        }
    }
}

#[derive(Clone, PartialEq)]
struct Inputs {
    source: Source,
    text: String,
    first: String,
    last: String,
    lifetime: String,
    active_delay: String,
    active_length: String,
    ready_seconds: f64,
    size: [f64; 2],
    center: [f64; 2],
    angle: f64,
    resolution: usize,
    threshold: f64,
    invert_image: bool,
    merge: bool,
    subtract: bool,
    order: usize,
    seed: u32,
    easing: i32,
    line: usize,
    note: Option<NoteId>,
    rotate: bool,
    samples_per_beat: usize,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            source: Source::Text,
            text: "PhiStudio".into(),
            first: "0".into(),
            last: "4".into(),
            lifetime: "4".into(),
            active_delay: "0".into(),
            active_length: "4".into(),
            ready_seconds: 0.5,
            size: [700., 120.],
            center: [0.; 2],
            angle: 0.,
            resolution: 80,
            threshold: 0.5,
            invert_image: false,
            merge: true,
            subtract: false,
            order: 0,
            seed: 1,
            easing: 1,
            line: 0,
            note: None,
            rotate: true,
            samples_per_beat: 16,
        }
    }
}

impl Inputs {
    fn activation(&self) -> Result<Activation, phistudio_core::ChartError> {
        Ok(Activation {
            delay: self.active_delay.parse()?,
            duration: self.active_length.parse()?,
            ready_seconds: self.ready_seconds,
            subtract: self.subtract,
        })
    }

    fn pattern(&self) -> Result<Pattern, phistudio_core::ChartError> {
        Ok(Pattern {
            first: self.first.parse()?,
            last: self.last.parse()?,
            lifetime: self.lifetime.parse()?,
            width: self.size[0],
            center: self.center,
            rotation: self.angle,
            reveal: [
                Reveal::Left,
                Reveal::Right,
                Reveal::Top,
                Reveal::Bottom,
                Reveal::Center,
                Reveal::Random(self.seed),
            ][self.order],
            easing: self.easing,
            merge: self.merge,
            activation: self.activation()?,
        })
    }
}

type Stamp = (u64, u64, u64);
type Reply = Result<Plan, String>;

struct Plan {
    values: Vec<Value>,
    models: Vec<noise::Field>,
    beats: [f64; 2],
}

impl Plan {
    fn build(
        values: Vec<Value>,
        tempo: &phistudio_core::TempoMap,
    ) -> Result<Self, phistudio_core::ChartError> {
        let mut beats = [f64::INFINITY, f64::NEG_INFINITY];
        let mut models = Vec::with_capacity(values.len());
        for field in &values {
            beats[0] =
                beats[0].min(noise::beat(field, "appearTime", Format::Next, tempo)?.as_f64());
            beats[1] =
                beats[1].max(noise::beat(field, "disappearTime", Format::Next, tempo)?.as_f64());
            models.push(noise::Field::new(field, tempo)?);
        }
        Ok(Self {
            values,
            models,
            beats,
        })
    }
}

struct TraceJob {
    beats: Vec<Beat>,
    poses: Vec<Pose>,
    line: usize,
    note: Option<NoteId>,
    activation: Activation,
    rotate: bool,
    size: [f64; 2],
}

#[derive(Default)]
pub(super) struct Generator {
    open: bool,
    input: Inputs,
    other_group: Inputs,
    picking_from: Option<RightMode>,
    stamp: Option<Stamp>,
    image: Option<MediaFile>,
    font: Option<MediaFile>,
    worker: Option<mpsc::Receiver<Reply>>,
    trace: Option<TraceJob>,
    plan: Option<Plan>,
    error: Option<String>,
    preview_beat: f64,
    playing: bool,
    full_pattern: bool,
}

impl Generator {
    fn discard(&mut self) {
        self.worker = None;
        self.trace = None;
        self.plan = None;
        self.error = None;
        self.playing = false;
    }

    fn sync_stamp(&mut self, stamp: Stamp) {
        if self.stamp != Some(stamp) {
            self.discard();
            if self
                .stamp
                .is_none_or(|old| (old.0, old.1) != (stamp.0, stamp.1))
            {
                self.input.note = None;
                self.other_group.note = None;
            }
            self.stamp = Some(stamp);
        }
    }

    fn set_group(&mut self, group: Group) {
        if self.input.source.group() != group {
            std::mem::swap(&mut self.input, &mut self.other_group);
            self.discard();
        }
    }
}

impl Workbench {
    pub(super) fn open_noise_generator(&mut self) {
        if self.noise.generator.open {
            return;
        }
        self.refresh_noise();
        let stamp = self.noise_generation_stamp();
        let start = self.grid_beat().floor().max(0.);
        self.noise.generator = Generator {
            open: true,
            stamp: Some(stamp),
            input: Inputs {
                first: start.to_string(),
                last: start.to_string(),
                ..Inputs::default()
            },
            other_group: Inputs {
                source: Source::Line,
                first: start.to_string(),
                last: (start + 4.).to_string(),
                line: self.line,
                note: self.selected,
                ..Inputs::default()
            },
            ..Generator::default()
        };
    }

    pub(crate) fn noise_generator_back(&mut self) -> bool {
        if self.finish_noise_note_pick(None) {
            return true;
        }
        let open = std::mem::take(&mut self.noise.generator.open);
        if open {
            self.noise.generator.discard();
        }
        open
    }

    fn noise_generation_stamp(&self) -> Stamp {
        (self.session, self.editor.revision(), self.asset_revision)
    }

    fn begin_noise_note_pick(&mut self) {
        let stamp = self.noise_generation_stamp();
        let generator = &mut self.noise.generator;
        generator.sync_stamp(stamp);
        generator.playing = false;
        generator.picking_from = Some(self.advanced.right_mode);
        self.advanced.right_mode = RightMode::Events;
        self.transport.playing = false;
        self.cancel_plugin_input();
        self.timeline.cancel_gesture();
    }

    pub(crate) fn noise_note_picker_active(&self) -> bool {
        self.noise.generator.picking_from.is_some() && self.advanced.right_mode == RightMode::Events
    }

    pub(crate) fn finish_noise_note_pick(&mut self, note: Option<NoteId>) -> bool {
        let stamp = self.noise_generation_stamp();
        let generator = &mut self.noise.generator;
        let Some(workspace) = generator.picking_from.take() else {
            return false;
        };
        if let Some(id) = note
            && generator.stamp == Some(stamp)
            && self.editor.document().note(id.line, id.index).is_ok()
        {
            generator.input.note = Some(id);
            generator.discard();
        }
        generator.sync_stamp(stamp);
        if self.advanced.right_mode == RightMode::Events {
            self.advanced.right_mode = workspace;
        }
        self.timeline.cancel_gesture();
        true
    }

    pub(crate) fn accept_noise_source(&mut self, kind: MediaKind, file: MediaFile) {
        let stamp = self.noise_generation_stamp();
        let generator = &mut self.noise.generator;
        if !generator.open || generator.stamp != Some(stamp) {
            return;
        }
        generator.discard();
        if kind == MediaKind::NoiseImage {
            generator.image = Some(file);
        } else {
            generator.font = Some(file);
        }
    }

    pub(crate) fn noise_generator_window(&mut self, ctx: &egui::Context) {
        if self.show_projects || !self.noise.generator.open {
            return;
        }
        let stamp = self.noise_generation_stamp();
        if self.noise.generator.picking_from.is_some() {
            if self.noise_note_picker_active() && self.noise.generator.stamp == Some(stamp) {
                return;
            }
            self.finish_noise_note_pick(None);
        }
        let lines = self.line_summaries();
        let generator = &mut self.noise.generator;
        generator.sync_stamp(stamp);
        if let Some(worker) = &generator.worker {
            let reply = match worker.try_recv() {
                Ok(reply) => Some(reply),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Noise Field generator stopped".into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(reply) = reply {
                generator.worker = None;
                receive(generator, reply);
            }
        }
        let mut open = true;
        let mut prepare = false;
        let mut apply = false;
        let mut pick = None;
        let mut pick_note = false;
        let enabled = !self.modal_open();
        let tempo = self.editor.document().tempo();
        let generator = &mut self.noise.generator;
        let screen = ctx.screen_rect();
        crate::i18n::window("Noise Field generators")
            .id(egui::Id::new("noise-field-generators"))
            .open(&mut open)
            .default_width((screen.width() - 32.).clamp(170., 430.))
            .default_height((screen.height() - 112.).clamp(150., 560.))
            .resize(|r| {
                r.max_size([
                    (screen.width() - 32.).max(170.),
                    (screen.height() - 94.).max(150.),
                ])
            })
            .default_pos([54., 56.])
            .show(ctx, |ui| {
                ui.set_enabled(enabled);
                let mut group = generator.input.source.group();
                crate::theme::rows::strip(ui, |ui| {
                    ui.label(tr("Tool group"));
                    crate::toolkit::choice(
                        ui,
                        "noise-generator-group",
                        &mut group,
                        &[(Group::Pattern, "Pattern"), (Group::Tracking, "Tracking")],
                    );
                });
                generator.set_group(group);
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_source(("noise-generator-controls", group as u8))
                    .max_height(ui.available_height().min(screen.height() - 180.).max(24.))
                    .touch_show_y(ui, |ui| {
                        let before = generator.input.clone();
                        generator_controls(ui, generator, &lines, &mut pick, &mut pick_note);
                        if before != generator.input {
                            generator.discard();
                        }
                        if let Some(plan) = &generator.plan {
                            ui.label(text(
                                "Generated fields: {0}",
                                &[plan.values.len().to_string()],
                            ));
                            let tracking =
                                matches!(generator.input.source, Source::Line | Source::Note);
                            crate::theme::rows::strip(ui, |ui| {
                                if ui
                                    .button(tr(if generator.playing { "Pause" } else { "Play" }))
                                    .clicked()
                                {
                                    generator.playing = !generator.playing;
                                    generator.full_pattern = false;
                                    if generator.preview_beat >= plan.beats[1] - 1e-6 {
                                        generator.preview_beat = plan.beats[0];
                                    }
                                }
                                if !tracking
                                    && ui
                                        .checkbox(
                                            &mut generator.full_pattern,
                                            tr("Show complete pattern"),
                                        )
                                        .changed()
                                {
                                    generator.playing = false;
                                }
                            });
                            if generator.playing {
                                let seconds = tempo.seconds_at(generator.preview_beat)
                                    + f64::from(ctx.input(|i| i.stable_dt).clamp(0., 0.1));
                                generator.preview_beat = tempo.beat_at(seconds).min(plan.beats[1]);
                                generator.playing = generator.preview_beat < plan.beats[1];
                                ctx.request_repaint();
                            }
                            if ui
                                .add(
                                    egui::Slider::new(
                                        &mut generator.preview_beat,
                                        plan.beats[0]..=plan.beats[1],
                                    )
                                    .max_decimals(3),
                                )
                                .changed()
                            {
                                generator.full_pattern = false;
                            }
                            paint_plan(
                                ui,
                                plan,
                                tempo,
                                generator.preview_beat,
                                generator.full_pattern && !tracking,
                            );
                        }
                        if let Some(error) = &generator.error {
                            ui.colored_label(ui.visuals().error_fg_color, tr(error));
                        }
                    });
                let busy = generator.worker.is_some() || generator.trace.is_some();
                crate::theme::rows::strip(ui, |ui| {
                    prepare = ui
                        .add_enabled(
                            !busy
                                && (generator.input.source != Source::Note
                                    || generator.input.note.is_some()),
                            egui::Button::new(tr("Prepare preview")),
                        )
                        .clicked();
                    apply = ui
                        .add_enabled(
                            generator.plan.is_some(),
                            egui::Button::new(tr("Generate Noise Fields")),
                        )
                        .clicked();
                    if busy && ui.button(tr("Cancel")).clicked() {
                        generator.discard();
                    }
                });
                if busy {
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                }
            });
        if !open {
            self.noise.generator.open = false;
            self.noise.generator.discard();
        } else if let Some(kind) = pick {
            self.open_media_picker(kind);
        } else if pick_note {
            self.begin_noise_note_pick();
        } else if prepare && self.flush_noise_draft() {
            if let Err(error) = self.prepare_noise_generation() {
                self.noise.generator.error = Some(error.to_string());
            }
        } else if apply {
            self.apply_noise_generation();
        }
    }

    fn prepare_noise_generation(&mut self) -> anyhow::Result<()> {
        let stamp = self.noise_generation_stamp();
        let doc = self.editor.document();
        let state = &mut self.noise.generator;
        state.discard();
        state.stamp = Some(stamp);
        let input = state.input.clone();
        if matches!(input.source, Source::Line | Source::Note) {
            let first: Beat = input.first.parse()?;
            let last: Beat = input.last.parse()?;
            let count =
                ((last.as_f64() - first.as_f64()) * input.samples_per_beat as f64).ceil() as usize;
            anyhow::ensure!(
                first >= Beat::ZERO
                    && last > first
                    && (1..generation::MAX_TRACE_SAMPLES).contains(&count),
                "Choose a positive tracing range with at most 2048 steps"
            );
            let note = if input.source == Source::Note {
                let id = input
                    .note
                    .ok_or_else(|| anyhow::anyhow!("Choose a source note"))?;
                doc.note(id.line, id.index)?;
                Some(id)
            } else {
                anyhow::ensure!(input.line < doc.line_count(), "Tracing line is unavailable");
                None
            };
            let mut beats = vec![first];
            for index in 1..count {
                let beat = Beat::from_grid(
                    first.as_f64() + (last.as_f64() - first.as_f64()) * index as f64 / count as f64,
                    1_000_000,
                )?;
                if beat > *beats.last().unwrap() && beat < last {
                    beats.push(beat);
                }
            }
            beats.push(last);
            state.trace = Some(TraceJob {
                beats,
                poses: Vec::new(),
                line: input.line,
                note,
                activation: input.activation()?,
                rotate: input.rotate,
                size: input.size,
            });
            return Ok(());
        }
        let spec = input.pattern()?;
        let image = state.image.clone();
        anyhow::ensure!(
            input.source != Source::Image || image.is_some(),
            "Choose a pattern image"
        );
        let font = state.font.clone();
        let tempo = doc.tempo().clone();
        let (send, receive) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("noise-pattern".into())
            .spawn(move || {
                let result = (|| -> anyhow::Result<Plan> {
                    let mask = if input.source == Source::Image {
                        image_mask(&image.unwrap(), &input)?
                    } else {
                        let mut data = Vec::new();
                        let font = if let Some(font) = font {
                            std::fs::File::open(font.path())?
                                .take(32 * 1024 * 1024 + 1)
                                .read_to_end(&mut data)?;
                            anyhow::ensure!(data.len() <= 32 * 1024 * 1024, "Font exceeds 32 MiB");
                            &data[..]
                        } else {
                            include_bytes!("../../../../assets/fonts/phira.ttf")
                        };
                        generation::text_mask(&input.text, font, input.resolution)?
                    };
                    Ok(Plan::build(
                        generation::pattern(&mask, spec, &tempo)?,
                        &tempo,
                    )?)
                })();
                let _ = send.send(result.map_err(|error| error.to_string()));
            })?;
        state.worker = Some(receive);
        Ok(())
    }

    pub(crate) fn update_noise_generation(&mut self, preview: &mut phistudio_prpr::Preview) {
        let stamp = self.noise_generation_stamp();
        let state = &mut self.noise.generator;
        if !state.open || state.stamp != Some(stamp) {
            return;
        }
        let Some(job) = &mut state.trace else { return };
        if let Some(error) = &self.render_error {
            let error = error.clone();
            state.trace = None;
            state.error = Some(error);
            return;
        }
        let tempo = self.editor.document().tempo();
        let start = job.poses.len();
        let batch = &job.beats[start..(start + 8).min(job.beats.len())];
        let times: Vec<_> = batch.iter().map(|b| tempo.seconds_at(b.as_f64())).collect();
        let poses = if let Some(note) = job.note {
            preview.sample_note_trace(note, None, &times)
        } else {
            preview.sample_line_trace(job.line, &times)
        };
        match poses {
            Ok(poses) => job
                .poses
                .extend(batch.iter().zip(poses).map(|(&beat, p)| Pose {
                    beat,
                    values: [p.position[0], p.position[1], p.rotation],
                })),
            Err(error) => {
                state.trace = None;
                state.error = Some(error.to_string());
                return;
            }
        }
        if job.poses.len() == job.beats.len() {
            let job = state.trace.take().unwrap();
            let result = generation::trace(&job.poses, job.size, job.rotate, job.activation, tempo)
                .and_then(|field| Plan::build(vec![field], tempo))
                .map_err(|error| error.to_string());
            receive(state, result);
        }
    }

    fn apply_noise_generation(&mut self) {
        if self.noise.generator.stamp != Some(self.noise_generation_stamp())
            || !self.flush_noise_draft()
        {
            return;
        }
        if self.noise.generator.stamp != Some(self.noise_generation_stamp()) {
            self.noise.generator.discard();
            return;
        }
        let Some(plan) = &self.noise.generator.plan else {
            return;
        };
        let start = self.noise.rows.len();
        let actions = plan
            .values
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, value)| Action::Insert {
                index: start + i,
                value,
            })
            .collect();
        if self.noise_actions("Generate Noise Fields", actions) {
            self.noise.generator.discard();
            self.noise.generator.stamp = Some(self.noise_generation_stamp());
            self.noise.animation = false;
            self.noise.selected = Some(start);
            self.noise.selection = [start].into();
            self.noise.key_selected = None;
            self.refresh_noise();
        }
    }
}

fn receive(generator: &mut Generator, reply: Reply) {
    match reply {
        Ok(plan) => {
            let input = &generator.input;
            let last = input
                .last
                .parse::<Beat>()
                .map_or(plan.beats[0], |beat| beat.as_f64());
            generator.preview_beat =
                last.clamp(plan.beats[0], (plan.beats[1] - 1e-6).max(plan.beats[0]));
            generator.plan = Some(plan);
        }
        Err(error) => generator.error = Some(error),
    }
}

fn image_mask(source: &MediaFile, input: &Inputs) -> anyhow::Result<Mask> {
    let mut reader = image::ImageReader::open(source.path())?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let resolution = input.resolution.clamp(16, 512) as u32;
    let rgba = reader
        .decode()?
        .resize(
            resolution,
            resolution,
            image::imageops::FilterType::Triangle,
        )
        .into_rgba8();
    let pixels = rgba
        .pixels()
        .map(|pixel| {
            let [r, g, b, a] = pixel.0;
            let luminance =
                (0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)) / 255.;
            a >= 128 && ((luminance >= input.threshold) != input.invert_image)
        })
        .collect();
    Ok(Mask {
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        pixels,
    })
}

fn number<N: egui::emath::Numeric>(ui: &mut egui::Ui, name: &str, value: &mut N, low: N, high: N) {
    crate::theme::rows::strip(ui, |ui| {
        ui.label(tr(name));
        ui.add(crate::numeric::Value::new(value).clamp_range(low..=high));
    });
}

fn beat(ui: &mut egui::Ui, name: &str, value: &mut String) {
    crate::theme::rows::strip(ui, |ui| {
        ui.label(tr(name));
        ui.add(egui::TextEdit::singleline(value).desired_width(86.));
    });
}

fn generator_controls(
    ui: &mut egui::Ui,
    state: &mut Generator,
    lines: &[LineSummary],
    pick: &mut Option<MediaKind>,
    pick_note: &mut bool,
) {
    let data = &mut state.input;
    let sources = match data.source.group() {
        Group::Pattern => [(Source::Text, "Text"), (Source::Image, "Image")],
        Group::Tracking => [
            (Source::Line, "Track judge line"),
            (Source::Note, "Track note"),
        ],
    };
    crate::theme::rows::strip(ui, |ui| {
        for (source, label) in sources {
            ui.selectable_value(&mut data.source, source, tr(label));
        }
    });
    if data.source == Source::Line {
        line_picker(ui, &mut data.line, lines);
    } else if data.source == Source::Note {
        ui.label(data.note.map_or_else(
            || tr("Choose a source note"),
            |id| {
                text(
                    "Line {0} · Note {1}",
                    &[id.line.to_string(), (id.index + 1).to_string()],
                )
            },
        ));
        *pick_note = ui.button(tr("Use selected note")).clicked();
    }
    beat(ui, "From beat", &mut data.first);
    beat(ui, "To beat", &mut data.last);
    number(ui, "Width", &mut data.size[0], 1., 2700.);
    if matches!(data.source, Source::Line | Source::Note) {
        number(ui, "Height", &mut data.size[1], 1., 2700.);
        number(ui, "Samples per beat", &mut data.samples_per_beat, 1, 64);
        ui.checkbox(&mut data.rotate, tr("Follow rotation"));
    } else {
        beat(ui, "Lifetime (beats)", &mut data.lifetime);
        number(ui, "Center X", &mut data.center[0], -100_000., 100_000.);
        number(ui, "Center Y", &mut data.center[1], -100_000., 100_000.);
        number(ui, "Rotate", &mut data.angle, -3600., 3600.);
        number(ui, "Pattern resolution", &mut data.resolution, 16, 512);
        ui.checkbox(&mut data.merge, tr("Merge adjacent cells"));
        let orders = [
            "Left to right",
            "Right to left",
            "Top to bottom",
            "Bottom to top",
            "Center outward",
            "Random",
        ];
        egui::ComboBox::from_id_source("pattern-order")
            .selected_text(tr(orders[data.order]))
            .touch_show_ui(ui, |ui| {
                for (index, label) in orders.into_iter().enumerate() {
                    ui.selectable_value(&mut data.order, index, tr(label));
                }
            });
        if data.order == 5 {
            number(ui, "Random seed", &mut data.seed, 0, u32::MAX);
        }
        number(ui, "Easing", &mut data.easing, 1, 29);
        if data.source == Source::Text {
            ui.add(egui::TextEdit::multiline(&mut data.text).desired_rows(2));
            if ui.button(tr("Choose font…")).clicked() {
                *pick = Some(MediaKind::NoiseFont);
            }
            if let Some(font) = &state.font {
                ui.label(font.name());
                if ui.button(tr("Reset")).clicked() {
                    state.font = None;
                    state.plan = None;
                    state.worker = None;
                }
            }
        } else {
            if ui.button(tr("Choose image…")).clicked() {
                *pick = Some(MediaKind::NoiseImage);
            }
            if let Some(image) = &state.image {
                ui.label(image.name());
            }
            number(ui, "Threshold", &mut data.threshold, 0., 1.);
            ui.checkbox(&mut data.invert_image, tr("Use dark foreground"));
        }
    }
    beat(ui, "Activation delay (beats)", &mut data.active_delay);
    beat(ui, "Activation duration (beats)", &mut data.active_length);
    number(
        ui,
        "Ready flash (seconds)",
        &mut data.ready_seconds,
        0.,
        10.,
    );
    ui.checkbox(&mut data.subtract, tr("Subtract"));
}

fn line_picker(ui: &mut egui::Ui, selected: &mut usize, lines: &[LineSummary]) {
    let label = |line: &LineSummary| format!("L{} · {}", line.index, line.name);
    let selected_text = lines.get(*selected).map_or_else(|| tr("Choose"), label);
    ui.label(tr("Judge line"));
    let width = ui.available_width();
    let mut job = egui::text::LayoutJob::simple(
        selected_text,
        egui::TextStyle::Button.resolve(ui.style()),
        ui.visuals().text_color(),
        (width - 32.).max(40.),
    );
    job.wrap.max_rows = 1;
    let caption = ui.fonts(|fonts| fonts.layout_job(job));
    egui::ComboBox::from_id_source("noise-tracking-line")
        .width(width)
        .selected_text(caption)
        .touch_show_ui(ui, |ui| {
            for line in lines {
                ui.selectable_value(selected, line.index, label(line));
            }
        });
}

fn paint_plan(
    ui: &mut egui::Ui,
    plan: &Plan,
    tempo: &phistudio_core::TempoMap,
    beat: f64,
    complete: bool,
) {
    let width = ui.available_width().clamp(96., 620.);
    let (rect, painter) = ui.allocate_painter(egui::vec2(width, width / 1.5), egui::Sense::hover());
    let rect = rect.rect;
    painter.rect_filled(rect, 3., ui.visuals().extreme_bg_color);
    let painter = painter.with_clip_rect(rect);
    let clock = tempo.seconds_at(beat.min((plan.beats[1] - 1e-6).max(plan.beats[0])));
    for (field, raw) in plan.models.iter().zip(&plan.values) {
        let time = if complete {
            noise::time(raw, "appearTime", Format::Next, tempo).unwrap_or(clock)
        } else {
            clock
        };
        if let Some(sample) = field.sample(time, 1.5) {
            let color = egui::Color32::from_rgb(sample.color[0], sample.color[1], sample.color[2]);
            let points = sample.corners().map(|p| {
                rect.center() + egui::vec2(p.x / 15. * rect.width(), -p.y / 10. * rect.height())
            });
            painter.add(egui::Shape::convex_polygon(
                points.into(),
                color.gamma_multiply(if sample.phase == 2 { 0.7 } else { 0.22 }),
                egui::Stroke::new(1_f32, color),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Rect, pos2, vec2};
    use phistudio_core::{ChartDocument, Note};

    fn button(pos: egui::Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn note_picker_opens_from_empty_selection_and_uses_the_events_grid() {
        let mut raw = ChartDocument::empty("Noise tracking", 120.)
            .unwrap()
            .as_json()
            .clone();
        raw["judgeLineList"][0]["Name"] = json!("Lead");
        let mut second = raw["judgeLineList"][0].clone();
        second["Name"] = json!("Backing");
        raw["judgeLineList"].as_array_mut().unwrap().push(second);
        let mut app = Workbench::new(ChartDocument::from_value(raw).unwrap(), None);
        app.editor
            .execute(Command::AddNote {
                line: 0,
                note: Note {
                    start_time: Beat::ONE,
                    end_time: Beat::ONE,
                    ..Note::default()
                },
            })
            .unwrap();
        let chart = app.editor.document().as_json().clone();
        let revision = app.editor.revision();
        app.advanced.right_mode = RightMode::NoiseFields;
        app.timeline.tool = Tool::Erase;
        app.open_noise_generator();
        let ctx = egui::Context::default();
        let frame = |app: &mut Workbench, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(380., 780.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.noise_generator_window(ctx),
            )
        };
        let click = |app: &mut Workbench, label: &str| {
            let pos = frame(app, vec![])
                .shapes
                .into_iter()
                .find_map(|clipped| match clipped.1 {
                    egui::Shape::Text(text) if text.galley.job.text == label => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing generator control {label}"));
            frame(app, vec![Event::PointerMoved(pos), button(pos, true)]);
            frame(app, vec![button(pos, false)]);
        };
        for _ in 0..3 {
            frame(&mut app, vec![]);
        }
        click(&mut app, "Pattern");
        click(&mut app, "Tracking");
        click(&mut app, "L0 · Lead");
        click(&mut app, "L1 · Backing");
        assert_eq!(app.noise.generator.input.line, 1);
        click(&mut app, "Track note");
        assert!(app.noise.generator.input.note.is_none());
        assert!(app.selected.is_none());
        click(&mut app, "Use selected note");
        assert!(app.advanced.right_mode == RightMode::Events);
        assert!(app.noise_note_picker_active());

        let grid =
            crate::grid_input::geometry(Rect::from_min_size(pos2(0., 80.), vec2(900., 610.)), &app);
        let at = pos2(grid.x(0.), grid.y(1.));
        crate::grid_input::handle(
            &mut app,
            &[button(at, true), button(at, false)],
            grid,
            grid.full_rect(),
            |_| true,
            false,
        );
        assert!(app.advanced.right_mode == RightMode::NoiseFields);
        assert!(app.noise.generator.open);
        assert!(!app.noise_note_picker_active());
        let id = NoteId { line: 0, index: 0 };
        assert_eq!(app.noise.generator.input.note, Some(id));
        app.prepare_noise_generation().unwrap();
        assert_eq!(app.noise.generator.trace.as_ref().unwrap().note, Some(id));
        assert!(app.timeline.tool == Tool::Erase);
        assert_eq!(app.editor.document().as_json(), &chart);
        assert_eq!(app.editor.revision(), revision);

        app.begin_noise_note_pick();
        app.back();
        assert!(app.advanced.right_mode == RightMode::NoiseFields);
        assert!(app.noise.generator.open);
        assert_eq!(app.noise.generator.input.note, Some(id));
    }
}
