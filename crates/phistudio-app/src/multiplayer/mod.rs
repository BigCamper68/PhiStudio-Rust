mod access;
mod chat;
mod credits;
mod cursors;
mod directory;
mod draft;
#[cfg(any(test, target_os = "ios"))]
mod ios_udp;
mod lobby;
mod media;
mod network;
mod presence;
mod routes;
mod session;
pub(crate) use phistudio_core::room_assets::storage;
mod wire;

use self::access::{Policy, Role};
use self::routes::{Probe, Route};
use self::session::{Event, Peer, Session};
use crate::{i18n::tr, scroll::TouchScroll as _, theme::rows, workbench::Workbench};
pub(crate) use draft::Interval;
use egui::Context;
pub(crate) use lobby::Lobby;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) temporary: Option<std::sync::Arc<storage::Temporary>>,
    previous: Option<Previous>,
    pub open: bool,
    setup: lobby::Setup,
    last_invite: String,
    settings: network::Settings,
    from_home: bool,
    answer: String,
    route: Option<Route>,
    host_offer: Option<wire::Invitation>,
    progress: Option<(u64, u64)>,
    retries: u32,
    invite: String,
    session: Option<Session>,
    peers: Vec<Peer>,
    revision: Option<u64>,
    pub(crate) synced: Option<u64>,
    pub(crate) checkpoint: Option<phistudio_core::collaboration::RoomCheckpoint>,
    resume: bool,
    error: Option<String>,
    reviews: std::collections::VecDeque<(String, usize, std::sync::mpsc::Sender<bool>)>,
    conflict: Option<std::sync::mpsc::Sender<u64>>,
    deferred: Option<Event>,
    cached: Option<phistudio_core::collaboration::Snapshot>,
    lease: std::sync::Arc<()>,
    policy: Policy,
    removing: Option<u64>,
    presence: presence::Presence,
    reload_resources: bool,
    pub(crate) chat: chat::Chat,
    touches: Vec<cursors::Cursor>,
    cursor: Option<(std::time::Instant, cursors::Cursor)>,
    activity: u64,
}

struct Previous {
    chart: std::sync::Arc<phistudio_core::ChartDocument>,
    file: Option<std::path::PathBuf>,
    assets: Option<std::path::PathBuf>,
    home: bool,
}

impl State {
    pub(crate) fn copies_allowed(&self) -> bool {
        self.temporary.as_ref().is_none_or(|t| t.allow_copies)
    }

    pub(crate) fn temporary(&self) -> bool {
        self.temporary.is_some()
    }

    pub fn title(&self, name: String, viewer: bool) -> String {
        if self.session.is_some() {
            let count = self.peers.len() + 1;
            if viewer {
                format!("● {count} · {} · {name}", tr("Viewer"))
            } else {
                format!("● {count} · {name}")
            }
        } else {
            name
        }
    }

    pub(crate) fn may_upload(&self) -> bool {
        self.session.as_ref().is_none_or(Session::may_upload)
    }
    pub(crate) fn imported(&self, undo: &phistudio_core::resources::ResourceUndo) {
        if let Some(room) = &self.session {
            room.queue_imports(undo.imported_names().map(str::to_owned));
        }
    }

    pub(crate) fn active(&self) -> bool {
        self.session.is_some()
    }
    pub(crate) fn stop(&mut self) {
        self.setup = Default::default();
        self.last_invite.clear();
        self.reload_resources = false;
        self.answer.clear();
        self.route = None;
        self.host_offer = None;
        self.progress = None;
        self.retries = 0;
        self.from_home = false;
        self.session = None;
        self.deferred = None;
        self.reviews.clear();
        self.conflict = None;
        self.cached = None;
        self.lease = Default::default();
        self.policy = Default::default();
        self.removing = None;
        self.presence = Default::default();
        self.touches.clear();
        self.cursor = None;
        self.chat = Default::default();
        self.peers.clear();
        self.revision = None;
        self.synced = None;
        self.resume = false;
        self.checkpoint = None;
        self.invite.clear();
    }
}

