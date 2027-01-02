//! Check the contents of the actual workbench, including glyph layout and controls.
use crate::workbench::Workbench;
use egui::{Context, Event, FullOutput, Pos2, Rect, Shape, Vec2, pos2, vec2};
use phistudio_core::{ChartDocument, EventId, EventType, Language, ProjectLibrary, ProjectSummary};

fn draw(app: &mut Workbench, ctx: &Context, size: Vec2, events: Vec<Event>) -> FullOutput {
    crate::gui::run_headless(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ctx| app.ui(ctx, false),
    )
}

pub(crate) fn lock_center(app: &Workbench) -> Option<Pos2> {
    note_header_rect(app, "lock").map(|rect| rect.center())
}

fn note_header_rect(app: &Workbench, key: &str) -> Option<Rect> {
    let id = format!("editor.timeline.notes.{key}");
    let [x, y, w, h] = app
        .plugins
        .composition
        .frame
        .nodes
        .iter()
        .find(|node| node.id == id)?
        .rect;
    Some(Rect::from_min_size(pos2(x, y), vec2(w, h)))
}

fn context() -> Context {
    let ctx = Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    ctx.set_global_style(crate::theme::style());
    ctx
}
fn texts(output: &FullOutput) -> impl Iterator<Item = (&Rect, &egui::epaint::TextShape)> {
    output.shapes.iter().filter_map(|s| {
        if let Shape::Text(t) = &s.shape {
            Some((&s.clip_rect, t))
        } else {
            None
        }
    })
}
fn button(output: &FullOutput, caption: &str) -> Rect {
    let (_, text) = texts(output)
        .find(|(_, t)| t.galley.job.text == caption)
        .unwrap_or_else(|| panic!("Missing {caption}"));
    let center = text.pos + text.galley.size() * 0.5;
    output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Rect(r)
                if r.rect.contains(center)
                    && (r.fill == crate::theme::raised()
                        || r.fill == crate::theme::text()
                        || r.fill
                            == crate::theme::blend(
                                crate::theme::raised(),
                                crate::theme::flick(),
                                0.04,
                            )) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap_or_else(|| panic!("No button behind {caption}"))
}
fn panel(ctx: &Context) -> Rect {
    egui::containers::panel::PanelState::load(
        ctx,
        egui::ViewportId::ROOT.root_ui_id().with("context"),
    )
    .unwrap()
    .outer_rect
}
fn width(ctx: &Context, size: Vec2, width: f32) {
    ctx.data_mut(|d| {
        d.insert_persisted(
            egui::ViewportId::ROOT.root_ui_id().with("context"),
            egui::containers::panel::PanelState {
                outer_rect: Rect::from_min_size(
                    pos2(size.x - width, 48.),
                    vec2(width, size.y - 112.),
                ),
            },
        )
    });
}
fn scroll(ctx: &Context, pane: Rect, y: f32) {
    let zone = crate::scroll::at(ctx, pane.center()).expect("Inspector scroll zone");
    let mut state = crate::scroll::Position::load(ctx, zone.id).unwrap();
    state.offset.y = y.min(zone.max_offset);
    state.store(ctx, zone.id);
}

#[test]
fn docked_event_labels_remain_readable_in_all_languages_scales_and_widths() {
    for language in Language::ALL {
        let mut app = Workbench::new(
            ChartDocument::from_value(
                serde_json::from_str(include_str!(
                    "../../../assets/charts/phistudio-demo.rpe.json"
                ))
                .unwrap(),
            )
            .unwrap(),
            None,
        );
        app.options.language = language;
        for scale in [0.75, 0.9, 1., 1.1, 1.25, 1.5] {
            let size = vec2(2048. / 2.75 / scale, 920. / 2.75 / scale);
            let ctx = context();
            for w in [190., 260., 350., 400.] {
                width(&ctx, size, w);
                app.select_event(Some(EventId {
                    line: 0,
                    layer: 0,
                    kind: EventType::MoveX,
                    index: 0,
                }));
                for _ in 0..4 {
                    draw(&mut app, &ctx, size, vec![]);
                }
                let pane = panel(&ctx);
                let mut checked = 0;
                for offset in [Some(0.), Some(100.), Some(200.), Some(350.)] {
                    if let Some(y) = offset {
                        scroll(&ctx, pane, y);
                    }
                    let output = draw(&mut app, &ctx, size, vec![]);
                    let _scope = crate::i18n::Scope::enter(language);
                    let labels = [
                        "Start beat",
                        "End beat",
                        "Start value",
                        "End value",
                        "Constant value",
                        "Easing",
                        "Bezier",
                        "Easing left",
                        "Easing right",
                        "Link group",
                    ]
                    .map(crate::i18n::tr);
                    for (clip, t) in
                        texts(&output).filter(|(_, t)| labels.contains(&t.galley.job.text))
                    {
                        checked += 1;
                        assert!(
                            t.galley.rows.len() <= 2,
                            "{language:?}/{scale}/{w}: fragmented {:?}, {} rows",
                            t.galley.job.text,
                            t.galley.rows.len()
                        );
                        assert!(!t.galley.job.justify, "Justified field label");
                        assert!(
                            t.pos.x >= clip.left() - 0.5
                                && t.pos.x + t.galley.size().x <= clip.right() + 0.5,
                            "{language:?}/{scale}/{w}: clipped label {:?}",
                            t.galley.job.text
                        );
                    }
                }
                assert!(
                    checked >= 2,
                    "No real property labels checked: {language:?}/{scale}/{w}"
                );
            }
        }
    }
}

#[test]
fn sidebar_buttons_have_room_to_paint_their_full_strokes() {
    let size = vec2(900., 820.);
    for (w, density) in [(190., 1.), (260., 1.25), (350., 2.75)] {
        let mut app = Workbench::new(ChartDocument::empty("Sidebar borders", 120.).unwrap(), None);
        let ctx = context();
        ctx.set_pixels_per_point(density);
        width(&ctx, size, w);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let output = draw(&mut app, &ctx, size, vec![]);
        let row = button(&output, "Line properties");
        for name in ["All line groups", "All line states"] {
            let (_, caption) = texts(&output)
                .find(|(_, t)| t.galley.job.text == name)
                .unwrap();
            let center = caption.pos + caption.galley.size() * 0.5;
            let field = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Rect(r)
                        if r.rect.contains(center)
                            && r.fill == crate::theme::field()
                            && r.stroke.width > 0. =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .min_by(|a, b| a.area().total_cmp(&b.area()))
                .expect("Outlined choice field");
            assert!(
                (field.left() - row.left()).abs() < 1.,
                "{name} {field:?} {row:?}"
            );
            assert!(
                (field.right() - row.right()).abs() < 1.,
                "{name} {field:?} {row:?}"
            );
        }
        for caption in ["▣", "↗", "♪", "+", "Line properties", "Line monitor", "BPM"] {
            let rect = button(&output, caption);
            let (clip, stroke) = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Rect(r) if r.rect == rect && r.stroke.width > 0. => {
                        Some((s.clip_rect, r.stroke.width))
                    }
                    _ => None,
                })
                .unwrap();
            // The stroke is centered on the edge, with half a pixel of antialiasing.
            let painted = rect.expand(stroke * 0.5 + 0.5 / ctx.pixels_per_point());
            assert!(
                clip.contains_rect(painted),
                "{caption} at {w}/{density}: {clip:?} clips {painted:?}"
            );
        }
    }
}

