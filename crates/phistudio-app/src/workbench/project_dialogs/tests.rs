use super::*;
#[test]
fn create_chart_requires_both_media_selections() {
    let root = tempfile::tempdir().unwrap();
    let mut draft = NewChart::default();
    assert!(!draft.ready());
    draft.audio = Some(MediaFile::new(
        root.path().join("audio.wav"),
        "audio.wav".into(),
        false,
    ));
    assert!(!draft.ready());
    draft.illustration = Some(MediaFile::new(
        root.path().join("art.png"),
        "art.png".into(),
        false,
    ));
    assert!(draft.ready());
    draft.name.clear();
    assert!(!draft.ready());
}

#[test]
fn confirmation_actions_remain_visible_on_short_screens_with_long_project_names() {
    let mut app = Workbench::new(ChartDocument::empty("Dialogs", 120.).unwrap(), None);
    app.show_projects = true;
    for language in phistudio_core::Language::ALL {
        app.options.language = language;
        let _scope = crate::i18n::Scope::enter(language);
        for deleting in [false, true] {
            app.files.new_chart = (!deleting).then(NewChart::default);
            app.files.delete_project =
                deleting.then(|| ("project".into(), "Long name ".repeat(60)));
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::fonts::definitions());
            let label = crate::i18n::tr(if deleting { "Delete" } else { "Create chart" });
            for height in [335., 185., 335.] {
                let viewport =
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600., height));
                let draw = |app: &mut Workbench| {
                    crate::gui::run_headless(
                        ctx.clone(),
                        egui::RawInput {
                            screen_rect: Some(viewport),
                            ..Default::default()
                        },
                        |ctx| app.ui(ctx, false),
                    )
                };
                for _ in 0..4 {
                    draw(&mut app);
                }
                let output = draw(&mut app);
                assert!(
                    output.shapes.iter().any(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == label => {
                            let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                            rect.center().y > height * 0.5
                                && s.clip_rect.intersect(viewport).contains_rect(rect)
                        }
                        _ => false,
                    }),
                    "{language:?} at {height}pt: {label}"
                );
            }
        }
    }
}

#[test]
fn multiplayer_and_plugins_share_the_project_header() {
    let mut app = Workbench::new(ChartDocument::empty("Header", 120.).unwrap(), None);
    app.show_projects = true;
    app.files.project_search = "probe".into();
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    for language in phistudio_core::Language::ALL {
        app.options.language = language;
        let _scope = crate::i18n::Scope::enter(language);
        for width in [375., 568., 873.] {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 320.));
            let output = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| app.ui(ctx, false),
            );
            let label = |key| {
                let name = crate::i18n::tr(key);
                output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == name => {
                            let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                            assert!(
                                s.clip_rect.intersect(screen).contains_rect(rect),
                                "{language:?} {width} {key} {rect:?}"
                            );
                            Some(rect)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{language:?} {width} {key}"))
            };
            let join = label("Multiplayer");
            let plugins = label("Plugins");
            assert!(
                join.right() < plugins.left() && (join.center().y - plugins.center().y).abs() < 1.
            );
        }
    }
}
