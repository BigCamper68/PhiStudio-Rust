use super::*;
#[test]
fn rgba_rows_and_unicode_names_are_preserved() {
    let mut data = (0..24).collect::<Vec<u8>>();
    crate::video_encoder::flip_rows(&mut data, 2, 3);
    assert_eq!(
        data,
        [
            16, 17, 18, 19, 20, 21, 22, 23, 8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6, 7
        ]
    );
    assert_eq!(
        movie_name(&"曲".repeat(120)),
        format!("{}.mp4", "曲".repeat(83))
    );
    assert_eq!(movie_name("Chart.MP4"), "Chart.mp4");
    assert_eq!(movie_name(" ../测试:曲目.mp4 "), "..测试曲目.mp4");
}

#[test]
fn export_keeps_the_summary_and_actions_visible_with_scrollable_settings() {
    use egui::{Context, Pos2, Rect, Shape, vec2};
    use phistudio_core::{ChartDocument, Language};

    for (size, compact) in [
        (vec2(960., 760.), false),
        (vec2(310., 440.), true),
        (vec2(440., 220.), true),
    ] {
        for language in Language::ALL {
            let mut app = Workbench::new(ChartDocument::empty("Video layout", 120.).unwrap(), None);
            app.transport.music_duration = Some(60.);
            app.open_video();
            let presentation = &mut app.video.settings.presentation;
            presentation.opening.enabled = true;
            presentation.results.enabled = true;
            presentation.results.show_challenge = true;
            presentation.results.show_collection = true;
            let _scope = crate::i18n::Scope::enter(language);
            let ctx = Context::default();
            ctx.set_global_style(crate::theme::style());
            ctx.set_fonts(crate::fonts::definitions());
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let mut draw = |events| {
                crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        crate::scroll::begin_frame(ctx);
                        app.video_window(ctx);
                    },
                )
            };
            for _ in 0..4 {
                draw(vec![]);
            }
            let output = draw(vec![]);
            let window = crate::window::visible_rect(&ctx, egui::Id::unique("Export MP4")).unwrap();
            assert!(
                screen.expand(1.).contains_rect(window),
                "{language:?} {size:?}: {window:?}"
            );
            let position = |output: &egui::FullOutput, caption| {
                let caption = tr(caption);
                output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Text(text) if text.galley.job.text == caption => {
                            let point = text.pos + text.galley.size() * 0.5;
                            s.clip_rect
                                .intersect(window)
                                .contains(point)
                                .then_some(point)
                        }
                        _ => None,
                    })
                    .max_by(|a, b| a.y.total_cmp(&b.y))
            };
            let summary = position(&output, "Duration").expect("visible duration");
            let estimate = position(&output, "Estimated size").expect("visible estimate");
            let export = position(&output, "Export MP4").expect("visible export action");
            let cancel = position(&output, "Cancel").expect("visible cancel action");
            assert!(export.y > window.center().y);
            assert!(estimate.x > summary.x && export.x > cancel.x);
            if compact {
                assert!(summary.y < export.y);
                let anchor = window.left_top() + vec2(window.width() / 2., 58.);
                let zone = crate::scroll::at(&ctx, anchor).expect("scrollable export settings");
                let expected = [
                    "HUD style",
                    "Combo label",
                    "Audio",
                    "Opening animation",
                    "Loading tip",
                    "Result music",
                    "Result avatar",
                    "Collection content",
                ];
                let mut reached = expected.map(|_| false);
                for _ in 0..60 {
                    crate::scroll::move_by(&ctx, zone, -36.);
                    let output = draw(vec![]);
                    assert_eq!(position(&output, "Export MP4"), Some(export));
                    for (label, found) in expected.iter().zip(&mut reached) {
                        *found |= position(&output, label).is_some();
                    }
                    if reached.iter().all(|found| *found) {
                        break;
                    }
                }
                for (label, found) in expected.iter().zip(reached) {
                    assert!(
                        found,
                        "{label} cannot be reached at {size:?} in {language:?}"
                    );
                }
            } else {
                let video = position(&output, "Video").unwrap();
                let appearance = position(&output, "Appearance").unwrap();
                let hud_style = position(&output, "HUD style").unwrap();
                let range = position(&output, "Time range").unwrap();
                let shaders = position(&output, "Chart shaders").unwrap();
                let effects = position(&output, "Hit effects").unwrap();
                let hud = position(&output, "HUD").unwrap();
                let combo = position(&output, "Combo label").unwrap();
                assert!(shaders.y < effects.y && effects.y < hud.y && hud.y < hud_style.y);
                assert!(video.y < range.y && range.y < appearance.y);
                assert!(window.width() < 600.);
                assert!(range.y - video.y < 280.);
                assert!(appearance.y - range.y < 152.);
                assert!(hud_style.y > appearance.y && hud_style.y < combo.y);
            }
            for pressed in [true, false] {
                draw(vec![
                    egui::Event::PointerMoved(export),
                    egui::Event::PointerButton {
                        pos: export,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
            assert!(app.video.start);
        }
    }
}
