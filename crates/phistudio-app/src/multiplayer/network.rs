//! Direct TCP, optional NAT-PMP leases and opt-in QUIC hole punching.
//! STUN only observes a binding request. Users exchange addresses themselves.
use super::wire;
use anyhow::{Result, anyhow, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use quinn::{
    ClientConfig, Endpoint, ServerConfig, TokioRuntime,
    rustls::{
        RootCertStore,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    },
};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::runtime::Runtime;

#[derive(Clone, Default)]
pub(super) struct Settings {
    pub p2p: bool,
    pub ipv6: bool,
    pub port: String,
    pub external: String,
    pub router: String,
}

impl Settings {
    pub fn port(&self) -> Result<u16> {
        Ok(if self.port.is_empty() {
            0
        } else {
            self.port.parse()?
        })
    }
    pub fn address(&self, port: u16) -> Result<SocketAddr> {
        let ip = if self.external.trim().is_empty() {
            let (bind, route, fallback) = if self.ipv6 {
                ("[::]:0", "[2001:db8::1]:80", "::1")
            } else {
                ("0.0.0.0:0", "192.0.2.1:80", "127.0.0.1")
            };
            UdpSocket::bind(bind)
                .and_then(|s| {
                    s.connect(route)?;
                    s.local_addr()
                })
                .map(|s| s.ip())
                .unwrap_or(fallback.parse()?)
        } else {
            self.external.trim().parse::<IpAddr>()?
        };
        ensure!(ip.is_ipv6() == self.ipv6, "Address family mismatch");
        Ok(SocketAddr::new(ip, port))
    }
}

pub(super) struct Lease {
    socket: UdpSocket,
    local: u16,
    granted: bool,
    pub address: SocketAddr,
    refresh: Instant,
}

impl Lease {
    pub fn open(router: &str, local: u16) -> Result<Self> {
        let ip = router.parse::<Ipv4Addr>()?;
        ensure!(ip.is_private(), "Use the router's private IPv4 address");
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.connect((ip, 5351))?;
        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
        socket.send(&[0, 0])?;
        let mut reply = [0; 32];
        ensure!(
            socket.recv(&mut reply)? == 12 && reply[..4] == [0, 128, 0, 0],
            "Router does not support NAT-PMP"
        );
        let ip = Ipv4Addr::new(reply[8], reply[9], reply[10], reply[11]);
        let mut lease = Self {
            socket,
            local,
            granted: false,
            address: SocketAddr::new(ip.into(), local),
            refresh: Instant::now(),
        };
        lease.renew()?;
        Ok(lease)
    }
    fn request(&self, seconds: u32) -> Result<()> {
        let mut packet = [0u8; 12];
        packet[1] = 2; // TCP
        packet[4..6].copy_from_slice(&self.local.to_be_bytes());
        packet[6..8].copy_from_slice(&self.address.port().to_be_bytes());
        packet[8..].copy_from_slice(&seconds.to_be_bytes());
        self.socket.send(&packet)?;
        Ok(())
    }
    pub fn renew(&mut self) -> Result<()> {
        if Instant::now() < self.refresh {
            return Ok(());
        }
        self.request(3600)?;
        let mut r = [0; 32];
        ensure!(
            self.socket.recv(&mut r)? == 16
                && r[..4] == [0, 130, 0, 0]
                && r[8..10] == self.local.to_be_bytes(),
            "Router denied port mapping"
        );
        let seconds = u32::from_be_bytes([r[12], r[13], r[14], r[15]]);
        ensure!(seconds >= 2, "Router denied port mapping");
        let port = u16::from_be_bytes([r[10], r[11]]);
        ensure!(port != 0, "Invalid external port");
        self.granted = true;
        self.address.set_port(port);
        self.refresh = Instant::now() + Duration::from_secs((seconds / 2).into());
        Ok(())
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if self.granted {
            let _ = self.request(0);
        }
    }
}

const COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
fn binding(request: &[u8; 20], data: &[u8]) -> Option<SocketAddr> {
    if data.len() < 20
        || data[..2] != [1, 1]
        || data[4..20] != request[4..20]
        || data.len() != 20 + usize::from(u16::from_be_bytes([data[2], data[3]]))
    {
        return None;
    }
    let mut p = &data[20..];
    while p.len() >= 4 {
        let n = usize::from(u16::from_be_bytes([p[2], p[3]]));
        if p[..2] == [0, 32] && n == 8 && p.len() >= 12 && p[5] == 1 {
            let port = u16::from_be_bytes([p[6] ^ COOKIE[0], p[7] ^ COOKIE[1]]);
            let ip = Ipv4Addr::new(
                p[8] ^ COOKIE[0],
                p[9] ^ COOKIE[1],
                p[10] ^ COOKIE[2],
                p[11] ^ COOKIE[3],
            );
            return Some(SocketAddr::new(ip.into(), port));
        }
        p = p.get(4 + n.next_multiple_of(4)..)?;
    }
    None
}

fn stun_request() -> Result<[u8; 20]> {
    let mut request = [0; 20];
    request[1] = 1;
    request[4..8].copy_from_slice(&COOKIE);
    request[8..].copy_from_slice(&wire::secret()?[..12]);
    Ok(request)
}

fn discover(socket: &UdpSocket) -> Result<(SocketAddr, SocketAddr)> {
    let stun = "stun.cloudflare.com:3478"
        .to_socket_addrs()?
        .find(SocketAddr::is_ipv4)
        .ok_or_else(|| anyhow!("STUN unavailable"))?;
    socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    let request = stun_request()?;
    for _ in 0..3 {
        socket.send_to(&request, stun)?;
        let mut buf = [0; 1024];
        if let Ok((n, from)) = socket.recv_from(&mut buf)
            && from == stun
            && let Some(addr) = binding(&request, &buf[..n])
        {
            socket.set_read_timeout(None)?;
            return Ok((addr, stun));
        }
    }
    Err(anyhow!("STUN unavailable"))
}

pub(super) struct Internet {
    pub endpoint: Endpoint,
    pub runtime: Arc<Runtime>,
    socket: UdpSocket,
    pub external: SocketAddr,
    pub certificate: Vec<u8>,
    stun: Option<SocketAddr>,
    refresh: Instant,
}

impl Internet {
    pub fn new(port: u16, certificate: Option<&[u8]>, lookup: bool) -> Result<Self> {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()?,
        );
        let socket = UdpSocket::bind(("0.0.0.0", port))?;
        let (external, stun) = if lookup {
            let (a, b) = discover(&socket)?;
            (a, Some(b))
        } else {
            (
                SocketAddr::new(Ipv4Addr::LOCALHOST.into(), socket.local_addr()?.port()),
                None,
            )
        };
        let (server, cert) = if let Some(bytes) = certificate {
            (None, bytes.to_vec())
        } else {
            let signed = rcgen::generate_simple_self_signed(vec!["room.phistudio.invalid".into()])?;
            let cert = CertificateDer::from(signed.cert);
            let key = PrivatePkcs8KeyDer::from(signed.signing_key.serialize_der());
            let mut cfg = ServerConfig::with_single_cert(vec![cert.clone()], key.into())?;
            let mut transport = quinn::TransportConfig::default();
            transport
                .max_idle_timeout(Some(Duration::from_secs(90).try_into()?))
                .keep_alive_interval(Some(Duration::from_secs(10)));
            transport
                .max_concurrent_bidi_streams(1u8.into())
                .max_concurrent_uni_streams(0u8.into());
            cfg.transport_config(Arc::new(transport));
            (Some(cfg), cert.to_vec())
        };
        let mut endpoint = {
            let _guard = runtime.enter();
            Endpoint::new(
                Default::default(),
                server,
                socket.try_clone()?,
                Arc::new(TokioRuntime),
            )?
        };
        if certificate.is_some() {
            let mut roots = RootCertStore::empty();
            roots.add(CertificateDer::from(cert.clone()))?;
            let mut cfg = ClientConfig::with_root_certificates(Arc::new(roots))?;
            let mut transport = quinn::TransportConfig::default();
            transport
                .max_idle_timeout(Some(Duration::from_secs(90).try_into()?))
                .keep_alive_interval(Some(Duration::from_secs(10)));
            cfg.transport_config(Arc::new(transport));
            endpoint.set_default_client_config(cfg);
        }
        Ok(Self {
            endpoint,
            runtime,
            socket,
            external,
            certificate: cert,
            stun,
            refresh: Instant::now(),
        })
    }
    pub fn offer(&self, key: &[u8; 16]) -> String {
        format!(
            "{}~{}",
            wire::invite(self.external, key),
            URL_SAFE_NO_PAD.encode(&self.certificate)
        )
    }
    pub fn maintain(&mut self, peer: Option<SocketAddr>) -> Result<()> {
        if let Some(stun) = self.stun
            && self.refresh.elapsed() > Duration::from_secs(15)
        {
            self.socket.send_to(&stun_request()?, stun)?;
            self.refresh = Instant::now();
        }
        if let Some(peer) = peer
            && peer.is_ipv4()
            && peer.port() > 0
            && !peer.ip().is_multicast()
        {
            self.socket.send_to(b"PSM2", peer)?;
        }
        Ok(())
    }
    pub fn connect(&self, addr: SocketAddr) -> Result<Channel> {
        let connection = self.runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(60),
                self.endpoint.connect(addr, "room.phistudio.invalid")?,
            )
            .await?
            .map_err(anyhow::Error::from)
        })?;
        let streams = self.runtime.block_on(connection.open_bi())?;
        Ok(Channel::quic(self.runtime.clone(), connection, streams))
    }
}

