use super::*;
use phistudio_core::{ChartDocument, Command, Note};
use std::time::{Duration, Instant};

fn editor(name: &str) -> Workbench {
    let mut app = Workbench::new(ChartDocument::empty(name, 120.).unwrap(), None);
    app.options.multiplayer_name = name.into();
    app
}

#[test]
fn player_name_survives_restart_without_joining_a_room() {
    let root = tempfile::tempdir().unwrap();
    let preferences = || crate::settings::Preferences::new(Some(root.path().to_owned()));
    let mut store = preferences();
    let mut app = editor("");
    store.update(&mut app);
    for name in [" Player One ", "Player Two", ""] {
        app.options.multiplayer_name = name.into();
        app.options.presence.save_joined_projects = true;
        store.flush(&app).unwrap();
        app = editor("");
        store = preferences();
        store.update(&mut app);
        assert_eq!(app.options.multiplayer_name, name);
        assert!(app.options.presence.save_joined_projects);
        assert_eq!(app.peer().name, name.trim());
    }
}

pub(super) fn until(apps: &mut [&mut Workbench], condition: impl Fn(&[&mut Workbench]) -> bool) {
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

pub(super) fn room() -> (Workbench, String) {
    start_host(editor("Host"))
}

fn start_host(mut host: Workbench) -> (Workbench, String) {
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| !a[0].multiplayer.invite.is_empty());
    let wire::Invitation {
        address: mut addr,
        key,
        ..
    } = wire::parse(&host.multiplayer.invite).unwrap();
    addr.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
    (host, wire::invite(addr, &key))
}

pub(super) fn join(name: &str, invite: &str) -> Workbench {
    let mut app = editor(name);
    app.multiplayer.invite = invite.into();
    app.start_multiplayer(false);
    app
}

#[test]
fn imported_events_survive_join_from_projects_and_from_the_editor() {
    use serde_json::json;
    let mut host = editor("Host");
    let mut raw = host.editor.document().as_json().clone();
    raw["judgeLineList"][0]["eventLayers"] = json!([{
        "alphaEvents": [{"startTime":[0,0,1],"endTime":[1,0,1],"start":-300,"end":300}],
        "moveXEvents": [{"startTime":[0,0,1],"endTime":[1,0,1],"easingType":0}]
    }]);
    host.replace_document(ChartDocument::from_value(raw.clone()).unwrap(), None, None);
    let (mut host, invite) = start_host(host);
    let dst = tempfile::tempdir().unwrap();
    let mut projects = editor("Projects");
    projects.multiplayer.invite = invite.clone();
    projects.workspace.root = Some(dst.path().into());
    projects.show_projects = true;
    projects.start_multiplayer(false);
    let mut standalone = join("Standalone", &invite);
    until(&mut [&mut host, &mut projects, &mut standalone], |apps| {
        apps[1..].iter().all(|app| app.multiplayer.synced.is_some())
    });
    assert!(!projects.show_projects);
    assert_eq!(
        phistudio_core::load_chart(projects.file.as_ref().unwrap())
            .unwrap()
            .as_json(),
        &raw
    );
    for app in [&projects, &standalone] {
        assert_eq!(app.editor.document().as_json(), &raw);
    }
    standalone.execute(Command::RenameChart("Still connected".into()));
    until(&mut [&mut host, &mut projects, &mut standalone], |apps| {
        apps.iter()
            .all(|app| app.editor.document().name() == "Still connected")
    });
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
    assert!(!host.editor.can_undo());
    assert_eq!(a.editor.history_rows().len(), 1);
    a.history_step_now(false);
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps.iter()
            .all(|a| a.editor.document().as_json()["judgeLineList"][0]["numOfNotes"] == 1)
    });
    assert_eq!(host.editor.document().note(0, 0).unwrap().x, 20.);
    a.history_step_now(true);
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps.iter().all(|a| a.editor.document().note_count() == 2)
    });
    host.multiplayer.stop();
    until(&mut [&mut a, &mut b], |apps| {
        apps.iter().all(|a| a.multiplayer.session.is_none())
    });
    assert_eq!(a.editor.document().name(), "A");
    assert_eq!(b.editor.document().name(), "B");
    assert!(!a.editor.is_dirty() && !b.editor.is_dirty());
}

