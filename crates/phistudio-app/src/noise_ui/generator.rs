use super::*;
use crate::scroll::TouchScroll as _;
use crate::{
    i18n::{format as text, tr},
    media::{MediaFile, MediaKind},
};
use phistudio_core::NoteId;
use phistudio_core::noise_fields::generation::{self, Activation, Mask, Pattern, Pose, Reveal};
use std::{io::Read, sync::mpsc};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Text,
    Image,
    Line,
    Note,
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
    note: usize,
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
            note: 0,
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
}

impl Workbench {
    pub(super) fn open_noise_generator(&mut self) {
        if self.noise.generator.open {
            return;
        }
        self.refresh_noise();
        let stamp = self.noise_generation_stamp();
        let start = self.grid_beat().floor().max(0.);
        let selected = self.selected;
        self.noise.generator = Generator {
            open: true,
            stamp: Some(stamp),
            input: Inputs {
                first: start.to_string(),
                last: start.to_string(),
                line: selected.map_or(self.line, |id| id.line),
                note: selected.map_or(0, |id| id.index),
                ..Inputs::default()
            },
            ..Generator::default()
        };
    }

    pub(crate) fn noise_generator_back(&mut self) -> bool {
        let open = std::mem::take(&mut self.noise.generator.open);
        if open {
            self.noise.generator.discard();
        }
        open
    }

    fn noise_generation_stamp(&self) -> Stamp {
        (self.session, self.editor.revision(), self.asset_revision)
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
        let generator = &mut self.noise.generator;
        if generator.stamp != Some(stamp) {
            generator.discard();
            generator.stamp = Some(stamp);
        }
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
        let enabled = !self.modal_open();
        let selected = self.selected;
        let tempo = self.editor.document().tempo();
        let generator = &mut self.noise.generator;
        let screen = ctx.screen_rect();
        crate::i18n::window("Noise Field generators")
            .open(&mut open)
            .default_width((screen.width() - 34.).clamp(170., 440.))
            .show(ctx, |ui| {
                ui.set_enabled(enabled);
                egui::ScrollArea::vertical()
                    .max_height((screen.height() - 110.).max(80.))
                    .touch_show_y(ui, |ui| {
                        let before = generator.input.clone();
                        generator_controls(ui, generator, selected, &mut pick);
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
                            ui.horizontal_wrapped(|ui| {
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
                ui.horizontal_wrapped(|ui| {
                    prepare = ui
                        .add_enabled(!busy, egui::Button::new(tr("Prepare preview")))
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
            anyhow::ensure!(input.line < doc.line_count(), "Tracing line is unavailable");
            let note = if input.source == Source::Note {
                doc.note(input.line, input.note)?;
                Some(NoteId {
                    line: input.line,
                    index: input.note,
                })
            } else {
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
    ui.horizontal_wrapped(|ui| {
        ui.label(tr(name));
        ui.add(crate::numeric::Value::new(value).clamp_range(low..=high));
    });
}

fn beat(ui: &mut egui::Ui, name: &str, value: &mut String) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr(name));
        ui.add(egui::TextEdit::singleline(value).desired_width(86.));
    });
}

fn generator_controls(
    ui: &mut egui::Ui,
    state: &mut Generator,
    selected: Option<NoteId>,
    pick: &mut Option<MediaKind>,
) {
    let data = &mut state.input;
    let sources = [
        (Source::Text, "Text"),
        (Source::Image, "Image"),
        (Source::Line, "Track judge line"),
        (Source::Note, "Track note"),
    ];
    let old_source = data.source;
    ui.horizontal_wrapped(|ui| {
        for (source, label) in sources {
            ui.selectable_value(&mut data.source, source, tr(label));
        }
    });
    if data.source != old_source
        && matches!(data.source, Source::Line | Source::Note)
        && let (Ok(first), Ok(last)) = (data.first.parse::<Beat>(), data.last.parse::<Beat>())
        && first >= last
        && let Ok(next) = first.checked_add(Beat::new(4, 0, 1).unwrap())
    {
        data.last = next.to_string();
    }
    beat(ui, "From beat", &mut data.first);
    beat(ui, "To beat", &mut data.last);
    number(ui, "Width", &mut data.size[0], 1., 2700.);
    if matches!(data.source, Source::Line | Source::Note) {
        number(ui, "Height", &mut data.size[1], 1., 2700.);
        let mut line = data.line.saturating_add(1);
        number(ui, "Judge line", &mut line, 1, 20000);
        data.line = line - 1;
        if data.source == Source::Note {
            let mut note = data.note.saturating_add(1);
            number(ui, "Note index", &mut note, 1, 1_000_000);
            data.note = note - 1;
            if ui
                .add_enabled(
                    selected.is_some(),
                    egui::Button::new(tr("Use selected note")),
                )
                .clicked()
                && let Some(id) = selected
            {
                data.line = id.line;
                data.note = id.index;
            }
        }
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