#[test]
fn sidebar_preview_fits_both_dimensions_and_the_add_line_button_remains_visible() {
    for language in Language::ALL {
        let mut app = Workbench::new(ChartDocument::empty("Sidebar", 120.).unwrap(), None);
        app.options.language = language;
        for scale in [0.75, 0.9, 1., 1.1, 1.25, 1.5] {
            let size = vec2(2048. / 2.75 / scale, 920. / 2.75 / scale);
            let ctx = context();
            for w in [190., 350., 400.] {
                width(&ctx, size, w);
                for _ in 0..4 {
                    draw(&mut app, &ctx, size, vec![]);
                }
                let pane = panel(&ctx);
                scroll(&ctx, pane, 0.);
                let output = draw(&mut app, &ctx, size, vec![]);
                let preview_buttons = ["▣", "↗", "♪"].map(|label| button(&output, label));
                for rect in preview_buttons {
                    assert!(
                        (rect.width() - 25.5).abs() <= 0.5 && (rect.height() - 24.).abs() <= 0.5,
                        "{rect:?}"
                    );
                    assert!((rect.center().y - preview_buttons[0].center().y).abs() < 0.5);
                    assert!(pane.contains_rect(rect));
                }
                let gutter = ctx.global_style().spacing.scroll.bar_width
                    + ctx.global_style().spacing.scroll.bar_inner_margin
                    + ctx.global_style().spacing.scroll.bar_outer_margin;
                let column = pane.width() - 16. - gutter;
                let available_height = pane.bottom() - 8. - app.preview.rect.top();
                assert!(
                    (app.preview.rect.center().x - (pane.left() + 8. + column * 0.5)).abs() < 1.
                );
                assert!(
                    (app.preview.rect.width() - column).abs() < 1.
                        || (app.preview.rect.height() - available_height).abs() < 2.,
                    "{language:?}/{scale}/{w}: unused Preview space"
                );
                assert!(pane.contains_rect(app.preview.rect));
                assert!(
                    (app.preview.rect.height() * app.preview_aspect() - app.preview.rect.width())
                        .abs()
                        < 1.
                );
                scroll(&ctx, pane, app.preview.rect.height() + 50.);
                let output = draw(&mut app, &ctx, size, vec![]);
                let add = button(&output, "+");
                assert!(
                    (add.right() - (pane.right() - 8. - gutter)).abs() < 1.,
                    "{language:?}/{scale}/{w}: + does not fit beside selector: {add:?}"
                );
                assert!((add.width() - add.height()).abs() < 0.5 && add.width() >= 31.);
                let (clip, t) = texts(&output)
                    .find(|(_, t)| t.galley.job.text == "+")
                    .unwrap();
                assert!(clip.contains(t.pos + t.galley.size() * 0.5));
                let zone = crate::scroll::at(&ctx, pane.center()).unwrap();
                assert_eq!(
                    crate::scroll::Position::load(&ctx, zone.id)
                        .unwrap()
                        .offset
                        .x,
                    0.
                );
            }
        }
    }
}

