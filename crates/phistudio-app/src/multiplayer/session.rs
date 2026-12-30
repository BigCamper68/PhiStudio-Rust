use super::access::{Access, Admission, Grants, Policy, Role, RoomAccess};
use super::routes::{self, Probe, Route};
use super::wire::{self, Wire};
use super::{
    media,
    network::{Channel, Internet, Lease, Settings},
};
use anyhow::{Result, anyhow, ensure};
use phistudio_core::collaboration::{KeyChange, Prepared, Snapshot};
use phistudio_core::collaboration::{Objects, Operation};
use phistudio_core::{
    ProjectOptions,
    room_assets::{Bundle, Download},
};
use phistudio_sdk::PatchOperation as Op;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::{
    collections::BTreeMap,
    net::{Shutdown, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const POLL: Duration = Duration::from_millis(40);
const LIMIT: usize = 5;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Peer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<super::draft::Draft>,
    pub touches: Vec<super::cursors::Cursor>,
    pub cursor: Option<super::cursors::Cursor>,
    pub selection: Vec<u64>,
    pub id: u64,
    #[serde(skip)]
    pub route: Option<Route>,
    pub color_slot: u8,
    pub role: Role,
    pub playing: bool,
    pub activity: u64,
    pub name: String,
    pub line: usize,
    pub beat: f64,
}

impl Peer {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.touches.len() <= 16
                && self.touches.iter().all(|c| c.valid())
                && self.cursor.is_none_or(|c| c.valid())
                && self.draft.as_ref().is_none_or(|d| d.valid())
                && self.selection.len() <= 512
                && self.selection.is_sorted()
                && !self.name.trim().is_empty()
                && self.name.len() <= 64
                && !self.name.contains(char::is_control)
                && self.line < 1_000_000
                && self.beat.is_finite()
                && self.beat.abs() <= 1_000_000_000.,
            "Invalid player details"
        );
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Request {
    upload: bool,
    post: Option<super::chat::Post>,
    seen: u64,
    proposal: Option<[u8; 16]>,
    peer: Peer,
    edits: Vec<Operation>,
    keys: Vec<KeyChange>,
}

#[derive(Serialize, Deserialize)]
struct Response {
    may_upload: bool,
    rejected: bool,
    credit: Option<(u64, super::credits::Credit)>,
    messages: Vec<super::chat::Message>,
    refresh: bool,
    role: Option<Role>,
    peers: Vec<Peer>,
    accepted: bool,
    previously_accepted: bool,
    edits: Vec<Operation>,
    keys: Vec<KeyChange>,
    revision: u64,
}

pub(super) enum Event {
    Review(String, usize, mpsc::Sender<bool>),
    Refreshed,
    Conflict(mpsc::Sender<u64>),
    Ready(String),
    Progress(u64, u64),
    Install {
        temporary: Option<Arc<super::storage::Temporary>>,
        download: Download,
        snapshot: Box<Snapshot>,
        expected: u64,
        reply: mpsc::Sender<Snapshot>,
    },
    Answer(Option<String>),
    Connected(Route),
    Retry(u32),
    Failed(String),
    Poll {
        known: Option<u64>,
        reply: mpsc::Sender<(Peer, Option<Snapshot>)>,
    },
    Apply {
        edit: Box<Prepared>,
        connection: u64,
        author: String,
        reply: mpsc::Sender<Option<Snapshot>>,
    },
    Status {
        role: Role,
        checkpoint: Box<phistudio_core::collaboration::RoomCheckpoint>,
        peers: Vec<Peer>,
        revision: u64,
        synced: Option<u64>,
    },
}

#[derive(Default)]
struct Connections {
    allow_copies: bool,
    save_joined_projects: bool,
    limit: std::sync::atomic::AtomicU16,
    relay: bool,
    credits: super::credits::Credits,
    chat: Mutex<super::chat::Log>,
    published: Mutex<Option<Arc<Bundle>>>,
    imports: Mutex<std::collections::BTreeSet<String>>,
    host_assets: Option<PathBuf>,
    may_upload: AtomicBool,
    #[cfg(test)]
    drop_ack: AtomicBool,
    receipts: Mutex<std::collections::VecDeque<[u8; 16]>>,
    stopped: AtomicBool,
    probe: Mutex<Probe>,
    endpoint: Mutex<Option<quinn::Endpoint>>,
    sockets: Mutex<BTreeMap<u64, TcpStream>>,
    access: Mutex<Access>,
}

#[derive(Clone)]
struct Bridge {
    tx: mpsc::Sender<Event>,
    connections: Arc<Connections>,
}

impl Bridge {
    fn poll(&self, last: Option<&Snapshot>) -> Result<(Peer, Option<Snapshot>)> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(Event::Poll {
                known: last.map(Snapshot::revision),
                reply,
            })
            .map_err(|_| anyhow!("Room closed"))?;
        Ok(rx.recv()?)
    }

    fn apply(&self, edit: Prepared, author: String, connection: u64) -> Result<Option<Snapshot>> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(Event::Apply {
                edit: Box::new(edit),
                connection,
                author,
                reply,
            })
            .map_err(|_| anyhow!("Room closed"))?;
        Ok(rx.recv()?)
    }

    // Serialize publications across peer workers. The UI only queues actual import names.
    fn inventory(&self, initial: &Bundle) -> Result<Arc<Bundle>> {
        let mut current = self.connections.published.lock().unwrap();
        let pending = std::mem::take(&mut *self.connections.imports.lock().unwrap());
        if !pending.is_empty() {
            let assets = self
                .connections
                .host_assets
                .as_deref()
                .ok_or_else(|| anyhow!("Invalid multiplayer resource"))?;
            let delta = Bundle::imports(assets, pending)?;
            *current = Some(Arc::new(
                current.as_deref().unwrap_or(initial).merged(&delta)?,
            ));
        }
        Ok(current
            .get_or_insert_with(|| Arc::new(initial.clone()))
            .clone())
    }

    fn upload(&self, id: u64, wire: &mut Wire, initial: &Bundle) -> Result<()> {
        let allowed = self.connections.host_assets.is_some()
            && self.connections.access.lock().unwrap().can_upload(id);
        wire.send(&allowed)?;
        ensure!(allowed, "Resource uploads are disabled");
        let cache = tempfile::tempdir()?;
        let manifest = media::receive(wire, cache.path(), None, None)?;
        let assets = self
            .connections
            .host_assets
            .as_deref()
            .ok_or_else(|| anyhow!("Invalid multiplayer resource"))?;
        let mut inventory = self.connections.published.lock().unwrap();
        let staged = inventory.as_deref().unwrap_or(initial).prepare_upload(
            &manifest,
            cache.path(),
            assets,
        )?;
        let access = self.connections.access.lock().unwrap();
        ensure!(
            !self.connections.stopped.load(Ordering::Acquire) && access.can_upload(id),
            "Resource uploads are disabled"
        );
        *inventory = Some(Arc::new(staged.publish()?));
        let _ = self.tx.send(Event::Refreshed);
        Ok(())
    }

    fn register(&self, id: u64, socket: &TcpStream) -> Result<()> {
        let mut sockets = self.connections.sockets.lock().unwrap();
        ensure!(
            !self.connections.stopped.load(Ordering::Acquire) && sockets.len() < LIMIT,
            "Room unavailable"
        );
        sockets.insert(id, socket.try_clone()?);
        Ok(())
    }
}

