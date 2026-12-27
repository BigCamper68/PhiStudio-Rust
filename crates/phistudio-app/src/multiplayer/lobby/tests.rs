use super::*;
use crate::{
    i18n::{Scope, tr},
    multiplayer::tests::{room, until},
};
use phistudio_core::{ChartDocument, Language};

#[test]
fn new_libraries_use_the_bundled_directory_and_saved_choices_take_priority() {
    let book = Book::default();
    if option_env!("PHISTUDIO_ROOM_DIRECTORY").is_none() {
        assert_eq!(book.endpoint, "https://phistudio-rooms.cikynf.workers.dev");
    }
    for endpoint in ["", "https://rooms.example.org"] {
        let saved = serde_json::json!({"endpoint":endpoint,"mine":[],"visited":[]});
        let restored: Book = serde_json::from_value(saved).unwrap();
        assert_eq!(restored.endpoint, endpoint);
    }
}

fn home() -> Workbench {
    let mut app = Workbench::new(ChartDocument::empty("Chart", 120.).unwrap(), None);
    app.options.multiplayer_name = "Player".into();
    app.show_projects = true;
    app.open_room_browser();
    app.lobby.book.endpoint.clear();
    app
}

#[test]
fn room_browser_actions_fit_small_screens_and_back_returns_to_projects() {
    let mut app = home();
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    for language in Language::ALL {
        let _scope = Scope::enter(language);
        app.options.language = language;
        for width in [375., 568., 873.] {
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 320.));
            for (page, keys) in [
                (Page::Mine, ["Create room", "Join room"]),
                (Page::Create, ["Back", "+ Create chart"]),
                (Page::Settings, ["Room directory", "Save"]),
                (Page::Public, ["Room directory", "Join room"]),
            ] {
                app.lobby.page = page;
                let output = crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        ..Default::default()
                    },
                    |ctx| app.ui(ctx, false),
                );
                for key in keys {
                    let label = tr(key);
                    assert!(
                        output.shapes.iter().any(|item| match &item.shape {
                            egui::Shape::Text(t) if t.galley.job.text == label => item
                                .clip_rect
                                .intersect(viewport)
                                .contains_rect(egui::Rect::from_min_size(t.pos, t.galley.size())),
                            _ => false,
                        }),
                        "{language:?} {width} {key}"
                    );
                }
            }
        }
    }
    app.lobby.page = Page::Create;
    app.back();
    assert!(app.lobby.open && app.lobby.page == Page::Mine);
    app.back();
    assert!(!app.lobby.open && app.show_projects);
}

#[test]
fn private_room_reopens_from_local_library_without_storing_an_invitation() {
    let root = tempfile::tempdir().unwrap();
    let mut app = home();
    app.workspace.root = Some(root.path().to_owned());
    app.open_room_browser();
    until(&mut [&mut app], |a| !a[0].lobby.busy());
    let location = phistudio_core::create_project(root.path(), app.editor.document()).unwrap();
    app.lobby.requested = Some((None, None));
    app.open_created_project(location);
    assert!(app.multiplayer.open && !app.show_projects && !app.lobby.open);
    app.multiplayer.setup.profile.allow_copies = true;
    app.start_multiplayer(true);
    until(&mut [&mut app], |a| !a[0].lobby.book.mine.is_empty());
    let owner = app.lobby.book.mine[0].owner.clone();
    let saved = app.lobby.store.as_ref().unwrap();
    saved
        .results
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .unwrap();
    let json = std::fs::read_to_string(root.path().join("room-library.json")).unwrap();
    assert!(!json.contains(&app.multiplayer.invite));
    app.multiplayer.stop();
    let mut reopened = home();
    reopened.workspace.root = Some(root.path().to_owned());
    reopened.open_room_browser();
    until(&mut [&mut reopened], |a| !a[0].lobby.busy());
    assert_eq!(reopened.lobby.book.mine[0].owner, owner);
    assert!(reopened.lobby.book.mine[0].allow_copies);
    assert!(!reopened.multiplayer.active());
}

#[test]
fn direct_join_is_recent_and_favorites_survive_reordering_without_direct_secrets() {
    let (mut host, invite) = room();
    let mut guest = home();
    guest.multiplayer.open = true;
    guest.multiplayer.invite = invite.clone();
    guest.start_join();
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    let book = &mut guest.lobby.book;
    assert_eq!(book.visited.len(), 1);
    let same = book.visited[0].clone();
    assert_eq!(same.direct, invite);
    book.visited[0].favorite = true;
    book.remember(same);
    assert_eq!(book.visited.len(), 1);
    assert!(book.visited[0].favorite);
    assert!(!serde_json::to_string(book).unwrap().contains(&invite));
}

