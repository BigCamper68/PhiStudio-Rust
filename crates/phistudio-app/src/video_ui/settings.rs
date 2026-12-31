use super::*;
use crate::{form::Form, numeric::Value, theme};
use egui::{RichText, Ui};

pub(super) fn video_settings(ui: &mut Ui, state: &mut VideoState) -> bool {
    let form = Form::aligned(ui, (ui.available_width() * 0.33).clamp(110., 166.), 196.);
    form.text(ui, "Filename", &mut state.name);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    form.text(ui, "Output path", &mut state.destination);

    let s = &mut state.settings;
    video_picture(ui, &form, s);
    video_range(ui, &form, s);
    video_appearance(ui, &form, s, &mut state.combo_label);
    video_audio(ui, &form, s);
    ui.push_id("opening", |ui| {
        super::presentation::opening(ui, &form, &mut s.presentation.opening)
    });
    ui.push_id("results", |ui| {
        super::presentation::results(ui, &form, &mut s.presentation.results)
    })
    .inner
}

fn heading(ui: &mut Ui, label: &str) {
    ui.separator();
    ui.colored_label(theme::accent(), RichText::new(tr(label)).strong());
}

fn video_picture(ui: &mut Ui, form: &Form, s: &mut VideoSettings) {
    heading(ui, "Video");
    form.field(ui, "Resolution", |ui| {
        TouchCombo::from_id_salt("mp4-resolution")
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
    });
    form.field(ui, "Width", |ui| {
        ui.add(Value::field(&mut s.width).range(64..=4096).speed(2.))
    });
    form.field(ui, "Height", |ui| {
        ui.add(Value::field(&mut s.height).range(64..=4096).speed(2.))
    });
    form.field(ui, "FPS", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let w = (ui.available_width() - 10.) / 6.;
            ui.spacing_mut().button_padding.x = 2.;
            for fps in [24, 25, 30, 50, 60, 120] {
                if ui
                    .add_sized(
                        [w, 32.],
                        egui::Button::selectable(s.fps == fps, fps.to_string()),
                    )
                    .clicked()
                {
                    s.fps = fps;
                }
            }
        })
    });
    form.slider(ui, "Video bitrate (Mbps)", &mut s.bitrate_mbps, 1..=100);
    ui.small(tr("H.264 video. Available resolution and FPS depend on the device encoder. Custom dimensions must be even."));
}

fn video_range(ui: &mut Ui, form: &Form, s: &mut VideoSettings) {
    ui.separator();
    form.field(ui, "Time range", |ui| {
        theme::checkbox(ui, &mut s.whole_song, tr("Whole song"))
    });
    if !s.whole_song {
        for (label, value) in [
            ("Start (seconds)", &mut s.start),
            ("End (seconds)", &mut s.end),
        ] {
            form.field(ui, label, |ui| {
                ui.add(Value::field(value).speed(0.1).range(0. ..=7200.))
            });
        }
    }
}

fn video_appearance(
    ui: &mut Ui,
    form: &Form,
    s: &mut VideoSettings,
    combo: &mut phistudio_core::ComboLabel,
) {
    heading(ui, "Appearance");
    theme::checkbox(ui, &mut s.shaders, tr("Chart shaders"));
    theme::checkbox(ui, &mut s.particles, tr("Hit effects"));
    theme::checkbox(ui, &mut s.hud, tr("HUD"));
    ui.add_enabled_ui(s.hud, |ui| {
        form.field(ui, "HUD style", |ui| {
            crate::settings_ui::hud_style_combo(ui, &mut s.hud_style, ui.available_width());
        });
        crate::settings_ui::combo_label_field(ui, form, combo);
    });
    ui.small(tr("Uses the current skin, aspect ratio, note scale and background settings. Export runs at normal speed."));
}

fn video_audio(ui: &mut Ui, form: &Form, s: &mut VideoSettings) {
    ui.separator();
    ui.horizontal(|ui| {
        theme::checkbox(ui, &mut s.audio, RichText::new(tr("Audio")).strong())
            .on_hover_text(tr("Include audio"));
        ui.small(tr("AAC · 48 kHz · Stereo"));
    });
    if s.audio {
        form.slider(ui, "Music volume", &mut s.music, 0. ..=1.);
        form.slider(ui, "Hitsound volume", &mut s.hitsounds, 0. ..=1.);
        form.slider(
            ui,
            "Audio bitrate (kbps)",
            &mut s.audio_bitrate_kbps,
            64..=320,
        );
    }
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
    ui.columns(2, |cols| {
        for (ui, (label, value)) in cols
            .iter_mut()
            .zip([("Duration", duration), ("Estimated size", size)])
        {
            ui.spacing_mut().item_spacing.y = 1.;
            ui.add(
                egui::Label::new(RichText::new(tr(label)).small().color(theme::caption()))
                    .truncate(),
            );
            ui.label(RichText::new(value).monospace().color(theme::accent()));
        }
    });
}