pub(super) struct Project {
    pub save_joined_projects: bool,
    pub root: Option<PathBuf>,
    pub assets: Option<PathBuf>,
    pub options: ProjectOptions,
    pub resume: Option<PathBuf>,
}

pub(super) struct Session {
    connections: Arc<Connections>,
    pub rx: mpsc::Receiver<Event>,
    pub host: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(endpoint) = self.connections.endpoint.lock().unwrap().take() {
            endpoint.close(0u32.into(), b"closed");
        }
        self.connections.stopped.store(true, Ordering::Release);
        for socket in self.connections.sockets.lock().unwrap().values() {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

impl Session {
    pub fn probe(&self) -> Probe {
        *self.connections.probe.lock().unwrap()
    }
    pub fn set_probe(&self, status: Probe) {
        *self.connections.probe.lock().unwrap() = status;
    }
    pub fn start(
        peer: &Peer,
        join: Option<(&str, u64)>,
        settings: Settings,
        project: Project,
        access: RoomAccess,
    ) -> Result<Self> {
        peer.validate()?;
        let Project {
            save_joined_projects,
            root,
            assets,
            options,
            resume,
        } = project;
        let target = join
            .map(|(invite, rev)| wire::parse(invite).map(|address| (address, rev)))
            .transpose()?;
        let (tx, rx) = mpsc::channel();
        let guest_token = access.guest_token;
        let connections = Arc::new(Connections {
            allow_copies: access.allow_copies,
            save_joined_projects,
            access: Mutex::new(Access::new(access)),
            host_assets: assets.clone(),
            relay: !settings.relay.trim().is_empty(),
            credits: super::credits::Credits::new(join.is_none()),
            ..Default::default()
        });
        let bridge = Bridge {
            tx,
            connections: connections.clone(),
        };
        thread::Builder::new()
            .name("multiplayer".into())
            .spawn(move || {
                let result = match target {
                    Some((invite, revision)) => {
                        guest(&bridge, invite, revision, root, resume, guest_token)
                    }
                    None => (|| {
                        let snapshot = bridge
                            .poll(None)?
                            .1
                            .ok_or_else(|| anyhow!("Missing host chart"))?;
                        let bundle = Arc::new(Bundle::capture(
                            snapshot.document(),
                            options,
                            assets.as_deref(),
                        )?);
                        host(&bridge, settings, bundle)
                    })(),
                };
                if let Err(e) = result {
                    let message = if interrupted(&e) {
                        "Room closed".to_owned()
                    } else if e.is::<quinn::ConnectionError>()
                        || e.is::<tokio::time::error::Elapsed>()
                        || e.downcast_ref::<std::io::Error>().is_some_and(|e| {
                            matches!(
                                e.kind(),
                                std::io::ErrorKind::ConnectionRefused
                                    | std::io::ErrorKind::TimedOut
                                    | std::io::ErrorKind::HostUnreachable
                                    | std::io::ErrorKind::NetworkUnreachable
                            )
                        })
                    {
                        "Direct connection failed. Check the address, firewall and NAT.".to_owned()
                    } else {
                        e.to_string()
                    };
                    let _ = bridge.tx.send(Event::Failed(message));
                }
            })?;
        Ok(Self {
            connections,
            rx,
            host: join.is_none(),
        })
    }

    pub fn queue_imports(&self, names: impl IntoIterator<Item = String>) {
        self.connections.imports.lock().unwrap().extend(names);
    }
    pub fn may_upload(&self) -> bool {
        self.host || self.connections.may_upload.load(Ordering::Acquire)
    }
    pub fn upload_enabled(&self, id: u64) -> bool {
        self.connections.access.lock().unwrap().upload_enabled(id)
    }
    pub fn set_upload(&self, id: u64, enabled: bool) {
        self.connections
            .access
            .lock()
            .unwrap()
            .set_upload(id, enabled);
    }
    pub fn limits(&self, options: &phistudio_core::PresenceOptions) {
        self.connections
            .limit
            .store(options.deletion_limit, Ordering::Relaxed);
        self.chat().lock().unwrap().limit = options.chat_limit;
    }
    pub fn credits(&self) -> &super::credits::Credits {
        &self.connections.credits
    }
    pub fn chat(&self) -> &Mutex<super::chat::Log> {
        &self.connections.chat
    }

    pub fn guests(&self) -> Vec<Peer> {
        self.connections.access.lock().unwrap().peers(0)
    }
    pub fn changed_grants(&self) -> Option<Grants> {
        self.connections.access.lock().unwrap().changed_grants()
    }
    pub fn policy(&self) -> Policy {
        self.connections.access.lock().unwrap().policy
    }
    pub fn set_policy(&self, policy: Policy) {
        if self.host {
            self.connections.access.lock().unwrap().policy = policy;
        }
    }
    pub fn change_role(&self, id: u64, role: Option<Role>) {
        if self.host {
            self.connections.access.lock().unwrap().change(id, role);
        }
    }
    pub fn can_apply(&self, connection: u64) -> bool {
        if !self.host {
            return connection == 0;
        }
        self.connections
            .access
            .lock()
            .unwrap()
            .permission(connection)
            == Some(Role::Editor)
    }
}

fn signal(socket: &mut TcpStream, expected: u8) -> Result<()> {
    use std::io::Read;
    let mut byte = [0];
    socket.read_exact(&mut byte)?;
    ensure!(byte[0] == expected, "Room unavailable");
    Ok(())
}

fn rendezvous(address: std::net::SocketAddr, key: &[u8; 16], host: bool) -> Result<TcpStream> {
    use std::io::Write;
    routes::check_destination(address)?;
    let mut socket = TcpStream::connect_timeout(&address, Duration::from_secs(6))?;
    socket.set_read_timeout(Some(Duration::from_secs(6)))?;
    socket.set_write_timeout(Some(Duration::from_secs(6)))?;
    let mut header = vec![if host { b'H' } else { b'G' }];
    header.extend_from_slice(ring::digest::digest(&ring::digest::SHA256, key).as_ref());
    socket.write_all(&header)?;
    Ok(socket)
}

fn relay_host(
    bridge: &Bridge,
    address: std::net::SocketAddr,
    key: [u8; 16],
    bundle: Arc<Bundle>,
) -> Result<()> {
    let mut id = 0;
    while !bridge.connections.stopped.load(Ordering::Acquire) {
        let mut socket = rendezvous(address, &key, true)?;
        signal(&mut socket, b'R')?;
        if id == 0 {
            let _ = bridge.tx.send(Event::Ready(format!(
                "relay:{}",
                wire::invite(address, &key)
            )));
        }
        id += 1;
        socket.set_read_timeout(Some(Duration::from_secs(35)))?;
        if signal(&mut socket, b'P').is_err() {
            continue;
        }
        if bridge.register(id, &socket).is_ok() {
            let worker = bridge.clone();
            let files = bundle.clone();
            thread::Builder::new()
                .name("relay-peer".into())
                .spawn(move || {
                    let _ = serve(&worker, id, Channel::Tcp(socket), key, &files);
                    worker.connections.access.lock().unwrap().disconnect(id);
                    worker.connections.sockets.lock().unwrap().remove(&id);
                })?;
        }
    }
    Ok(())
}

fn host(bridge: &Bridge, settings: Settings, bundle: Arc<Bundle>) -> Result<()> {
    let key = wire::secret()?;
    if !settings.relay.trim().is_empty() {
        return relay_host(bridge, settings.relay.trim().parse()?, key, bundle);
    }
    if settings.p2p {
        return internet_host(bridge, key, settings.port()?, bundle);
    }
    let bind = if settings.ipv6 { "::" } else { "0.0.0.0" };
    let listener = TcpListener::bind((bind, settings.port()?)).map_err(|error| {
        if settings.ipv6 && error.kind() != std::io::ErrorKind::AddrInUse {
            anyhow!(routes::NO_IPV6)
        } else {
            error.into()
        }
    })?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let mut lease = if settings.router.is_empty() || settings.ipv6 {
        None
    } else {
        Some(Lease::open(&settings.router, port)?)
    };
    let mut address = lease
        .as_ref()
        .map_or(settings.address(port)?, |l| l.address);
    let _ = bridge.tx.send(Event::Ready(wire::invite(address, &key)));
    let mut id = 0;
    while !bridge.connections.stopped.load(Ordering::Acquire) {
        if let Some(l) = &mut lease {
            l.renew()?;
            if address != l.address {
                address = l.address;
                let _ = bridge.tx.send(Event::Ready(wire::invite(address, &key)));
            }
        }
        match listener.accept() {
            Ok((socket, _)) => {
                id += 1;
                if bridge.register(id, &socket).is_ok() {
                    let worker = bridge.clone();
                    let files = bundle.clone();
                    thread::Builder::new()
                        .name("room-peer".into())
                        .spawn(move || {
                            let _ = serve(&worker, id, Channel::Tcp(socket), key, &files);
                            worker.connections.access.lock().unwrap().disconnect(id);
                            worker.connections.sockets.lock().unwrap().remove(&id);
                        })?;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(POLL),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::Interrupted | std::io::ErrorKind::ConnectionAborted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn internet_host(bridge: &Bridge, key: [u8; 16], port: u16, bundle: Arc<Bundle>) -> Result<()> {
    let mut net = Internet::new(port, None, !cfg!(test))?;
    *bridge.connections.endpoint.lock().unwrap() = Some(net.endpoint.clone());
    let _ = bridge.tx.send(Event::Ready(net.offer(&key)));
    let mut id = 0;
    let mut workers: Vec<thread::JoinHandle<()>> = Vec::new();
    while !bridge.connections.stopped.load(Ordering::Acquire) {
        net.maintain(
            &mut bridge.connections.probe.lock().unwrap(),
            std::time::Instant::now(),
        );
        let Ok(Some(incoming)) = net
            .runtime
            .block_on(async { tokio::time::timeout(POLL, net.endpoint.accept()).await })
        else {
            continue;
        };
        workers.retain(|w| !w.is_finished());
        if workers.len() >= LIMIT {
            incoming.refuse();
            continue;
        }
        id += 1;
        let worker = bridge.clone();
        let runtime = net.runtime.clone();
        let files = bundle.clone();
        workers.push(
            thread::Builder::new()
                .name("internet-peer".into())
                .spawn(move || {
                    let result = runtime.block_on(async {
                        tokio::time::timeout(Duration::from_secs(30), async {
                            let connection = incoming.await?;
                            let streams = connection.accept_bi().await?;
                            Ok::<_, anyhow::Error>(Channel::quic(
                                runtime.clone(),
                                connection,
                                streams,
                            ))
                        })
                        .await
                    });
                    if let Ok(Ok(socket)) = result {
                        let _ = serve(&worker, id, socket, key, &files);
                    }
                    worker.connections.access.lock().unwrap().disconnect(id);
                })?,
        );
    }
    Ok(())
}

fn serve(bridge: &Bridge, id: u64, socket: Channel, key: [u8; 16], bundle: &Bundle) -> Result<()> {
    let remote = socket.remote()?;
    let route = if bridge.connections.relay {
        Route::Relay
    } else {
        Route::from_peer(remote, matches!(socket, Channel::Quic { .. }))
    };
    let mut wire = Wire::open(socket, &key, true)?;
    let token = wire.receive()?;
    let admission = bridge.connections.access.lock().unwrap().admit(id, token);
    if !matches!(admission, Admission::Allowed) {
        wire.send(&admission)?;
        return Ok(());
    }
    // Older clients must not publish a restricted room before learning its policy.
    wire.send(&Admission::Joined {
        allow_copies: bridge.connections.allow_copies,
    })?;
    bridge.connections.probe.lock().unwrap().confirm(remote);
    let mut sent = bridge.inventory(bundle)?;
    media::serve(&mut wire, &sent)?;
    let mut last: Option<Snapshot> = None;
    let mut objects = Objects::default();
    loop {
        let mut request: Request = wire.receive()?;
        request.peer.route = Some(route);
        request.peer.validate()?;
        if request.upload {
            bridge.upload(id, &mut wire, bundle)?;
        }
        let initial_download = last.is_none();
        let (host, mut current) = bridge.poll(last.as_ref())?;
        let mut peers = vec![host];
        let role = {
            let mut access = bridge.connections.access.lock().unwrap();
            let role = access.update(id, request.peer.clone());
            if role.is_some()
                && let Some(post) = request.post
                && let Some(peer) = access.sender(id)
            {
                bridge.connections.chat.lock().unwrap().submit(peer, post);
            }
            peers.extend(access.peers(id));
            role
        };
        if role.is_none() {
            wire.send(&Response {
                may_upload: false,
                rejected: false,
                credit: None,
                messages: vec![],
                refresh: false,
                role,
                peers: vec![],
                accepted: false,
                previously_accepted: false,
                edits: vec![],
                keys: vec![],
                revision: 0,
            })?;
            return Ok(());
        }
        let previously_accepted = last.is_none()
            && request
                .proposal
                .is_some_and(|id| bridge.connections.receipts.lock().unwrap().contains(&id));
        let mut accepted = false;
        let mut rejected = false;
        if role == Some(Role::Editor)
            && current.is_none()
            && (!request.edits.is_empty() || !request.keys.is_empty())
        {
            let base = last.as_ref().ok_or_else(|| anyhow!("Missing base"))?;
            let mut next = objects.clone();
            let (patch, reset) = next.decode(request.edits)?;
            if let Some(edit) = base.prepare_room(patch, &request.keys, false)? {
                let limit = usize::from(bridge.connections.limit.load(Ordering::Relaxed));
                if limit > 0 && !request.keys.is_empty() {
                    let count = edit.removed_objects();
                    if count >= limit {
                        let (reply, rx) = mpsc::channel();
                        bridge
                            .tx
                            .send(Event::Review(request.peer.name.clone(), count, reply))
                            .map_err(|_| anyhow!("Room closed"))?;
                        rejected = !rx.recv()?;
                    }
                }
                if !rejected {
                    current = bridge.apply(edit, request.peer.name, id)?;
                }
                if let Some(applied) = &current {
                    if let Some(proposal) = request.proposal {
                        let mut receipts = bridge.connections.receipts.lock().unwrap();
                        receipts.push_back(proposal);
                        if receipts.len() > 2048 {
                            receipts.pop_front();
                        }
                    }
                    accepted = true;
                    if reset {
                        next.reset(applied)
                    }
                    objects = next;
                } else {
                    current = bridge.poll(None)?.1;
                }
            }
        }
        let edits = match (&last, &current) {
            (None, Some(next)) => {
                objects.reset(next);
                vec![Operation::Field(Op::Replace {
                    path: String::new(),
                    value: next.root().clone(),
                })]
            }
            (Some(old), Some(next)) if !accepted => {
                let edits = objects.encode(old, next);
                if objects.decode(edits.clone())?.1 {
                    objects.reset(next)
                }
                edits
            }
            _ => vec![],
        };
        let keys = match &current {
            Some(next) if !accepted => next.key_changes(last.as_ref()),
            _ => vec![],
        };
        last = current.or(last);
        let revision = last
            .as_ref()
            .ok_or_else(|| anyhow!("Missing host chart"))?
            .revision();
        #[cfg(test)]
        if accepted && bridge.connections.drop_ack.swap(false, Ordering::Relaxed) {
            return Ok(());
        }
        let role = bridge.connections.access.lock().unwrap().permission(id);
        let next = bridge.inventory(bundle)?;
        let refresh = role.is_some() && !Arc::ptr_eq(&sent, &next);
        let may_upload = bridge.connections.host_assets.is_some()
            && bridge.connections.access.lock().unwrap().can_upload(id);
        let messages = bridge.connections.chat.lock().unwrap().since(request.seen);
        let credit = match request.peer.selection.as_slice() {
            [key] => bridge
                .connections
                .credits
                .get(*key)
                .map(|credit| (*key, credit)),
            _ => None,
        };
        wire.send(&Response {
            may_upload,
            rejected,
            credit,
            messages,
            refresh,
            role,
            peers,
            accepted,
            previously_accepted,
            edits,
            keys,
            revision,
        })?;
        if refresh {
            // The first reply can race an import before the guest has
            // installed its project. It still needs a complete inventory.
            if initial_download {
                media::serve(&mut wire, &next)?;
            } else {
                media::serve(&mut wire, &next.changes_since(&sent))?;
            }
            sent = next;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[derive(Default)]
struct Guest {
    temporary: Option<Arc<super::storage::Temporary>>,
    assets: Option<PathBuf>,
    room: [u8; 32],
    base: Option<Snapshot>,
    recovered: Option<phistudio_core::collaboration::RoomKeys>,
    inflight: Option<([u8; 16], Snapshot)>,
    admitted: bool,
    upload: Option<Bundle>,
    retries: u32,
}

fn interrupted(error: &anyhow::Error) -> bool {
    error.downcast_ref::<std::io::Error>().is_some_and(|e| {
        matches!(
            e.kind(),
            std::io::ErrorKind::UnexpectedEof
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::BrokenPipe
        )
    })
}

fn guest(
    bridge: &Bridge,
    invite: wire::Invitation,
    starting_revision: u64,
    root: Option<PathBuf>,
    resume: Option<PathBuf>,
    guest_token: Option<[u8; 16]>,
) -> Result<()> {
    let wire::Invitation {
        relay,
        address,
        key,
        certificate: cert,
        lan,
    } = invite;
    let token = match guest_token {
        Some(token) => token,
        None => wire::secret()?,
    };
    let mut state = Guest::default();
    state
        .room
        .copy_from_slice(ring::digest::digest(&ring::digest::SHA256, &key).as_ref());
    if let Some(chart) = resume {
        state.assets = chart.parent().map(|dir| dir.join("assets"));
        let local = bridge
            .poll(None)?
            .1
            .ok_or_else(|| anyhow!("Missing local chart"))?;
        let root = root
            .as_deref()
            .ok_or_else(|| anyhow!("No matching room checkpoint"))?;
        let (base, keys) = phistudio_core::collaboration::RoomCheckpoint::restore(
            root,
            &chart,
            local.document(),
            state.room,
        )?;
        state.base = Some(base);
        state.recovered = Some(keys);
    }
    loop {
        if bridge.connections.stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut missing_mapping = false;
        let result = (|| -> Result<()> {
            let (channel, route) = if relay {
                let mut socket = rendezvous(address, &key, false)?;
                bridge.register(0, &socket)?;
                signal(&mut socket, b'P')?;
                (Channel::Tcp(socket), Route::Relay)
            } else if let Some(cert) = &cert {
                let net = Internet::new(0, Some(cert), !cfg!(test))?;
                *bridge.connections.endpoint.lock().unwrap() = Some(net.endpoint.clone());
                missing_mapping = net.external.ip().is_unspecified();
                let answer = (!missing_mapping).then(|| net.external.to_string());
                let _ = bridge.tx.send(Event::Answer(answer));
                net.connect(address, lan)?
            } else {
                routes::check_destination(address)?;
                let socket = TcpStream::connect_timeout(&address, Duration::from_secs(6))?;
                bridge.register(0, &socket)?;
                (Channel::Tcp(socket), Route::from_peer(address, false))
            };
            let mut wire = Wire::open(channel, &key, false)?;
            wire.send(&token)?;
            let allow_copies = match wire.receive::<Admission>()? {
                Admission::Locked => anyhow::bail!("The room is locked."),
                Admission::Removed => anyhow::bail!("The host removed you from the room."),
                Admission::Allowed => false,
                Admission::Joined { allow_copies } => allow_copies,
            };
            if !state.admitted {
                let persistent =
                    allow_copies && bridge.connections.save_joined_projects && root.is_some();
                ensure!(
                    state.recovered.is_none() || persistent,
                    "Local copies are disabled"
                );
                if !persistent {
                    state.temporary = Some(Arc::new(super::storage::Temporary::new(
                        root.as_deref(),
                        allow_copies,
                    )?));
                }
            } else {
                ensure!(
                    state.temporary.as_ref().is_none_or(|t| t.allow_copies) == allow_copies,
                    "Room permissions changed"
                );
            }
            let storage = state.temporary.as_ref().map(|t| t.path().to_owned());
            let _ = bridge.tx.send(Event::Connected(route));
            state.run(
                bridge,
                &mut wire,
                starting_revision,
                storage
                    .as_deref()
                    .or(root.as_deref())
                    .ok_or_else(|| anyhow!("Missing room storage"))?,
            )
        })();
        let Err(error) = result else { return Ok(()) };
        if bridge.connections.stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        let network = error.is::<std::io::Error>()
            || error.is::<quinn::ConnectionError>()
            || error.is::<quinn::ReadExactError>()
            || error.is::<quinn::WriteError>()
            || error.is::<tokio::time::error::Elapsed>();
        if !state.admitted && state.base.is_none() {
            if cert.is_some()
                && (error.is::<tokio::time::error::Elapsed>()
                    || matches!(
                        error.downcast_ref::<quinn::ConnectionError>(),
                        Some(quinn::ConnectionError::TimedOut)
                    ))
            {
                if missing_mapping {
                    anyhow::bail!("STUN unavailable");
                }
                anyhow::bail!(
                    "P2P connection timed out. Retry and send your address to the host. Both networks must allow UDP."
                );
            }
            if interrupted(&error) {
                anyhow::bail!(
                    "Connection interrupted before joining. Keep the host app open and check the invitation."
                );
            }
            return Err(error);
        }
        if !network || state.retries >= 4 {
            return Err(error);
        }
        state.retries += 1;
        let _ = bridge.tx.send(Event::Retry(state.retries));
        thread::sleep(Duration::from_millis(150 << state.retries));
    }
}

impl Guest {
    fn run(
        &mut self,
        bridge: &Bridge,
        wire: &mut Wire,
        starting_revision: u64,
        root: &std::path::Path,
    ) -> Result<()> {
        // Keep the transfer cache alive from the first offset through publication and retries.
        let _lease = phistudio_core::storage_cleanup::Session::open(root)?;
        self.admitted = true;
        let mut manifest = media::receive(wire, root, Some(&bridge.tx), self.assets.as_deref())?;
        let mut local: Option<Snapshot> = None;
        let mut objects = Objects::default();
        let mut first = true;
        let mut pending = false;
        loop {
            let (peer, fresh) = bridge.poll(local.as_ref())?;
            pending |= fresh.is_some();
            let mut snapshot = fresh
                .or(local)
                .ok_or_else(|| anyhow!("Missing local chart"))?;
            let edits = match &self.base {
                Some(old) if pending && !first => objects.encode(old, &snapshot),
                _ => vec![],
            };
            let keys = if pending && !first {
                snapshot.key_changes(self.base.as_ref())
            } else {
                vec![]
            };
            pending = !edits.is_empty() || !keys.is_empty();
            if pending {
                self.inflight = Some((wire::secret()?, snapshot.clone()));
            }
            let (post, seen) = {
                let mut log = bridge.connections.chat.lock().unwrap();
                (log.outgoing.pop_front(), log.last())
            };
            if !first && self.upload.is_none() {
                let names = std::mem::take(&mut *bridge.connections.imports.lock().unwrap());
                if !names.is_empty() {
                    let assets = self
                        .assets
                        .as_deref()
                        .ok_or_else(|| anyhow!("Invalid multiplayer resource"))?;
                    self.upload = Some(Bundle::imports(assets, names)?);
                }
            }
            let request = Request {
                upload: !first && self.upload.is_some(),
                post,
                seen,
                peer,
                edits,
                keys,
                proposal: self.inflight.as_ref().map(|p| p.0),
            };
            wire.send(&request)?;
            if request.upload
                && let Some(delta) = &self.upload
            {
                ensure!(wire.receive::<bool>()?, "Resource uploads are disabled");
                media::serve(wire, delta)?;
            }
            let response: Response = wire.receive()?;
            if request.upload {
                self.upload = None;
            }
            bridge.connections.may_upload.store(
                response.may_upload && self.assets.is_some(),
                Ordering::Release,
            );
            // Install files before publishing a chart revision that may reference them.
            if response.refresh {
                manifest = media::receive(wire, root, Some(&bridge.tx), self.assets.as_deref())?;
            }
            let role = response
                .role
                .ok_or_else(|| anyhow!("The host removed you from the room."))?;
            ensure!(role != Role::Host, "Invalid roster");
            ensure!(
                role != Role::Viewer || !pending || response.accepted,
                "Editing permission changed."
            );
            ensure!(
                !response.peers.is_empty() && response.peers.len() <= LIMIT,
                "Invalid roster"
            );
            bridge.connections.credits.receive(response.credit);
            ensure!(response.messages.len() <= 16, "Invalid chat batch");
            for message in response.messages {
                bridge.connections.chat.lock().unwrap().append(message);
            }
            for p in &response.peers {
                p.validate()?;
            }
            if let Some((_, sent)) = self.inflight.take()
                && first
                && response.previously_accepted
            {
                self.base = Some(sent);
            }
            if response.accepted {
                ensure!(
                    pending && response.edits.is_empty() && response.keys.is_empty(),
                    "Unexpected acknowledgement"
                );
                if objects.decode(request.edits)?.1 {
                    objects.reset(&snapshot)
                }
                self.base = Some(snapshot.clone());
                pending = false;
            } else if response.rejected || !response.edits.is_empty() || !response.keys.is_empty() {
                let (patch, reset) = objects.decode(response.edits)?;
                // No local edits: apply the received operation directly. A
                // racing gesture falls through to the three-way merge below.
                let direct = if !first
                    && !pending
                    && let Some(edit) =
                        snapshot.prepare_room(patch.clone(), &response.keys, false)?
                {
                    bridge.apply(edit, response.peers[0].name.clone(), 0)?
                } else {
                    None
                };
                if let Some(applied) = direct {
                    snapshot = applied;
                    if reset {
                        objects.reset(&snapshot)
                    }
                    self.base = Some(snapshot.clone());
                } else {
                    let base = self.base.as_ref().unwrap_or(&snapshot);
                    let remote = base
                        .prepare_room(patch, &response.keys, first)?
                        .map_or_else(|| base.clone(), |edit| edit.result());
                    if reset {
                        objects.reset(&remote)
                    }
                    if self.base.is_none() {
                        ensure!(
                            snapshot.revision() == starting_revision,
                            "Chart changed while joining"
                        );
                        let download = Download::prepare(root, remote.document(), &manifest)?;
                        let (reply, rx) = mpsc::channel();
                        self.assets = Some(download.assets_path());
                        let _ = bridge.tx.send(Event::Install {
                            temporary: self.temporary.clone(),
                            download,
                            snapshot: Box::new(remote.clone()),
                            expected: starting_revision,
                            reply,
                        });
                        snapshot = rx
                            .recv()
                            .map_err(|_| anyhow!("Chart changed while joining"))?;
                    } else {
                        loop {
                            ensure!(
                                (self.base.is_some() && self.recovered.is_none())
                                    || snapshot.revision() == starting_revision,
                                "Chart changed while joining"
                            );
                            let merged = snapshot.merge_room(
                                self.base.as_ref(),
                                &remote,
                                self.recovered.as_ref(),
                            );
                            let (edit, has_pending) = match merged {
                                Ok(result) if !response.rejected => result,
                                Ok(_) | Err(_) if self.base.is_some() => {
                                    // Never discard a gesture made after the decision.
                                    let (reply, rx) = mpsc::channel();
                                    bridge
                                        .tx
                                        .send(Event::Conflict(reply))
                                        .map_err(|_| anyhow!("Room closed"))?;
                                    let revision = rx.recv()?;
                                    if revision != snapshot.revision() {
                                        snapshot = bridge
                                            .poll(None)?
                                            .1
                                            .ok_or_else(|| anyhow!("Missing local chart"))?;
                                        continue;
                                    }
                                    snapshot.merge_room(None, &remote, None)?
                                }
                                Ok(_) => anyhow::bail!("Invalid roster"),
                                Err(error) => return Err(error.into()),
                            };
                            pending = has_pending;
                            let Some(edit) = edit else {
                                break;
                            };
                            if let Some(applied) =
                                bridge.apply(edit, response.peers[0].name.clone(), 0)?
                            {
                                snapshot = applied;
                                break;
                            }
                            snapshot = bridge
                                .poll(None)?
                                .1
                                .ok_or_else(|| anyhow!("Missing local chart"))?;
                        }
                    }
                    self.recovered = None;
                    self.base = Some(if pending { remote } else { snapshot.clone() });
                }
            }
            ensure!(self.base.is_some(), "Missing initial chart");
            self.retries = 0;
            first = false;
            let _ = bridge.tx.send(Event::Status {
                role,
                checkpoint: Box::new(phistudio_core::collaboration::RoomCheckpoint {
                    room: self.room,
                    base: self
                        .base
                        .clone()
                        .ok_or_else(|| anyhow!("Missing initial chart"))?,
                }),
                peers: response.peers,
                revision: response.revision,
                synced: (!pending).then_some(snapshot.revision()),
            });
            local = Some(snapshot);
            thread::sleep(POLL);
        }
    }
}

#[cfg(test)]
impl Session {
    pub fn drop_next_ack(&self) {
        self.connections.drop_ack.store(true, Ordering::Relaxed);
    }
    pub fn break_link(&self) {
        let peers = self.connections.sockets.lock().unwrap();
        peers.get(&0).unwrap().shutdown(Shutdown::Both).unwrap();
    }
}
