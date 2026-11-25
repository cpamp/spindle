//! Organizer MCP (docs/orchestration-plan.md): a per-agent opt-in MCP server through which an
//! agent coordinates work in its project the way the user does from the sidebar.
//!
//! ```text
//! Agent CLI ── MCP stdio ──> <app exe> organizer-mcp (bridge.rs)
//!                               │ platform::rpc: token, then one call (protocol.rs)
//!                               ▼
//!                      service.rs: caller from token (token.rs), scope, allowlisted tools
//!                               ▼
//!                      SessionManager: the same operations the UI uses
//! ```

pub mod bridge;
pub mod protocol;
pub mod service;
pub mod text;
pub mod token;
pub mod tools;

pub use token::{Caller, Registry, Token};

/// The MCP server's name in the CLI's configuration; tools show as `mcp__agent_organizer__…`.
pub const SERVER_NAME: &str = "agent_organizer";
/// Where the bridge connects, and its credential. Set only on MCP-enabled launches.
pub const ENDPOINT_VAR: &str = "AGENT_ORGANIZER_MCP_ENDPOINT";
pub const TOKEN_VAR: &str = "AGENT_ORGANIZER_MCP_TOKEN";
/// The same values through Claude Code's `${VAR}` expansion of the server's `env`, in case the
/// CLI doesn't pass its own environment to MCP servers.
pub const EXPANDED_ENDPOINT_VAR: &str = "AGENT_ORGANIZER_MCP_ENDPOINT_FROM_CONFIG";
pub const EXPANDED_TOKEN_VAR: &str = "AGENT_ORGANIZER_MCP_TOKEN_FROM_CONFIG";
/// Every variable above starts with this. Users can't set such variables on agents, and they
/// are removed from every launch that isn't given them.
pub const RESERVED_PREFIX: &str = "AGENT_ORGANIZER_MCP_";
pub const RESERVED_VARS: [&str; 4] = [
    ENDPOINT_VAR,
    TOKEN_VAR,
    EXPANDED_ENDPOINT_VAR,
    EXPANDED_TOKEN_VAR,
];

/// Whether an environment variable name is reserved for Organizer MCP (any case, as Windows
/// names are case-insensitive).
pub fn is_reserved(name: &str) -> bool {
    name.len() >= RESERVED_PREFIX.len()
        && name.as_bytes()[..RESERVED_PREFIX.len()].eq_ignore_ascii_case(RESERVED_PREFIX.as_bytes())
}

/// Fixed v1 limits.
pub mod limits {
    /// Running agents one agent may have started through the organizer at a time.
    pub const RUNNING_AGENTS_PER_CALLER: usize = 6;
    /// Workspaces one session may create (feature folders count too).
    pub const WORKSPACES_PER_SESSION: u32 = 8;
    pub const PROMPT_BYTES: usize = 32 * 1024;
    pub const OUTPUT_BYTES: usize = 64 * 1024;
    /// `wait_for_agent`: default and longest wait. Codex is given a matching MCP tool timeout.
    pub const WAIT_DEFAULT_MS: u64 = 60_000;
    pub const WAIT_MAX_MS: u64 = 300_000;
    /// `stop_agent` waits at most this long for the exit (stop escalation takes about 3 s).
    pub const STOP_WAIT_MS: u64 = 15_000;
    /// `send_prompt` waits this long after the user last typed into the target's terminal.
    pub const USER_INPUT_QUIET: std::time::Duration = std::time::Duration::from_secs(5);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_names_match_in_any_case() {
        for name in RESERVED_VARS {
            assert!(is_reserved(name));
        }
        assert!(is_reserved("agent_organizer_mcp_token"));
        assert!(is_reserved("AGENT_ORGANIZER_MCP_ANYTHING"));
        assert!(!is_reserved("AGENT_ORGANIZER_ENDPOINT"));
        assert!(!is_reserved("AGENT_ORGANIZER_MCP"));
        assert!(!is_reserved("PATH"));
        assert!(!is_reserved("ÄGENT_ORGANIZER_MCP_X"));
    }
}