#[test]
fn bad_key_and_competing_renames_do_not_overwrite_local_work() {
    let (mut host, invite) = room();
    let wire::Invitation {
        address, mut key, ..
    } = wire::parse(&invite).unwrap();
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
        a[1].multiplayer.conflict.is_some()
    });
    assert_eq!(guest.editor.document().as_json()["META"]["name"], "Local");
    guest
        .multiplayer
        .conflict
        .take()
        .unwrap()
        .send(guest.editor.revision())
        .unwrap();
    until(&mut [&mut host, &mut guest], |a| {
        a[1].editor.document().name() == "Remote"
    });
    assert!(guest.multiplayer.active());
    assert_eq!(host.editor.document().as_json()["META"]["name"], "Remote");
}

#[test]
fn mobile_window_opens_and_back_dismisses_it() {
    let mut app = editor("Guest");
    app.multiplayer.open = true;
    let ctx = Context::default();
    let _ = crate::gui::run_headless(
        ctx.clone(),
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
    let previous = guest.editor.document().clone();
    until(&mut [&mut host, &mut guest], |apps| {
        apps[1].multiplayer.synced.is_some()
    });
    guest.history_step_now(false);
    assert_eq!(guest.editor.document().as_json()["META"]["name"], "Host");
    host.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    until(&mut [&mut host, &mut guest], |a| {
        a[1].editor.document().note_count() == 1
    });
    guest.leave_room();
    guest.start_multiplayer(true);
    assert!(!guest.editor.can_undo());
    guest.multiplayer.stop();
    guest.history_step_now(false);
    assert_eq!(guest.editor.document().as_json(), previous.as_json());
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
    assert_eq!(guest.editor.document().as_json()["META"]["name"], "Guest");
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
    assert_eq!(guest.multiplayer.route, Some(Route::Internet));
    assert_eq!(host.multiplayer.peers[0].route, Some(Route::Internet));
    assert!(guest.multiplayer.answer.is_empty());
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
    let chart = guest.file.clone().unwrap();
    assert!(guest.multiplayer.temporary());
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
    assert_eq!(guest.file.as_ref(), Some(&chart));
    assert!(chart.is_file());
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
    host.multiplayer.setup.profile.allow_copies = true;
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| !a[0].multiplayer.invite.is_empty());
    let wire::Invitation {
        address: mut addr,
        key,
        ..
    } = wire::parse(&host.multiplayer.invite).unwrap();
    addr.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
    let mut guest = editor("Guest");
    guest.multiplayer.invite = wire::invite(addr, &key);
    guest.workspace.root = Some(dst.path().into());
    guest.options.presence.save_joined_projects = true;
    guest.show_projects = true;
    guest.start_multiplayer(false);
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

    fs::write(src.path().join("bg.png"), b"new cover").unwrap();
    host.multiplayer
        .session
        .as_ref()
        .unwrap()
        .queue_imports(["bg.png".into()]);
    until(&mut [&mut host, &mut guest], |a| {
        fs::read(a[1].asset_root().unwrap().join("bg.png")).unwrap() == b"new cover"
    });
    let file = guest.file.clone().unwrap();
    let mut checkpoints = crate::persistence::Checkpoints::new(Some(dst.path().into()));
    checkpoints.flush(&guest, false).unwrap();
    drop(guest);
    fs::write(src.path().join("bg.png"), b"offline update").unwrap();
    host.multiplayer
        .session
        .as_ref()
        .unwrap()
        .queue_imports(["bg.png".into()]);
    host.execute(Command::RenameChart("Later".into()));
    let mut recovered = Workbench::new(
        phistudio_core::load_chart(&file).unwrap(),
        Some(file.clone()),
    );
    recovered.workspace.root = Some(dst.path().into());
    recovered.options.multiplayer_name = "Back".into();
    recovered.options.presence.save_joined_projects = true;
    recovered.multiplayer.invite = wire::invite(addr, &key);
    recovered.multiplayer.resume = true;
    recovered.start_multiplayer(false);
    until(&mut [&mut host, &mut recovered], |a| {
        a[1].multiplayer.synced.is_some()
    });
    assert_eq!(
        fs::read(file.parent().unwrap().join("assets/bg.png")).unwrap(),
        b"offline update"
    );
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
fn loopback_ipv6_never_becomes_a_room_invitation() {
    let mut host = editor("IPv6");
    host.multiplayer.settings.ipv6 = true;
    host.multiplayer.settings.external = "::1".into();
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| a[0].multiplayer.error.is_some());
    assert_eq!(host.multiplayer.error.as_deref(), Some(routes::NO_IPV6));
    assert!(host.multiplayer.invite.is_empty());
    assert!(!host.multiplayer.active());

    let mut guest = join(
        "Guest",
        &wire::invite("[::1]:8000".parse().unwrap(), &[0; 16]),
    );
    until(&mut [&mut guest], |a| a[0].multiplayer.error.is_some());
    assert!(guest.multiplayer.error.unwrap().contains("IPv6"));
}