impl Workbench {
    fn peer(&self) -> Peer {
        let share = self.share_grid_cursor();
        Peer {
            draft: if share && self.options.presence.share_selection && self.multiplayer.active() {
                draft::Draft::capture(self)
            } else {
                None
            },
            touches: if share {
                self.multiplayer.touches.clone()
            } else {
                vec![]
            },
            cursor: self
                .multiplayer
                .cursor
                .filter(|(t, _)| share && t.elapsed().as_secs_f32() < 1.6)
                .map(|(_, c)| c),
            selection: if self.options.presence.share_selection && self.multiplayer.active() {
                self.selected_keys()
            } else {
                vec![]
            },
            id: 0,
            route: None,
            color_slot: 0,
            role: if self.multiplayer.session.as_ref().is_some_and(|s| s.host) {
                Role::Host
            } else if self.editor.read_only() {
                Role::Viewer
            } else {
                Role::Editor
            },
            playing: self.transport.playing,
            activity: self.multiplayer.activity,
            name: self.options.multiplayer_name.trim().to_owned(),
            line: self.line,
            beat: self.transport.beat,
        }
    }

    pub(crate) fn leave_room(&mut self) {
        let previous = self.multiplayer.previous.take();
        self.multiplayer.stop();
        if let Some(previous) = previous {
            let home = self.show_projects || previous.home;
            self.replace_document(
                std::sync::Arc::unwrap_or_clone(previous.chart),
                previous.file,
                previous.assets,
            );
            if home {
                self.open_projects();
            }
        }
    }

    fn start_multiplayer(&mut self, host: bool) {
        let resume = std::mem::take(&mut self.multiplayer.resume);
        if !host && !resume && self.editor.is_dirty() {
            return;
        }
        let join = (!host).then_some((self.multiplayer.invite.as_str(), self.editor.revision()));
        match Session::start(
            &self.peer(),
            join,
            self.multiplayer.settings.clone(),
            session::Project {
                save_joined_projects: self.options.presence.save_joined_projects,
                root: self.workspace.root.clone(),
                assets: self.asset_root().map(ToOwned::to_owned),
                options: self.project_options.clone(),
                resume: if resume { self.file.clone() } else { None },
            },
            self.multiplayer.setup.access(self.multiplayer.policy),
        ) {
            Ok(session) => {
                if host {
                    self.editor.host_access(&self.multiplayer.lease);
                    session.set_policy(self.multiplayer.policy);
                }
                self.multiplayer.from_home = self.show_projects;
                self.multiplayer.error = None;
                self.multiplayer.session = Some(session);
                self.multiplayer.last_invite = std::mem::take(&mut self.multiplayer.invite);
            }
            Err(error) => self.multiplayer.error = Some(error.to_string()),
        }
    }

    fn shared_snapshot(&mut self) -> phistudio_core::collaboration::Snapshot {
        self.attributed_snapshot(None)
    }
    fn attributed_snapshot(
        &mut self,
        author: Option<String>,
    ) -> phistudio_core::collaboration::Snapshot {
        if let Some(snapshot) = &self.multiplayer.cached
            && snapshot.revision() == self.editor.revision()
        {
            return snapshot.clone();
        }
        let snapshot = self.editor.collaboration_snapshot();
        if let Some(room) = &self.multiplayer.session
            && room.host
        {
            room.credits().track(
                snapshot.clone(),
                author.unwrap_or_else(|| self.options.multiplayer_name.trim().to_owned()),
            );
        }
        self.multiplayer.cached = Some(snapshot.clone());
        snapshot
    }

