use super::*;
use phistudio_prpr::{CoverImage, MediaInspection};
use std::time::{Duration, Instant};

pub(super) const COMPACT_HEIGHT: f32 = 150.;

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
    view: image_view::ImageView,
    player: audio::Player,
    viewport: Rect,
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
            view: Default::default(),
            player: Default::default(),
            viewport: Rect::NOTHING,
        })
    }

    pub(super) fn update_clock(&mut self, clock: Option<(f64, bool)>) {
        if let Some(clip) = &self.media.audio {
            self.player.observe(clip.length(), clock);
        }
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
        audition: &mut Audition,
    ) -> Rect {
        self.upload(ui.ctx());
        if let Some(texture) = &self.texture {
            let image_height = if height < COMPACT_HEIGHT {
                (height - 26.).max(48.)
            } else {
                (height - 104.).clamp(64., 320.)
            };
            let area = vec2(ui.available_width(), image_height);
            let (rect, response) = ui.allocate_exact_size(area, egui::Sense::click_and_drag());
            let paint = ui.painter_at(rect);
            if kind == ResourceKind::Font {
                paint.rect_filled(rect, 3., Color32::BLACK);
            } else {
                paint_background(&paint, rect, *background);
            }
            self.view.show(ui, &response, texture);
            if kind != ResourceKind::Font {
                ui.horizontal(|ui| {
                    for mode in [Background::Checker, Background::Black, Background::White] {
                        let (tile, response) =
                            ui.allocate_exact_size(vec2(32., 32.), egui::Sense::click());
                        let label = match mode {
                            Background::Checker => "Checkerboard",
                            Background::White => "White",
                            Background::Black => "Black",
                        };
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                ui.is_enabled(),
                                tr(label),
                            )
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
                            egui::StrokeKind::Middle,
                        );
                    }
                    if !self.frames.is_empty()
                        && ButtonKind::Secondary
                            .sized(
                                ui,
                                if self.paused { "Play" } else { "Pause" },
                                vec2(ui.available_width().min(120.), 32.),
                                true,
                            )
                            .clicked()
                    {
                        self.paused = !self.paused;
                        self.next = None;
                    }
                });
            }
            return rect;
        }
        if let Some(clip) = &self.media.audio {
            return self.player.show(ui, clip, &self.peaks, height, audition);
        }
        Rect::NOTHING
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
    let size = texture.resolution_vec2();
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    p.image(
        texture.id(),
        Rect::from_center_size(rect.center(), size * scale),
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Browser {
    pub(crate) fn probe_viewport(&self) -> Option<Rect> {
        Some(self.preview.as_ref()?.as_ref().ok()?.viewport)
    }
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
        let zooming = file.kind != ResourceKind::Audio
            && state.preview.as_ref().is_some_and(|result| {
                result.as_ref().is_ok_and(|preview| {
                    ui.input(|input| {
                        input.smooth_scroll_delta().y != 0.
                            && input
                                .pointer
                                .hover_pos()
                                .is_some_and(|pos| preview.viewport.contains(pos))
                    })
                })
            });
        let mut interactive = Rect::NOTHING;
        let scroll = ScrollArea::vertical()
            .scroll_source(if zooming {
                egui::scroll_area::ScrollSource::NONE
            } else {
                egui::scroll_area::ScrollSource::SCROLL_BAR
                    | egui::scroll_area::ScrollSource::MOUSE_WHEEL
            })
            .id_salt(("resource-detail", name))
            .min_scrolled_height(0.)
            .max_height(height)
            .touch_show_y(ui, |ui| {
                ui.set_min_height(height);
                let compact = height < COMPACT_HEIGHT;
                let describe = |ui: &mut Ui, state: &Browser| {
                    ui.add(egui::Label::new(RichText::new(name).size(15.)).wrap());
                    let mut info = format!("{} · {}", tr(file.kind.label()), size(file.bytes));
                    if let Some(Ok(preview)) = &state.preview {
                        if let Some(clip) = &preview.media.audio {
                            info.push_str(&format!(" · {}", preview.player.time(clip.length())));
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
                };
                if !compact {
                    describe(ui, state);
                }
                match &mut state.preview {
                    Some(Ok(preview)) => {
                        interactive = preview.show(
                            ui,
                            file.kind,
                            &mut state.background,
                            height,
                            &mut self.workspace.audition,
                        )
                    }
                    Some(Err(error)) => {
                        ui.colored_label(theme::flick(), tr(error));
                    }
                    None if state.inspect || self.workspace.loading => {
                        ui.spinner();
                    }
                    None => {}
                }
                if compact {
                    describe(ui, state);
                }
                if file.references > 0 && ui.link(format!("{} ›", references(file))).clicked() {
                    state.page = super::details::Page::Uses(0);
                    self.workspace.audition = Some(None);
                } else if file.references == 0 {
                    ui.colored_label(theme::muted(), references(file));
                }
            });
        if let Some(Ok(preview)) = &mut state.preview {
            preview.viewport = interactive.intersect(scroll.inner_rect);
            crate::scroll::exclude(ui.ctx(), scroll.id, preview.viewport);
        }
        let ready = !self.workspace.loading;
        if self.workspace.confirm_delete.as_ref() == Some(name) && file.unreferenced() {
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
                    let width = ui.available_width() - 36. - ui.spacing().item_spacing.x * 2.;
                    let replace_key = if width >= 320. {
                        "Replace from file…"
                    } else {
                        "Replace…"
                    };
                    let replace = ButtonKind::Secondary.sized(
                        ui,
                        replace_key,
                        vec2(width * 0.55, 36.),
                        ready && self.multiplayer.may_upload(),
                    );
                    if ButtonKind::Secondary
                        .sized(ui, "Actions", vec2(width * 0.45, 36.), ready)
                        .on_hover_text(tr("Resource actions"))
                        .clicked()
                    {
                        state.page = super::details::Page::Actions;
                        self.workspace.audition = Some(None);
                    }
                    let delete = rows::icon(ui, "Delete", ready && file.unreferenced(), 36.);
                    [replace, delete]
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