#[test]
fn viewers_receive_edits_and_retain_permissions_across_a_locked_reconnect() {
    let (mut host, invite) = room();
    host.multiplayer
        .session
        .as_ref()
        .unwrap()
        .set_policy(Policy {
            locked: false,
            viewers: true,
        });
    let mut guest = join("Host", &invite);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some() && a[0].multiplayer.peers.len() == 1
    });
    assert_eq!(guest.multiplayer.route, Some(Route::Lan));
    assert_eq!(host.multiplayer.peers[0].route, Some(Route::Lan));
    let id = host.multiplayer.peers[0].id;
    assert_ne!(id, 0);
    assert!(guest.editor.read_only());
    guest.execute(Command::RenameChart("Forbidden".into()));
    assert_eq!(guest.editor.document().name(), "Host");
    host.execute(Command::RenameChart("Allowed".into()));
    until(&mut [&mut host, &mut guest], |a| {
        a[1].editor.document().name() == "Allowed"
    });
    let session = host.multiplayer.session.as_ref().unwrap();
    session.change_role(id, Some(Role::Editor));
    session.set_policy(Policy {
        locked: true,
        viewers: true,
    });
    until(&mut [&mut host, &mut guest], |a| !a[1].editor.read_only());
    guest.multiplayer.session.as_ref().unwrap().break_link();
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.retries > 0
    });
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some() && !a[0].multiplayer.peers.is_empty()
    });
    assert_eq!(host.multiplayer.peers[0].id, id);
    guest.execute(Command::RenameChart("Edited".into()));
    until(&mut [&mut host, &mut guest], |a| {
        a[0].editor.document().name() == "Edited"
            && a[1].multiplayer.synced == Some(a[1].editor.revision())
    });
    host.multiplayer
        .session
        .as_ref()
        .unwrap()
        .change_role(id, Some(Role::Viewer));
    until(&mut [&mut host, &mut guest], |a| a[1].editor.read_only());
    assert!(!guest.editor.undo());
    host.multiplayer
        .session
        .as_ref()
        .unwrap()
        .change_role(id, None);
    until(&mut [&mut host, &mut guest], |a| {
        !a[1].multiplayer.active() && a[0].multiplayer.peers.is_empty()
    });
    assert!(!guest.editor.read_only());
    assert!(!guest.editor.undo());
    assert_eq!(guest.editor.document().name(), "Host");
    let mut other = join("Host", &invite);
    until(&mut [&mut host, &mut other], |a| !a[1].multiplayer.active());
    assert_eq!(
        other.multiplayer.error.as_deref(),
        Some("The room is locked.")
    );
    assert!(!other.editor.is_dirty());
}

#[test]
fn host_rechecks_access_before_applying_a_deferred_edit() {
    // An opted-in local copy keeps unconfirmed edits when write access is revoked.
    let mut host = editor("Host");
    host.multiplayer.setup.profile.allow_copies = true;
    let (mut host, invite) = start_host(host);
    let dst = tempfile::tempdir().unwrap();
    let mut guest = editor("Guest");
    guest.workspace.root = Some(dst.path().into());
    guest.options.presence.save_joined_projects = true;
    guest.multiplayer.invite = invite;
    guest.start_multiplayer(false);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some() && a[0].multiplayer.peers.len() == 1
    });
    guest.execute(Command::RenameChart("Pending".into()));
    host.preview.fullscreen = true;
    until(&mut [&mut host, &mut guest], |a| {
        matches!(a[0].multiplayer.deferred, Some(Event::Apply { .. }))
    });
    host.multiplayer
        .session
        .as_ref()
        .unwrap()
        .change_role(host.multiplayer.peers[0].id, Some(Role::Viewer));
    host.preview.fullscreen = false;
    until(&mut [&mut host, &mut guest], |a| !a[1].multiplayer.active());
    assert_eq!(host.editor.document().name(), "Host");
    assert_eq!(guest.editor.document().name(), "Pending");
    assert!(guest.editor.is_dirty());
    assert!(host.multiplayer.session.as_ref().unwrap().policy().viewers);
}