#[test]
fn sidebar_actions_are_single_rows_and_open_docked_defaults_at_minimum_width() {
    let size = vec2(400., 800.);
    for language in Language::ALL {
        let mut app = Workbench::new(ChartDocument::empty("Sidebar actions", 120.).unwrap(), None);
        app.options.language = language;
        let ctx = context();
        let _scope = crate::i18n::Scope::enter(language);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let output = draw(&mut app, &ctx, size, vec![]);
        let pane = panel(&ctx);
        let labels = [
            "Line properties",
            "Line monitor",
            "BPM",
            "Groups",
            "Controls",
            "New note defaults",
            "New line defaults",
        ];
        let mut previous = f32::NEG_INFINITY;
        for key in labels {
            let label = crate::i18n::tr(key);
            let (clip, text) = texts(&output)
                .find(|(clip, text)| {
                    text.galley.job.text == label
                        && pane.contains(text.pos)
                        && clip.contains(text.pos + text.galley.size() * 0.5)
                })
                .unwrap_or_else(|| panic!("Missing {label} in {language:?}"));
            assert_eq!(text.galley.rows.len(), 1, "{label}");
            assert!(text.pos.y > previous);
            assert!(clip.contains_rect(Rect::from_min_size(text.pos, text.galley.size())));
            previous = text.pos.y;
        }
        for (label, kind) in [
            ("New note defaults", crate::workbench::Panel::Notes),
            ("New line defaults", crate::workbench::Panel::Lines),
        ] {
            let point = button(&output, &crate::i18n::tr(label)).center();
            for pressed in [true, false] {
                draw(
                    &mut app,
                    &ctx,
                    size,
                    vec![
                        Event::PointerMoved(point),
                        Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            assert_eq!(app.windows.dock.current(), Some(kind));
            assert!(app.panel_back());
            draw(&mut app, &ctx, size, vec![]);
        }
    }
}

#[test]
fn projects_actions_separator_and_rows_share_both_edges_with_scrollbar_outside() {
    for language in Language::ALL {
        let mut app = Workbench::new(ChartDocument::empty("Projects", 120.).unwrap(), None);
        app.options.language = language;
        app.show_projects = true;
        app.file = Some("unused/chart.json".into());
        app.library = Some(ProjectLibrary {
            projects: (0..8)
                .map(|i| ProjectSummary {
                    workspace: format!("unused/{i}").into(),
                    name: format!("Project {i}"),
                    source_name: "Chart.pez".into(),
                    notes: 1000,
                    events: Some(42),
                    edit_time_ms: 65_000,
                    last_opened_ms: 0,
                    cover: None,
                })
                .collect(),
            issues: vec![],
        });
        for scale in [0.75, 0.9, 1., 1.1, 1.25, 1.5] {
            let size = vec2(2048. / 2.75 / scale, 920. / 2.75 / scale);
            let ctx = context();
            for _ in 0..4 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let output = draw(&mut app, &ctx, size, vec![]);
            let _scope = crate::i18n::Scope::enter(language);
            let create = button(&output, &crate::i18n::tr("+ Create chart"));
            let export = button(
                &output,
                &crate::i18n::tr(
                    if texts(&output)
                        .any(|(_, t)| t.galley.job.text == crate::i18n::tr("Export project…"))
                    {
                        "Export project…"
                    } else {
                        "Export…"
                    },
                ),
            );
            let row_end = button(
                &output,
                &crate::i18n::tr(if size.x - 49. < 960. {
                    "More…"
                } else {
                    "Delete"
                }),
            );
            let line = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::LineSegment { points: p, .. }
                        if (p[0].y - p[1].y).abs() < 0.1
                            && (p[1].x - p[0].x).abs() > size.x * 0.6
                            && p[0].y > export.bottom()
                            && p[0].y < row_end.top() =>
                    {
                        Some(Rect::from_two_pos(p[0], p[1]))
                    }
                    _ => None,
                })
                .expect("Project separator");
            assert!(
                (create.left() - line.left()).abs() < 1.
                    && (row_end.right() - line.right()).abs() < 1.
                    && (export.right() - line.right()).abs() < 1.,
                "{language:?}/{scale}: actions {create:?}/{export:?}, line {line:?}, rows {row_end:?}"
            );
            assert!(
                row_end.top() < size.y - 32.,
                "No list viewport left at {language:?}/{scale}"
            );
            assert!(line.right() < size.x - 24., "Scrollbar gutter lost");
        }
    }
}

#[test]
fn compact_windows_menu_does_not_justify_playback_speed_letters() {
    for language in Language::ALL {
        for scale in [1.1, 1.25, 1.5] {
            let mut app = Workbench::new(ChartDocument::empty("Speed", 120.).unwrap(), None);
            app.options.language = language;
            let size = vec2(2048. / 2.75 / scale, 920. / 2.75 / scale);
            let ctx = context();
            for _ in 0..4 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let output = draw(&mut app, &ctx, size, vec![]);
            let _scope = crate::i18n::Scope::enter(language);
            let (_, t) = texts(&output)
                .find(|(_, t)| t.galley.job.text == crate::i18n::tr("Windows"))
                .unwrap();
            let at = t.pos + t.galley.size() * 0.5;
            let event = |pressed| Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            draw(
                &mut app,
                &ctx,
                size,
                vec![Event::PointerMoved(at), event(true)],
            );
            draw(&mut app, &ctx, size, vec![event(false)]);
            let output = draw(&mut app, &ctx, size, vec![]);
            let (_, t) = texts(&output)
                .find(|(_, t)| t.galley.job.text == crate::i18n::tr("Sidebar"))
                .unwrap();
            let zone = crate::scroll::at(&ctx, t.pos + t.galley.size() * 0.5).unwrap();
            let mut state = crate::scroll::Position::load(&ctx, zone.id).unwrap();
            state.offset.y = zone.max_offset;
            state.store(&ctx, zone.id);
            let output = draw(&mut app, &ctx, size, vec![]);
            let (_, t) = texts(&output)
                .find(|(_, t)| t.galley.job.text == crate::i18n::tr("Playback speed"))
                .expect("Playback speed caption after scrolling");
            assert!(
                !t.galley.job.justify && t.galley.job.halign == egui::Align::Min,
                "{language:?}/{scale}: spaced-out speed caption"
            );
        }
    }
}

#[test]
fn projects_keep_time_events_and_notes_visible_in_that_order_on_phones() {
    for language in Language::ALL {
        let mut app = Workbench::new(ChartDocument::empty("Projects", 120.).unwrap(), None);
        app.options.language = language;
        app.show_projects = true;
        app.library = Some(ProjectLibrary {
            projects: vec![ProjectSummary {
                workspace: "unused/project".into(),
                name: "Chart with a long title".into(),
                source_name: "A long imported project filename.pez".into(),
                notes: 1000,
                events: Some(42),
                edit_time_ms: 65_000,
                last_opened_ms: 0,
                cover: None,
            }],
            issues: vec![],
        });
        for width in [320., 360., 873.] {
            let size = vec2(width, 400.);
            let ctx = context();
            for _ in 0..4 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let output = draw(&mut app, &ctx, size, vec![]);
            let (clip, text) = texts(&output)
                .find(|(_, t)| t.galley.job.text.contains("1:05"))
                .unwrap();
            let label = &text.galley.job.text;
            assert!(label.find("1:05").unwrap() < label.find("42").unwrap());
            assert!(label.find("42").unwrap() < label.find("1000").unwrap());
            assert!(
                text.pos.x + text.galley.size().x <= clip.right() + 0.5,
                "{language:?}/{width}: clipped {label:?}"
            );
        }
    }
}

#[test]
fn edit_controls_keep_their_rows_when_the_sidebar_is_resized() {
    use crate::workbench::Panel;
    let size = vec2(873., 740.);
    for language in Language::ALL {
        let _scope = crate::i18n::Scope::enter(language);
        let mut app = Workbench::new(ChartDocument::empty("Edit", 120.).unwrap(), None);
        app.options.language = language;
        app.open_panel(Panel::Edit);
        let ctx = context();
        let mut baseline = None;
        for w in [190., 240., 320., 400., 190.] {
            width(&ctx, size, w);
            for _ in 0..2 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let out = draw(&mut app, &ctx, size, vec![]);
            let pane = panel(&ctx);
            let positions = [
                &["Copy"][..],
                &["Paste at cursor", "Paste"],
                &["Cut"],
                &["Duplicate", "Make copy"],
                &["Paste options"],
                &["Clipboard history"],
                &["Delete"],
            ]
            .map(|keys| {
                let (clip, text) = texts(&out)
                    .find(|(_, t)| {
                        pane.contains(t.pos)
                            && keys
                                .iter()
                                .any(|key| t.galley.job.text == crate::i18n::tr(key))
                    })
                    .unwrap_or_else(|| panic!("Missing {keys:?} at {w} in {language:?}"));
                assert_eq!(text.galley.rows.len(), 1);
                assert!(pane.contains_rect(*clip));
                assert!(clip.height() >= 36.);
                clip.center().y
            });
            assert_eq!(positions[2], positions[3]);
            assert_eq!(
                *baseline.get_or_insert(positions),
                positions,
                "{language:?} at {w}"
            );
        }
    }
}

fn tap_label(app: &mut Workbench, ctx: &Context, size: Vec2, label: &str) {
    for _ in 0..4 {
        draw(app, ctx, size, vec![]);
    }
    let output = draw(app, ctx, size, vec![]);
    let point = texts(&output)
        .find_map(|(clip, text)| {
            let center = text.pos + text.galley.size() * 0.5;
            (text.galley.job.text == label && clip.contains(center)).then_some(center)
        })
        .unwrap_or_else(|| panic!("Missing {label}"));
    for pressed in [true, false] {
        draw(
            app,
            ctx,
            size,
            vec![
                Event::PointerMoved(point),
                Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn opening_grid_settings_dismisses_the_windows_menu() {
    let mut app = Workbench::new(ChartDocument::empty("Grid menu", 120.).unwrap(), None);
    let ctx = context();
    let size = vec2(1194., 834.);
    tap_label(&mut app, &ctx, size, "Windows");
    tap_label(&mut app, &ctx, size, "Grid settings");
    assert!(app.windows.grid);
    for _ in 0..3 {
        draw(&mut app, &ctx, size, vec![]);
    }
    let output = draw(&mut app, &ctx, size, vec![]);
    assert!(texts(&output).any(|(_, t)| t.galley.job.text == "Vertical grid lines"));
    assert!(!texts(&output).any(|(_, t)| t.galley.job.text == "Grid settings"));
    assert!(output.shapes.iter().any(|s| matches!(&s.shape, Shape::Rect(r)
        if r.rect.height() == 16. && r.rect.width() > 180. && r.fill == crate::theme::raised()
    )), "Grid zoom should use the wide rail");
}

#[test]
fn narrow_spanish_preview_keeps_the_title_and_full_width_action() {
    let mut app = Workbench::new(ChartDocument::empty("Preview", 120.).unwrap(), None);
    app.options.language = Language::Spanish;
    let _scope = crate::i18n::Scope::enter(Language::Spanish);
    for size in [vec2(873., 393.), vec2(393., 873.)] {
        let ctx = context();
        width(&ctx, size, 190.);
        for (behind, workspace) in [(false, true), (true, true), (true, false)] {
            app.options.preview_behind_grid = behind;
            app.options.preview_in_workspace = workspace;
            for _ in 0..4 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let output = draw(&mut app, &ctx, size, vec![]);
            let pane = panel(&ctx);
            let (_, title) = texts(&output)
                .find(|(_, t)| t.galley.job.text == "VISTA PREVIA")
                .unwrap();
            let rect = Rect::from_min_size(title.pos, title.galley.size());
            assert!(pane.contains_rect(rect), "{pane:?} {rect:?}");
            assert!(!rect.intersects(button(&output, "▣")));
            if behind {
                let labels = if workspace {
                    ["Open Preview in workspace", "In workspace"]
                } else {
                    ["Fullscreen Preview ↗", "Fullscreen ↗"]
                }
                .map(crate::i18n::tr);
                let (_, caption) = texts(&output)
                    .find(|(_, t)| labels.contains(&t.galley.job.text))
                    .unwrap();
                assert_eq!(caption.galley.rows.len(), 1);
                let action = button(&output, &caption.galley.job.text);
                assert!(action.width() >= pane.width() - 30.);
                assert!(
                    action.contains_rect(Rect::from_min_size(caption.pos, caption.galley.size()))
                );
            }
        }
    }
}

#[test]
fn edit_panel_detaches_and_redocks_without_changing_the_chart() {
    use crate::workbench::Panel;
    let mut app = Workbench::new(ChartDocument::empty("Docking", 120.).unwrap(), None);
    let original = app.editor.document().as_json().clone();
    app.open_panel(Panel::Edit);
    let size = vec2(873., 393.);
    let ctx = context();
    let tap = |app: &mut Workbench, label: &str| tap_label(app, &ctx, size, label);
    tap(&mut app, "↗");
    assert!(app.windows.edit);
    assert_eq!(app.windows.dock.current(), None);
    tap(&mut app, "Dock in sidebar");
    assert!(!app.windows.edit);
    assert_eq!(app.windows.dock.current(), Some(Panel::Edit));
    assert_eq!(app.editor.document().as_json(), &original);
    assert!(!app.editor.can_undo());
}

#[test]
fn storyboard_tools_share_one_scroll_area_from_header_to_clone() {
    for size in [vec2(873., 393.), vec2(1194., 834.)] {
        for floating in [false, true] {
            let mut app = Workbench::new(ChartDocument::empty("Storyboard", 120.).unwrap(), None);
            app.advanced.right_mode = crate::advanced_ui::RightMode::Storyboard;
            app.tools.scope = crate::toolkit::Scope::Events;
            if floating {
                app.tools.show = true;
            } else {
                app.open_panel(crate::workbench::Panel::Tools);
            }
            let ctx = context();
            let render = |app: &mut Workbench| {
                for _ in 0..4 {
                    draw(app, &ctx, size, vec![]);
                }
                draw(app, &ctx, size, vec![])
            };
            let visible = |output: &FullOutput, label: &str| {
                texts(output)
                    .find_map(|(clip, text)| {
                        let center = text.pos + text.galley.size() * 0.5;
                        (text.galley.job.text == label && clip.contains(center)).then_some(center)
                    })
                    .unwrap_or_else(|| panic!("Missing {label} at {size:?}, floating={floating}"))
            };
            let top = visible(&render(&mut app), "Storyboard tools");
            let zone = crate::scroll::at(&ctx, top).unwrap();
            assert!(crate::scroll::move_by(&ctx, zone, -zone.max_offset));
            let bottom = visible(&render(&mut app), "Apply clone / move");
            assert_eq!(crate::scroll::at(&ctx, bottom).unwrap().id, zone.id);
            assert_eq!(
                crate::scroll::Position::load(&ctx, zone.id)
                    .unwrap()
                    .offset
                    .y,
                zone.max_offset
            );
        }
    }
}

#[test]
fn narrow_easing_picker_keeps_the_curve_and_label_tappable() {
    use crate::scroll::TouchCombo;
    let ctx = context();
    let mut easing = 1;
    let mut frame = |events| {
        crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(393., 873.))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::Area::new(egui::Id::unique("picker"))
                    .fixed_pos(pos2(260., 20.))
                    .show(ctx, |ui| {
                        TouchCombo::from_id_salt("ease")
                            .width(120.)
                            .selected_text("Linear")
                            .touch_show_list(ui, crate::authoring_ui::EASING_LIST_WIDTH, |ui| {
                                crate::authoring_ui::easing_options(ui, &mut easing, true);
                            });
                    });
            },
        )
    };
    for _ in 0..5 {
        frame(vec![]);
    }
    let output = frame(vec![]);
    let (_, button) = texts(&output)
        .find(|(_, t)| t.galley.job.text == "Linear")
        .unwrap();
    let pos = button.pos + button.galley.size() * 0.5;
    for pressed in [true, false] {
        frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    for _ in 0..3 {
        frame(vec![]);
    }
    let output = frame(vec![]);
    let (clip, label) = texts(&output)
        .find(|(_, t)| t.galley.job.text == "4 · Out Quad")
        .unwrap();
    let rect = Rect::from_min_size(label.pos, label.galley.size());
    assert_eq!(label.galley.rows.len(), 1);
    assert!(clip.contains_rect(rect), "{clip:?} {rect:?}");
    let point = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Path(p)
                if p.points.len() > 20 && (p.points[0].y - rect.center().y).abs() < 12. =>
            {
                Some(p.points[p.points.len() / 2])
            }
            _ => None,
        })
        .unwrap();
    let mut router = crate::touch::TouchRouter::default();
    for phase in [egui::TouchPhase::Start, egui::TouchPhase::End] {
        let time = ctx.input(|i| i.time) + 0.02;
        let (events, canceled) = router.event_with_context(&ctx, phase, 1, point, time);
        assert!(!canceled);
        frame(events);
    }
    assert_eq!(easing, 4);
}

#[test]
fn motion_modes_share_one_row_in_every_language_at_phone_widths() {
    let mut app = Workbench::new(ChartDocument::empty("Motion", 120.).unwrap(), None);
    app.tools.page = crate::toolkit::Page::Motion;
    app.open_panel(crate::workbench::Panel::Tools);
    let ctx = context();
    for language in Language::ALL {
        app.options.language = language;
        let _scope = crate::i18n::Scope::enter(language);
        for size in [vec2(873., 393.), vec2(393., 873.)] {
            width(&ctx, size, 190.);
            for _ in 0..4 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let output = draw(&mut app, &ctx, size, vec![]);
            let [left, right] =
                [("Trajectory", "Path"), ("Note Tracing", "Trace")].map(|(key, short)| {
                    let title = crate::i18n::tr(key);
                    let compact = crate::i18n::tr(short);
                    let (clip, t) = texts(&output)
                        .find(|(_, t)| t.galley.job.text == title || t.galley.job.text == compact)
                        .unwrap_or_else(|| panic!("Missing {title}"));
                    assert!(
                        !t.galley.rows[0].glyphs.iter().any(|g| g.chr == '…'),
                        "{language:?} {title}"
                    );
                    let rect = Rect::from_min_size(t.pos, t.galley.size());
                    assert_eq!(t.galley.rows.len(), 1);
                    assert!(clip.contains_rect(rect), "{title} {clip:?} {rect:?}");
                    rect
                });
            assert!(left.right() < right.left());
            assert!((left.center().y - right.center().y).abs() < 1.);
        }
    }
}

#[test]
fn header_menus_are_compact_and_start_below_the_button() {
    let size = vec2(1280., 800.);
    for (title, first) in [("File", "Projects…"), ("Windows", "Sidebar")] {
        let ctx = context();
        let mut app = Workbench::new(ChartDocument::empty("Menus", 120.).unwrap(), None);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let id = format!("editor.menus.{}", title.to_lowercase());
        let [x, y, w, h] = app
            .plugins
            .composition
            .frame
            .nodes
            .iter()
            .find(|node| node.id == id)
            .unwrap()
            .rect;
        let anchor = Rect::from_min_size(pos2(x, y), vec2(w, h));
        assert!(anchor.height() >= 32.);
        tap_label(&mut app, &ctx, size, title);
        for _ in 0..3 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let output = draw(&mut app, &ctx, size, vec![]);
        let (clip, text) = texts(&output)
            .find(|(_, t)| t.galley.job.text == first)
            .unwrap_or_else(|| panic!("Missing {first}"));
        assert!(text.pos.y >= anchor.bottom() && text.pos.y < anchor.bottom() + 60.);
        assert!(
            clip.width() <= 170. && (clip.left() - anchor.left()).abs() < 14.,
            "{title}: {clip:?}, {anchor:?}"
        );
    }
}

#[test]
fn choice_lists_use_the_space_below_and_only_scroll_when_needed() {
    use crate::scroll::TouchCombo;
    let ctx = context();
    let style = ctx.global_style();
    assert!(style.visuals.window_shadow.blur > style.visuals.popup_shadow.blur);
    assert!(style.visuals.popup_shadow.blur > 0);
    for (index, (top, count)) in [(140., 2), (140., 40), (320., 40)].into_iter().enumerate() {
        let frame = |events| {
            let mut field = Rect::NOTHING;
            let mut item = Rect::NOTHING;
            let _ = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(720., 380.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    crate::scroll::begin_frame(ctx);
                    egui::Area::new(egui::Id::unique(("choices", index)))
                        .fixed_pos(pos2(280., top))
                        .default_size(vec2(160., 36.))
                        .show(ctx, |ui| {
                            field = TouchCombo::from_id_salt("choice")
                                .width(160.)
                                .selected_text("Pick")
                                .touch_show_ui(ui, |ui| {
                                    for i in 0..count {
                                        let row = ui.button(format!("Item {i}"));
                                        if i == 0 {
                                            item = row.rect;
                                        }
                                    }
                                })
                                .response
                                .rect;
                        });
                },
            );
            (field, item)
        };
        for _ in 0..3 {
            frame(vec![]);
        }
        let pos = frame(vec![]).0.center();
        for pressed in [true, false] {
            frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ]);
        }
        for _ in 0..3 {
            frame(vec![]);
        }
        let (button, first) = frame(vec![]);
        assert!(
            first.is_positive() && (first.left() - button.left()).abs() < 14.,
            "{button:?} {first:?}"
        );
        if top < 300. {
            assert!(
                (0. ..=14.).contains(&(first.top() - button.bottom())),
                "{button:?} {first:?}"
            );
        } else {
            assert!(first.bottom() <= button.top());
        }
        let zone = crate::scroll::at(&ctx, first.center());
        assert_eq!(zone.map(|z| z.axis), (count > 2).then_some(1));
        egui::Popup::close_all(&ctx);
    }
}

