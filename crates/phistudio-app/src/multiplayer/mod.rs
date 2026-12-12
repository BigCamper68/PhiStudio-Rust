mod session;
mod wire;

use self::session::{Event, Peer, Session};
use crate::{i18n::tr, scroll::TouchScroll as _, theme::rows, workbench::Workbench};
use egui::Context;

#[derive(Default)]
pub(crate) struct State {
    pub open: bool,
    name: String,
    invite: String,
    session: Option<Session>,
    peers: Vec<Peer>,
    revision: Option<u64>,
    synced: Option<u64>,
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

    fn stop(&mut self) {
        self.session = None;
        self.deferred = None;
        self.cached = None;
        self.join_state = None;
        self.peers.clear();
        self.revision = None;
        self.synced = None;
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
        if !self.flush_shader_draft() || (!host && self.editor.is_dirty()) {
            return;
        }
        let join = (!host).then_some((self.multiplayer.invite.as_str(), self.editor.revision()));
        match Session::start(&self.peer(), join) {
            Ok(session) => {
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
        if self.show_projects {
            if self.multiplayer.session.is_some() {
                self.multiplayer.stop();
            }
            self.multiplayer.open = false;
            return;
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
                peers,
                revision,
                synced,
            } => {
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
                if self.flush_shader_draft() && self.editor.accept_peer_edit(edit, label.clone()) {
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
        self.multiplayer.open = open;
    }

    fn room_controls(&mut self, ui: &mut egui::Ui, host: bool) {
        if let Some(revision) = self.multiplayer.revision {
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
                ui.label(&self.multiplayer.invite);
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
        if rows::row(ui, if host { "Close room" } else { "Leave room" }).clicked() {
            self.multiplayer.stop();
        }
    }

    fn room_setup(&mut self, ui: &mut egui::Ui) {
        ui.label(tr("Player name"));
        ui.add(egui::TextEdit::singleline(&mut self.multiplayer.name).desired_width(f32::INFINITY));
        ui.label(tr(
            "Use the same LAN or VPN. Media stays local. Anyone with the invitation can edit.",
        ));
        let named = !self.multiplayer.name.trim().is_empty();
        if rows::enabled_row(ui, "Create room", named).clicked() {
            self.start_multiplayer(true);
        }
        ui.separator();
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
        ui.label(tr(
            "Save first. Joining loads the host’s chart into this project as unsaved changes.",
        ));
        let ready = named && !self.multiplayer.invite.trim().is_empty() && !self.editor.is_dirty();
        if rows::enabled_row(ui, "Join room", ready).clicked() {
            self.start_multiplayer(false);
        }
    }
}

#[cfg(test)]
mod tests;