#[test]
fn remote_edits_do_not_pause_playback_or_trigger_editor_sounds() {
    use phistudio_core::{Beat, BpmChange, EventType, LineEvent, NoteId};
    let (mut host, invite) = room();
    let mut guest = join("Guest", &invite);
    until(&mut [&mut host, &mut guest], |a| {
        a.iter().all(|w| w.multiplayer.peers.len() == 1)
    });
    let receive = |sender: &mut Workbench, receiver: &mut Workbench, command: Command| {
        let ctx = Context::default();
        let other = Context::default();
        let revision = receiver.editor.revision();
        receiver.sounds.take_cues();
        receiver.transport.playing = true;
        receiver.transport.beat = 4.;
        sender.execute(command);
        assert!(!sender.sounds.take_cues().is_empty());
        let deadline = Instant::now() + Duration::from_secs(8);
        while receiver.editor.revision() == revision {
            sender.poll_multiplayer(&other);
            let _ = crate::gui::run_headless(ctx.clone(), Default::default(), |ctx| {
                receiver.sound_ui(ctx, false)
            });
            assert!(receiver.transport.playing);
            assert!(receiver.sounds.take_cues().is_empty());
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            receiver
                .editor
                .document()
                .tempo()
                .seconds_at(receiver.transport.beat),
            2.
        );
    };
    receive(
        &mut guest,
        &mut host,
        Command::AddNote {
            line: 0,
            note: Note::default(),
        },
    );
    guest.select(Some(NoteId { line: 0, index: 0 }));
    receive(
        &mut host,
        &mut guest,
        Command::AddEvent {
            line: 0,
            layer: 0,
            kind: EventType::MoveX,
            event: LineEvent {
                start_time: Beat::new(3, 0, 1).unwrap(),
                end_time: Beat::new(4, 0, 1).unwrap(),
                ..Default::default()
            },
        },
    );
    receive(
        &mut guest,
        &mut host,
        Command::UpdateBpm {
            index: 0,
            change: BpmChange {
                start: Beat::ZERO,
                bpm: 60.,
            },
        },
    );
    assert_eq!(host.transport.beat, 2.);
}

#[test]
fn interrupted_handshake_does_not_report_a_closed_room() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut guest = join(
        "Guest",
        &wire::invite(listener.local_addr().unwrap(), &[0; 16]),
    );
    let worker = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut header = [0; 20];
        std::io::Read::read_exact(&mut socket, &mut header).unwrap();
    });
    until(&mut [&mut guest], |a| a[0].multiplayer.error.is_some());
    worker.join().unwrap();
    assert_eq!(
        guest.multiplayer.error.as_deref(),
        Some(
            "Connection interrupted before joining. Keep the host app open and check the invitation."
        )
    );
}

mod personal;

#[test]
#[ignore = "requires tools/room-relay.py listening on localhost"]
fn relay_joins_without_opening_a_listener() {
    let mut host = editor("Relay");
    host.multiplayer.settings.relay = "127.0.0.1:7401".into();
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| !a[0].multiplayer.invite.is_empty());
    let code = host
        .multiplayer
        .host_offer
        .as_ref()
        .unwrap()
        .code()
        .unwrap();
    let mut guest = join("Guest", &code);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    assert_eq!(guest.multiplayer.route, Some(Route::Relay));
    assert_eq!(guest.editor.document().name(), "Relay");
}

