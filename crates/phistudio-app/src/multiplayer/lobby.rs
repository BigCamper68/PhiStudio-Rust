//! Room browser and local room profiles. The private library owns these records,
//! independently of the active chart and its undo history.
mod storage;
mod ui;

use super::{
    Workbench,
    access::{Grants, RoomAccess},
    directory::{self, Summary},
    network, wire,
};
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::mpsc, time::Duration};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Visibility {
    #[default]
    Private,
    Unlisted,
    Public,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Record {
    info: Summary,
    endpoint: String,
    favorite: bool,
    #[serde(skip)]
    direct: String,
    // Returning guests prove their identity to this room only.
    guest: Option<[u8; 16]>,
}

impl Record {
    fn same(&self, other: &Self) -> bool {
        self.endpoint == other.endpoint && self.info.code == other.info.code
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Profile {
    #[serde(default)]
    pub(super) allow_copies: bool,
    record: Record,
    owner: String,
    project: PathBuf,
    visibility: Visibility,
    settings: network::Settings,
    grants: Grants,
}

#[derive(Clone, Serialize, Deserialize)]
struct Book {
    endpoint: String,
    mine: Vec<Profile>,
    visited: Vec<Record>,
}

impl Default for Book {
    fn default() -> Self {
        let url = option_env!("PHISTUDIO_ROOM_DIRECTORY")
            .unwrap_or("https://phistudio-rooms.cikynf.workers.dev");
        let endpoint = directory::origin(url).unwrap_or_default();
        Self {
            endpoint,
            mine: Vec::new(),
            visited: Vec::new(),
        }
    }
}

impl Book {
    fn remember(&mut self, mut record: Record) {
        if let Some(i) = self.visited.iter().position(|v| v.same(&record)) {
            let old = self.visited.remove(i);
            record.favorite |= old.favorite;
            record.guest = record.guest.or(old.guest);
        }
        self.visited.insert(0, record);
        if self.visited.len() > 128
            && let Some(i) = self.visited.iter().rposition(|r| !r.favorite)
        {
            self.visited.remove(i);
        }
    }

    fn save_host(&mut self, profile: Profile) {
        self.mine.retain(|p| p.owner != profile.owner);
        self.mine.insert(0, profile);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Mine,
    Public,
    Recent,
    Favorites,
    Create,
    Settings,
}

enum Response {
    Rooms(Vec<Summary>),
    Join(Summary, String),
}

#[derive(Default)]
pub(crate) struct Lobby {
    pub(crate) open: bool,
    page: Page,
    query: String,
    pub(crate) project_query: String,
    available_only: bool,
    forget: Option<usize>,
    book: Book,
    store: Option<storage::Store>,
    url: String,
    error: Option<String>,
    public: Vec<Summary>,
    job: Option<mpsc::Receiver<Result<Response>>>,
    // Only open setup for the project explicitly selected by the user.
    requested: Option<(Option<PathBuf>, Option<Profile>)>,
}

#[derive(Default)]
pub(super) struct Setup {
    pub(super) profile: Profile,
    save: bool,
    password: String,
    pub join_password: String,
    pub host_only: bool,
    pub join_tab: bool,
    guest: Option<Record>,
    pub listing: Option<directory::Listing>,
    pub host_id: Option<String>,
}

impl Setup {
    pub fn protected(&self) -> bool {
        self.profile.visibility != Visibility::Private && self.profile.record.info.protected != 0
    }

    pub fn access(&self, policy: super::Policy) -> RoomAccess {
        RoomAccess {
            allow_copies: self.profile.allow_copies,
            policy,
            grants: self.profile.grants.clone(),
            capacity: self.profile.record.info.capacity,
            guest_token: self.guest.as_ref().and_then(|r| r.guest),
        }
    }
}

impl Lobby {
    pub(crate) fn picking_project(&self) -> bool {
        self.open && self.page == Page::Create
    }

    pub(super) fn endpoint(&self) -> &str {
        &self.book.endpoint
    }

    pub(crate) fn cancel_join(&mut self) {
        self.job = None;
    }

    pub(crate) fn back(&mut self) {
        self.job = None;
        self.error = None;
        self.requested = None;
        if matches!(self.page, Page::Create | Page::Settings) {
            self.page = Page::Mine;
        } else {
            self.open = false;
        }
    }

    fn save(&mut self) {
        if let Some(store) = &self.store {
            store.write(self.book.clone());
        }
    }

    fn load(&mut self, root: Option<&PathBuf>) {
        if self.store.is_none()
            && let Some(root) = root
        {
            self.store = Some(storage::Store::new(root.clone()));
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.store.as_ref().is_some_and(|s| s.loading) || self.job.is_some()
    }

    fn fetch(&mut self, work: impl FnOnce(String) -> Result<Response> + Send + 'static) {
        let endpoint = self.book.endpoint.clone();
        let (tx, rx) = mpsc::channel();
        self.error = None;
        self.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(work(endpoint));
        });
    }

    fn refresh(&mut self) {
        if self.book.endpoint.is_empty() || self.busy() {
            return;
        }
        let query = self.query.clone();
        self.fetch(move |endpoint| directory::list(&endpoint, &query).map(Response::Rooms));
    }
}

impl Workbench {
    pub(crate) fn room_project_loaded(&mut self) {
        self.lobby.open = false;
        self.lobby.job = None;
        if let Some((expected, profile)) = self.lobby.requested.take()
            && let Some(current) = self.current_workspace()
            && expected.as_ref().is_none_or(|path| *path == current)
        {
            self.open_host_setup(profile);
        }
    }

    fn open_host_setup(&mut self, profile: Option<Profile>) {
        self.show_projects = false;
        self.lobby.open = false;
        let s = &mut self.multiplayer;
        s.open = true;
        s.error = None;
        s.setup = Setup::default();
        s.setup.save = true;
        s.setup.host_only = true;
        if let Some(profile) = profile {
            s.policy.viewers = profile.record.info.viewers != 0;
            s.settings = profile.settings.clone();
            s.setup.profile = profile;
        }
    }

    pub(super) fn poll_lobby(&mut self, ctx: &egui::Context) {
        if self.lobby.requested.is_some()
            && self.files.new_chart.is_none()
            && self.files.imported_project.is_none()
            && self.files.pending_open.is_none()
            && !self.plugin_file_hook_modal()
            && !self.files.busy
            && self.files.request.is_none()
        {
            self.lobby.requested = None;
        }
        if self.lobby.open || self.multiplayer.open {
            self.lobby.load(self.workspace.root.as_ref());
        }
        if let Some(store) = &mut self.lobby.store {
            while let Ok(result) = store.results.try_recv() {
                store.loading = false;
                match result {
                    Ok(Some(book)) => self.lobby.book = book,
                    Ok(None) => (),
                    Err(_) if self.multiplayer.open => {
                        self.multiplayer.error = Some("Could not save or load rooms".into())
                    }
                    Err(_) => self.lobby.error = Some("Could not save or load rooms".into()),
                }
            }
        }
        if self.lobby.busy() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let Some(job) = &self.lobby.job else { return };
        let response = match job.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(anyhow::anyhow!(directory::FAILED)),
        };
        self.lobby.job = None;
        match response {
            Ok(Response::Rooms(rooms)) => self.lobby.public = rooms,
            Ok(Response::Join(info, invite))
                if self.multiplayer.open
                    && !self.multiplayer.active()
                    && !self.editor.is_dirty() =>
            {
                let mut record = Record {
                    info,
                    endpoint: self.lobby.book.endpoint.clone(),
                    ..Default::default()
                };
                record.guest = self
                    .lobby
                    .book
                    .visited
                    .iter()
                    .find(|r| r.same(&record))
                    .and_then(|r| r.guest)
                    .or_else(|| wire::secret().ok());
                self.multiplayer.setup.guest = Some(record);
                self.multiplayer.invite = invite;
                self.start_multiplayer(false);
            }
            Ok(Response::Join(..)) => (),
            Err(e) if self.multiplayer.open => self.multiplayer.error = Some(e.to_string()),
            Err(e) => self.lobby.error = Some(e.to_string()),
        }
    }

    pub(super) fn start_join(&mut self) {
        let code = self.multiplayer.invite.trim().to_ascii_uppercase();
        self.multiplayer.setup.guest = None;
        if directory::valid_code(&code) {
            if self.lobby.book.endpoint.is_empty() {
                self.multiplayer.error = Some("Set a directory URL to use short codes".into());
                return;
            }
            self.multiplayer.error = None;
            let password = std::mem::take(&mut self.multiplayer.setup.join_password);
            self.lobby.fetch(move |endpoint| {
                let (room, invite) = directory::resolve(&endpoint, &code, &password)?;
                Ok(Response::Join(room, invite))
            });
        } else {
            self.start_multiplayer(false);
        }
    }

    pub(super) fn remember_join(&mut self, host: &str) {
        let mut record = self.multiplayer.setup.guest.take().unwrap_or_default();
        if record.endpoint.is_empty() {
            record.direct = std::mem::take(&mut self.multiplayer.last_invite);
            if record.direct.is_empty() {
                return;
            }
            record.info.host = host.to_owned();
            record.info.title = self.editor.document().name().to_owned();
            record.info.code = B64.encode(ring::digest::digest(
                &ring::digest::SHA256,
                record.direct.as_bytes(),
            ));
        }
        self.lobby.book.remember(record);
        self.lobby.save();
    }

    pub(super) fn publish_host(&mut self) -> Result<()> {
        let project = self.current_workspace();
        let s = &mut self.multiplayer;
        let setup = &mut s.setup;
        let p = &mut setup.profile;
        let info = &mut p.record.info;
        if info.title.trim().is_empty() {
            info.title = self.editor.document().name().chars().take(40).collect();
        }
        if info.capacity == 0 {
            info.capacity = 6;
        }
        info.viewers = u8::from(s.policy.viewers);
        info.host = self.options.multiplayer_name.trim().to_owned();
        if p.owner.is_empty() {
            p.owner = B64.encode(wire::secret()?);
        }
        if p.visibility == Visibility::Private {
            p.record.endpoint.clear();
            p.grants.clear();
            info.code.clear();
        } else {
            let endpoint = &self.lobby.book.endpoint;
            ensure!(
                !endpoint.is_empty()
                    && (p.record.endpoint.is_empty() || p.record.endpoint == *endpoint),
                directory::INVALID
            );
            p.record.endpoint = endpoint.clone();
            if info.code.is_empty() {
                info.code = directory::code()?;
            }
            let password = std::mem::take(&mut setup.password);
            ensure!(
                info.protected == 0 || !password.is_empty(),
                directory::PASSWORD
            );
            setup.listing = Some(directory::Listing::start(
                endpoint.clone(),
                info.clone(),
                p.visibility == Visibility::Public,
                p.owner.clone(),
                password,
                &s.invite,
            )?);
        }
        if setup.save
            && let Some(path) = project
        {
            p.project = path.file_name().map(PathBuf::from).unwrap_or(path);
            p.settings = s.settings.clone();
            if p.visibility != Visibility::Private {
                setup.host_id = Some(p.owner.clone());
            }
            self.lobby.book.save_host(p.clone());
            self.lobby.save();
        }
        Ok(())
    }

    pub(super) fn update_listing(&mut self) {
        let s = &mut self.multiplayer;
        let Some(room) = s.session.as_ref().filter(|r| r.host) else {
            return;
        };
        let policy = room.policy();
        if let Some(listing) = s.setup.listing.as_mut()
            && let Some(result) = listing.poll(s.peers.len() + 1, policy.viewers, policy.locked)
        {
            match result {
                Ok(()) => {
                    if s.error.as_deref() == Some(directory::FAILED) {
                        s.error = None
                    }
                }
                Err(error) => s.error = Some(error.to_string()),
            }
        }
        if let Some(id) = &s.setup.host_id
            && let Some(profile) = self.lobby.book.mine.iter_mut().find(|p| p.owner == *id)
        {
            let changed = room.changed_grants();
            if changed.is_some() || profile.record.info.viewers != u8::from(policy.viewers) {
                if let Some(grants) = changed {
                    profile.grants = grants;
                }
                profile.record.info.viewers = u8::from(policy.viewers);
                self.lobby.save();
            }
        }
    }
}

#[cfg(test)]
mod tests;
