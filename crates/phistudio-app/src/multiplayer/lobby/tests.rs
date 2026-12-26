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
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(viewport),
                        ..Default::default()
                    },
                    |ctx| app.ui(ctx, false),
                );
                for key in keys {
                    let label = tr(key);
                    assert!(
                        output.shapes.iter().any(|item| match &item.1 {
                            egui::Shape::Text(t) if t.galley.job.text == label => item
                                .0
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