#[test]
fn scrolled_content_stays_inside_both_faded_edges() {
    use crate::scroll::TouchScroll as _;
    for density in [1., 1.25, 2.75] {
        let ctx = context();
        ctx.set_pixels_per_point(density);
        for _ in 0..3 {
            let _ = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(480., 320.))),
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|ui| {
                        ui.label("Release notes");
                        let body = egui::ScrollArea::vertical()
                            .max_height(90.)
                            .vertical_scroll_offset(45.)
                            .touch_show_y(ui, |ui| {
                                ui.add_space(240.);
                                ui.clip_rect()
                            });
                        assert!(body.state.clamped_offset().y > 0.);
                        assert_eq!(body.inner.y_range(), body.inner_rect.y_range());
                    });
                },
            );
        }
    }
}

#[test]
fn toolbar_note_textures_replace_labels_only_when_enabled() {
    let mut app = Workbench::new(ChartDocument::empty("Tools", 120.).unwrap(), None);
    let ctx = context();
    let mut skin = crate::timeline::tests::style();
    skin.tap.id = 71;
    skin.hold.id = 72;
    skin.hold.size = [100., 200.];
    skin.flick.id = 73;
    skin.drag.id = 74;
    app.skin = Some(phistudio_prpr::EditorSkin {
        name: "Test".into(),
        author: String::new(),
        normal: skin.clone(),
        highlighted: skin,
        grid: None,
    });
    assert!(!app.options.toolbar_note_textures);
    for language in Language::ALL {
        app.options.language = language;
        let _scope = crate::i18n::Scope::enter(language);
        for size in [vec2(1280., 800.), vec2(873., 393.), vec2(712., 335.)] {
            let mut original = None;
            for enabled in [false, true] {
                app.options.toolbar_note_textures = enabled;
                for _ in 0..3 {
                    draw(&mut app, &ctx, size, vec![]);
                }
                let out = draw(&mut app, &ctx, size, vec![]);
                let bounds: Vec<_> = app
                    .plugins
                    .composition
                    .frame
                    .nodes
                    .iter()
                    .filter(|node| node.id.starts_with("editor.toolbar."))
                    .map(|node| (node.id.clone(), node.rect))
                    .collect();
                assert_eq!(
                    original.get_or_insert_with(|| bounds.clone()),
                    &bounds,
                    "{language:?} at {size:?}"
                );
                let visible = |key: &str| {
                    texts(&out).any(|(_, t)| t.pos.y > size.y - 70. && t.galley.job.text == key)
                };
                assert!(visible(&crate::i18n::tr("Select")));
                assert!(!visible("…"));
                if language == Language::English {
                    for command in ["Grid", "Edit", "Tools", "Add"] {
                        assert!(
                            texts(&out).any(|(clip, t)| {
                                t.pos.y > size.y - 70.
                                    && t.galley.job.text == command
                                    && clip
                                        .contains_rect(Rect::from_min_size(t.pos, t.galley.size()))
                            }),
                            "{command} clipped at {size:?}, textures={enabled}"
                        );
                    }
                }
                for (id, label) in [(71, "Tap"), (72, "Hold"), (73, "Flick"), (74, "Drag")] {
                    assert_eq!(
                        visible(&crate::i18n::tr(label)),
                        !enabled,
                        "{label} at {size:?}"
                    );
                    let texture = out.shapes.iter().find_map(|s| {
                        let Shape::Mesh(mesh) = &s.shape else {
                            return None;
                        };
                        (mesh.texture_id == egui::TextureId::User(id)
                            && mesh.vertices.iter().all(|v| v.pos.y > size.y - 70.))
                        .then_some(mesh)
                    });
                    assert_eq!(texture.is_some(), enabled, "{label} at {size:?}");
                    if let Some(mesh) = texture {
                        assert!(mesh.vertices.iter().any(|v| v.uv == pos2(0.1, 0.2)));
                        assert!(mesh.vertices.iter().any(|v| v.uv == pos2(0.6, 0.8)));
                        let key = format!("editor.toolbar.{}", label.to_ascii_lowercase());
                        let [x, y, w, h] = app
                            .plugins
                            .composition
                            .frame
                            .nodes
                            .iter()
                            .find(|node| node.id == key)
                            .unwrap()
                            .rect;
                        let button = Rect::from_min_size(pos2(x, y), vec2(w, h));
                        let bounds = mesh.calc_bounds();
                        assert_eq!(button.height(), 36., "{label} at {size:?}");
                        assert!(button.contains_rect(bounds));
                        assert!(bounds.center().distance(button.center()) < 0.1);
                        assert!((bounds.width() - (w - 4.)).abs() < 0.1);
                        if id == 72 {
                            assert!((bounds.height() * 4. - bounds.width()).abs() < 0.1);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn fields_match_in_height_and_center_text_before_and_during_numeric_editing() {
    let ctx = context();
    crate::theme::apply(&ctx, &Default::default());
    let mut number = 246;
    let mut value = "sample".to_owned();
    let mut other = "ordinary".to_owned();
    for frame in 0..4 {
        let output = crate::gui::run_headless(ctx.clone(), egui::RawInput::default(), |ctx| {
            ctx.root_ui(|root| {
                egui::CentralPanel::default_margins().show(root, |ui| {
                    ui.text_edit_singleline(&mut other);
                    ui.add(crate::form::text_field(ui, &mut value));
                    let r = ui.add(crate::numeric::Value::field(&mut number));
                    if frame == 1 {
                        r.request_focus();
                    }
                    if frame >= 2 {
                        assert!(r.has_focus());
                    }
                })
            });
        });
        if frame == 0 {
            continue;
        }
        for label in ["sample", "ordinary", "246"] {
            let (_, text) = texts(&output)
                .find(|(_, t)| t.galley.job.text == label)
                .unwrap();
            let center = text.pos + text.galley.size() * 0.5;
            let rect = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Rect(r)
                        if r.rect.contains(center) && r.fill == crate::theme::field() =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .unwrap();
            assert!((rect.height() - 28.).abs() <= 0.5, "{label}: {rect:?}");
            assert!(
                (center.y - rect.center().y).abs() <= 1.,
                "{label}: {center:?} {rect:?}"
            );
        }
    }
}

#[test]
fn grid_header_controls_share_a_baseline() {
    use crate::advanced_ui::RightMode;
    for (mode, title) in [
        (RightMode::Events, "Events"),
        (RightMode::Shaders, "Shaders"),
        (RightMode::NoiseFields, "Noise Fields"),
    ] {
        let mut app = Workbench::new(ChartDocument::empty("Header", 120.).unwrap(), None);
        app.advanced.right_mode = mode;
        let ctx = context();
        let size = vec2(1440., 800.);
        for _ in 0..3 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let out = draw(&mut app, &ctx, size, vec![]);
        let labels: Vec<_> = texts(&out)
            .filter(|(_, t)| t.pos.y > 38. && t.pos.y < 70.)
            .map(|(_, t)| {
                (
                    t.galley.job.text.as_str(),
                    t.pos.y + t.galley.size().y * 0.5,
                )
            })
            .collect();
        let y = labels.iter().find(|(text, _)| *text == title).unwrap().1;
        if mode == RightMode::Events {
            assert!(!labels.iter().any(|(text, _)| *text == "Notes"));
        } else {
            assert!(!labels.iter().any(|(text, _)| matches!(*text, "<" | ">")));
            let controls: &[&str] = if mode == RightMode::Shaders {
                &["X ", "1.00", "New:", "Select effect"]
            } else {
                &["X ", "1.00", "rpe-next", "Subtract", "Select field"]
            };
            for &prefix in controls {
                let center = labels
                    .iter()
                    .find(|(text, _)| text.starts_with(prefix))
                    .unwrap()
                    .1;
                assert!((center - y).abs() <= 0.5, "{labels:?}");
            }
        }
    }
}

#[test]
fn numeric_form_value_keeps_its_left_edge_when_focused() {
    let ctx = context();
    crate::theme::apply(&ctx, &Default::default());
    let mut number = 246;
    let mut left = None;
    for frame in 0..4 {
        let output = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(320., if frame < 2 { 400. } else { 200. }),
                )),
                ..Default::default()
            },
            |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins().show(root, |ui| {
                        let form = crate::form::Form::new(ui, &["Start value"]);
                        form.field(ui, "Start value", |ui| {
                            let response = ui.add(crate::numeric::Value::field(&mut number));
                            if frame == 1 {
                                response.request_focus();
                            }
                            if frame >= 2 {
                                assert!(response.has_focus());
                            }
                        });
                    })
                });
            },
        );
        let (_, text) = texts(&output)
            .find(|(_, t)| t.galley.job.text == "246")
            .unwrap();
        let x = *left.get_or_insert(text.pos.x);
        assert!(
            (text.pos.x - x).abs() <= 1.,
            "frame {frame}: {x} -> {}",
            text.pos.x
        );
    }
}

