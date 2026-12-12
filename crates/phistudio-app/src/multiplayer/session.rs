use super::wire::{self, Wire};
use anyhow::{Result, anyhow, ensure};
use phistudio_core::collaboration::{Prepared, Snapshot, changes, merge};
use phistudio_sdk::PatchOperation as Op;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    net::{Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const POLL: Duration = Duration::from_millis(180);
const LIMIT: usize = 5;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Peer {
    pub name: String,
    pub line: usize,
    pub beat: f64,
}

impl Peer {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.trim().is_empty()
                && self.name.len() <= 64
                && !self.name.contains(char::is_control)
                && self.line < 1_000_000
                && self.beat.is_finite(),
            "Invalid player details"
        );
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Request {
    peer: Peer,
    edits: Vec<Op>,
}

#[derive(Serialize, Deserialize)]
struct Response {
    peers: Vec<Peer>,
    accepted: bool,
    edits: Vec<Op>,
    revision: u64,
}

pub(super) enum Event {
    Ready(String),
    Failed(String),
    Poll {
        known: Option<u64>,
        reply: mpsc::Sender<(Peer, Option<Snapshot>)>,
    },
    Apply {
        edit: Prepared,
        author: String,
        reply: mpsc::Sender<Option<Snapshot>>,
    },
    Status {
        peers: Vec<Peer>,
        revision: u64,
        synced: Option<u64>,
    },
}

#[derive(Default)]
struct Connections {
    stopped: AtomicBool,
    sockets: Mutex<BTreeMap<u64, TcpStream>>,
    peers: Mutex<BTreeMap<u64, Peer>>,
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

    fn apply(&self, edit: Prepared, author: String) -> Result<Option<Snapshot>> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(Event::Apply {
                edit,
                author,
                reply,
            })
            .map_err(|_| anyhow!("Room closed"))?;
        Ok(rx.recv()?)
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

pub(super) struct Session {
    connections: Arc<Connections>,
    pub rx: mpsc::Receiver<Event>,
    pub host: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.connections.stopped.store(true, Ordering::Release);
        for socket in self.connections.sockets.lock().unwrap().values() {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

impl Session {
    pub fn start(peer: &Peer, join: Option<(&str, u64)>) -> Result<Self> {
        peer.validate()?;
        let target = join
            .map(|(invite, rev)| wire::parse(invite).map(|address| (address, rev)))
            .transpose()?;
        let (tx, rx) = mpsc::channel();
        let connections = Arc::new(Connections::default());
        let bridge = Bridge {
            tx,
            connections: connections.clone(),
        };
        thread::Builder::new()
            .name("multiplayer".into())
            .spawn(move || {
                let result = match target {
                    Some(((address, key), revision)) => guest(&bridge, address, key, revision),
                    None => host(&bridge),
                };
                if let Err(e) = result {
                    let message = if e.downcast_ref::<std::io::Error>().is_some_and(|e| {
                        matches!(
                            e.kind(),
                            std::io::ErrorKind::UnexpectedEof
                                | std::io::ErrorKind::ConnectionReset
                                | std::io::ErrorKind::BrokenPipe
                        )
                    }) {
                        "Room closed".to_owned()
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

    pub fn guests(&self) -> Vec<Peer> {
        self.connections
            .peers
            .lock()
            .unwrap()
            .values()
            .cloned()
            .collect()
    }
}

fn local_ip() -> Option<std::net::IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // Route lookup only. No datagram is sent.
    socket.connect("192.0.2.1:80").ok()?;
    Some(socket.local_addr().ok()?.ip())
}

fn host(bridge: &Bridge) -> Result<()> {
    let listener = TcpListener::bind("0.0.0.0:0")?;
    listener.set_nonblocking(true)?;
    let key = wire::secret()?;
    let ip = local_ip().unwrap_or(std::net::Ipv4Addr::LOCALHOST.into());
    let address = SocketAddr::new(ip, listener.local_addr()?.port());
    let _ = bridge.tx.send(Event::Ready(wire::invite(address, &key)));
    let mut id = 0;
    while !bridge.connections.stopped.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((socket, _)) => {
                id += 1;
                if bridge.register(id, &socket).is_ok() {
                    let worker = bridge.clone();
                    thread::Builder::new()
                        .name("room-peer".into())
                        .spawn(move || {
                            let _ = serve(&worker, id, socket, key);
                            worker.connections.peers.lock().unwrap().remove(&id);
                            worker.connections.sockets.lock().unwrap().remove(&id);
                        })?;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(POLL),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

// The host editor serializes proposals. Each connection knows exactly which
// snapshot the guest last saw because there is only one request in flight.
fn serve(bridge: &Bridge, id: u64, socket: TcpStream, key: [u8; 16]) -> Result<()> {
    let mut wire = Wire::open(socket, &key, true)?;
    let mut last: Option<Snapshot> = None;
    loop {
        let request: Request = wire.receive()?;
        request.peer.validate()?;
        let (host, mut current) = bridge.poll(last.as_ref())?;
        let mut peers = vec![host];
        {
            let mut active = bridge.connections.peers.lock().unwrap();
            active.insert(id, request.peer.clone());
            peers.extend(
                active
                    .iter()
                    .filter(|(other, _)| **other != id)
                    .map(|(_, p)| p.clone()),
            );
        }
        let mut accepted = false;
        if current.is_none() && !request.edits.is_empty() {
            let base = last.as_ref().ok_or_else(|| anyhow!("Missing base"))?;
            if let Some(edit) = base.prepare(request.edits)? {
                current = bridge.apply(edit, request.peer.name)?;
                accepted = current.is_some();
                if !accepted {
                    current = bridge.poll(None)?.1;
                }
            }
        }
        let edits = match (&last, &current) {
            (None, Some(next)) => vec![Op::Replace {
                path: String::new(),
                value: next.root().clone(),
            }],
            (Some(old), Some(next)) if !accepted => changes(old.root(), next.root()),
            _ => Vec::new(),
        };
        last = current.or(last);
        let revision = last
            .as_ref()
            .ok_or_else(|| anyhow!("Missing host chart"))?
            .revision();
        wire.send(&Response {
            peers,
            accepted,
            edits,
            revision,
        })?;
        thread::sleep(Duration::from_millis(35));
    }
}

fn guest(
    bridge: &Bridge,
    address: SocketAddr,
    key: [u8; 16],
    starting_revision: u64,
) -> Result<()> {
    let socket = TcpStream::connect_timeout(&address, Duration::from_secs(8))?;
    bridge.register(0, &socket)?;
    let mut wire = Wire::open(socket, &key, false)?;
    let mut local: Option<Snapshot> = None;
    let mut base: Option<Snapshot> = None;
    let mut pending = false;
    loop {
        let (peer, fresh) = bridge.poll(local.as_ref())?;
        pending |= fresh.is_some();
        let mut snapshot = fresh
            .or(local)
            .ok_or_else(|| anyhow!("Missing local chart"))?;
        let edits = match &base {
            Some(old) if pending => changes(old.root(), snapshot.root()),
            _ => Vec::new(),
        };
        pending = !edits.is_empty();
        wire.send(&Request { peer, edits })?;
        let response: Response = wire.receive()?;
        ensure!(
            !response.peers.is_empty() && response.peers.len() <= LIMIT,
            "Invalid roster"
        );
        for p in &response.peers {
            p.validate()?;
        }
        if response.accepted {
            ensure!(
                pending && response.edits.is_empty(),
                "Unexpected acknowledgement"
            );
            base = Some(snapshot.clone());
            pending = false;
        } else if !response.edits.is_empty() {
            let remote = base.as_ref().unwrap_or(&snapshot).updated(response.edits)?;
            loop {
                let merged = if let Some(old) = &base {
                    merge(old.root(), snapshot.root(), remote.root())?
                } else {
                    ensure!(
                        snapshot.revision() == starting_revision,
                        "Chart changed while joining"
                    );
                    remote.root().clone()
                };
                pending = merged != *remote.root();
                let Some(edit) = snapshot.prepare(changes(snapshot.root(), &merged))? else {
                    break;
                };
                if let Some(applied) = bridge.apply(edit, response.peers[0].name.clone())? {
                    snapshot = applied;
                    break;
                }
                snapshot = bridge
                    .poll(None)?
                    .1
                    .ok_or_else(|| anyhow!("Missing local chart"))?;
            }
            base = Some(remote);
        }
        ensure!(base.is_some(), "Missing initial chart");
        let _ = bridge.tx.send(Event::Status {
            peers: response.peers,
            revision: response.revision,
            synced: (!pending).then_some(snapshot.revision()),
        });
        local = Some(snapshot);
        thread::sleep(POLL);
    }
}
