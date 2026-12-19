use super::*;
use phistudio_prpr::{CoverImage, MediaInspection};
use std::time::{Duration, Instant};

#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum Background {
    #[default]
    Checker,
    Black,
    White,
}

pub(crate) struct Preview {
    media: MediaInspection,
    peaks: Vec<f32>,
    texture: Option<TextureHandle>,
    frames: Vec<(CoverImage, u32)>,
    frame: usize,
    next: Option<Instant>,
    paused: bool,
    enlarged: bool,
}

impl Preview {
    pub(crate) fn load(path: &Path, name: &str) -> anyhow::Result<Self> {
        let mut frames = vec![];
        let media = phistudio_prpr::inspect_resource(path, name, &mut frames)?;
        let peaks = media
            .audio
            .as_ref()
            .map(crate::editor_sounds::waveform_peaks)
            .unwrap_or_default();
        Ok(Self {
            media,
            peaks,
            texture: None,
            frames,
            frame: 0,
            next: None,
            paused: false,
            enlarged: false,
        })
    }

    fn upload(&mut self, ctx: &egui::Context) {
        let still = self.media.image.take();
        let image = if self.frames.is_empty() {
            still.as_ref()
        } else {
            let now = Instant::now();
            let advance = !self.paused && self.next.is_some_and(|t| t <= now);
            if advance {
                self.frame = (self.frame + 1) % self.frames.len();
            }
            let (image, delay) = &self.frames[self.frame];
            if !self.paused {
                if self.next.is_none() || advance {
                    self.next = Some(now + Duration::from_millis(*delay as u64));
                }
                if let Some(next) = self.next {
                    ctx.request_repaint_after(next.saturating_duration_since(now));
                }
            }
            (advance || self.texture.is_none()).then_some(image)
        };
        if let Some(image) = image {
            let pixels = egui::ColorImage::from_rgba_unmultiplied(image.size, &image.rgba);
            if let Some(texture) = &mut self.texture {
                texture.set(pixels, egui::TextureOptions::LINEAR);
            } else {
                self.texture = Some(ctx.load_texture(
                    "resource-preview",
                    pixels,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        kind: ResourceKind,
        background: &mut Background,
        height: f32,
        audition: &mut Option<Option<phistudio_prpr::ResourceAudioClip>>,
    ) {
        self.upload(ui.ctx());
        if let Some(texture) = &self.texture {
            let width = ui.available_width();
            let draw = |ui: &mut Ui, area: egui::Vec2| {
                let (rect, response) = ui.allocate_exact_size(area, egui::Sense::click());
                let paint = ui.painter_at(rect);
                if kind == ResourceKind::Font {
                    paint.rect_filled(rect, 3., Color32::BLACK);
                } else {
                    paint_background(&paint, rect, *background);
                }
                paint_texture(&paint, rect.shrink(3.), texture);
                response.clicked()
            };
            let clicked = if self.enlarged {
                let h = (width * 2. / texture.aspect_ratio()).clamp(96., 720.);
                ScrollArea::horizontal()
                    .id_source("resource-zoom")
                    .max_width(width)
                    .max_height(h + 10.)
                    .touch_show_x(ui, |ui| draw(ui, vec2(width * 2., h)))
                    .inner
            } else {
                draw(ui, vec2(width, (height - 104.).clamp(48., 190.)))
            };
            if clicked {
                self.enlarged = !self.enlarged;
            }
            if kind != ResourceKind::Font {
                ui.horizontal_wrapped(|ui| {
                    for mode in [Background::Checker, Background::Black, Background::White] {
                        let (tile, response) =
                            ui.allocate_exact_size(vec2(32., 32.), egui::Sense::click());
                        let label = match mode {
                            Background::Checker => "Checkerboard",
                            Background::White => "White",
                            Background::Black => "Black",
                        };
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, tr(label))
                        });
                        if response.on_hover_text(tr(label)).clicked() {
                            *background = mode;
                        }
                        paint_background(ui.painter(), tile.shrink(4.), mode);
                        ui.painter().rect_stroke(
                            tile.shrink(1.),
                            3.,
                            (
                                1.,
                                if mode == *background {
                                    theme::accent()
                                } else {
                                    theme::border()
                                },
                            ),
                        );
                    }
                    if !self.frames.is_empty()
                        && ui
                            .button(tr(if self.paused { "Play" } else { "Pause" }))
                            .clicked()
                    {
                        self.paused = !self.paused;
                        self.next = None;
                    }
                    if ui.button(if self.enlarged { "−" } else { "+" }).clicked() {
                        self.enlarged = !self.enlarged;
                    }
                });
            }
        }
        if let Some(clip) = &self.media.audio {
            crate::editor_sounds::waveform(ui, &self.peaks);
            let [play, stop] = rows::pair(ui, ("Play sound", true), ("Stop sound", true));
            if play.clicked() {
                *audition = Some(Some(clip.clone()));
            }
            if stop.clicked() {
                *audition = Some(None);
            }
        }
    }
}

fn paint_background(p: &egui::Painter, rect: Rect, mode: Background) {
    p.rect_filled(
        rect,
        0.,
        match mode {
            Background::Black => Color32::BLACK,
            Background::White => Color32::WHITE,
            Background::Checker => theme::base(),
        },
    );
    if mode == Background::Checker {
        let step = (rect.width() / 44.).clamp(8., 20.);
        for row in 0..(rect.height() / step).ceil() as usize {
            for col in ((row % 2)..(rect.width() / step).ceil() as usize).step_by(2) {
                let origin = rect.min + vec2(col as f32, row as f32) * step;
                p.rect_filled(
                    Rect::from_min_size(origin, egui::Vec2::splat(step)).intersect(rect),
                    0.,
                    theme::raised(),
                );
            }
        }
    }
}

pub(super) fn paint_texture(p: &egui::Painter, rect: Rect, texture: &TextureHandle) {
    let size = texture.size_vec2();
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    p.image(
        texture.id(),
        Rect::from_center_size(rect.center(), size * scale),
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
}

impl Workbench {
    pub(super) fn resource_details(
        &mut self,
        ui: &mut Ui,
        state: &mut Browser,
        entries: &[Resource],
    ) {
        let Some(file) = state
            .selected
            .as_ref()
            .and_then(|name| entries.binary_search_by(|r| r.name.cmp(name)).ok())
            .map(|i| &entries[i])
        else {
            ui.label(tr("Select a resource"));
            return;
        };
        if !matches!(state.page, super::details::Page::Preview) {
            self.resource_page(ui, state, file);
            return;
        }
        let height = (ui.available_height() - 42.).max(1.);
        let name = &file.name;
        ScrollArea::vertical()
            .id_source(("resource-detail", name))
            .min_scrolled_height(0.)
            .max_height(height)
            .touch_show_y(ui, |ui| {
                ui.set_min_height(height);
                ui.add(egui::Label::new(RichText::new(name).size(15.)).wrap(true));
                let mut info = format!("{} · {}", tr(file.kind.label()), size(file.bytes));
                if let Some(Ok(preview)) = &state.preview {
                    if let Some(clip) = &preview.media.audio {
                        info.push_str(&format!(" · {:.3} s", clip.length()));
                    } else if file.kind != ResourceKind::Font {
                        info.push_str(" · ");
                        info.push_str(
                            &preview
                                .media
                                .details
                                .replace("GIF first frame", &tr("GIF first frame")),
                        );
                    }
                }
                ui.small(info);
                match &mut state.preview {
                    Some(Ok(preview)) => preview.show(
                        ui,
                        file.kind,
                        &mut state.background,
                        height,
                        &mut self.workspace.audition,
                    ),
                    Some(Err(error)) => {
                        ui.colored_label(theme::flick(), tr(error));
                    }
                    None if state.inspect || self.workspace.loading => {
                        ui.spinner();
                    }
                    None => {}
                }
                if file.references > 0 && ui.link(format!("{} ›", references(file))).clicked() {
                    state.page = super::details::Page::Uses(0);
                    self.workspace.audition = Some(None);
                } else if file.references == 0 {
                    ui.colored_label(theme::muted(), references(file));
                }
            });
        let ready = !self.workspace.loading;
        if self.workspace.confirm_delete.as_ref() == Some(name) && file.references == 0 {
            let [delete, cancel] = rows::pair(ui, ("Confirm delete", ready), ("Cancel", true));
            if delete.clicked() {
                self.workspace_request(WorkspaceJob::DeleteResource(name.clone()));
                self.workspace.confirm_delete = None;
            }
            if cancel.clicked() {
                self.workspace.confirm_delete = None;
            }
        } else {
            let [replace, delete] = ui
                .horizontal(|ui| {
                    let width = (ui.available_width() - 42.).max(1.);
                    let buttons = ui
                        .allocate_ui(vec2(width, 36.), |ui| {
                            rows::pair(
                                ui,
                                ("Replace from file…", ready),
                                ("Delete", ready && file.references == 0),
                            )
                        })
                        .inner;
                    if ui
                        .add_enabled(ready, egui::Button::new("•••").min_size(vec2(36., 36.)))
                        .on_hover_text(tr("Resource actions"))
                        .clicked()
                    {
                        state.page = super::details::Page::Actions;
                        self.workspace.audition = Some(None);
                    }
                    buttons
                })
                .inner;
            if replace.clicked() {
                self.workspace.resource_target = Some(name.clone());
                self.workspace.audition = Some(None);
                self.open_media_picker(MediaKind::Resource);
            }
            if delete.clicked() {
                self.workspace.confirm_delete = Some(name.clone());
            }
        }
    }
}