#[test]
fn text_tool_fields_share_a_value_column_and_fit_narrow_panels() {
    let mut app = Workbench::new(ChartDocument::empty("Text layout", 120.).unwrap(), None);
    app.tools.page = crate::toolkit::Page::Text;
    app.text_composition.spec.center = [21.5, 35.5];
    app.text_composition.spec.rotation = 47.5;
    app.text_composition.spec.tracking = 3.5;
    let original = app.editor.document().as_json().clone();
    for language in Language::ALL {
        app.options.language = language;
        let _scope = crate::i18n::Scope::enter(language);
        let ctx = context();
        crate::theme::apply(&ctx, &Default::default());
        for width in [156., 300., 420.] {
            let output = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 1800.))),
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default_margins()
                            .frame(egui::Frame::new())
                            .show(root, |ui| app.tools_content(ui));
                    })
                },
            );
            let mut column = None;
            for (key, value) in [
                ("Center X", "21.5"),
                ("Center Y", "35.5"),
                ("Rotate", "47.5"),
                ("Letter spacing", "3.5"),
                ("Line spacing", "1.3"),
                ("Outline flatness", "1.5"),
            ] {
                let center = |label: &str| {
                    let (_, t) = texts(&output)
                        .find(|(_, t)| t.galley.job.text == label)
                        .unwrap_or_else(|| panic!("Missing {label} at {width} in {language:?}"));
                    t.pos + t.galley.size() * 0.5
                };
                let point = center(value);
                let label = center(&crate::i18n::tr(key));
                let field = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Rect(r)
                            if r.fill == crate::theme::field() && r.rect.contains(point) =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!(
                    field.width() >= 87. && (field.right() - width).abs() <= 1.,
                    "{key} {language:?} {width} {field:?}"
                );
                assert!((field.height() - 28.).abs() <= 1.);
                assert_eq!(*column.get_or_insert(field.x_range()), field.x_range());
                if width >= 300. {
                    assert!(
                        label.x < field.left() && (point.y - label.y).abs() <= 2.,
                        "{language:?} {key} {label:?} {field:?}"
                    );
                } else {
                    assert!(!field.contains(label));
                }
            }
        }
    }
    assert_eq!(app.editor.document().as_json(), &original);
}

