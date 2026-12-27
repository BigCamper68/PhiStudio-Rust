//! Roles belong to the host. A private random credential survives transport
//! retries. Only the public participant number appears in the roster.
use super::session::Peer;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub(super) enum Role {
    Host,
    Editor,
    Viewer,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Self::Host => "Host",
            Self::Editor => "Editor",
            Self::Viewer => "Viewer",
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Policy {
    pub locked: bool,
    pub viewers: bool,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Grant {
    role: Option<Role>,
    upload: bool,
}
pub(super) type Grants = BTreeMap<String, Grant>;

fn member_key(token: &[u8; 16]) -> String {
    URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, token))
}

#[derive(Default)]
pub(super) struct RoomAccess {
    pub allow_copies: bool,
    pub policy: Policy,
    pub capacity: u8,
    pub grants: Grants,
    pub guest_token: Option<[u8; 16]>,
}

#[derive(Default)]
pub(super) struct Access {
    capacity: u8,
    saved: Grants,
    changed: bool,
    pub policy: Policy,
    members: BTreeMap<u64, Member>,
}

struct Member {
    upload: bool,
    token: [u8; 16],
    connection: u64,
    slot: u8,
    role: Option<Role>,
    peer: Option<Peer>,
}

#[derive(Serialize, Deserialize)]
pub(super) enum Admission {
    Joined { allow_copies: bool },
    Allowed,
    Locked,
    Removed,
}

impl Access {
    pub fn new(options: RoomAccess) -> Self {
        Self {
            policy: options.policy,
            capacity: options.capacity,
            saved: options.grants,
            ..Self::default()
        }
    }

    fn remember(&mut self, id: u64) {
        let Some(m) = self.members.get(&id) else {
            return;
        };
        let key = member_key(&m.token);
        if self.saved.len() < 256 || self.saved.contains_key(&key) {
            self.saved.insert(
                key,
                Grant {
                    role: m.role,
                    upload: m.upload,
                },
            );
            self.changed = true;
        }
    }

    pub fn changed_grants(&mut self) -> Option<Grants> {
        std::mem::take(&mut self.changed).then(|| self.saved.clone())
    }

    pub fn admit(&mut self, connection: u64, token: [u8; 16]) -> Admission {
        if self.capacity >= 2
            && self
                .members
                .values()
                .filter(|m| m.connection != 0 && m.token != token)
                .count()
                + 1
                >= self.capacity as usize
        {
            return Admission::Locked;
        }
        let slot = (1..=6)
            .find(|s| {
                !self
                    .members
                    .values()
                    .any(|m| m.connection != 0 && m.slot == *s)
            })
            .unwrap_or(1);
        if let Some(member) = self.members.values_mut().find(|m| m.token == token) {
            if member.connection == 0 {
                member.slot = slot;
            }
            if member.role.is_none() {
                return Admission::Removed;
            }
            member.connection = connection;
            return Admission::Allowed;
        }
        let known = self.saved.get(&member_key(&token)).copied();
        if self.policy.locked && known.is_none() {
            return Admission::Locked;
        }
        let role = match known {
            Some(Grant {
                role: None | Some(Role::Host),
                ..
            }) => return Admission::Removed,
            Some(Grant {
                role: Some(role), ..
            }) => role,
            None if self.policy.viewers => Role::Viewer,
            None => Role::Editor,
        };
        if self.members.len() >= 256
            && let Some(id) = self
                .members
                .iter()
                .find(|(_, m)| m.connection == 0)
                .map(|(id, _)| *id)
        {
            self.members.remove(&id);
        }
        self.members.insert(
            connection,
            Member {
                upload: role == Role::Editor && known.is_some_and(|g| g.upload),
                token,
                connection,
                slot,
                role: Some(role),
                peer: None,
            },
        );
        Admission::Allowed
    }