#[test]
fn shared_selection_resolves_creator_after_guest_edit() {
    let (mut host, invite) = room();
    let mut guest = join("Creator", &invite);
    until(&mut [&mut host, &mut guest], |a| {
        a[1].multiplayer.synced.is_some()
    });
    guest.execute(Command::AddNote {
        line: 0,
        note: Note::default(),
    });
    let id = phistudio_core::NoteId { line: 0, index: 0 };
    guest.select(Some(id));
    let key = guest.editor.note_key(id).unwrap();
    until(&mut [&mut host, &mut guest], |a| {
        a[0].multiplayer.peers.iter().any(|p| p.selection == [key])
            && a[1]
                .multiplayer
                .session
                .as_ref()
                .unwrap()
                .credits()
                .get(key)
                .is_some()
    });
    let credit = host
        .multiplayer
        .session
        .as_ref()
        .unwrap()
        .credits()
        .get(key)
        .unwrap();
    assert_eq!(credit.created.unwrap().0, "Creator");
    guest.options.presence.share_selection = false;
    until(&mut [&mut host, &mut guest], |a| {
        a[0].multiplayer.peers[0].selection.is_empty()
    });
}

#[test]
fn resource_imports_reach_the_room_before_line_edits_and_require_individual_grants() {
    use crate::{files::FileManager, media::MediaFile, workspace_ui::WorkspaceJob};
    use std::fs;
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let png = include_bytes!("../../../../assets/skins/phigros/click.png");
    let source = src.path().join("texture.png");
    fs::write(&source, png).unwrap();
    let import = |app: &mut Workbench, name: &str| {
        let mut files = FileManager::new(app.workspace.root.clone());
        let player = app.options.multiplayer_name.clone();
        files.update(app);
        app.options.multiplayer_name = player;
        app.workspace_request(WorkspaceJob::ImportResources(vec![MediaFile::new(
            source.clone(),
            name.into(),
            false,
        )]));
        let deadline = Instant::now() + Duration::from_secs(8);
        while app.files.busy || app.files.request.is_some() {
            files.update(app);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.error.is_none(), "{:?}", app.error);
        app.workspace
            .resource_undo
            .as_ref()
            .unwrap()
            .name()
            .to_owned()
    };
    let mut host = editor("Host");
    let doc = host.editor.document().clone();
    let loc = phistudio_core::create_project(src.path(), &doc).unwrap();
    host.replace_document(doc, Some(loc.chart), loc.assets);
    host.workspace.root = Some(src.path().into());
    host.start_multiplayer(true);
    until(&mut [&mut host], |a| !a[0].multiplayer.invite.is_empty());
    let wire::Invitation {
        address: mut addr,
        key,
        ..
    } = wire::parse(&host.multiplayer.invite).unwrap();
    addr.set_ip(std::net::Ipv4Addr::LOCALHOST.into());
    let managed = |name, path: &std::path::Path| {
        let mut guest = editor(name);
        guest.workspace.root = Some(path.into());
        guest.multiplayer.invite = wire::invite(addr, &key);
        guest.start_multiplayer(false);
        guest
    };
    let mut a = managed("A", dst.path());
    let mut b = managed("B", other.path());
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps.iter().all(|app| app.multiplayer.peers.len() == 2)
    });
    b.workspace.view = Some(crate::workspace_ui::View::Resources);
    let shared = import(&mut host, "host.png");
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps.iter()
            .all(|app| app.asset_root().unwrap().join(&shared).is_file())
            && apps[2].files.request.is_some()
    });
    let mut browser = FileManager::new(b.workspace.root.clone());
    let deadline = Instant::now() + Duration::from_secs(8);
    while b.files.request.is_some() || b.workspace.loading {
        browser.update(&mut b);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    b.options.multiplayer_name = "B".into();
    assert!(
        b.workspace
            .resources
            .iter()
            .any(|entry| entry.name == shared)
    );
    b.workspace.view = None;
    assert!(!a.multiplayer.may_upload() && !b.multiplayer.may_upload());
    let id = host
        .multiplayer
        .peers
        .iter()
        .find(|peer| peer.name == "A")
        .unwrap()
        .id;
    host.multiplayer
        .session
        .as_ref()
        .unwrap()
        .set_upload(id, true);
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps[1].multiplayer.may_upload()
    });
    assert!(!b.multiplayer.may_upload());
    let texture = import(&mut a, "guest.png");
    let mut properties = a.editor.document().line_properties(0).unwrap();
    properties.texture = texture.clone();
    a.execute(Command::EditLine {
        index: 0,
        properties,
    });
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        apps.iter().all(|app| {
            if app.editor.document().line_properties(0).unwrap().texture != texture {
                return false;
            }
            assert_eq!(
                fs::read(app.asset_root().unwrap().join(&texture)).unwrap(),
                png
            );
            true
        })
    });
    host.multiplayer
        .session
        .as_ref()
        .unwrap()
        .set_upload(id, false);
    until(&mut [&mut host, &mut a, &mut b], |apps| {
        !apps[1].multiplayer.may_upload()
    });
    a.workspace_request(WorkspaceJob::ImportResources(vec![MediaFile::new(
        source,
        "blocked.png".into(),
        false,
    )]));
    assert!(a.error.is_some() && a.files.request.is_none());
}

