//! Address selection, local connection diagnostics and manual NAT traversal.
use anyhow::{Result, anyhow, ensure};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Route {
    Lan,
    Ipv6,
    Internet,
    Direct,
    Relay,
}

impl Route {
    pub fn from_peer(remote: SocketAddr, quic: bool) -> Self {
        match remote.ip() {
            IpAddr::V6(_) => Self::Ipv6,
            IpAddr::V4(ip) if ip.is_private() || (!quic && ip.is_loopback()) => Self::Lan,
            _ if quic => Self::Internet,
            _ => Self::Direct,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Lan => "LAN",
            Self::Ipv6 => "IPv6",
            Self::Internet => "Internet P2P",
            Self::Relay => "TCP relay",
            Self::Direct => "TCP/IPv4",
        }
    }
}

pub(super) fn local_ipv4() -> Option<Ipv4Addr> {
    #[cfg(target_os = "ios")]
    if let Some(address) = crate::ios::lan_ipv4() {
        return Some(address);
    }
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // Mobile VPNs can route public destinations through a tunnel while
    // keeping LAN traffic on the physical interface.
    if socket.connect("192.168.0.1:80").is_ok()
        && let Ok(SocketAddr::V4(addr)) = socket.local_addr()
        && addr.ip().is_private()
    {
        return Some(*addr.ip());
    }
    socket.connect("192.0.2.1:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        _ => None,
    }
}

pub(super) const NO_IPV6: &str = "No usable IPv6 route. Try LAN or Internet P2P.";

pub(super) fn global(ip: Ipv6Addr) -> bool {
    let [a, b, ..] = ip.segments();
    a >> 13 == 1 && (a, b) != (0x2001, 0xdb8) && !(a == 0x3fff && b < 0x1000)
}

// UDP connect selects a source interface without sending any packets.
fn ipv6_source(bind: Ipv6Addr, destination: Ipv6Addr) -> Result<Ipv6Addr> {
    let source = UdpSocket::bind((bind, 0))
        .and_then(|socket| {
            socket.connect((destination, 443))?;
            socket.local_addr()
        })
        .map_err(|_| anyhow!(NO_IPV6))?;
    match source.ip() {
        IpAddr::V6(ip) if global(ip) => Ok(ip),
        _ => Err(anyhow!(NO_IPV6)),
    }
}

pub(super) fn host_ipv6(manual: Option<Ipv6Addr>) -> Result<Ipv6Addr> {
    if let Some(ip) = manual {
        ensure!(global(ip), NO_IPV6);
    }
    ipv6_source(
        manual.unwrap_or(Ipv6Addr::UNSPECIFIED),
        Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111),
    )
}

pub(super) fn check_destination(address: SocketAddr) -> Result<()> {
    if let IpAddr::V6(ip) = address.ip() {
        ensure!(
            global(ip),
            "Invalid host IPv6 address. Ask for a new invitation."
        );
        ipv6_source(Ipv6Addr::UNSPECIFIED, ip)?;
    }
    Ok(())
}

pub(super) fn guest_address(text: &str, host: SocketAddr) -> Option<SocketAddr> {
    let address = text.trim().parse::<SocketAddr>().ok()?;
    let IpAddr::V4(ip) = address.ip() else {
        return None;
    };
    (address != host
        && address.port() != 0
        && !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && (1..224).contains(&ip.octets()[0])
        && ip.octets()[..3] != [192, 0, 0]
        && !(ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]))
        && !ip.is_documentation()
        && !(ip.octets()[0] == 198 && matches!(ip.octets()[1], 18 | 19)))
    .then_some(address)
}

pub(super) const PROBE_TIME: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Probe {
    #[default]
    Idle,
    Invalid,
    Running {
        address: SocketAddr,
        next: Instant,
        until: Instant,
        sent: bool,
    },
    Connected,
    TimedOut,
    SendFailed,
}

impl Probe {
    pub fn start(address: SocketAddr, now: Instant) -> Self {
        Self::Running {
            address,
            next: now,
            until: now + PROBE_TIME,
            sent: false,
        }
    }
    pub fn confirm(&mut self, peer: SocketAddr) {
        if matches!(self, Self::Running { address, .. } if *address == peer) {
            *self = Self::Connected;
        }
    }
    pub fn tick(&mut self, socket: &UdpSocket, now: Instant) {
        if let Self::Running {
            address,
            next,
            until,
            sent,
        } = self
        {
            if now >= *until {
                *self = if *sent {
                    Self::TimedOut
                } else {
                    Self::SendFailed
                };
            } else if now >= *next {
                *sent |= socket.send_to(b"PSM2", *address).is_ok();
                *next = now + Duration::from_millis(500);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv6_requires_a_routable_source() {
        for ip in [
            "::",
            "::1",
            "fe80::1",
            "ff02::1",
            "::ffff:192.168.1.1",
            "2001:db8::1",
            "3fff::1234",
            "fd00::1",
        ] {
            assert!(host_ipv6(Some(ip.parse().unwrap())).is_err());
        }
        assert!(global("2606:4700:4700::1111".parse().unwrap()));
        assert_eq!(
            Route::from_peer("[2606:4700:4700::1111]:80".parse().unwrap(), false),
            Route::Ipv6
        );
    }

    #[test]
    fn guest_address_requires_another_public_endpoint() {
        let host = "1.1.1.1:123".parse().unwrap();
        for bad in [
            "",
            "1.1.1.1:123",
            "8.8.8.8",
            "8.8.8.8:0",
            "127.0.0.1:5",
            "192.168.1.2:456",
            "100.64.1.2:999",
            "224.1.2.3:444",
            "0.0.0.0:123",
            "[::1]:123",
            "8.8.8.8:123#key",
            "255.255.255.255:88",
        ] {
            assert_eq!(guest_address(bad, host), None);
        }
        assert_eq!(guest_address(" 1.1.1.1:456\n", host).unwrap().port(), 456);
    }

    #[test]
    fn only_a_matching_endpoint_confirms_the_probe() {
        let address = "1.1.1.1:123".parse().unwrap();
        let now = Instant::now();
        let mut probe = Probe::start(address, now);
        probe.confirm("1.1.1.1:124".parse().unwrap());
        assert!(matches!(probe, Probe::Running { .. }));
        probe.confirm(address);
        assert_eq!(probe, Probe::Connected);
        let mut failed = Probe::start(address, now);
        failed.tick(&UdpSocket::bind("127.0.0.1:0").unwrap(), now + PROBE_TIME);
        assert_eq!(failed, Probe::SendFailed);
    }
}
