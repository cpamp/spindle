//! Saved agents (in the store) and their link to running sessions (in memory). Changes and
//! starts are serialized by the lifecycle lock, so double starts, or a delete racing a start,
//! cannot happen. No directory exclusivity: many agents may share one workspace.
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use super::providers::LaunchRequest;
use super::session_manager::lock;
use super::{CreateSession, SessionError, SessionManager};
use crate::domain::{
    Agent, AppSettings, NotificationSettings, ProviderId, ProviderSettings, SessionInfo,
    SessionStatus, TerminalSettings,
};
use crate::platform::exe::ExeError;
use crate::terminal::{PtyError, TermSize};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAgent {
    pub name: String,
    pub provider: ProviderId,
    pub workspace_id: String,
    pub executable: Option<String>,
    pub extra_args: Vec<String>,
    pub env_overrides: BTreeMap<String, String>,
    /// Organizer MCP from the first launch. Never set for agents created through Organizer MCP.
    #[serde(default)]
    pub organizer_mcp_enabled: bool,
}

/// Everything the user can edit. Provider and workspace are fixed once created.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUpdate {
    pub name: String,
    pub executable: Option<String>,
    pub extra_args: Vec<String>,
    pub env_overrides: BTreeMap<String, String>,
    /// Lets the user enter an ID the app can't capture itself (Codex), or clear it.
    pub last_provider_session_id: Option<String>,
    /// OS notifications for this agent (badges are always shown).
    pub notifications_enabled: bool,
    /// Organizer MCP from the next launch. Turning it off revokes a running session's access now.
    #[serde(default)]
    pub organizer_mcp_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartMode {
    /// A fresh provider conversation.
    New,
    /// Continue the agent's saved provider session ID.
    Resume,
}

pub(super) fn invalid(message: &str) -> SessionError {
    SessionError::Configuration(message.into())
}

pub(super) fn name(value: &str, what: &str) -> Result<String, SessionError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(SessionError::Configuration(format!("Enter a {what} name.")));
    }
    Ok(value.into())
}

pub(super) fn is_live(session: &SessionInfo) -> bool {
    !matches!(session.status, SessionStatus::Exited { .. })
}

fn executable(provider: ProviderId, value: Option<String>) -> Result<Option<String>, SessionError> {
    let value = value
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty());
    if provider == ProviderId::Custom && value.is_none() {
        return Err(invalid("Enter the executable to run."));
    }
    Ok(value)
}

fn check_env(env: &BTreeMap<String, String>) -> Result<(), SessionError> {
    for (key, value) in env {
        if crate::organizer::is_reserved(key) {
            return Err(SessionError::Configuration(format!(
                "Environment names starting with {} are reserved for Organizer MCP.",
                crate::organizer::RESERVED_PREFIX
            )));
        }
        if key.is_empty() || key.contains(['=', '\0']) || value.contains('\0') {
            return Err(invalid(
                "Environment names must be nonempty and contain neither '=' nor NUL; values cannot contain NUL.",
            ));
        }
    }
    Ok(())
}

impl SessionManager {
    pub fn create_agent(&self, request: NewAgent) -> Result<Agent, SessionError> {
        self.create_agent_by(request, None)
    }

    /// `created_by` is the agent that asked for this one through Organizer MCP; such agents
    /// never get Organizer MCP themselves.
    pub(crate) fn create_agent_by(
        &self,
        request: NewAgent,
        created_by: Option<String>,
    ) -> Result<Agent, SessionError> {
        let name = name(&request.name, "agent")?;
        let executable = executable(request.provider, request.executable)?;
        check_env(&request.env_overrides)?;
        let organizer_mcp_enabled = request.organizer_mcp_enabled && created_by.is_none();
        if organizer_mcp_enabled {
            self.check_organizer_support(request.provider)?;
        }
        let _lifecycle = lock(&self.inner.lifecycle);
        if self.inner.store.workspace(&request.workspace_id)?.is_none() {
            return Err(invalid("That workspace no longer exists."));
        }
        let agent = Agent {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            provider: request.provider,
            workspace_id: request.workspace_id,
            executable,
            extra_args: request.extra_args,
            env_overrides: request.env_overrides,
            last_provider_session_id: None,
            notifications_enabled: true,
            organizer_mcp_enabled,
            created_by_agent_id: created_by,
        };
        self.inner.store.insert_agent(&agent)?;
        Ok(agent)
    }

