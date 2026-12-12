use super::*;
use egui::{Align, Layout, RichText, Ui, vec2};

pub(super) fn video_settings(ui: &mut Ui, state: &mut VideoState) -> bool {
    filename_field(ui, "Filename", &mut state.name);
    let s = &mut state.settings;
    let pick_avatar = if ui.available_width() >= 620. {
        let width = ui.available_width() - ui.spacing().item_spacing.x;
        let video_width = (width * 0.55).floor();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(video_width, 0.), Layout::top_down(Align::Min), |ui| {
                video_picture(ui, s);
                video_range(ui, s);
                super::presentation::opening(ui, &mut s.presentation.opening);
            });
            ui.allocate_ui_with_layout(
                vec2(width - video_width, 0.),
                Layout::top_down(Align::Min),
                |ui| {
                    video_appearance(ui, s);
                    video_audio(ui, s);
                    super::presentation::results(ui, &mut s.presentation.results)
                },
            )
            .inner
        })
        .inner
    } else {
        video_picture(ui, s);
        video_range(ui, s);
        video_appearance(ui, s);
        video_audio(ui, s);
        super::presentation::opening(ui, &mut s.presentation.opening);
        super::presentation::results(ui, &mut s.presentation.results)
    };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    filename_field(ui, "Output path", &mut state.destination);
    pick_avatar
}

fn filename_field(ui: &mut Ui, label: &str, value: &mut String) {
    let caption = ui.label(tr(label));
    ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width()))
        .labelled_by(caption.id);
}

pub(super) fn card<R>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = egui::Frame::group(ui.style()).inner_margin(10.);
    let width = ui.available_width() - frame.total_margin().sum().x;
    frame
        .show(ui, |ui| {
            ui.set_width(width.max(0.));
            draw(ui)
        })
        .inner
}

fn video_picture(ui: &mut Ui, s: &mut VideoSettings) {
    card(ui, |ui| {
        ui.strong(tr("Video"));
        ui.label(tr("Resolution"));
        egui::ComboBox::from_id_source("mp4-resolution")
            .width(ui.available_width())
            .selected_text(format!("{} × {}", s.width, s.height))
            .touch_show_ui(ui, |ui| {
                for (w, h) in [
                    (1280, 720),
                    (1920, 1080),
                    (2560, 1440),
                    (3840, 2160),
                    (1920, 1440),
                    (1080, 1920),
                ] {
                    if ui
                        .selectable_label(s.width == w && s.height == h, format!("{w} × {h}"))
                        .clicked()
                    {
                        s.width = w;
                        s.height = h;
                    }
                }
            });
        ui.horizontal_wrapped(|ui| {
            for (label, value) in [("Width", &mut s.width), ("Height", &mut s.height)] {
                ui.label(tr(label));
                ui.add(
                    crate::numeric::Value::new(value)
                        .clamp_range(64..=4096)
                        .speed(2.),
                );
            }
        });
        ui.label(tr("FPS"));
        let spacing = ui.spacing();
        let size = vec2(
            ((ui.available_width() - spacing.item_spacing.x * 5.) / 6.)
                .floor()
                .max(spacing.interact_size.x),
            spacing.interact_size.y,
        );
        crate::theme::rows::strip(ui, |ui| {
            for fps in [24, 25, 30, 50, 60, 120] {
                if ui
                    .add_sized(
                        size,
                        egui::SelectableLabel::new(s.fps == fps, fps.to_string()),
                    )
                    .clicked()
                {
                    s.fps = fps;
                }
            }
        });
        slider(ui, "Video bitrate (Mbps)", &mut s.bitrate_mbps, 1..=100);
        ui.small(tr("H.264 video. Available resolution and FPS depend on the device encoder. Custom dimensions must be even."));
    });
}

fn video_range(ui: &mut Ui, s: &mut VideoSettings) {
    card(ui, |ui| {
        ui.strong(tr("Time range"));
        checkbox_row(ui, RichText::new(tr("Whole song")), &mut s.whole_song);
        if !s.whole_song {
            let form = crate::form::Form::new(ui, &["Start (seconds)", "End (seconds)"]);
            for (label, value) in [
                ("Start (seconds)", &mut s.start),
                ("End (seconds)", &mut s.end),
            ] {
                form.field(ui, label, |ui| {
                    ui.add(
                        crate::numeric::Value::new(value)
                            .speed(0.1)
                            .clamp_range(0. ..=7200.),
                    );
                });
            }
        }
        slider(ui, "Extra tail (seconds)", &mut s.tail, 0. ..=10.);
    });
}