#[test]
fn bpm_list_fills_the_panel_and_keeps_add_at_the_bottom_while_editing() {
    use crate::workbench::Panel;
    let mut raw = ChartDocument::empty("Tempo", 120.)
        .unwrap()
        .as_json()
        .clone();
    raw["BPMList"] = serde_json::Value::Array(
        (0..40)
            .map(|i| serde_json::json!({"bpm":120+i,"startTime":[4*i,0,1]}))
            .collect(),
    );
    for size in [vec2(873., 393.), vec2(1100., 800.)] {
        let ctx = context();
        let mut app = Workbench::new(ChartDocument::from_value(raw.clone()).unwrap(), None);
        app.open_panel(Panel::Bpm);
        let add_center = |out: &FullOutput| {
            texts(out)
                .find_map(|(clip, t)| {
                    let center = t.pos + t.galley.size() * 0.5;
                    (t.galley.job.text == "+ BPM change" && clip.contains(center)).then_some(center)
                })
                .expect("BPM action should be visible")
        };
        let mut previous = None;
        for editing in [false, true] {
            if editing {
                tap_label(&mut app, &ctx, size, "+ BPM change");
                assert!(app.bpm_draft.is_some());
            }
            for _ in 0..4 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let out = draw(&mut app, &ctx, size, vec![]);
            let add = add_center(&out);
            let sidebar = panel(&ctx);
            assert!(
                (sidebar.bottom() - add.y - 26.).abs() < 2.,
                "{size:?} {sidebar:?} {add:?}"
            );
            let list =
                crate::scroll::at(&ctx, pos2(sidebar.center().x, sidebar.top() + 60.)).unwrap();
            assert!(list.max_offset > 0.);
            if let Some(bottom) = previous {
                assert!(list.rect.bottom() < bottom - 90.);
            } else {
                assert!((list.rect.bottom() + 23. - add.y).abs() < 2.);
            }
            previous = Some(list.rect.bottom());
            assert!(crate::scroll::move_by(&ctx, list, -list.max_offset));
            let out = draw(&mut app, &ctx, size, vec![]);
            assert_eq!(add, add_center(&out));
        }
        assert_eq!(app.editor.document().as_json(), &raw);
    }
}

#[test]
fn group_members_show_five_or_six_lines_and_retain_the_selection() {
    use crate::workbench::Panel;
    let mut raw = ChartDocument::empty("Groups", 120.)
        .unwrap()
        .as_json()
        .clone();
    raw["judgeLineList"] = serde_json::Value::Array(vec![raw["judgeLineList"][0].clone(); 20]);
    let mut app = Workbench::new(ChartDocument::from_value(raw.clone()).unwrap(), None);
    app.open_groups();
    app.open_panel(Panel::Groups);
    let ctx = context();
    let size = vec2(1080., 840.);
    for _ in 0..5 {
        draw(&mut app, &ctx, size, vec![]);
    }
    let visible_lines = |out: &FullOutput| {
        texts(out)
            .filter_map(|(clip, t)| {
                let label = &t.galley.job.text;
                (label.starts_with('L')
                    && label.contains(" · ")
                    && clip.contains(t.pos + t.galley.size() * 0.5))
                .then(|| (label.clone(), t.pos + t.galley.size() * 0.5))
            })
            .collect::<Vec<_>>()
    };
    let out = draw(&mut app, &ctx, size, vec![]);
    assert!(!texts(&out).any(|(_, t)| matches!(t.galley.job.text.as_str(), "Up" | "Down")));
    let lines = visible_lines(&out);
    assert_eq!(lines.len(), 6, "{lines:?}");
    let list = crate::scroll::at(&ctx, lines[0].1).unwrap();
    assert!(crate::scroll::move_by(&ctx, list, -list.max_offset));
    let end = visible_lines(&draw(&mut app, &ctx, size, vec![]));
    assert!(end.last().unwrap().0.starts_with("L19 · "));
    tap_label(&mut app, &ctx, size, &end.last().unwrap().0);
    assert_eq!(list.axis, 1);
    let list = crate::scroll::at(&ctx, end[0].1).unwrap();
    assert!(crate::scroll::move_by(&ctx, list, list.max_offset));
    let top = visible_lines(&draw(&mut app, &ctx, size, vec![]));
    assert_eq!(top[0].0, lines[0].0);
    tap_label(&mut app, &ctx, size, "↗");
    tap_label(&mut app, &ctx, size, "Dock in sidebar");
    assert_eq!(app.windows.dock.current(), Some(Panel::Groups));

    let small = vec2(873., 393.);
    for _ in 0..5 {
        draw(&mut app, &ctx, small, vec![]);
    }
    let outer = crate::scroll::at(&ctx, panel(&ctx).center()).unwrap();
    assert!(crate::scroll::move_by(&ctx, outer, -outer.max_offset));
    let out = draw(&mut app, &ctx, small, vec![]);
    let compact = visible_lines(&out);
    assert_eq!(compact.len(), 5, "{compact:?}");
    let inner = crate::scroll::at(&ctx, compact[0].1).unwrap();
    assert_ne!(inner.id, outer.id);
    let move_row = button(&out, "Move checked lines to selected group");
    assert!((move_row.top() - inner.rect.bottom() - 5.).abs() < 2.);
    assert!(crate::scroll::move_by(&ctx, inner, -inner.max_offset));
    let out = draw(&mut app, &ctx, small, vec![]);
    assert!(visible_lines(&out).last().unwrap().0.starts_with("L19 · "));
    assert_eq!(
        button(&out, "Move checked lines to selected group"),
        move_row
    );
    assert_eq!(
        app.inspector.groups.as_ref().unwrap().members,
        [0, 19].into()
    );
    assert_eq!(app.editor.document().as_json(), &raw);
}