#[test]
fn participants_keeps_the_standard_sidebar_row_after_preview() {
    let (mut host, _) = room();
    host.multiplayer.open = false;
    host.options.language = phistudio_core::Language::English;
    let ctx = Context::default();
    ctx.set_fonts(crate::fonts::definitions());
    ctx.set_global_style(crate::theme::style());
    for w in [400., 800., 1200.] {
        let draw = |app: &mut Workbench| {
            crate::gui::run_headless(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, 950.),
                    )),
                    ..Default::default()
                },
                |ctx| app.ui(ctx, false),
            )
        };
        draw(&mut host);
        draw(&mut host);
        let output = draw(&mut host);
        let row = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.job.text == label => Some(s.clip_rect),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"))
        };
        let participants = row("Participants");
        let line = row("Line properties");
        assert!(participants.top() >= host.preview.rect.bottom());
        assert!(participants.bottom() < line.top());
        assert!(
            (participants.size() - line.size()).length() < 0.1,
            "{participants:?} {line:?}"
        );
    }
}

#[test]
fn live_creation_previews_respect_sharing_and_cancel_without_chart_edits() {
    use crate::{
        event_grid::EventGesture,
        grid_input::{Gesture, geometry},
    };
    use phistudio_core::{Beat, EventType, LineEvent, NoteKind};
    let (mut host, invite) = room();
    let mut guest = join("Guest", &invite);
    until(&mut [&mut host, &mut guest], |apps| {
        apps[1].multiplayer.synced.is_some()
    });
    let before = [host.editor.revision(), guest.editor.revision()];
    let grid = geometry(
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 480.)),
        &host,
    );
    host.timeline.drag = Some(Gesture::Event(EventGesture::Create {
        line: 0,
        kind: EventType::Speed,
        grid: grid.events(),
        event: LineEvent {
            start_time: Beat::ZERO,
            end_time: Beat::ONE,
            ..Default::default()
        },
    }));
    guest.timeline.drag = Some(Gesture::Create {
        grid,
        kind: NoteKind::Hold,
        x: 175.,
        start: Beat::ZERO,
        end: Beat::ONE,
        above: None,
    });
    until(&mut [&mut host, &mut guest], |apps| {
        apps[0].multiplayer.peers.iter().any(|peer|matches!(&peer.draft,Some(draft::Draft::Note{note,..}) if note.kind==NoteKind::Hold && note.x==175.))
        && apps[1].multiplayer.peers.iter().any(|peer|matches!(&peer.draft,Some(draft::Draft::Event{kind:EventType::Speed,..})))
    });
    guest.options.presence.share_selection = false;
    host.timeline.cancel_gesture();
    until(&mut [&mut host, &mut guest], |apps| {
        apps.iter().all(|app| {
            app.multiplayer
                .peers
                .first()
                .is_some_and(|p| p.draft.is_none())
        })
    });
    assert_eq!(before, [host.editor.revision(), guest.editor.revision()]);
}

