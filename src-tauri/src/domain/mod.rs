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
    Cursor,
}

impl ProviderId {
    pub const ALL: [ProviderId; 4] = [Self::Custom, Self::ClaudeCode, Self::Codex, Self::Cursor];

    /// The stored (and serialized) name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Custom => "custom",
            Self::ClaudeCode => "claude_code",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionReason {
    /// The CLI is asking for permission (Claude Code `permission_prompt`).
    Permission,
    /// The CLI is waiting for other input (idle prompt, a question).
    Input,
    /// The agent finished its turn.
    TurnComplete,
    /// Fallback: the terminal bell rang.
    Bell,
    /// Fallback: output went quiet after unfocused activity.
    Quiet,
}

/// Confirmed provider events outrank best-effort terminal signals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Strength {
    Fallback,
    Hook,
}

impl AttentionReason {
    pub fn strength(self) -> Strength {
        match self {
            Self::Permission | Self::Input | Self::TurnComplete => Strength::Hook,
            Self::Bell | Self::Quiet => Strength::Fallback,
        }
    }
}

/// What a running agent is doing (D66). Runtime only, never saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    /// A turn is in progress.
    Working,
    /// Waiting at its prompt.
    Idle,
}

/// Why a running session needs the user (Spec §7). Runtime only, never saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attention {
    pub reason: AttentionReason,
    pub strength: Strength,
    pub message: Option<String>,
    pub since_ms: u64,
}

/// Context and plan usage a provider reports about a running session (Claude Code's status line).
/// Every field can be absent: Claude Code fills them in after the first API response, and plan
/// limits only exist for subscription accounts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Input tokens (including cache reads and writes) in the context window.
    pub context_used: Option<u64>,
    pub context_size: Option<u64>,
    pub context_percent: Option<f64>,
    /// Share of the rolling 5-hour plan limit used, 0–100.
    pub five_hour_percent: Option<f64>,
    /// Share of the weekly plan limit used, 0–100.
    pub seven_day_percent: Option<f64>,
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
    /// Set while a running session needs the user.
    pub attention: Option<Attention>,
    /// Whether a running agent is busy with a turn; `None` until there's evidence either way.
    pub activity: Option<Activity>,
    /// Last reported context and plan usage, while running.
    pub usage: Option<Usage>,
    /// Organizer MCP for this launch; `None` when the agent didn't have it enabled at launch.
    pub organizer: Option<OrganizerState>,
    /// Turn state as providers report it, for the organizer (D70); agent sessions only.
    pub turn: Option<crate::notifications::turns::TurnSummary>,
    pub started_at_ms: u64,
}

/// Whether a session launched with Organizer MCP can use it. Runtime only, never saved; the saved
/// preference is `Agent::organizer_mcp_enabled`, which applies at the next launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerState {
    /// The session has the organizer server and a valid credential.
    Active,
    /// Turned off while running: every call fails, but the CLI lists the tools until restarted.
    Revoked,
    /// The provider has no per-session MCP configuration; launched without it.
    Unsupported,
    /// The app's organizer endpoint couldn't be started; launched without it.
    Unavailable,
}

/// A named group of repos, which features can span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
}

/// A root folder plus everything organized under it. Non-Git folders are allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub id: String,
    /// `None` shows the repo at the top level, outside any project.
    pub project_id: Option<String>,
    pub name: String,
    pub root_path: String,
    /// Preselected as the base of new worktrees; `None` means whichever branch is checked out.
    pub default_branch: Option<String>,
}

/// One branch worked on across some of a project's repos: a worktree per repo, grouped in
/// `folder`, where feature-level agents run (through the feature's `Feature` workspace).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feature {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub branch: String,
    pub folder: String,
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
    /// A feature's folder; it belongs to no repo.
    Feature,
}

impl WorkspaceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Worktree => "worktree",
            Self::Plain => "plain",
            Self::Feature => "feature",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Main, Self::Worktree, Self::Plain, Self::Feature]
            .into_iter()
            .find(|k| k.as_str() == value)
    }
}

/// A directory agents run in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    /// `None` only for a feature's folder.
    pub repo_id: Option<String>,
    /// `None` places the workspace directly under its repo. A repo's workspace can only be in a
    /// feature of the repo's project.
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
    /// Gives the agent's next launch the Organizer MCP server. Only the desktop user sets it.
    #[serde(default)]
    pub organizer_mcp_enabled: bool,
    /// The agent that started this one through Organizer MCP, if any.
    #[serde(default)]
    pub created_by_agent_id: Option<String>,
}

/// Everything saved, as flat lists; the frontend builds the sidebar tree from it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tree {
    pub projects: Vec<Project>,
    pub repos: Vec<Repo>,
    pub features: Vec<Feature>,
    pub workspaces: Vec<Workspace>,
    pub agents: Vec<Agent>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSettings {
    pub claude_code: Option<String>,
    pub codex: Option<String>,
    pub cursor: Option<String>,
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
            font_family: crate::platform::info::DEFAULT_TERMINAL_FONT.into(),
            font_size: 13,
        }
    }
}

impl TerminalSettings {
    pub const FONT_SIZES: std::ops::RangeInclusive<u16> = 6..=40;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationSettings {
    /// OS notifications for every agent; badges are always shown.
    pub enabled: bool,
    /// Treat the terminal bell as a (weak) attention signal.
    pub bell: bool,
    /// Output silence after unfocused activity that counts as a (weak) signal; 0 disables.
    pub quiet_seconds: u32,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            bell: true,
            quiet_seconds: 20,
        }
    }
}

/// UI colour scheme (Spec §9: dark by default).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceSettings {
    pub theme: Theme,
}

impl NotificationSettings {
    pub const MAX_QUIET_SECONDS: u32 = 3600;

    pub fn quiet_after(&self) -> Option<std::time::Duration> {
        (self.quiet_seconds > 0).then(|| std::time::Duration::from_secs(self.quiet_seconds.into()))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub worktree_location: Option<String>,
    /// Where new feature folders go; `None` is a `features` folder in the home directory.
    pub feature_location: Option<String>,
    pub provider_paths: ProviderSettings,
    pub terminal: TerminalSettings,
    pub notifications: NotificationSettings,
    pub appearance: AppearanceSettings,
}

/// What the UI needs to know about a provider without hard-coding it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: ProviderId,
    pub display_name: &'static str,
    pub session_ids: SessionIdSupport,
    /// The CLI can be given the Organizer MCP server for a session.
    pub organizer_mcp: bool,
}

/// How a provider's own session (conversation) ID can be obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionIdSupport {
    /// The app assigns the ID at launch, so every start can later be resumed.
    Assigned,
    /// The CLI reports IDs through hooks; capture may require hook trust or a completed turn.
    Reported,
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