#[test]
fn control_point_actions_keep_the_curve_draft_across_docking() {
    use crate::workbench::Panel;
    let mut app = Workbench::new(ChartDocument::empty("Controls", 120.).unwrap(), None);
    let original = app.editor.document().as_json().clone();
    app.open_controls(phistudio_core::ControlKind::Position);
    app.open_panel(Panel::Controls);
    let ctx = context();
    let size = vec2(1080., 910.);
    let count = |app: &Workbench| app.inspector.control.as_ref().unwrap().points.len();
    let before = count(&app);
    let tap = |app: &mut Workbench, label: &str| tap_label(app, &ctx, size, label);
    tap(&mut app, "Add point");
    assert_eq!(count(&app), before + 1);
    tap(&mut app, "↗");
    tap(&mut app, "Dock in sidebar");
    assert_eq!(count(&app), before + 1);
    tap(&mut app, "Remove");
    assert_eq!(count(&app), before);
    tap(&mut app, "Reload");
    assert_eq!(app.editor.document().as_json(), &original);
    assert!(!app.editor.can_undo());
}

fn check_resize(app: &mut Workbench, title: &str) {
    let ctx = context();
    let size = vec2(1200., 1100.);
    let window = || crate::window::visible_rect(&ctx, egui::Id::unique(title)).unwrap();
    for _ in 0..5 {
        draw(app, &ctx, size, vec![]);
    }
    // Cross the old plot height limits, then resize again from the corner.
    for delta in [
        vec2(0., 42.),
        vec2(-120., 200.),
        vec2(50., 42.),
        vec2(0., -80.),
    ] {
        let before = window();
        let start = if delta.x == 0. {
            before.shrink(1.).center_bottom()
        } else {
            before.shrink(1.).right_bottom()
        };
        let end = start + delta;
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [
            vec![Event::PointerMoved(start)],
            vec![press(start, true)],
            vec![Event::PointerMoved(start + delta.normalized() * 6.)],
            vec![Event::PointerMoved(end)],
            vec![press(end, false)],
            vec![],
        ] {
            draw(app, &ctx, size, events);
            assert!(
                (window().min - before.min).length() < 2.
                    && window().height() >= before.height() + delta.y.min(0.) - 2.,
                "{title}: {before:?} -> {:?}",
                window()
            );
        }
        assert!(
            (window().size() - before.size() - delta).abs().max_elem() < 3.,
            "{title}: {before:?} -> {:?}",
            window()
        );
    }
}

#[test]
fn resize_audio_notes_without_shrinking_on_grab() {
    let mut app = Workbench::new(ChartDocument::empty("Audio", 120.).unwrap(), None);
    app.open_audio_notes();
    check_resize(&mut app, "Notes from audio markers");
}

#[test]
fn resize_speed_curve_without_shrinking_on_grab() {
    let mut app = Workbench::new(
        ChartDocument::from_value(
            serde_json::from_str(include_str!(
                "../../../assets/charts/phistudio-demo.rpe.json"
            ))
            .unwrap(),
        )
        .unwrap(),
        None,
    );
    app.select(Some(phistudio_core::NoteId { line: 0, index: 0 }));
    app.open_speed_curve();
    check_resize(&mut app, "Note speed curve");
}

#[test]
fn resize_custom_easing_without_shrinking_on_grab() {
    let mut app = Workbench::new(ChartDocument::empty("Curve", 120.).unwrap(), None);
    let id = EventId {
        line: 0,
        layer: 0,
        kind: EventType::MoveX,
        index: 0,
    };
    let event = app.editor.document().event(id).unwrap();
    app.open_custom_easing(crate::custom_easing_ui::DraftKey {
        session: app.session,
        revision: app.editor.revision(),
        id,
        times: [event.start_time.to_string(), event.end_time.to_string()],
        event,
    });
    check_resize(&mut app, "Custom easing editor");
}