pub(super) enum Channel {
    Tcp(TcpStream),
    Quic {
        runtime: Arc<Runtime>,
        _connection: quinn::Connection,
        send: quinn::SendStream,
        recv: quinn::RecvStream,
    },
}
impl Channel {
    pub fn quic(
        runtime: Arc<Runtime>,
        _connection: quinn::Connection,
        (send, recv): (quinn::SendStream, quinn::RecvStream),
    ) -> Self {
        Self::Quic {
            runtime,
            _connection,
            send,
            recv,
        }
    }
    pub fn write_all(&mut self, data: &[u8]) -> Result<()> {
        match self {
            Self::Tcp(s) => s.write_all(data)?,
            Self::Quic { runtime, send, .. } => runtime.block_on(async {
                tokio::time::timeout(Duration::from_secs(15), send.write_all(data)).await
            })??,
        }
        Ok(())
    }
    pub fn read_exact(&mut self, data: &mut [u8]) -> Result<()> {
        match self {
            Self::Tcp(s) => s.read_exact(data)?,
            Self::Quic { runtime, recv, .. } => runtime.block_on(async {
                tokio::time::timeout(Duration::from_secs(60), recv.read_exact(data)).await
            })??,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Uses a public STUN service"]
    fn public_binding() {
        let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
        let (mapped, _) = discover(&socket).unwrap();
        assert_ne!(mapped.port(), 0);
    }
    #[test]
    fn stun_must_match_transaction() {
        let req = stun_request().unwrap();
        let mut r = req.to_vec();
        r[0] = 1;
        r[3] = 12;
        r.extend([
            0,
            32,
            0,
            8,
            0,
            1,
            0x21,
            0x13,
            0x21 ^ 1,
            0x12 ^ 2,
            0xa4 ^ 3,
            0x42 ^ 4,
        ]);
        assert_eq!(binding(&req, &r).unwrap().port(), 1);
        r[8] ^= 1;
        assert!(binding(&req, &r).is_none());
    }
}

#[cfg(test)]
mod mapping_tests {
    use super::*;
    #[test]
    fn lease_uses_assigned_external_port_and_releases_it() {
        let router = UdpSocket::bind("127.0.0.1:0").unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        for socket in [&router, &client] {
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
        }
        client.connect(router.local_addr().unwrap()).unwrap();
        let worker = std::thread::spawn(move || {
            let mut r = [0; 12];
            let (n, from) = router.recv_from(&mut r).unwrap();
            assert_eq!(n, 12);
            assert_eq!(&r[..8], &[0, 2, 0, 0, 1, 1, 1, 1]);
            assert_eq!(r[8..], 3600u32.to_be_bytes());
            router
                .send_to(&[0, 130, 0, 0, 0, 0, 0, 1, 1, 1, 2, 2, 0, 0, 0, 60], from)
                .unwrap();
            router.recv_from(&mut r).unwrap();
            assert_eq!(&r[6..], &[2, 2, 0, 0, 0, 0]);
        });
        let mut lease = Lease {
            socket: client,
            local: 257,
            address: "203.0.113.1:257".parse().unwrap(),
            granted: false,
            refresh: Instant::now(),
        };
        lease.renew().unwrap();
        assert_eq!(lease.address.port(), 514);
        drop(lease);
        worker.join().unwrap();
    }
}