    /// A prompt saved for a CLI to read, under the organizer's folder (cleared at app start).
    fn write_prompt_file(&self, prompt: &str) -> Result<std::path::PathBuf, SessionError> {
        let dir = self.prompt_dir();
        let path = dir.join(format!("{}.md", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&path, prompt))
            .map_err(|e| {
                SessionError::Configuration(format!("Couldn't save the prompt for the agent: {e}"))
            })?;
        Ok(path)
    }

    fn check_organizer_support(&self, provider: ProviderId) -> Result<(), SessionError> {
        let provider = self.inner.providers.get(provider);
        if !provider.supports_organizer() {
            return Err(SessionError::Configuration(format!(
                "{} can't be given Organizer MCP yet: it has no per-session MCP configuration.",
                provider.display_name()
            )));
        }
        Ok(())
    }

    /// Applies to the next start; a running session keeps the configuration it started with.
    pub fn update_agent(&self, id: &str, update: AgentUpdate) -> Result<Agent, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let mut agent = self
            .inner
            .store
            .agent(id)?
            .ok_or_else(|| invalid("That agent no longer exists."))?;
        let session_id = match update
            .last_provider_session_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(value) => {
                let provider = self.inner.providers.get(agent.provider);
                if !provider.session_id_support().can_resume() {
                    return Err(SessionError::Configuration(format!(
                        "{} can't resume sessions, so it has no session ID.",
                        provider.display_name()
                    )));
                }
                let uuid = uuid::Uuid::parse_str(value)
                    .map_err(|_| invalid("The session ID must be a UUID."))?;
                Some(uuid.hyphenated().to_string())
            }
        };
        agent.name = name(&update.name, "agent")?;
        agent.executable = executable(agent.provider, update.executable)?;
        check_env(&update.env_overrides)?;
        agent.extra_args = update.extra_args;
        agent.env_overrides = update.env_overrides;
        // An edit dialog can predate a /clear hook. While live, the provider owns this ID;
        // saving unrelated configuration must not restore the dialog's stale value.
        if !self.sessions_of(&HashSet::from([id])).iter().any(is_live) {
            agent.last_provider_session_id = session_id;
        }
        agent.notifications_enabled = update.notifications_enabled;
        if update.organizer_mcp_enabled && !agent.organizer_mcp_enabled {
            self.check_organizer_support(agent.provider)?;
        }
        let revoke = agent.organizer_mcp_enabled && !update.organizer_mcp_enabled;
        agent.organizer_mcp_enabled = update.organizer_mcp_enabled;
        self.inner.store.update_agent(&agent)?;
        if revoke {
            self.revoke_organizer(id);
        }
        for entry in lock(&self.inner.sessions).values() {
            if entry.info.agent_id.as_deref() == Some(id) {
                *lock(&entry.title) = agent.name.clone();
            }
        }
        self.inner.publish();
        Ok(agent)
    }

    pub fn start_agent(&self, id: &str, mode: StartMode) -> Result<SessionInfo, SessionError> {
        self.start_agent_with(id, mode, None)
    }

    /// Starts the agent, giving the CLI `initial_prompt` as its first prompt.
    pub(crate) fn start_agent_with(
        &self,
        id: &str,
        mode: StartMode,
        initial_prompt: Option<String>,
    ) -> Result<SessionInfo, SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let store = &self.inner.store;
        let agent = store
            .agent(id)?
            .ok_or_else(|| invalid("That agent no longer exists."))?;
        let workspace = store
            .workspace(&agent.workspace_id)?
            .ok_or_else(|| invalid("That agent's workspace no longer exists."))?;
        if !Path::new(&workspace.path).is_dir() {
            return Err(SessionError::Configuration(format!(
                "The workspace folder '{}' is missing. Restore it, or change the workspace's folder.",
                workspace.path
            )));
        }
        let previous = self.sessions_of(&HashSet::from([id]));
        if previous.iter().any(is_live) {
            return Err(invalid("This agent is already running or stopping."));
        }
        let resume = match mode {
            StartMode::New => None,
            StartMode::Resume => Some(
                agent
                    .last_provider_session_id
                    .as_deref()
                    .ok_or_else(|| invalid("This agent has no saved session to resume."))?,
            ),
        };
        let paths = store.settings()?.provider_paths;
        let executable = match agent.provider {
            ProviderId::Custom => agent.executable.clone(),
            ProviderId::ClaudeCode => paths.claude_code,
            ProviderId::Codex => paths.codex,
            ProviderId::Cursor => paths.cursor,
        };
        let launch = |initial_prompt: Option<String>| {
            self.create_for_agent(
                CreateSession {
                    provider: agent.provider,
                    title: Some(agent.name.clone()),
                    launch: LaunchRequest {
                        executable: executable.clone(),
                        args: agent.extra_args.clone(),
                        cwd: workspace.path.clone().into(),
                        env: agent.env_overrides.clone().into_iter().collect(),
                        initial_prompt,
                    },
                    size: TermSize {
                        cols: 120,
                        rows: 30,
                    },
                },
                Some(id.into()),
                resume,
                agent.organizer_mcp_enabled,
            )
        };
        let info = match launch(initial_prompt.clone()) {
            // A batch file that isn't an npm shim can't take this prompt as an argument (D71):
            // hand it over in a file instead.
            Err(SessionError::Pty(PtyError::Launch(ExeError::UnsafeBatchArgument { .. })))
                if initial_prompt.is_some() =>
            {
                let file = self.write_prompt_file(initial_prompt.as_deref().unwrap_or_default())?;
                launch(Some(format!(
                    "Your task is in the file {}. Read it and follow it.",
                    file.display()
                )))?
            }
            other => other?,
        };
        // The process is already running; a failed write only loses the ID for a later resume.
        if let Err(e) = store.set_agent_session_id(id, info.provider_session_id.as_deref()) {
            tracing::error!(agent = id, error = %e, "saving the provider session ID failed");
        }
        // Retain the old terminal on failed launch; discard it only after successful replacement.
        for session in previous {
            self.close(session.id)?;
        }
        Ok(info)
    }

    /// Deletes the agent's record and its finished terminal. Its directory is untouched.
    pub fn remove_agent(&self, id: &str) -> Result<(), SessionError> {
        let _lifecycle = lock(&self.inner.lifecycle);
        let sessions = self.sessions_of(&HashSet::from([id]));
        if sessions.iter().any(is_live) {
            return Err(invalid("Stop the agent before deleting it."));
        }
        if !self.inner.store.delete_agent(id)? {
            return Err(invalid("That agent no longer exists."));
        }
        self.revoke_organizer(id);
        for session in sessions {
            self.close(session.id)?;
        }
        Ok(())
    }

    /// Sessions (live or finished) that belong to any of `agents`.
    pub(super) fn sessions_of(&self, agents: &HashSet<&str>) -> Vec<SessionInfo> {
        self.list()
            .into_iter()
            .filter(|s| s.agent_id.as_deref().is_some_and(|a| agents.contains(a)))
            .collect()
    }

    pub fn settings(&self) -> Result<AppSettings, SessionError> {
        Ok(self.inner.store.settings()?)
    }

    /// Validates, normalizes and saves; returns what was saved.
    pub fn set_settings(&self, settings: AppSettings) -> Result<AppSettings, SessionError> {
        let path = |p: Option<String>| p.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
        let font_family = settings.terminal.font_family.trim().to_string();
        if font_family.is_empty() || font_family.len() > 200 {
            return Err(invalid("Enter a terminal font (at most 200 characters)."));
        }
        if !TerminalSettings::FONT_SIZES.contains(&settings.terminal.font_size) {
            return Err(SessionError::Configuration(format!(
                "The terminal font size must be between {} and {}.",
                TerminalSettings::FONT_SIZES.start(),
                TerminalSettings::FONT_SIZES.end()
            )));
        }
        if settings.notifications.quiet_seconds > NotificationSettings::MAX_QUIET_SECONDS {
            return Err(SessionError::Configuration(format!(
                "Quiet detection must be between 0 (off) and {} seconds.",
                NotificationSettings::MAX_QUIET_SECONDS
            )));
        }
        let worktree_location = path(settings.worktree_location);
        if worktree_location
            .as_ref()
            .is_some_and(|p| !std::path::Path::new(p).is_absolute())
        {
            return Err(invalid("Enter a full path for the worktree base folder."));
        }
        let feature_location = path(settings.feature_location);
        if feature_location
            .as_ref()
            .is_some_and(|p| !std::path::Path::new(p).is_absolute())
        {
            return Err(invalid("Enter a full path for the feature base folder."));
        }
        let settings = AppSettings {
            worktree_location,
            feature_location,
            provider_paths: ProviderSettings {
                claude_code: path(settings.provider_paths.claude_code),
                codex: path(settings.provider_paths.codex),
                cursor: path(settings.provider_paths.cursor),
            },
            terminal: TerminalSettings {
                font_family,
                font_size: settings.terminal.font_size,
            },
            notifications: settings.notifications,
            appearance: settings.appearance,
        };
        self.inner.store.set_settings(&settings)?;
        Ok(settings)
    }
}