#[test]
fn room_picker_reuses_the_project_card_and_opens_setup_without_management_actions() {
    use egui::{Context, Event, PointerButton, RawInput, Rect, Shape, vec2};
    let root = tempfile::tempdir().unwrap();
    let mut app = home();
    let location = phistudio_core::create_project(root.path(), app.editor.document()).unwrap();
    app.file = Some(location.chart);
    app.workspace.root = Some(root.path().to_owned());
    app.library = Some(phistudio_core::list_projects(root.path()).unwrap());
    app.lobby.page = Page::Create;
    app.files.project_search = "older filter".into();
    let ctx = Context::default();
    ctx.set_global_style(crate::theme::style());
    ctx.set_fonts(crate::fonts::definitions());
    let frame = |app: &mut Workbench, events| {
        crate::gui::run_headless(
            ctx.clone(),
            RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(873., 393.))),
                events,
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        )
    };
    let output = frame(&mut app, vec![]);
    let labels: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) => Some((t.galley.job.text.as_str(), t.pos + t.galley.size() * 0.5)),
            _ => None,
        })
        .collect();
    for key in [
        "More…",
        "Delete",
        "Import ZIP/PEZ…",
        "Export project…",
        "Plugins",
        "Undo delete",
    ] {
        assert!(!labels.iter().any(|(s, _)| *s == tr(key)), "{key}");
    }
    let (_, pos) = labels
        .iter()
        .find(|(s, _)| s.starts_with("Chart") && s.contains(tr("  ·  Current").as_str()))
        .unwrap();
    assert!(labels.iter().any(|(s, _)| s.contains("0 notes")));
    assert!(output.shapes.iter().any(
        |s| matches!(&s.shape,Shape::Rect(r) if r.rect.contains(*pos) && r.rect.height()==64.)
    ));
    let pointer = |pressed| Event::PointerButton {
        pos: *pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&mut app, vec![Event::PointerMoved(*pos), pointer(true)]);
    frame(&mut app, vec![pointer(false)]);
    assert!(app.multiplayer.open && app.multiplayer.setup.host_only);
    assert!(!app.show_projects && !app.multiplayer.active());
    assert_eq!(app.files.project_search, "older filter");
    app.back();
    assert!(!app.multiplayer.setup.host_only);
}

#[test]
fn saved_room_actions_fit_beside_or_below_long_captions() {
    let mut app = home();
    let mut profile = Profile::default();
    profile.record.info.title = "Long title ".repeat(4);
    profile.record.info.description = "Long description ".repeat(7);
    profile.record.info.host = "Host".into();
    app.lobby.book.save_host(profile);
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    ctx.set_global_style(crate::theme::style());
    for language in Language::ALL {
        let _scope = Scope::enter(language);
        app.options.language = language;
        for width in [375., 568., 873., 1194.] {
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 393.));
            let out = crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(viewport),
                    ..Default::default()
                },
                |ctx| app.ui(ctx, false),
            );
            let label = |key| {
                let name = tr(key);
                out.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == name => {
                            let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                            assert!(
                                s.clip_rect.intersect(viewport).contains_rect(rect),
                                "{language:?} {width} {key} {rect:?}"
                            );
                            Some(rect)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{language:?} {width} {key}"))
            };
            let open = label("Open room");
            let forget = label("Forget room");
            assert!(
                open.right() < forget.left() && (open.center().y - forget.center().y).abs() < 1.
            );
        }
    }
}

#[test]
fn room_and_project_search_precede_actions_and_share_the_title_row_when_wide() {
    let mut app = home();
    app.lobby.book.endpoint = "https://rooms.example.org".into();
    app.lobby.query = "room filter".into();
    app.lobby.project_query = "chart filter".into();
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    ctx.set_global_style(crate::theme::style());
    for language in Language::ALL {
        let _scope = Scope::enter(language);
        app.options.language = language;
        for width in [375., 568., 873.] {
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 393.));
            for (page, title, query, action, trailing) in [
                (
                    Page::Mine,
                    "Multiplayer",
                    "room filter",
                    "Create room",
                    "Settings",
                ),
                (
                    Page::Public,
                    "Multiplayer",
                    "room filter",
                    "Create room",
                    "↻",
                ),
                (
                    Page::Create,
                    "Choose a project",
                    "chart filter",
                    "+ Create chart",
                    "Back",
                ),
            ] {
                app.lobby.page = page;
                let out = crate::gui::run_headless(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        ..Default::default()
                    },
                    |ctx| app.ui(ctx, false),
                );
                let rect = |name: &str| {
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.job.text == name => {
                                let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                                assert!(
                                    s.clip_rect.intersect(viewport).contains_rect(rect),
                                    "{language:?} {width} {name} {rect:?} {:?}",
                                    s.clip_rect
                                );
                                Some(rect)
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("{language:?} {width} {name}"))
                };
                let field = rect(query);
                let heading = rect(&tr(title));
                assert!(field.bottom() < rect(&tr(action)).top());
                assert!(!field.intersects(heading) && !field.intersects(rect(&tr(trailing))));
                if width >= 873. {
                    assert!((field.center().y - heading.center().y).abs() < 2.);
                }
            }
        }
    }
}
