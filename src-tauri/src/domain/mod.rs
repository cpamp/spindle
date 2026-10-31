//! Plain data shared across modules and sent to the frontend.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Identifies a running session for the lifetime of the app process (not persisted).
pub type SessionId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    Custom,
    ClaudeCode,
    Codex,
}

impl ProviderId {
    pub const ALL: [ProviderId; 3] = [Self::Custom, Self::ClaudeCode, Self::Codex];

    /// The stored (and serialized) name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Custom => "custom",
            Self::ClaudeCode => "claude_code",
            Self::Codex => "codex",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == value)
    }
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
    pub agent_id: Option<String>,
    pub provider_session_id: Option<String>,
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

/// A root folder plus everything organized under it. Non-Git folders are allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root_path: String,
}

/// Optional named grouping of workspaces inside a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    pub id: String,
    pub project_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceKind {
    /// The project root.
    Main,
    /// A Git worktree (Phase 4).
    Worktree,
    /// Any other existing directory.
    Plain,
}

impl WorkspaceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Worktree => "worktree",
            Self::Plain => "plain",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Main, Self::Worktree, Self::Plain]
            .into_iter()
            .find(|k| k.as_str() == value)
    }
}

/// A directory agents run in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub project_id: String,
    /// `None` places the workspace directly under its project.
    pub feature_id: Option<String>,
    pub name: String,
    pub path: String,
    pub kind: WorkspaceKind,
    pub branch: Option<String>,
    /// Derived by reconciliation (the folder no longer exists); never stored.
    #[serde(default)]
    pub missing: bool,
}

/// Saved agent configuration. A running session references it by ID and is never the source
/// of truth for any of these fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub provider: ProviderId,
    pub workspace_id: String,
    pub executable: Option<String>,
    pub extra_args: Vec<String>,
    pub env_overrides: BTreeMap<String, String>,
    pub last_provider_session_id: Option<String>,
    pub notifications_enabled: bool,
}

/// Everything saved, as flat lists; the frontend builds the sidebar tree from it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tree {
    pub projects: Vec<Project>,
    pub features: Vec<Feature>,
    pub workspaces: Vec<Workspace>,
    pub agents: Vec<Agent>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSettings {
    pub claude_code: Option<String>,
    pub codex: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TerminalSettings {
    pub font_family: String,
    pub font_size: u16,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            font_family: r#""Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace"#
                .into(),
            font_size: 13,
        }
    }
}

impl TerminalSettings {
    pub const FONT_SIZES: std::ops::RangeInclusive<u16> = 6..=40;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub provider_paths: ProviderSettings,
    pub terminal: TerminalSettings,
}

/// What the UI needs to know about a provider without hard-coding it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: ProviderId,
    pub display_name: &'static str,
    pub session_ids: SessionIdSupport,
}

/// How a provider's own session (conversation) ID can be obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionIdSupport {
    /// The app assigns the ID at launch, so every start can later be resumed.
    Assigned,
    /// The CLI resumes by ID but offers no reliable way to capture it; the user may enter it.
    Manual,
    /// The CLI can't resume; sessions always start fresh.
    Unsupported,
}

impl SessionIdSupport {
    pub fn can_resume(self) -> bool {
        self != Self::Unsupported
    }
}
