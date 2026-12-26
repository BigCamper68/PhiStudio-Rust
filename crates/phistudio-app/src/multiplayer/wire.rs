//! A room invite carries a random 128-bit secret. Both peers contribute fresh
//! randomness to each connection, with distinct keys per direction.
use super::network::Channel;
use anyhow::{Result, anyhow, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    aead, hmac,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

const MAX_FRAME: usize = 16 * 1024 * 1024;
const MAGIC: &[u8; 4] = b"PSM5";
const AUTH: &str = "Invalid invitation or damaged message";

pub(super) fn secret() -> Result<[u8; 16]> {
    let mut key = [0; 16];
    SystemRandom::new()
        .fill(&mut key)
        .map_err(|_| anyhow!("Random source unavailable"))?;
    Ok(key)
}

pub(super) fn invite(address: SocketAddr, key: &[u8; 16]) -> String {
    format!("{address}#{}", URL_SAFE_NO_PAD.encode(key))
}

pub(super) struct Invitation {
    pub relay: bool,
    pub address: SocketAddr,
    pub key: [u8; 16],
    pub certificate: Option<Vec<u8>>,
    pub lan: Option<SocketAddr>,
}

pub(super) fn parse(text: &str) -> Result<Invitation> {
    fn decode(text: &str) -> Option<Invitation> {
        let text = text.trim();
        let relay = text.starts_with("relay:");
        let mut parts = text.strip_prefix("relay:").unwrap_or(text).split('~');
        let (address, code) = parts.next()?.split_once('#')?;
        let address: SocketAddr = address.parse().ok()?;
        let key = URL_SAFE_NO_PAD.decode(code).ok()?.try_into().ok()?;
        let certificate = match parts.next() {
            Some(data) if address.is_ipv4() && !data.is_empty() => {
                Some(URL_SAFE_NO_PAD.decode(data).ok()?)
            }
            Some(_) => return None,
            None => None,
        };
        let lan = if let Some(text) = parts.next() {
            let local: SocketAddr = text.parse().ok()?;
            if !matches!(local.ip(), IpAddr::V4(ip) if ip.is_private()) || local.port() == 0 {
                return None;
            }
            Some(local)
        } else {
            None
        };
        ((!relay || certificate.is_none()) && parts.next().is_none() && address.port() > 0)
            .then_some(Invitation {
                relay,
                address,
                key,
                certificate,
                lan,
            })
    }
    ensure!(text.len() <= 2048, "Invalid invitation");
    decode(text).ok_or_else(|| anyhow!("Invalid invitation"))
}

struct Direction {
    key: aead::LessSafeKey,
    sequence: u64,
}

impl Direction {
    fn nonce(&mut self) -> Result<aead::Nonce> {
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| anyhow!("Sequence exhausted"))?;
        let mut bytes = [0; 12];
        bytes[4..].copy_from_slice(&self.sequence.to_be_bytes());
        Ok(aead::Nonce::assume_unique_for_key(bytes))
    }
}

pub(super) struct Wire {
    socket: Channel,
    tx: Direction,
    rx: Direction,
}

