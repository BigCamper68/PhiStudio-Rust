use super::*;
use phistudio_core::{ChartDocument, Command, Note};
use std::time::{Duration, Instant};

fn editor(name: &str) -> Workbench {
    let mut app = Workbench::new(ChartDocument::empty(name, 120.).unwrap(), None);
    app.multiplayer.name = name.into();
    app
}

fn until(apps: &mut [&mut Workbench], condition: impl Fn(&[&mut Workbench]) -> bool) {
    let ctx = Context::default();
    let deadline = Instant::now() + Duration::from_secs(8);
    while !condition(apps) {
        for app in apps.iter_mut() {
            app.poll_multiplayer(&ctx);
        }
        assert!(
            Instant::now() < deadline,
            "{:?}",
            apps.iter()
                .map(|a| (
                    &a.multiplayer.error,
                    a.editor.revision(),
                    a.multiplayer.revision
                ))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn room() -> (Workbench, String) {
    let mut host = editor("Host");
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| !a[0].multiplayer.invite.is_empty());
    let (mut addr, key) = wire::parse(&host.multiplayer.invite).unwrap();
    addr.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
    (host, wire::invite(addr, &key))
}

fn join(name: &str, invite: &str) -> Workbench {
    let mut app = editor(name);
    app.multiplayer.invite = invite.into();
    app.start_multiplayer(false);
    app
}

#[test]
fn three_editors_converge_on_concurrent_notes_and_undo_without_echo() {
    let (mut host, invite) = room();
    let mut a = join("A", &invite);
    let mut b = join("B", &invite);
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps.iter().all(|a| a.multiplayer.peers.len() == 2)
    });
    assert_eq!(
        host.editor.document().as_json(),
        a.editor.document().as_json()
    );
    for (app, x) in [(&mut a, 10.), (&mut b, 20.)] {
        app.execute(Command::AddNote {
            line: 0,
            note: Note {
                x,
                ..Default::default()
            },
        });
    }
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps.iter()
            .all(|a| a.editor.document().as_json()["judgeLineList"][0]["numOfNotes"] == 2)
    });
    assert_eq!(host.editor.revision(), 2);
    assert_eq!(
        host.editor.document().as_json(),
        a.editor.document().as_json()
    );
    assert_eq!(
        host.editor.document().as_json(),
        b.editor.document().as_json()
    );
    host.history_step_now(false);
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps.iter()
            .all(|a| a.editor.document().as_json()["judgeLineList"][0]["numOfNotes"] == 1)
    });
    host.multiplayer.stop();
    until(&mut [&mut a, &mut b], |apps| {
        apps.iter().all(|a| a.multiplayer.session.is_none())
    });
    assert!(a.editor.is_dirty());
}

#[test]
fn bad_key_and_competing_renames_do_not_overwrite_local_work() {
    let (mut host, invite) = room();
    let (address, mut key) = wire::parse(&invite).unwrap();
    key[0] ^= 1;
    let mut bad = join("Bad", &wire::invite(address, &key));
    until(&mut [&mut host, &mut bad], |a| {
        a[1].multiplayer.error.is_some()
    });
    assert!(!bad.editor.is_dirty());
    assert!(host.multiplayer.peers.is_empty());
    let mut guest = join("Guest", &invite);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.revision.is_some()
    });
    guest.execute(Command::RenameChart("Local".into()));
    host.execute(Command::RenameChart("Remote".into()));
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.error.is_some()
    });
    assert_eq!(guest.editor.document().as_json()["META"]["name"], "Local");
    assert_eq!(host.editor.document().as_json()["META"]["name"], "Remote");
}

#[test]
fn mobile_window_opens_and_back_dismisses_it() {
    let mut app = editor("Guest");
    app.multiplayer.open = true;
    let ctx = Context::default();
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640., 320.),
            )),
            ..Default::default()
        },
        |ctx| app.ui(ctx, false),
    );
    assert!(app.modal_open());
    app.back();
    assert!(!app.multiplayer.open);
}

#[test]
fn joining_cannot_publish_the_previous_project_through_undo() {
    let (mut host, invite) = room();
    let mut guest = join("Previous", &invite);
    until(&mut [&mut host, &mut guest], |apps| {
        apps[1].multiplayer.synced.is_some()
    });
    guest.history_step_now(false);
    assert_eq!(guest.editor.document().as_json()["META"]["name"], "Host");
    guest.multiplayer.stop();
    guest.history_step_now(false);
    assert_eq!(
        guest.editor.document().as_json()["META"]["name"],
        "Previous"
    );
    assert!(!guest.editor.is_dirty());
}

#[test]
fn late_join_cannot_replace_changes_or_follow_a_project_switch() {
    let (mut host, invite) = room();
    let mut guest = join("Old", &invite);
    guest.execute(Command::RenameChart("New".into()));
    until(&mut [&mut host, &mut guest], |apps| {
        apps[1].multiplayer.error.is_some()
    });
    assert_eq!(guest.editor.document().as_json()["META"]["name"], "New");
    let mut guest = join("Guest", &invite);
    until(&mut [&mut host, &mut guest], |apps| {
        apps[1].multiplayer.synced.is_some()
    });
    host.replace_document(ChartDocument::empty("Private", 120.).unwrap(), None, None);
    until(&mut [&mut guest], |apps| {
        apps[0].multiplayer.session.is_none()
    });
    assert_eq!(guest.editor.document().as_json()["META"]["name"], "Host");
}
