//! Plain data shared across modules and sent to the frontend.

use serde::{Deserialize, Serialize};

/// Identifies a running session for the lifetime of the app process (not persisted).
pub type SessionId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SessionStatus {
    Running,
    Stopping,
    Exited {
        code: Option<u32>,
        /// The exit followed a user stop request.
        stopped: bool,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: SessionId,
    pub title: String,
    pub provider: ProviderId,
    /// The resolved executable (not the cmd.exe wrapper used for batch files).
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub pid: Option<u32>,
    pub status: SessionStatus,
    pub started_at_ms: u64,
}