    pub(crate) fn poll_multiplayer(&mut self, ctx: &Context) {
        let _language = crate::i18n::Scope::enter(self.options.language);
        self.poll_lobby(ctx);
        if self.multiplayer.active() && self.show_projects != self.multiplayer.from_home {
            self.leave_room();
            self.multiplayer.open = false;
        }
        if self.multiplayer.reload_resources
            && !self.files.busy
            && !self.workspace.loading
            && self.files.request.is_none()
        {
            self.multiplayer.reload_resources = false;
            if self.workspace.view == Some(crate::workspace_ui::View::Resources) {
                self.workspace_request(crate::workspace_ui::WorkspaceJob::Resources);
            }
        }
        if self.multiplayer.active() {
            if ctx.input(|i| {
                i.pointer.any_down()
                    || i.events.iter().any(|e| {
                        matches!(e, egui::Event::Key { .. } | egui::Event::MouseWheel { .. })
                    })
            }) {
                self.multiplayer.activity = self.multiplayer.activity.wrapping_add(1);
            }
            self.update_presence(ctx);
            self.update_listing();
        }
        let Some(session) = self.multiplayer.session.as_ref() else {
            return;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if session.host {
            session.limits(&self.options.presence);
            self.multiplayer.peers = session.guests();
        }
        let Some(event) = self
            .multiplayer
            .deferred
            .take()
            .or_else(|| session.rx.try_recv().ok())
        else {
            return;
        };
        match event {
            Event::Review(name, count, reply) => {
                self.multiplayer.reviews.push_back((name, count, reply));
                self.multiplayer.open = true;
            }
            Event::Refreshed => {
                self.line_tools.invalidate_thumbnails();
                self.project_covers = None;
                self.multiplayer.reload_resources = true;
                self.asset_revision = self.asset_revision.wrapping_add(1);
                self.sync_plugin_project();
                self.multiplayer.progress = None;
                self.status = tr("Resources updated");
            }
            Event::Conflict(reply) => {
                self.multiplayer.conflict = Some(reply);
                self.multiplayer.open = true;
            }
            Event::Answer(address) => {
                self.multiplayer.error = address.is_none().then(|| "STUN unavailable".into());
                self.multiplayer.answer = address.unwrap_or_default();
                self.multiplayer.open = true;
            }
            Event::Connected(route) => {
                self.multiplayer.error = None;
                self.multiplayer.route = Some(route);
                self.multiplayer.answer.clear();
            }
            Event::Retry(n) => {
                self.multiplayer.error = None;
                self.multiplayer.route = None;
                self.multiplayer.answer.clear();
                self.multiplayer.retries = n;
                self.multiplayer.progress = None;
                self.multiplayer.synced = None;
            }
            Event::Progress(done, total) => self.multiplayer.progress = Some((done, total)),
            Event::Install {
                temporary,
                snapshot,
                download,
                expected,
                reply,
            } => {
                if self.editor.revision() == expected
                    && !self.editor.is_dirty()
                    && !self.files.busy
                    && !self.close_requested
                {
                    let mut state = std::mem::take(&mut self.multiplayer);
                    state.temporary = temporary;
                    if state.temporary() {
                        state.previous = Some(Previous {
                            chart: self.editor.document_snapshot(),
                            file: self.file.clone(),
                            assets: self.asset_root().map(ToOwned::to_owned),
                            home: state.from_home,
                        });
                    }
                    state.from_home = false;
                    state.cached = None;
                    let location = download.publish();
                    self.install_document(
                        snapshot.document().clone(),
                        Some(location.chart),
                        location.assets,
                        state,
                    );
                    self.editor.install_room_keys(&snapshot);
                    self.editor.guest_access(&self.multiplayer.lease, true);
                    self.show_projects = false;
                    let _ = reply.send(self.shared_snapshot());
                }
            }
            Event::Ready(invite) => {
                self.multiplayer.host_offer = wire::parse(&invite).ok();
                self.multiplayer.invite = invite;
                self.multiplayer.revision = Some(self.editor.revision());
                if let Err(error) = self.publish_host() {
                    let setup = std::mem::take(&mut self.multiplayer.setup);
                    let policy = self.multiplayer.policy;
                    self.leave_room();
                    self.multiplayer.setup = setup;
                    self.multiplayer.policy = policy;
                    self.multiplayer.error = Some(error.to_string());
                    self.multiplayer.open = true;
                }
            }
            Event::Failed(message) => {
                self.leave_room();
                self.multiplayer.error = Some(message.clone());
                self.error = Some(message);
                self.multiplayer.open = true;
            }
            Event::Status {
                role,
                checkpoint,
                peers,
                revision,
                synced,
            } => {
                self.editor
                    .guest_access(&self.multiplayer.lease, role == Role::Viewer);
                self.multiplayer.checkpoint =
                    (!self.multiplayer.temporary()).then_some(*checkpoint);
                self.multiplayer.retries = 0;
                self.multiplayer.progress = None;
                self.multiplayer.synced = synced;
                if self.multiplayer.revision.is_none()
                    && let Some(host) = peers.first()
                {
                    self.remember_join(&host.name);
                }
                self.multiplayer.peers = peers;
                self.multiplayer.revision = Some(revision);
            }
            Event::Poll { known, reply } => {
                let snapshot =
                    (known != Some(self.editor.revision())).then(|| self.shared_snapshot());
                let _ = reply.send((self.peer(), snapshot));
            }
            Event::Apply { .. }
                if (!self.multiplayer.open && self.modal_open())
                    || self.preview.fullscreen
                    || ctx.egui_wants_keyboard_input()
                    || ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) =>
            {
                self.multiplayer.deferred = Some(event);
            }
            Event::Apply {
                edit,
                connection,
                author,
                reply,
            } => {
                // Recheck here as a gesture can defer a prepared edit past revocation.
                if !session.can_apply(connection) {
                    let _ = reply.send(None);
                    return;
                }
                let label = if session.host {
                    format!("{} · {author}", tr("Multiplayer"))
                } else {
                    tr("Multiplayer")
                };
                let beat = self.transport.beat;
                let seconds = self
                    .transport
                    .playing
                    .then(|| self.editor.document().tempo().seconds_at(beat));
                if self.editor.accept_peer_edit(*edit) {
                    if let Some(seconds) = seconds {
                        // Keep the audio position even if a peer changed the tempo map.
                        let tempo = self.editor.document().tempo();
                        if tempo.seconds_at(beat) != seconds {
                            self.transport.beat = tempo.beat_at(seconds);
                        }
                    }
                    self.reset_after_external_edit();
                    self.status = label;
                    let _ = reply.send(Some(self.attributed_snapshot(Some(author))));
                } else {
                    let _ = reply.send(None);
                }
            }
        }
    }

