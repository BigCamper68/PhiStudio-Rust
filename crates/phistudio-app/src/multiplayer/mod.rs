mod media;
mod network;
mod session;
mod wire;

use self::session::{Event, Peer, Session};
use crate::{i18n::tr, scroll::TouchScroll as _, theme::rows, workbench::Workbench};
use egui::Context;

#[derive(Default)]
pub(crate) struct State {
    pub open: bool,
    settings: network::Settings,
    from_home: bool,
    answer: String,
    offer: Option<(String, u64, std::sync::mpsc::Sender<()>)>,
    cover: Option<egui::TextureHandle>,
    progress: Option<(u64, u64)>,
    retries: u32,
    name: String,
    invite: String,
    session: Option<Session>,
    peers: Vec<Peer>,
    revision: Option<u64>,
    pub(crate) synced: Option<u64>,
    pub(crate) checkpoint: Option<phistudio_core::collaboration::RoomCheckpoint>,
    resume: bool,
    error: Option<String>,
    deferred: Option<Event>,
    cached: Option<phistudio_core::collaboration::Snapshot>,
    pub(crate) join_state: Option<u64>,
}

impl State {
    pub fn title(&self, name: String) -> String {
        if self.session.is_some() {
            format!("● {} · {name}", self.peers.len() + 1)
        } else {
            name
        }
    }

    pub(crate) fn active(&self) -> bool {
        self.session.is_some()
    }
    pub(crate) fn stop(&mut self) {
        self.answer.clear();
        self.offer = None;
        self.cover = None;
        self.progress = None;
        self.retries = 0;
        self.from_home = false;
        self.session = None;
        self.deferred = None;
        self.cached = None;
        self.join_state = None;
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
        Peer {
            name: self.multiplayer.name.trim().to_owned(),
            line: self.line,
            beat: self.transport.beat,
        }
    }

    fn start_multiplayer(&mut self, host: bool) {
        let resume = std::mem::take(&mut self.multiplayer.resume);
        if !self.flush_shader_draft() || (!host && !resume && self.editor.is_dirty()) {
            return;
        }
        let join = (!host).then_some((self.multiplayer.invite.as_str(), self.editor.revision()));
        match Session::start(
            &self.peer(),
            join,
            self.multiplayer.settings.clone(),
            self.workspace.root.clone(),
            self.asset_root().map(ToOwned::to_owned),
            self.project_options.clone(),
            if resume { self.file.clone() } else { None },
        ) {
            Ok(session) => {
                self.multiplayer.from_home = self.show_projects;
                self.multiplayer.error = None;
                self.multiplayer.session = Some(session);
                self.multiplayer.invite.clear();
            }
            Err(error) => self.multiplayer.error = Some(error.to_string()),
        }
    }

    fn shared_snapshot(&mut self) -> phistudio_core::collaboration::Snapshot {
        if let Some(snapshot) = &self.multiplayer.cached
            && snapshot.revision() == self.editor.revision()
        {
            return snapshot.clone();
        }
        let snapshot = self.editor.collaboration_snapshot();
        self.multiplayer.cached = Some(snapshot.clone());
        snapshot
    }

    pub(crate) fn poll_multiplayer(&mut self, ctx: &Context) {
        if self.multiplayer.active() && self.show_projects != self.multiplayer.from_home {
            self.multiplayer.stop();
            self.multiplayer.open = false;
        }
        let Some(session) = self.multiplayer.session.as_ref() else {
            return;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if session.host {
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
            Event::Offer(name, size, preview, reply) => {
                if preview.len() == 168 * 104 * 4 {
                    self.multiplayer.cover = Some(ctx.load_texture(
                        "room-preview",
                        egui::ColorImage::from_rgba_unmultiplied([168, 104], &preview),
                        egui::TextureOptions::LINEAR,
                    ));
                }
                self.multiplayer.offer = Some((name, size, reply));
                self.multiplayer.open = true;
            }
            Event::Answer(address) => {
                self.multiplayer.answer = address;
                self.multiplayer.open = true;
            }
            Event::Retry(n) => {
                self.multiplayer.retries = n;
                self.multiplayer.progress = None;
                self.multiplayer.synced = None;
            }
            Event::Progress(done, total) => self.multiplayer.progress = Some((done, total)),
            Event::Install {
                doc,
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
                    state.from_home = false;
                    state.cached = None;
                    let location = download.publish();
                    self.replace_document(doc, Some(location.chart), location.assets);
                    self.multiplayer = state;
                    self.show_projects = false;
                    let _ = reply.send(self.shared_snapshot());
                }
            }
            Event::Ready(invite) => {
                self.multiplayer.invite = invite;
                self.multiplayer.revision = Some(self.editor.revision());
            }
            Event::Failed(message) => {
                self.multiplayer.stop();
                self.multiplayer.error = Some(message.clone());
                self.error = Some(message);
                self.multiplayer.open = true;
            }
            Event::Status {
                checkpoint,
                peers,
                revision,
                synced,
            } => {
                self.multiplayer.checkpoint = Some(*checkpoint);
                self.multiplayer.retries = 0;
                self.multiplayer.progress = None;
                self.multiplayer.synced = synced;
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
                    || ctx.wants_keyboard_input()
                    || ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) =>
            {
                self.multiplayer.deferred = Some(event);
            }
            Event::Apply {
                edit,
                author,
                reply,
            } => {
                let host = session.host;
                let anchor = self.anchor();
                let label = format!("{} · {author}", tr("Multiplayer"));
                if self.flush_shader_draft() && self.editor.accept_peer_edit(*edit, label.clone()) {
                    self.after_external_edit(anchor);
                    // Never broadcast the pre-join local chart via Undo.
                    if !host && self.multiplayer.revision.is_none() {
                        self.multiplayer.join_state = Some(self.editor.current_state_id());
                    }
                    self.status = label;
                    let _ = reply.send(Some(self.shared_snapshot()));
                } else {
                    let _ = reply.send(None);
                }
            }
        }
    }