    pub fn disconnect(&mut self, connection: u64) {
        if let Some(m) = self
            .members
            .values_mut()
            .find(|m| m.connection == connection)
        {
            m.connection = 0;
            m.peer = None;
        }
    }

    pub fn permission(&self, connection: u64) -> Option<Role> {
        self.members
            .values()
            .find(|m| m.connection == connection)?
            .role
    }

    pub fn can_upload(&self, connection: u64) -> bool {
        self.members
            .values()
            .any(|m| m.connection == connection && m.role == Some(Role::Editor) && m.upload)
    }

    pub fn upload_enabled(&self, id: u64) -> bool {
        self.members.get(&id).is_some_and(|m| m.upload)
    }

    pub fn set_upload(&mut self, id: u64, enabled: bool) {
        if let Some(m) = self.members.get_mut(&id)
            && m.role == Some(Role::Editor)
        {
            m.upload = enabled;
            self.remember(id);
        }
    }

    pub fn update(&mut self, connection: u64, mut peer: Peer) -> Option<Role> {
        let (&id, m) = self
            .members
            .iter_mut()
            .find(|(_, m)| m.connection == connection)?;
        let role = m.role?;
        peer.id = id;
        peer.color_slot = m.slot;
        peer.role = role;
        m.peer = Some(peer);
        Some(role)
    }

    pub fn sender(&self, connection: u64) -> Option<&Peer> {
        self.members
            .values()
            .find(|m| m.connection == connection)?
            .peer
            .as_ref()
    }

    pub fn peers(&self, except: u64) -> Vec<Peer> {
        self.members
            .values()
            .filter(|m| m.connection != except)
            .filter_map(|m| m.peer.clone())
            .collect()
    }

    pub fn change(&mut self, id: u64, role: Option<Role>) {
        if role == Some(Role::Host) {
            return;
        }
        let Some(m) = self.members.get_mut(&id).filter(|m| m.role.is_some()) else {
            return;
        };
        m.role = role;
        if role != Some(Role::Editor) {
            m.upload = false;
        }
        if let Some(role) = role {
            if let Some(p) = &mut m.peer {
                p.role = role;
            }
            // A fresh identity must not bypass a demotion.
            if role == Role::Viewer {
                self.policy.viewers = true;
            }
        } else {
            m.peer = None;
            self.policy.locked = true;
            self.policy.viewers = true;
        }
        self.remember(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_grant_follows_the_member_and_is_cleared_on_demotion() {
        let mut access = Access::default();
        access.admit(1, [1; 16]);
        access.admit(2, [2; 16]);
        assert!(!access.can_upload(1));
        access.set_upload(1, true);
        assert!(access.can_upload(1));
        assert!(!access.can_upload(2));
        access.disconnect(1);
        access.admit(3, [1; 16]);
        assert!(!access.can_upload(1));
        assert!(access.can_upload(3));
        access.change(1, Some(Role::Viewer));
        access.set_upload(1, true);
        assert!(!access.can_upload(3));
        access.change(1, Some(Role::Editor));
        assert!(!access.can_upload(3));
    }
}

#[test]
fn saved_room_permissions_follow_the_returning_credential_and_respect_capacity() {
    let mut first = Access::default();
    assert!(matches!(first.admit(1, [1; 16]), Admission::Allowed));
    first.set_upload(1, true);
    let mut second = Access::new(RoomAccess {
        grants: first.changed_grants().unwrap(),
        capacity: 2,
        policy: Policy {
            viewers: true,
            locked: false,
        },
        ..Default::default()
    });
    assert!(matches!(second.admit(2, [1; 16]), Admission::Allowed));
    assert!(second.can_upload(2));
    assert!(matches!(second.admit(3, [2; 16]), Admission::Locked));
    second.disconnect(2);
    assert!(matches!(second.admit(4, [2; 16]), Admission::Allowed));
    assert_eq!(second.permission(4), Some(Role::Viewer));
    assert!(!second.can_upload(4));
}