    pub(crate) fn multiplayer_window(&mut self, ctx: &Context) {
        self.chat_window(ctx);
        if !self.multiplayer.open {
            return;
        }
        let mut open = true;
        let screen = ctx.viewport_rect();
        let title = if self.multiplayer.active() {
            "Multiplayer"
        } else if self.show_projects {
            "Join room"
        } else if self.multiplayer.setup.host_only {
            "Create room"
        } else {
            "Multiplayer"
        };
        let size = (screen.size() - egui::vec2(24., 20.))
            .clamp(egui::vec2(240., 100.), egui::vec2(450., 480.));
        crate::i18n::window(title)
            .open(&mut open)
            .default_pos(screen.center() - size * 0.5)
            .default_size(size)
            .min_width(240.)
            .show(ctx, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let setup = &mut self.multiplayer.setup;
                if self.multiplayer.session.is_none()
                    && !self.show_projects
                    && !setup.host_only
                    && !self.lobby.busy()
                {
                    ui.horizontal(|ui| {
                        let width = if ui.available_width() < 310. {
                            (ui.available_width() - ui.spacing().item_spacing.x) * 0.5
                        } else {
                            0.
                        };
                        for (join, key) in [(false, "Create room"), (true, "Join room")] {
                            if crate::theme::tab(ui, tr(key), width, setup.join_tab == join)
                                .clicked()
                            {
                                setup.join_tab = join;
                            }
                        }
                    });
                    ui.add_space(3.);
                }
                egui::ScrollArea::vertical()
                    .id_salt(("room-content", title, setup.join_tab))
                    .min_scrolled_height(0.)
                    .max_height(ui.available_height().max(1.))
                    .touch_show_y(ui, |ui| {
                        if let Some(error) = &self.multiplayer.error {
                            ui.label(tr(error));
                        }
                        if let Some(session) = &self.multiplayer.session {
                            self.room_controls(ui, session.host);
                        } else {
                            self.room_setup(ui);
                        }
                    });
            });
        open &= self.multiplayer.open;
        if !open && self.multiplayer.from_home {
            self.leave_room();
        }
        if !open {
            self.cancel_room_dialog();
        }
        self.multiplayer.open = open;
    }

    pub(crate) fn participants_panel(&mut self, ui: &mut egui::Ui) {
        if let Some(session) = &self.multiplayer.session {
            let host = session.host;
            ui.strong(self.participants_label());
            if rows::row(ui, "Multiplayer").clicked() {
                self.multiplayer.open = true;
            }
            let me = self.peer();
            ui.label(format!("{} · {}", me.name, tr(me.role.label())));
            for peer in self.multiplayer.peers.clone() {
                ui.push_id(peer.id, |ui| self.participant_controls(ui, &peer, host));
            }
        } else {
            ui.label(tr("Room closed"));
        }
    }

    pub(crate) fn participants_label(&self) -> String {
        let dot = if self.multiplayer.retries > 0 {
            "!"
        } else if self.multiplayer.revision.is_none() {
            "..."
        } else {
            "●"
        };
        format!(
            "{dot} {} {}",
            tr("Participants"),
            self.multiplayer.peers.len() + 1
        )
    }

    fn room_controls(&mut self, ui: &mut egui::Ui, host: bool) {
        if let Some((name, count, _)) = self.multiplayer.reviews.front() {
            ui.label(crate::i18n::format(
                "{0} requests deletion of {1} objects",
                &[name.clone(), count.to_string()],
            ));
            let [allow, reject] = rows::pair(ui, ("Allow", true), ("Reject", true));
            if (allow.clicked() || reject.clicked())
                && let Some((_, _, reply)) = self.multiplayer.reviews.pop_front()
            {
                let _ = reply.send(allow.clicked());
            }
            return;
        }
        if self.multiplayer.conflict.is_some() {
            ui.label(tr(
                "Concurrent edits. Using the room version discards all unconfirmed local edits.",
            ));
            if rows::row(ui, "Use room version").clicked()
                && let Some(reply) = self.multiplayer.conflict.take()
            {
                let _ = reply.send(self.editor.revision());
            }
            let leave = if self.multiplayer.temporary() {
                "Leave room"
            } else {
                "Keep local edits and leave"
            };
            if rows::row(ui, leave).clicked() {
                self.leave_room();
            }
            return;
        }
        if let Some(route) = self.multiplayer.route {
            ui.label(crate::i18n::format(
                "Connection via {0}",
                &[tr(route.label())],
            ));
        }
        if let Some((done, total)) = self.multiplayer.progress {
            ui.add(egui::ProgressBar::new(done as f32 / total.max(1) as f32).show_percentage());
        } else if self.multiplayer.retries > 0 {
            ui.label(format!(
                "{} {}/4",
                tr("Reconnecting…"),
                self.multiplayer.retries
            ));
        } else if let Some(revision) = self.multiplayer.revision {
            let revision = if host {
                self.editor.revision()
            } else {
                revision
            };
            ui.strong(format!(
                "{} · r{revision}",
                tr(if host { "Hosting" } else { "Connected" })
            ));
            if !host {
                ui.label(tr(if self.multiplayer.temporary() {
                    "Temporary session"
                } else {
                    "Local copy enabled"
                }));
                if !self.multiplayer.copies_allowed() {
                    ui.small(tr("Local copies are disabled"));
                }
            }
            if host {
                if let Some(listing) = &self.multiplayer.setup.listing {
                    if listing.online {
                        ui.strong(&listing.code);
                        if rows::row(ui, "Copy room code").clicked() {
                            ui.ctx().copy_text(listing.code.clone());
                        }
                    } else {
                        ui.label(tr("Waiting for room directory…"));
                    }
                }
                if !self.multiplayer.setup.protected() {
                    ui.label(tr("Only share the invitation with trusted editors."));
                    if self.multiplayer.settings.p2p {
                        // A partial invitation without its certificate cannot be pasted.
                        let internet = tr("Internet P2P");
                        if self
                            .multiplayer
                            .host_offer
                            .as_ref()
                            .is_some_and(|offer| offer.lan.is_some())
                        {
                            ui.label(format!("{internet} + LAN"));
                        } else {
                            ui.label(internet);
                        }
                    } else {
                        ui.label(&self.multiplayer.invite);
                    }
                    if self.multiplayer.setup.listing.is_none()
                        && let Some(code) = self
                            .multiplayer
                            .host_offer
                            .as_ref()
                            .and_then(wire::Invitation::code)
                        && rows::row(ui, "Copy room code").clicked()
                    {
                        ui.ctx().copy_text(code);
                    }
                    if rows::row(ui, "Copy invitation").clicked() {
                        ui.ctx().copy_text(self.multiplayer.invite.clone());
                    }
                }
                if self.multiplayer.settings.p2p {
                    self.guest_address_controls(ui);
                }
            } else if self.multiplayer.synced != Some(self.editor.revision()) {
                ui.spinner();
                ui.label(tr("Waiting for the host to confirm changes…"));
            }
            if host && let Some(s) = &self.multiplayer.session {
                let mut policy = s.policy();
                let locked =
                    crate::theme::checkbox(ui, &mut policy.locked, tr("Lock room")).changed();
                let viewers =
                    crate::theme::checkbox(ui, &mut policy.viewers, tr("New guests are viewers"))
                        .changed();
                if locked || viewers {
                    s.set_policy(policy);
                }
            }
            ui.separator();
            let me = self.peer();
            ui.strong(format!("{} · {}", me.name, tr(me.role.label())));
            for p in self.multiplayer.peers.clone() {
                ui.push_id(p.id, |ui| self.participant_controls(ui, &p, host));
            }
        } else {
            ui.spinner();
            ui.label(tr("Connecting…"));
        }
        if !host
            && !self.multiplayer.answer.is_empty()
            && (self.multiplayer.retries > 0 || self.multiplayer.revision.is_none())
        {
            ui.label(tr(
                "Send this address to the host if the connection stalls.",
            ));
            ui.label(&self.multiplayer.answer);
            if rows::row(ui, "Copy all").clicked() {
                ui.ctx().copy_text(self.multiplayer.answer.clone());
            }
        }
        if rows::row(ui, if host { "Close room" } else { "Leave room" }).clicked() {
            self.leave_room();
        }
    }

    fn guest_address_controls(&mut self, ui: &mut egui::Ui) {
        let Some(room) = &self.multiplayer.session else {
            return;
        };
        let status = room.probe();
        let running = matches!(status, Probe::Running { .. });
        ui.label(tr(
            "If joining stalls, paste the guest’s address while they are still connecting.",
        ));
        if ui
            .add_enabled(
                !running,
                egui::TextEdit::singleline(&mut self.multiplayer.answer)
                    .hint_text(tr("IPv4:port"))
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            room.set_probe(Probe::Idle);
        }
        let validate =
            |text: &str| routes::guest_address(text, self.multiplayer.host_offer.as_ref()?.address);
        #[cfg(target_os = "android")]
        if rows::enabled_row(ui, "Paste", !running).clicked() {
            self.multiplayer.answer = crate::android::room_invitation()
                .ok()
                .and_then(|text| validate(&text))
                .map(|address| address.to_string())
                .unwrap_or_default();
            room.set_probe(if self.multiplayer.answer.is_empty() {
                Probe::Invalid
            } else {
                Probe::Idle
            });
        }
        if rows::enabled_row(ui, "Connect to guest", !running).clicked() {
            room.set_probe(
                validate(&self.multiplayer.answer).map_or(Probe::Invalid, |addr| {
                    Probe::start(addr, std::time::Instant::now())
                }),
            );
        }
        match room.probe() {
            Probe::Idle => return,
            Probe::Invalid => ui.label(tr("Paste the guest’s public IPv4 address and port.")),
            Probe::Connected => ui.label(tr("Guest connected.")),
            Probe::SendFailed => ui.label(tr("Could not send UDP packets. Check your connection.")),
            Probe::TimedOut => ui.label(tr("No confirmation from this address. Ask the guest to retry and send a fresh address.")),
            Probe::Running { until, .. } => {
                let left = until.saturating_duration_since(std::time::Instant::now()).as_secs_f32();
                ui.add(egui::ProgressBar::new(1.0 - left / routes::PROBE_TIME.as_secs_f32())
                    .text(crate::i18n::format("Waiting for guest… {0} s", &[left.ceil().to_string()])))
            }
        };
    }

    fn participant_controls(&mut self, ui: &mut egui::Ui, peer: &Peer, host: bool) {
        ui.separator();
        ui.colored_label(
            peer.color(),
            format!("{} · {}", peer.name, tr(peer.role.label())),
        );
        ui.label(format!(
            "{} {} · {} {:.2}",
            tr("Line"),
            peer.line,
            tr("Beat"),
            peer.beat
        ));
        self.peer_navigation(ui, peer);
        let muted = &mut self.multiplayer.chat.muted;
        let mut mute = muted.contains(&peer.id);
        if crate::theme::checkbox(ui, &mut mute, tr("Mute chat")).changed() {
            if mute {
                muted.insert(peer.id);
            } else {
                muted.remove(&peer.id);
            }
        }
        if !host {
            return;
        }
        if let Some(route) = peer.route {
            ui.label(crate::i18n::format(
                "Connection via {0}",
                &[tr(route.label())],
            ));
        }
        let Some(room) = &self.multiplayer.session else {
            return;
        };
        if peer.role == Role::Editor && self.asset_root().is_some() {
            let mut allow = room.upload_enabled(peer.id);
            if crate::theme::checkbox(ui, &mut allow, tr("Allow resource uploads")).changed() {
                room.set_upload(peer.id, allow);
            }
        }
        if self.multiplayer.removing == Some(peer.id) {
            ui.label(tr("Removing a guest also locks the room."));
            let [remove, cancel] = rows::pair(ui, ("Remove guest", true), ("Cancel", true));
            if remove.clicked() {
                room.change_role(peer.id, None);
            }
            if remove.clicked() || cancel.clicked() {
                self.multiplayer.removing = None;
            }
        } else {
            let viewer = peer.role == Role::Viewer;
            let [toggle, remove] = rows::pair(
                ui,
                (if viewer { "Allow editing" } else { "View only" }, true),
                ("Remove guest", true),
            );
            if toggle.clicked() {
                room.change_role(
                    peer.id,
                    Some(if viewer { Role::Editor } else { Role::Viewer }),
                );
            }
            if remove.clicked() {
                self.multiplayer.removing = Some(peer.id);
            }
        }
    }

    pub(crate) fn cancel_room_dialog(&mut self) {
        self.lobby.cancel_join();
        if !self.multiplayer.active() {
            self.multiplayer.setup = Default::default();
        }
    }

    fn room_setup(&mut self, ui: &mut egui::Ui) {
        if self.lobby.busy() {
            ui.spinner();
            return;
        }
        let hosting = !self.show_projects
            && (self.multiplayer.setup.host_only || !self.multiplayer.setup.join_tab);
        let labels: &[&str] = if hosting {
            &["Player name", "Room name", "Description", "Participants"]
        } else {
            &["Player name", "Room code or invitation"]
        };
        let form = crate::form::Form::with_value_width(ui, labels, 135.);
        form.text(ui, "Player name", &mut self.options.multiplayer_name);
        let named = !self.options.multiplayer_name.trim().is_empty();
        if hosting {
            let configured = self.host_settings(ui, &form);
            crate::theme::checkbox(
                ui,
                &mut self.multiplayer.policy.viewers,
                tr("New guests are viewers"),
            );
            ui.collapsing(tr("Connection settings"), |ui| {
                let s = &mut self.multiplayer.settings;
                ui.label(tr("TCP relay (IP:port, optional)"));
                ui.add(crate::form::text_field(ui, &mut s.relay).desired_width(ui.available_width()));
                if !s.relay.trim().is_empty() {
                    s.p2p = false;
                    return;
                }
                crate::theme::checkbox(ui, &mut s.p2p, tr("Internet P2P · Cloudflare STUN"));
                ui.label(tr("Port (blank for automatic)"));
                ui.add(crate::form::text_field(ui, &mut s.port).desired_width(ui.available_width()));
                if s.p2p {
                    ui.label(tr("The invitation includes your local address when available. Guests try LAN automatically."));
                } else {
                    crate::theme::checkbox(ui, &mut s.ipv6, "IPv6");
                    ui.label(tr("Public or local IP (optional)"));
                    ui.add(crate::form::text_field(ui, &mut s.external).desired_width(ui.available_width()));
                    if !s.ipv6 {
                        ui.label(tr("Router IP for NAT-PMP port forwarding (optional)"));
                        ui.add(crate::form::text_field(ui, &mut s.router).desired_width(ui.available_width()));
                    }
                }
            });
            ui.small(tr(
                "The room shares the chart and referenced media with everyone invited.",
            ));
            ui.add_space(4.);
            if room_button(ui, "Create room", named && configured) {
                self.start_multiplayer(true);
            }
            return;
        }
        form.text(ui, "Room code or invitation", &mut self.multiplayer.invite);
        #[cfg(target_os = "android")]
        if rows::row(ui, "Paste").clicked() {
            match crate::android::room_invitation() {
                Ok(invite)
                    if wire::parse(&invite).is_ok()
                        || directory::valid_code(&invite.trim().to_ascii_uppercase()) =>
                {
                    self.multiplayer.invite = invite;
                    self.multiplayer.error = None;
                }
                _ => self.multiplayer.error = Some("Invalid invitation".into()),
            }
        }
        let short = directory::valid_code(&self.multiplayer.invite.trim().to_ascii_uppercase());
        if short {
            ui.small(self.lobby.endpoint());
            ui.small(tr("Joining shares your network address and project resources. Public rooms are visible to everyone."));
            ui.add(
                crate::form::text_field(ui, &mut self.multiplayer.setup.join_password)
                    .password(true)
                    .hint_text(tr("Room password"))
                    .desired_width(f32::INFINITY),
            );
        }
        ui.small(tr(
            "Save first. Automatic copies require your setting and the host’s permission.",
        ));
        if self.multiplayer.invite.contains('~') {
            ui.label(tr("Internet P2P · Cloudflare STUN"));
        }
        if !self.show_projects
            && !short
            && self.file.is_some()
            && self.workspace.root.is_some()
            && self.options.presence.save_joined_projects
            && rows::enabled_row(
                ui,
                "Resume room",
                named && !self.multiplayer.invite.trim().is_empty(),
            )
            .clicked()
        {
            self.multiplayer.resume = true;
            self.start_multiplayer(false);
            return;
        }
        let ready = named && !self.multiplayer.invite.trim().is_empty() && !self.editor.is_dirty();
        ui.add_space(4.);
        if room_button(ui, "Join room", ready) {
            self.start_join();
        }
    }
}

fn room_button(ui: &mut egui::Ui, key: &str, enabled: bool) -> bool {
    crate::theme::ButtonKind::Primary
        .sized(ui, key, egui::vec2(ui.available_width(), 32.), enabled)
        .clicked()
}

#[cfg(test)]
mod tests;
