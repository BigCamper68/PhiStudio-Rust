//! Roles belong to the host. A private random credential survives transport
//! retries. Only the public participant number appears in the roster.
use super::session::Peer;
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

#[derive(Default)]
pub(super) struct Access {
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
    Allowed,
    Locked,
    Removed,
}

impl Access {
    pub fn admit(&mut self, connection: u64, token: [u8; 16]) -> Admission {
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
        if self.policy.locked {
            return Admission::Locked;
        }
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
                upload: false,
                token,
                connection,
                slot,
                role: Some(if self.policy.viewers {
                    Role::Viewer
                } else {
                    Role::Editor
                }),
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