#[test]
fn copies_require_two_opt_ins_and_manual_copies_keep_resources() {
    use crate::{
        files::{FileManager, FileRequest},
        workspace_ui::WorkspaceJob,
    };
    use std::fs;
    for allow in [false, true] {
        let mut host = editor("Shared");
        assert!(!host.multiplayer.setup.profile.allow_copies);
        host.multiplayer.setup.profile.allow_copies = allow;
        let (mut host, invite) = start_host(host);
        for save in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let library = || phistudio_core::list_projects(root.path()).unwrap().projects;
            let mut guest = editor("Previous");
            guest.workspace.root = Some(root.path().to_owned());
            let mut files = FileManager::new(guest.workspace.root.clone());
            files.update(&mut guest);
            assert!(!guest.options.presence.save_joined_projects);
            guest.options.presence.save_joined_projects = save;
            guest.options.multiplayer_name = format!("Guest {save}");
            guest.multiplayer.invite = invite.clone();
            guest.show_projects = true;
            guest.start_multiplayer(false);
            until(&mut [&mut host, &mut guest], |a| {
                a[1].multiplayer.synced.is_some()
            });
            files.update(&mut guest);
            assert_eq!(guest.multiplayer.copies_allowed(), allow);
            assert_eq!(guest.multiplayer.temporary(), !(allow && save));
            assert_eq!(library().len(), usize::from(allow && save));
            let chart = guest.file.clone().unwrap();
            if allow && save {
                guest.leave_room();
                assert!(chart.is_file());
                assert_eq!(guest.editor.document().name(), "Shared");
                continue;
            }
            assert!(chart.starts_with(root.path().join("phistudio-room-sessions")));
            assert!(guest.multiplayer.checkpoint.is_none());
            assert!(guest.current_workspace().is_none());
            assert!(!root.path().join("room-cache").exists());
            storage::cleanup(root.path()).unwrap();
            assert!(chart.exists());
            let assets = guest.asset_root().unwrap().to_owned();
            fs::write(assets.join("extra.png"), b"guest media").unwrap();
            guest.execute(Command::RenameChart("Guest edits".into()));
            let mut checkpoints = crate::persistence::Checkpoints::new(Some(root.path().into()));
            checkpoints.update(&mut guest);
            checkpoints.flush(&guest, false).unwrap();
            assert!(
                phistudio_core::load_recovery(root.path())
                    .unwrap()
                    .is_none()
            );
            guest.save_action();
            if allow {
                let deadline = Instant::now() + Duration::from_secs(5);
                while guest.files.busy || guest.files.request.is_some() {
                    files.update(&mut guest);
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert!(guest.error.is_none(), "{:?}", guest.error);
                assert_eq!(guest.file.as_ref(), Some(&chart));
                assert!(guest.multiplayer.temporary());
                let projects = library();
                assert_eq!(projects.len(), 1);
                let copy =
                    phistudio_core::open_project(root.path(), &projects[0].workspace).unwrap();
                assert_eq!(
                    fs::read(copy.assets.join("extra.png")).unwrap(),
                    b"guest media"
                );
                assert_eq!(
                    phistudio_core::load_chart(&copy.charts[0].path)
                        .unwrap()
                        .name(),
                    "Guest edits"
                );
            } else {
                assert!(guest.files.request.is_none());
                let forbidden = root.path().join("forbidden.json");
                guest.save(forbidden.clone());
                assert!(!forbidden.exists());
                for request in [
                    FileRequest::SaveWorkspace,
                    FileRequest::ExportCurrent,
                    FileRequest::Workspace(WorkspaceJob::ExportResource("extra.png".into())),
                ] {
                    guest.error = None;
                    guest.files.request = Some(request);
                    files.update(&mut guest);
                    assert_eq!(guest.error.as_deref(), Some("Local copies are disabled"));
                    assert!(!guest.files.busy);
                }
                assert!(library().is_empty());
            }
            guest.leave_room();
            assert!(guest.show_projects && !guest.multiplayer.active());
            assert_eq!(guest.editor.document().name(), "Previous");
            let deadline = Instant::now() + Duration::from_secs(3);
            while chart.exists() {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(library().len(), usize::from(allow));
        }
    }
}

#[test]
fn cleanup_only_reclaims_abandoned_guest_sessions() {
    let root = tempfile::tempdir().unwrap();
    let live = storage::Temporary::new(Some(root.path()), false).unwrap();
    let parent = live.path().parent().unwrap();
    let abandoned = parent.join("guest-abandoned");
    std::fs::create_dir(&abandoned).unwrap();
    std::fs::write(abandoned.join("active"), b"").unwrap();
    let unrelated = parent.join("notes");
    std::fs::create_dir(&unrelated).unwrap();
    storage::cleanup(root.path()).unwrap();
    assert!(!abandoned.exists());
    assert!(live.path().exists() && unrelated.exists());
}
