//! Optional room discovery. Only explicit directory rooms publish an invitation.
//! Chart edits and resources continue to use the existing peer transport.
use super::{routes, wire};
use anyhow::{Result, anyhow, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use ring::{aead, pbkdf2};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{net::IpAddr, num::NonZeroU32, sync::mpsc, time::Duration};

pub(super) const OFFLINE: &str = "Room offline or unknown code";
pub(super) const FAILED: &str = "Room directory unavailable";
pub(super) const INVALID: &str = "Invalid room directory address";
pub(super) const ADDRESS: &str = "Use Internet P2P or a public server address";
pub(super) const PASSWORD: &str = "Check the room password";
pub(super) const FULL: &str = "Room is full";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Summary {
    pub code: String,
    pub title: String,
    pub description: String,
    pub host: String,
    pub players: u8,
    pub capacity: u8,
    pub viewers: u8,
    pub locked: u8,
    pub protected: u8,
}

impl Summary {
    fn valid(&self) -> bool {
        valid_code(&self.code)
            && !self.title.trim().is_empty()
            && self.title.len() <= 320
            && self.host.len() <= 256
            && self.description.len() <= 960
            && [&self.title, &self.description, &self.host]
                .iter()
                .all(|v| !v.chars().any(char::is_control))
            && (2..=6).contains(&self.capacity)
            && (1..=self.capacity).contains(&self.players)
    }
}

pub(super) fn code() -> Result<String> {
    let random = wire::secret()?;
    Ok(random[..10]
        .iter()
        .map(|b| b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789"[(b & 31) as usize] as char)
        .collect())
}

pub(super) fn valid_code(code: &str) -> bool {
    code.len() == 10
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || (b'2'..=b'9').contains(&b))
}

pub(super) fn origin(raw: &str) -> Result<String> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|_| anyhow!(INVALID))?;
    let local = cfg!(test) && url.host_str() == Some("127.0.0.1") && url.scheme() == "http";
    ensure!(
        (url.scheme() == "https" || local)
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        INVALID
    );
    Ok(url.origin().ascii_serialization())
}

// A directory entry cannot send clients to a LAN service. Direct invitations
// supplied by the user still support local networks and LAN fallback.
fn checked_offer(offer: &str) -> Result<()> {
    let target = wire::parse(offer)?;
    ensure!(target.lan.is_none(), ADDRESS);
    match target.address.ip() {
        IpAddr::V4(_) => ensure!(
            routes::guest_address(&target.address.to_string(), "0.0.0.0:0".parse()?).is_some(),
            ADDRESS
        ),
        IpAddr::V6(ip) => ensure!(routes::global(ip), ADDRESS),
    }
    Ok(())
}

fn password_key(password: &str, code: &str) -> Result<aead::LessSafeKey> {
    let mut bytes = [0; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(600_000).unwrap(),
        code.as_bytes(),
        password.as_bytes(),
        &mut bytes,
    );
    Ok(aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::AES_256_GCM, &bytes).map_err(|_| anyhow!(FAILED))?,
    ))
}

fn seal(offer: &str, code: &str, password: &str) -> Result<String> {
    if password.is_empty() {
        return Ok(offer.to_owned());
    }
    let mut data = offer.as_bytes().to_vec();
    let mut nonce = [0; 12];
    nonce.copy_from_slice(&wire::secret()?[..12]);
    password_key(password, code)?
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(code.as_bytes()),
            &mut data,
        )
        .map_err(|_| anyhow!(FAILED))?;
    Ok(B64.encode([nonce.as_slice(), &data].concat()))
}

fn unseal(payload: &str, code: &str, password: &str) -> Result<String> {
    let mut bytes = B64.decode(payload).map_err(|_| anyhow!(PASSWORD))?;
    ensure!(bytes.len() >= 28 && !password.is_empty(), PASSWORD);
    let (nonce, data) = bytes.split_at_mut(12);
    let nonce = aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| anyhow!(PASSWORD))?;
    let text = password_key(password, code)?
        .open_in_place(nonce, aead::Aad::from(code.as_bytes()), data)
        .map_err(|_| anyhow!(PASSWORD))?;
    Ok(std::str::from_utf8(text)?.to_owned())
}

struct Client {
    root: String,
    rt: tokio::runtime::Runtime,
    http: reqwest::Client,
}

impl Client {
    fn new(endpoint: &str) -> Result<Self> {
        let root = format!("{}/v1/rooms", origin(endpoint)?);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { root, rt, http })
    }
    fn send(&self, req: reqwest::RequestBuilder) -> Result<Value> {
        self.rt.block_on(async {
            let mut response = req.send().await.map_err(|_| anyhow!(FAILED))?;
            match response.status().as_u16() {
                200 => (),
                404 => anyhow::bail!(OFFLINE),
                409 => anyhow::bail!(FULL),
                _ => anyhow::bail!(FAILED),
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| anyhow!(FAILED))? {
                ensure!(bytes.len() + chunk.len() <= 512 * 1024, FAILED);
                bytes.extend_from_slice(&chunk);
            }
            serde_json::from_slice(&bytes).map_err(|_| anyhow!(FAILED))
        })
    }

    fn post(&self, code: &str, action: &str, data: &Value) -> Result<Value> {
        ensure!(valid_code(code), OFFLINE);
        self.send(
            self.http
                .post(format!("{}/{code}/{action}", self.root))
                .header("Content-Type", "application/json")
                .body(serde_json::to_vec(data)?),
        )
    }
}

