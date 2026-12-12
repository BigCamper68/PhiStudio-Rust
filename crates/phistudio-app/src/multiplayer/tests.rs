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

#[test]
fn encrypted_quic_room_exchanges_chart_and_edits() {
    let mut host = editor("UDP");
    host.multiplayer.settings.p2p = true;
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| !a[0].multiplayer.invite.is_empty());
    assert!(host.multiplayer.invite.contains('~'));
    let mut guest = join("Guest", &host.multiplayer.invite);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    guest.execute(Command::RenameChart("QUIC".into()));
    until(&mut [&mut host, &mut guest], |a| {
        a[0].editor.document().name() == "QUIC"
    });
}

#[test]
fn lost_connection_rebases_offline_edits() {
    let (mut host, invite) = room();
    let mut guest = join("Guest", &invite);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    guest.multiplayer.session.as_ref().unwrap().break_link();
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.retries > 0
    });
    guest.execute(Command::RenameChart("Offline".into()));
    host.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    until(&mut [&mut host, &mut guest], |a| {
        a.iter().all(|e| {
            e.editor.document().name() == "Offline" && e.editor.document().note_count() == 1
        })
    });
}

#[test]
fn project_home_joins_into_separate_workspace_and_resumes_media() {
    use phistudio_core::room_assets::{BLOCK, Bundle};
    use std::fs;
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let music = vec![42u8; 2 * BLOCK + 37];
    fs::write(src.path().join("song.ogg"), &music).unwrap();
    fs::write(src.path().join("bg.png"), b"cover").unwrap();
    fs::write(src.path().join("unrelated.png"), b"private").unwrap();
    let mut host = editor("Media");
    host.file = Some(src.path().join("chart.json"));
    host.project_options.music = Some("song.ogg".into());
    host.project_options.illustration = Some("bg.png".into());
    let bundle = Bundle::capture(
        host.editor.document(),
        host.project_options.clone(),
        host.asset_root(),
    )
    .unwrap();
    let track = bundle
        .manifest
        .files
        .iter()
        .find(|f| f.name == "song.ogg")
        .unwrap();
    fs::write(track.cache_path(dst.path()).unwrap(), &music[..BLOCK]).unwrap();
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| !a[0].multiplayer.invite.is_empty());
    let (mut addr, key) = wire::parse(&host.multiplayer.invite).unwrap();
    addr.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
    let mut guest = editor("Guest");
    guest.multiplayer.invite = wire::invite(addr, &key);
    guest.workspace.root = Some(dst.path().into());
    guest.show_projects = true;
    guest.start_multiplayer(false);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.offer.is_some()
    });
    let (title, size, reply) = guest.multiplayer.offer.take().unwrap();
    assert_eq!(title, "Media");
    assert_eq!(size, music.len() as u64 + 5);
    reply.send(()).unwrap();
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    assert!(!guest.show_projects);
    let assets = guest.asset_root().unwrap();
    assert!(assets.starts_with(dst.path()));
    assert_eq!(fs::read(assets.join("song.ogg")).unwrap(), music);
    assert_eq!(fs::read(assets.join("bg.png")).unwrap(), b"cover");
    assert!(!assets.join("unrelated.png").exists());
    assert_eq!(guest.project_options.music.as_deref(), Some("song.ogg"));
    assert_eq!(guest.editor.document().name(), "Media");
    assert!(!guest.editor.is_dirty());
    assert_eq!(
        phistudio_core::list_projects(dst.path())
            .unwrap()
            .projects
            .len(),
        1
    );

    let file = guest.file.clone().unwrap();
    let mut checkpoints = crate::persistence::Checkpoints::new(Some(dst.path().into()));
    checkpoints.flush(&guest, false).unwrap();
    drop(guest);
    host.execute(Command::RenameChart("Later".into()));
    let mut recovered = Workbench::new(
        phistudio_core::load_chart(&file).unwrap(),
        Some(file.clone()),
    );
    recovered.workspace.root = Some(dst.path().into());
    recovered.multiplayer.name = "Back".into();
    recovered.multiplayer.invite = wire::invite(addr, &key);
    recovered.multiplayer.resume = true;
    recovered.start_multiplayer(false);
    until(&mut [&mut host, &mut recovered], |a| {
        a[1].multiplayer.synced.is_some()
    });
    assert_eq!(recovered.file.as_ref(), Some(&file));
    assert_eq!(recovered.editor.document().name(), "Later");
}

#[test]
fn dropped_ack_does_not_duplicate_a_note_when_the_host_edits_again() {
    let (mut host, invite) = room();
    let mut guest = join("Guest", &invite);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    host.multiplayer.session.as_ref().unwrap().drop_next_ack();
    guest.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.retries > 0
    });
    host.execute(Command::AddNote {
        line: 0,
        note: Note {
            x: 34.,
            ..Default::default()
        },
    });
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    assert_eq!(guest.editor.document().note_count(), 2);
    assert_eq!(
        host.editor.document().as_json(),
        guest.editor.document().as_json()
    );
}

#[test]
fn direct_ipv6_uses_the_advertised_address() {
    if std::net::TcpListener::bind("[::1]:0").is_err() {
        return;
    }
    let mut host = editor("IPv6");
    host.multiplayer.settings.ipv6 = true;
    host.multiplayer.settings.external = "::1".into();
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| !a[0].multiplayer.invite.is_empty());
    assert!(host.multiplayer.invite.starts_with("[::1]:"));
    let mut guest = join("Guest", &host.multiplayer.invite);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    assert_eq!(guest.editor.document().name(), "IPv6");
}
