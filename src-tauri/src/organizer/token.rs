//! Organizer MCP credentials: one fresh random token per MCP-enabled launch, kept only as a
//! SHA-256 digest mapped to the agent session it identifies. Never persisted.

use std::sync::Mutex;

use sha2::{Digest, Sha256};

use crate::domain::SessionId;

/// A credential as handed to a launch. `Debug` never shows the value.
pub struct Token(String);

impl Token {
    /// 256 bits from the OS CSPRNG, as 64 hex digits.
    fn generate() -> Self {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("the OS random number generator is available");
        Self(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// The value, for the launch environment only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(<redacted>)")
    }
}

/// The agent session a valid token identifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub agent_id: String,
    pub session: SessionId,
}

struct Grant {
    digest: [u8; 32],
    caller: Caller,
    /// Workspaces this session has created through the organizer, for the per-session limit.
    workspaces_created: u32,
}

#[derive(Default)]
pub struct Registry {
    grants: Mutex<Vec<Grant>>,
}

fn digest(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

/// Compares every byte, so timing doesn't reveal how much of a digest matched.
fn same(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl Registry {
    fn grants(&self) -> std::sync::MutexGuard<'_, Vec<Grant>> {
        self.grants
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A new token for one launch of `agent_id` as runtime session `session`.
    pub fn issue(&self, agent_id: &str, session: SessionId) -> Token {
        let token = Token::generate();
        self.grants().push(Grant {
            digest: digest(token.expose()),
            caller: Caller {
                agent_id: agent_id.into(),
                session,
            },
            workspaces_created: 0,
        });
        token
    }

    /// The session a presented token belongs to, if it is still valid.
    pub fn resolve(&self, token: &str) -> Option<Caller> {
        let presented = digest(token);
        let mut found = None;
        // Checks every grant rather than stopping at a match.
        for grant in self.grants().iter() {
            if same(&grant.digest, &presented) {
                found = Some(grant.caller.clone());
            }
        }
        found
    }

    /// Invalidates the session's token. Returns whether there was one.
    pub fn revoke_session(&self, session: SessionId) -> bool {
        let mut grants = self.grants();
        let before = grants.len();
        grants.retain(|g| g.caller.session != session);
        grants.len() != before
    }

    /// Invalidates every token of the agent. Returns whether there was one.
    pub fn revoke_agent(&self, agent_id: &str) -> bool {
        let mut grants = self.grants();
        let before = grants.len();
        grants.retain(|g| g.caller.agent_id != agent_id);
        grants.len() != before
    }

    pub fn revoke_all(&self) {
        self.grants().clear();
    }

    /// Counts `count` more workspaces against the session's `limit`. Returns false, counting
    /// nothing, if that would exceed it or the session has no grant.
    pub fn reserve_workspaces(&self, session: SessionId, count: u32, limit: u32) -> bool {
        let mut grants = self.grants();
        let Some(grant) = grants.iter_mut().find(|g| g.caller.session == session) else {
            return false;
        };
        if grant.workspaces_created + count > limit {
            return false;
        }
        grant.workspaces_created += count;
        true
    }

    /// Returns workspaces counted by `reserve_workspaces` that weren't created after all.
    pub fn release_workspaces(&self, session: SessionId, count: u32) {
        if let Some(grant) = self
            .grants()
            .iter_mut()
            .find(|g| g.caller.session == session)
        {
            grant.workspaces_created = grant.workspaces_created.saturating_sub(count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_random_and_redacted() {
        let a = Token::generate();
        let b = Token::generate();
        assert_eq!(a.expose().len(), 64);
        assert!(a.expose().chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a.expose(), b.expose());
        let shown = format!("{a:?}");
        assert!(!shown.contains(a.expose()));
        assert!(shown.contains("redacted"));
    }

    #[test]
    fn resolves_only_live_tokens() {
        let registry = Registry::default();
        let a = registry.issue("agent-a", 1);
        let b = registry.issue("agent-b", 2);
        let c = registry.issue("agent-a", 3);
        assert_eq!(
            registry.resolve(a.expose()),
            Some(Caller {
                agent_id: "agent-a".into(),
                session: 1
            })
        );
        assert_eq!(registry.resolve(b.expose()).unwrap().session, 2);
        assert_eq!(registry.resolve(""), None);
        assert_eq!(registry.resolve(&a.expose().to_uppercase()), None);
        assert!(registry.revoke_session(1));
        assert!(!registry.revoke_session(1));
        assert_eq!(registry.resolve(a.expose()), None);
        assert!(registry.revoke_agent("agent-a"));
        assert_eq!(registry.resolve(c.expose()), None);
        assert!(registry.resolve(b.expose()).is_some());
        registry.revoke_all();
        assert_eq!(registry.resolve(b.expose()), None);
    }

    #[test]
    fn workspace_limit_is_per_session() {
        let registry = Registry::default();
        let _a = registry.issue("agent", 1);
        let _b = registry.issue("agent", 2);
        assert!(registry.reserve_workspaces(1, 5, 8));
        assert!(!registry.reserve_workspaces(1, 4, 8));
        assert!(registry.reserve_workspaces(1, 3, 8));
        assert!(!registry.reserve_workspaces(1, 1, 8));
        registry.release_workspaces(1, 2);
        assert!(registry.reserve_workspaces(1, 2, 8));
        assert!(registry.reserve_workspaces(2, 8, 8));
        assert!(!registry.reserve_workspaces(9, 1, 8));
    }
}