pub(super) fn list(endpoint: &str, query: &str) -> Result<Vec<Summary>> {
    let client = Client::new(endpoint)?;
    let value = client.send(client.http.get(&client.root).query(&[("q", query)]))?;
    let rooms: Vec<Summary> = serde_json::from_value(value).map_err(|_| anyhow!(FAILED))?;
    ensure!(
        rooms.len() <= 100 && rooms.iter().all(Summary::valid),
        FAILED
    );
    Ok(rooms)
}

pub(super) fn resolve(endpoint: &str, code: &str, password: &str) -> Result<(Summary, String)> {
    let value = Client::new(endpoint)?.post(code, "join", &json!({}))?;
    let room: Summary = serde_json::from_value(value.clone()).map_err(|_| anyhow!(FAILED))?;
    ensure!(room.valid() && room.code == code, FAILED);
    let raw = value["invite"].as_str().ok_or_else(|| anyhow!(FAILED))?;
    let invite = if room.protected != 0 {
        unseal(raw, code, password)?
    } else {
        raw.to_owned()
    };
    checked_offer(&invite)?;
    Ok((room, invite))
}

pub(super) struct Listing {
    pub code: String,
    pub online: bool,
    state: (usize, bool, bool),
    updates: mpsc::Sender<(usize, bool, bool)>,
    events: mpsc::Receiver<Result<()>>,
}

impl Listing {
    pub fn start(
        endpoint: String,
        room: Summary,
        public: bool,
        owner: String,
        password: String,
        offer: &str,
    ) -> Result<Self> {
        let invite = offer.split('~').take(2).collect::<Vec<_>>().join("~");
        checked_offer(&invite)?;
        let lease = B64.encode(wire::secret()?);
        let code = room.code.clone();
        let state = (1, room.viewers != 0, false);
        let (updates, changes) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        let failures = tx.clone();
        let publish = move || -> Result<()> {
            let client = Client::new(&endpoint)?;
            let payload = seal(&invite, &room.code, &password)?;
            let identity = json!({"owner":owner, "lease":lease});
            let mut opening = json!({
                "title":room.title, "host":room.host, "description":room.description,
                "capacity":room.capacity, "public":public, "protected":!password.is_empty(),
                "invite":payload,"owner":owner,"lease":lease
            });
            let mut current = state;
            let mut first = true;
            loop {
                let (players, viewers, locked) = current;
                let mut pulse = identity.clone();
                let data = if first { &mut opening } else { &mut pulse };
                data["players"] = json!(players);
                data["viewers"] = json!(viewers);
                data["locked"] = json!(locked);
                let action = if first { "open" } else { "pulse" };
                let result = client.post(&room.code, action, data).and_then(|v| {
                    ensure!(v["ok"] == true, FAILED);
                    Ok(())
                });
                if result.is_ok() {
                    first = false;
                }
                if tx.send(result).is_err() {
                    break;
                }
                match changes.recv_timeout(Duration::from_secs(60)) {
                    Ok(next) => current = changes.try_iter().last().unwrap_or(next),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => (),
                }
            }
            let _ = client.post(&room.code, "close", &identity);
            Ok(())
        };
        std::thread::Builder::new()
            .name("room-listing".into())
            .spawn(move || {
                if let Err(e) = publish() {
                    let _ = failures.send(Err(e));
                }
            })?;
        Ok(Self {
            code,
            online: false,
            state,
            updates,
            events,
        })
    }

    pub fn poll(&mut self, players: usize, viewers: bool, locked: bool) -> Option<Result<()>> {
        let next = (players, viewers, locked);
        if self.state != next {
            self.state = next;
            let _ = self.updates.send(next);
        }
        let result = self.events.try_recv().ok()?;
        self.online = result.is_ok();
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_rejects_redirect_targets_and_private_offers() {
        assert_eq!(
            origin("https://example.org/").unwrap(),
            "https://example.org"
        );
        for bad in [
            "http://example.org",
            "https://user@example.org",
            "https://example.org/path",
            "https://example.org/?token=test",
        ] {
            assert!(origin(bad).is_err());
        }
        for address in ["127.0.0.1:5000", "192.168.0.1:5000", "[::1]:5000"] {
            let invite = wire::invite(address.parse().unwrap(), &[1; 16]);
            assert!(checked_offer(&invite).is_err());
        }
    }

    #[test]
    #[ignore = "requires node tools/room-directory/local.mjs"]
    fn directory_round_trip() {
        let url = "http://127.0.0.1:8787";
        let code = code().unwrap();
        let owner = B64.encode(wire::secret().unwrap());
        let offer = wire::invite("1.1.1.1:5000".parse().unwrap(), &wire::secret().unwrap());
        let room = Summary {
            code: code.clone(),
            title: "Discovery".into(),
            host: "Host".into(),
            capacity: 4,
            ..Default::default()
        };
        let mut listing =
            Listing::start(url.into(), room, true, owner, "secret".into(), &offer).unwrap();
        listing
            .events
            .recv_timeout(Duration::from_secs(15))
            .unwrap()
            .unwrap();
        assert!(
            list(url, "Discovery")
                .unwrap()
                .iter()
                .any(|r| r.code == code && r.protected == 1)
        );
        assert_eq!(
            resolve(url, &code, "wrong").unwrap_err().to_string(),
            PASSWORD
        );
        assert_eq!(resolve(url, &code, "secret").unwrap().1, offer);
        listing.poll(4, true, false);
        listing
            .events
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(resolve(url, &code, "secret").unwrap_err().to_string(), FULL);
        drop(listing);
        for _ in 0..50 {
            if list(url, "").unwrap().iter().all(|r| r.code != code) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("listing still public after close");
    }
}