#[test]
fn grid_gestures_cross_the_divider_above_its_background() {
    use crate::{advanced_ui::RightMode, workbench::Tool};
    for mode in [
        RightMode::Events,
        RightMode::Storyboard,
        RightMode::Shaders,
        RightMode::NoiseFields,
    ] {
        let mut app = Workbench::new(ChartDocument::empty("Grid gestures", 120.).unwrap(), None);
        app.advanced.right_mode = mode;
        let ctx = context();
        let size = vec2(1080., 600.);
        for _ in 0..3 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let grid = crate::grid_input::geometry(app.timeline.area, &app);
        let seam = grid.rect.right_center() + vec2(6., 0.);
        let start = seam - vec2(80., 50.);
        for tool in [Tool::BoxSelect, Tool::Erase] {
            app.timeline.tool = tool;
            let end = if tool == Tool::Erase {
                seam
            } else {
                seam + vec2(75., 45.)
            };
            let out = draw(
                &mut app,
                &ctx,
                size,
                vec![
                    Event::PointerMoved(start),
                    Event::PointerButton {
                        pos: start,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    Event::PointerMoved(end),
                ],
            );
            let divider = out
                .shapes
                .iter()
                .rposition(|s| {
                    matches!(&s.shape, Shape::Rect(r)
                if r.rect.contains(seam) && (r.rect.width()-12.).abs() < 0.1)
                })
                .unwrap();
            let bounds = if tool == Tool::Erase {
                Rect::from_center_size(seam, vec2(28., 28.))
            } else {
                Rect::from_two_pos(start, end)
            };
            let visible = out.shapes[divider + 1..].iter().any(|s| {
                s.clip_rect.contains_rect(bounds)
                    && match &s.shape {
                        Shape::Circle(c) => {
                            tool == Tool::Erase && c.center == end && c.radius == 14.
                        }
                        Shape::Rect(r) => {
                            tool == Tool::BoxSelect && r.rect == bounds && r.stroke.width > 0.
                        }
                        _ => false,
                    }
            });
            assert!(
                visible,
                "mode {} eraser {}",
                mode as u8,
                tool == Tool::Erase
            );
            app.timeline.cancel_gesture();
            draw(
                &mut app,
                &ctx,
                size,
                vec![Event::PointerButton {
                    pos: end,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
    }
}

#[test]
fn note_header_icons_share_width_and_open_their_windows() {
    for key in ["audio", "multi"] {
        let mut app = Workbench::new(ChartDocument::empty("Header", 120.).unwrap(), None);
        let ctx = context();
        let size = vec2(1200., 700.);
        for _ in 0..3 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let out = draw(&mut app, &ctx, size, vec![]);
        let left = |label: &str| {
            texts(&out)
                .find(|(_, t)| t.galley.job.text == label)
                .unwrap()
                .1
                .pos
                .x
        };
        assert!((left("X 0") - left("-675")).abs() < 0.5);
        let lock = note_header_rect(&app, "lock").unwrap();
        for name in ["audio", "multi", "handles"] {
            let rect = note_header_rect(&app, name).unwrap();
            assert_eq!(rect.width(), lock.width());
            assert_eq!(rect.center().y, lock.center().y);
        }
        let pos = note_header_rect(&app, key).unwrap().center();
        for pressed in [true, false] {
            draw(
                &mut app,
                &ctx,
                size,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        assert_eq!(app.audio_guide.show, key == "audio");
        assert_eq!(app.multi_line.show, key == "multi");
    }
}

#[test]
fn pressing_a_grid_header_button_keeps_its_background_and_border_clear() {
    let mut app = Workbench::new(ChartDocument::empty("Grid header", 120.).unwrap(), None);
    let ctx = context();
    let size = vec2(1200., 700.);
    app.options.lock_horizontal = true;
    for _ in 0..3 {
        draw(&mut app, &ctx, size, vec![]);
    }
    let out = draw(&mut app, &ctx, size, vec![]);
    let (_, camera) = texts(&out)
        .find(|(_, t)| t.galley.job.text == "X 0")
        .unwrap();
    assert_eq!(
        camera.galley.job.sections[0].format.color,
        crate::theme::muted()
    );
    assert!(!texts(&out).any(|(_, t)| t.galley.job.text == "X locked"));
    let center = |label: &str| {
        let (_, text) = texts(&out)
            .find(|(_, t)| t.galley.job.text == label)
            .unwrap();
        text.pos + text.galley.rect.center().to_vec2()
    };
    let pos = note_header_rect(&app, "audio").unwrap().center();
    let pressed = draw(
        &mut app,
        &ctx,
        size,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for point in [pos, lock_center(&app).unwrap(), center("Events")] {
        for s in &pressed.shapes {
            if let Shape::Rect(r) = &s.shape
                && r.rect.contains(point)
                && r.rect.height() <= 32.
            {
                assert!(r.stroke.is_empty());
                if point != center("Events") {
                    assert_eq!(r.fill, egui::Color32::TRANSPARENT);
                }
            }
        }
    }
}

#[test]
fn file_room_tabs_switch_without_starting_a_session() {
    let mut app = Workbench::new(ChartDocument::empty("Tabs", 120.).unwrap(), None);
    app.multiplayer.open = true;
    app.options.multiplayer_name = "Guest".into();
    let ctx = context();
    let size = vec2(382., 770.);
    for (tab, visible, hidden) in [
        ("Join room", "Room code or invitation", "Participants"),
        ("Create room", "Participants", "Room code or invitation"),
    ] {
        tap_label(&mut app, &ctx, size, tab);
        let output = draw(&mut app, &ctx, size, vec![]);
        let shown = |key| {
            texts(&output).any(|(clip, t)| {
                t.galley.job.text == key && clip.contains(t.pos + t.galley.size() * 0.5)
            })
        };
        assert!(shown(visible) && !shown(hidden));
        assert_eq!(app.options.multiplayer_name, "Guest");
        assert!(!app.multiplayer.active());
    }
}

#[test]
fn pattern_selection_cancels_pending_deletion_and_inserts_the_selected_pattern() {
    use crate::files::FileRequest;
    use crate::workspace_ui::{View, WorkspaceJob};
    let mut app = Workbench::new(ChartDocument::empty("Patterns", 120.).unwrap(), None);
    app.workspace.view = Some(View::Patterns);
    app.workspace.patterns = [
        "First phrase",
        "Second phrase",
        "Third phrase",
        "Fourth phrase",
    ]
    .into_iter()
    .map(|name| phistudio_core::patterns::PatternSummary {
        id: name.into(),
        name: name.into(),
        favorite: false,
        objects: 4,
        lines: 1,
        duration: 2.,
    })
    .collect();
    let ctx = context();
    let size = vec2(873., 393.);
    tap_label(&mut app, &ctx, size, "First phrase");
    tap_label(&mut app, &ctx, size, "Delete");
    assert_eq!(
        app.workspace.confirm_delete.as_deref(),
        Some("First phrase")
    );
    assert!(app.files.request.is_none());
    tap_label(&mut app, &ctx, size, "Third phrase");
    assert!(app.workspace.confirm_delete.is_none());
    tap_label(&mut app, &ctx, size, "Insert pattern");
    assert!(
        matches!(app.files.request,Some(FileRequest::Workspace(WorkspaceJob::InsertPattern { ref id, .. })) if id=="Third phrase")
    );
}

#[test]
fn tools_sections_survive_navigation_resize_and_docking_without_editing() {
    use crate::{toolkit::Page, workbench::Panel};
    let mut app = Workbench::new(ChartDocument::empty("Tools", 120.).unwrap(), None);
    let original = app.editor.document().as_json().clone();
    app.tools.page = Page::Transform;
    app.open_panel(Panel::Tools);
    let ctx = context();
    let size = vec2(1270., 1100.);
    let has = |app: &mut Workbench, needle: &str| {
        for _ in 0..3 {
            draw(app, &ctx, size, vec![]);
        }
        let output = draw(app, &ctx, size, vec![]);
        texts(&output).any(|(clip, text)| {
            text.galley.job.text == needle && clip.contains(text.pos + text.galley.size() * 0.5)
        })
    };
    assert!(has(&mut app, "Shift beats"));
    assert!(!has(&mut app, "Mirror center X"));
    let mirror_height = |app: &Workbench| {
        app.plugins
            .composition
            .frame
            .nodes
            .iter()
            .find(|node| node.id == "editor.tools.transform.mirror")
            .unwrap()
            .rect[3]
    };
    let closed = mirror_height(&app);
    tap_label(&mut app, &ctx, size, "Mirror options");
    assert!(has(&mut app, "Mirror center X"));
    assert!(mirror_height(&app) > closed + 32.);
    assert!(has(&mut app, "Shift beats"));
    tap_label(&mut app, &ctx, size, "Shift");
    assert!(!has(&mut app, "Shift beats"));
    app.tools.page = Page::Notes;
    assert!(has(&mut app, "Time range"));
    app.tools.page = Page::Transform;
    width(&ctx, size, 190.);
    assert!(has(&mut app, "Mirror center X"));
    tap_label(&mut app, &ctx, size, "↗");
    assert!(app.tools.show);
    // The floating window initially shows the mode, with the center below the fold.
    assert!(has(&mut app, "Mirror X"));
    tap_label(&mut app, &ctx, size, "Dock in sidebar");
    assert_eq!(app.windows.dock.current(), Some(Panel::Tools));
    assert!(!has(&mut app, "Shift beats"));
    assert!(has(&mut app, "Mirror center X"));
    app.tools.scroll_to_repeat = true;
    assert!(has(&mut app, "Additional copies"));
    assert!(!app.tools.scroll_to_repeat);
    assert_eq!(app.editor.document().as_json(), &original);
    assert!(!app.editor.can_undo());
}

#[test]
fn tools_easing_window_stays_paired_across_locales_and_widths() {
    let mut app = Workbench::new(ChartDocument::empty("Tools", 120.).unwrap(), None);
    app.select_event(Some(EventId {
        line: 0,
        layer: 0,
        kind: EventType::MoveX,
        index: 0,
    }));
    app.tools.page = crate::toolkit::Page::Events;
    for language in Language::ALL {
        let _scope = crate::i18n::Scope::enter(language);
        let ctx = context();
        crate::theme::apply(&ctx, &Default::default());
        for w in [156., 260., 400.] {
            let output = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, 1400.))),
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|root| {
                        egui::CentralPanel::default_margins()
                            .frame(egui::Frame::new())
                            .show(root, |ui| app.tools_content(ui));
                    });
                },
            );
            let bounds = |key: &str| {
                let caption = crate::i18n::tr(key);
                let (clip, t) = texts(&output)
                    .find(|(_, t)| t.galley.job.text == caption)
                    .unwrap_or_else(|| panic!("Missing {key} in {language:?} at {w}"));
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                assert!(
                    clip.expand(1.).contains_rect(rect),
                    "{caption} {rect:?} clip {clip:?} at {w} {language:?}"
                );
                rect
            };
            let left = bounds("Easing left");
            let right = bounds("Easing right");
            assert!(left.right() < right.left());
            let first = bounds("0");
            let last = bounds("1");
            assert!(first.right() < last.left());
            assert!((first.center().y - last.center().y).abs() < 1.);
            assert!(first.top() > left.bottom().max(right.bottom()));
            assert!(bounds("Split and join").top() > first.bottom());
        }
    }
}