    pub(crate) fn multiplayer_window(&mut self, ctx: &Context) {
        if !self.multiplayer.open {
            return;
        }
        let mut open = true;
        let screen = ctx.screen_rect();
        crate::i18n::window("Multiplayer")
            .open(&mut open)
            .default_width((screen.width() - 36.).clamp(180., 420.))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height((screen.height() - 100.).max(60.))
                    .touch_show(ui, |ui| {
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
        if !open && (self.multiplayer.offer.is_some() || self.multiplayer.from_home) {
            self.multiplayer.stop();
        }
        self.multiplayer.open = open;
    }

    fn room_controls(&mut self, ui: &mut egui::Ui, host: bool) {
        if let Some((title, size, _)) = &self.multiplayer.offer {
            if let Some(texture) = &self.multiplayer.cover {
                ui.image(texture.id(), egui::vec2(168., 104.));
            }
            ui.strong(title);
            ui.label(format!("{:.2} MiB", *size as f64 / 1048576.));
            if rows::row(ui, "Download a new project").clicked()
                && let Some((_, _, reply)) = self.multiplayer.offer.take()
            {
                let _ = reply.send(());
            }
        } else if let Some((done, total)) = self.multiplayer.progress {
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
            if host {
                ui.label(tr("Only share the invitation with trusted editors."));
                ui.label(
                    self.multiplayer
                        .invite
                        .split('~')
                        .next()
                        .unwrap_or_default(),
                );
                if self.multiplayer.settings.p2p {
                    ui.label(tr("If needed, paste the guest address here."));
                    ui.text_edit_singleline(&mut self.multiplayer.answer);
                    #[cfg(target_os = "android")]
                    if rows::row(ui, "Paste").clicked()
                        && let Ok(text) = crate::android::room_invitation()
                        && text.parse::<std::net::SocketAddr>().is_ok()
                    {
                        self.multiplayer.answer = text;
                    }
                    if rows::row(ui, "Connect to guest").clicked()
                        && let Ok(addr) = self.multiplayer.answer.trim().parse()
                        && let Some(s) = self.multiplayer.session.as_ref()
                    {
                        s.punch(addr);
                    }
                }
                if rows::row(ui, "Copy invitation").clicked() {
                    ui.output_mut(|o| o.copied_text = self.multiplayer.invite.clone());
                }
            } else if self.multiplayer.synced != Some(self.editor.revision()) {
                ui.spinner();
                ui.label(tr("Waiting for the host to confirm changes…"));
            } else if self.multiplayer.join_state == Some(self.editor.current_state_id()) {
                ui.label(tr("Leave the room before undoing the initial sync."));
            }
            ui.separator();
            for p in std::iter::once(self.peer()).chain(self.multiplayer.peers.iter().cloned()) {
                ui.label(format!(
                    "{} · {} {} · {} {:.2}",
                    p.name,
                    tr("Line"),
                    p.line,
                    tr("Beat"),
                    p.beat
                ));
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
                ui.output_mut(|o| o.copied_text = self.multiplayer.answer.clone());
            }
        }
        if rows::row(ui, if host { "Close room" } else { "Leave room" }).clicked() {
            self.multiplayer.stop();
        }
    }

    fn room_setup(&mut self, ui: &mut egui::Ui) {
        ui.label(tr("Player name"));
        ui.add(egui::TextEdit::singleline(&mut self.multiplayer.name).desired_width(f32::INFINITY));
        let named = !self.multiplayer.name.trim().is_empty();
        if !self.show_projects {
            ui.label(tr(
                "The room shares the chart and referenced media with everyone invited.",
            ));
            ui.collapsing(tr("Connection settings"), |ui| {
                let s = &mut self.multiplayer.settings;
                ui.checkbox(&mut s.p2p, tr("Internet P2P · Cloudflare STUN"));
                ui.label(tr("Port (blank for automatic)"));
                ui.text_edit_singleline(&mut s.port);
                if !s.p2p {
                    ui.checkbox(&mut s.ipv6, "IPv6");
                    ui.label(tr("Public or local IP (optional)"));
                    ui.text_edit_singleline(&mut s.external);
                    if !s.ipv6 {
                        ui.label(tr("Router IP for NAT-PMP port forwarding (optional)"));
                        ui.text_edit_singleline(&mut s.router);
                    }
                }
            });
            if rows::enabled_row(ui, "Create room", named).clicked() {
                self.start_multiplayer(true);
            }
            ui.separator();
        }
        ui.label(tr("Invitation"));
        #[cfg(target_os = "android")]
        if rows::row(ui, "Paste").clicked() {
            match crate::android::room_invitation() {
                Ok(invite) if wire::parse(&invite).is_ok() => {
                    self.multiplayer.invite = invite;
                    self.multiplayer.error = None;
                }
                _ => self.multiplayer.error = Some("Invalid invitation".into()),
            }
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.multiplayer.invite).desired_width(f32::INFINITY),
        );
        ui.label(tr(if self.workspace.root.is_some() {
            "Save first. Joining creates a new local project."
        } else {
            "Save first. Joining loads the host’s chart into this project as unsaved changes."
        }));
        if self.multiplayer.invite.contains('~') {
            ui.label(tr("Internet P2P · Cloudflare STUN"));
        }
        if !self.show_projects
            && self.file.is_some()
            && self.workspace.root.is_some()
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
        if rows::enabled_row(ui, "Join room", ready).clicked() {
            self.start_multiplayer(false);
        }
    }
}

#[cfg(test)]
mod tests;