fn video_appearance(ui: &mut Ui, s: &mut VideoSettings) {
    card(ui, |ui| {
        ui.strong(tr("Appearance"));
        checkbox_row(ui, RichText::new(tr("HUD")), &mut s.hud);
        crate::settings_ui::hud_style_picker(ui, &mut s.hud_style);
        for (label, value) in [
            ("Hit effects", &mut s.particles),
            ("Chart shaders", &mut s.shaders),
        ] {
            checkbox_row(ui, RichText::new(tr(label)), value);
        }
        ui.small(tr("Uses the current skin, aspect ratio, note scale and background settings. Export runs at normal speed."));
    });
}

fn video_audio(ui: &mut Ui, s: &mut VideoSettings) {
    card(ui, |ui| {
        checkbox_row(ui, RichText::new(tr("Audio")).strong(), &mut s.audio)
            .on_hover_text(tr("Include audio"));
        ui.add_enabled_ui(s.audio, |ui| {
            slider(ui, "Music volume", &mut s.music, 0. ..=1.);
            slider(ui, "Hitsound volume", &mut s.hitsounds, 0. ..=1.);
            slider(
                ui,
                "Audio bitrate (kbps)",
                &mut s.audio_bitrate_kbps,
                64..=320,
            );
            ui.small(tr("AAC · 48 kHz · Stereo"));
        });
    });
}

pub(super) fn setting_row(
    ui: &mut Ui,
    label: RichText,
    control_width: f32,
    control: impl FnOnce(&mut Ui) -> egui::Response,
) -> (egui::Response, egui::Response) {
    ui.horizontal(|ui| {
        let height = ui.spacing().interact_size.y;
        let width = (ui.available_width() - ui.spacing().item_spacing.x - control_width).max(0.);
        let caption = ui
            .allocate_ui_with_layout(
                vec2(width, height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(width);
                    ui.add(
                        egui::Label::new(label)
                            .wrap(true)
                            .sense(egui::Sense::click()),
                    )
                },
            )
            .inner;
        let response = control(ui).labelled_by(caption.id);
        (caption, response)
    })
    .inner
}

pub(super) fn checkbox_row(ui: &mut Ui, label: RichText, value: &mut bool) -> egui::Response {
    let size = ui.spacing().interact_size.y;
    let (caption, mut response) = setting_row(ui, label, size, |ui| {
        ui.add(egui::Checkbox::without_text(value))
    });
    if caption.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    caption.union(response)
}

fn slider<Num: egui::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut Num,
    range: std::ops::RangeInclusive<Num>,
) {
    let speed =
        (range.end().to_f64() - range.start().to_f64()) / f64::from(ui.available_width().max(1.));
    setting_row(ui, RichText::new(tr(label)), 58., |ui| {
        ui.add_sized(
            [58., ui.spacing().interact_size.y],
            egui::DragValue::new(value)
                .speed(speed)
                .clamp_range(range.clone())
                .max_decimals(if Num::INTEGRAL { 0 } else { 3 }),
        )
    });
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = ui.available_width();
        ui.add(egui::Slider::new(value, range).show_value(false))
            .on_hover_text(tr(label));
    });
}

pub(super) fn video_summary(ui: &mut Ui, s: &VideoSettings, song_end: Option<f64>) {
    let (duration, size) = if let Ok(plan) = s.plan(song_end.unwrap_or(s.end)) {
        let duration = plan.duration();
        let tenths = (duration * 10.).round() as u64;
        let size = duration
            * (f64::from(s.bitrate_mbps) / 8.
                + if s.audio {
                    f64::from(s.audio_bitrate_kbps) / 8000.
                } else {
                    0.
                });
        let size = if size >= 1000. {
            fmt("{0} GB", &[format!("{:.2}", size / 1000.)])
        } else {
            fmt("{0} MB", &[format!("{size:.1}")])
        };
        (
            format!("{}:{:02}.{}", tenths / 600, (tenths / 10) % 60, tenths % 10),
            size,
        )
    } else {
        ("—".into(), "—".into())
    };
    ui.horizontal(|ui| {
        ui.style_mut().wrap = Some(false);
        for (label, value) in [("Duration", duration), ("Estimated size", size)] {
            ui.vertical(|ui| {
                ui.small(tr(label));
                ui.label(value);
            });
        }
    });
}