impl Wire {
    pub fn open(mut socket: Channel, key: &[u8; 16], host: bool) -> Result<Self> {
        if let Channel::Tcp(s) = &socket {
            // Darwin can inherit O_NONBLOCK from the listening socket. The
            // worker uses blocking read_exact/write_all with bounded timeouts.
            s.set_nonblocking(false)?;
            s.set_nodelay(true)?;
            s.set_read_timeout(Some(Duration::from_secs(8)))?;
            s.set_write_timeout(Some(Duration::from_secs(15)))?;
        }
        let own = secret()?;
        socket.write_all(MAGIC)?;
        socket.write_all(&own)?;
        let mut header = [0; 20];
        socket.read_exact(&mut header)?;
        ensure!(&header[..4] == MAGIC, "Incompatible multiplayer version");
        let other = &header[4..];
        let (server, guest) = if host {
            (&own[..], other)
        } else {
            (other, &own[..])
        };
        let derive = |sender: bool| -> Result<Direction> {
            let tag = hmac::sign(
                &hmac::Key::new(hmac::HMAC_SHA256, key),
                &[MAGIC.as_slice(), server, guest, &[sender as u8]].concat(),
            );
            let key = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, tag.as_ref())
                .map_err(|_| anyhow!(AUTH))?;
            Ok(Direction {
                key: aead::LessSafeKey::new(key),
                sequence: 0,
            })
        };
        let mut wire = Self {
            socket,
            tx: derive(host)?,
            rx: derive(!host)?,
        };
        // Prove possession before permitting chart-sized allocations.
        wire.send(&true)?;
        ensure!(wire.receive_limit::<bool>(64)?, AUTH);
        if let Channel::Tcp(s) = &wire.socket {
            s.set_read_timeout(Some(Duration::from_secs(60)))?;
        }
        Ok(wire)
    }

    pub fn send(&mut self, data: &impl Serialize) -> Result<()> {
        self.send_bytes(serde_json::to_vec(data)?)
    }
    pub fn send_bytes(&mut self, mut bytes: Vec<u8>) -> Result<()> {
        ensure!(
            bytes.len() + 16 <= MAX_FRAME,
            "Multiplayer message exceeds 16 MiB"
        );
        let nonce = self.tx.nonce()?;
        self.tx
            .key
            .seal_in_place_append_tag(nonce, aead::Aad::empty(), &mut bytes)
            .map_err(|_| anyhow!(AUTH))?;
        self.socket.write_all(&(bytes.len() as u32).to_be_bytes())?;
        self.socket.write_all(&bytes)?;
        Ok(())
    }

    pub fn receive<T: DeserializeOwned>(&mut self) -> Result<T> {
        self.receive_limit(MAX_FRAME)
    }

    fn receive_limit<T: DeserializeOwned>(&mut self, limit: usize) -> Result<T> {
        Ok(serde_json::from_slice(&self.receive_bytes(limit)?)?)
    }
    pub fn receive_bytes(&mut self, limit: usize) -> Result<Vec<u8>> {
        let mut length = [0; 4];
        self.socket.read_exact(&mut length)?;
        let length = u32::from_be_bytes(length) as usize;
        ensure!((16..=limit).contains(&length), "Invalid multiplayer frame");
        let mut bytes = vec![0; length];
        self.socket.read_exact(&mut bytes)?;
        let nonce = self.rx.nonce()?;
        let data = self
            .rx
            .key
            .open_in_place(nonce, aead::Aad::empty(), &mut bytes)
            .map_err(|_| anyhow!(AUTH))?;
        let n = data.len();
        bytes.truncate(n);
        Ok(bytes)
    }
}

#[test]
fn handshake_waits_for_peer_on_inherited_nonblocking_socket() {
    use std::net::{TcpListener, TcpStream};
    for address in ["127.0.0.1:0", "[::1]:0"] {
        let listener = match TcpListener::bind(address) {
            Ok(listener) => listener,
            Err(_) if address.starts_with('[') => continue,
            Err(e) => panic!("{e}"),
        };
        let guest = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        server.set_nonblocking(true).unwrap();
        let worker = std::thread::spawn(move || {
            let mut wire = Wire::open(Channel::Tcp(server), &[1; 16], true).unwrap();
            assert_eq!(wire.receive::<u32>().unwrap(), 42);
        });
        // Wait until the host is reading before letting the guest start its handshake.
        guest
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut magic = [0; 4];
        assert!(guest.peek(&mut magic).unwrap() > 0);
        std::thread::sleep(Duration::from_millis(30));
        let mut wire = Wire::open(Channel::Tcp(guest), &[1; 16], false).unwrap();
        wire.send(&42u32).unwrap();
        worker.join().unwrap();
    }
}
