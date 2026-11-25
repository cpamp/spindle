//! Claude Code 2.1.316: interactive --session-id UUID, --resume UUID; attention hooks through
//! `--settings <file>` (D36). The status line reports context and plan usage to the app, then
//! runs the user's own status line.
use super::{
    AttentionSetup, HookCommand, LaunchRequest, LaunchSpec, OrganizerLaunch, OrganizerSetup,
    Provider, ProviderError, SessionIdSupport,
};
use crate::domain::ProviderId;
use crate::notifications::hook::SUBCOMMAND;
use crate::notifications::status_line;
use std::path::{Path, PathBuf};

const HOOKS_FILE: &str = "claude-hooks.json";
const MCP_FILE: &str = "claude-mcp.json";

pub struct ClaudeCode;

impl ClaudeCode {
    fn build(
        &self,
        request: &LaunchRequest,
        id: &str,
        resume: bool,
    ) -> Result<LaunchSpec, ProviderError> {
        super::validate_id(id)?;
        super::reject_flags(
            &request.args,
            &[
                "--session-id",
                "--continue",
                "-c",
                "--resume",
                "-r",
                "--fork-session",
                "--from-pr",
                "--teleport",
                "--background",
                "--bg",
                "--desktop",
                "--cloud",
                "--worktree",
                "-w",
                "--tmux",
                "--no-session-persistence",
                "--print",
                "-p",
            ],
        )?;
        let mut args = vec![
            if resume { "--resume" } else { "--session-id" }.into(),
            id.into(),
        ];
        args.extend(request.args.clone());
        super::push_prompt(&mut args, request);
        Ok(LaunchSpec {
            program: self.resolve_executable(request)?,
            args,
            env: request.env.clone(),
            cwd: request.cwd.clone(),
            provider_session_id: Some(id.into()),
        })
    }
}

impl Provider for ClaudeCode {
    fn id(&self) -> ProviderId {
        ProviderId::ClaudeCode
    }
    fn display_name(&self) -> &'static str {
        "Claude Code"
    }
    fn resolve_executable(&self, request: &LaunchRequest) -> Result<PathBuf, ProviderError> {
        super::resolve_cli(request, "claude")
    }
    fn new_session(&self, request: &LaunchRequest) -> Result<LaunchSpec, ProviderError> {
        self.build(request, &uuid::Uuid::new_v4().to_string(), false)
    }
    fn resume_session(
        &self,
        request: &LaunchRequest,
        id: &str,
    ) -> Result<LaunchSpec, ProviderError> {
        self.build(request, id, true)
    }
    fn session_id_support(&self) -> SessionIdSupport {
        SessionIdSupport::Assigned
    }
    /// A file rather than inline JSON: `claude.cmd` shims can't receive `"` (D7).
    fn attention_setup(&self, hooks: &HookCommand) -> AttentionSetup {
        let path = hooks.config_dir.join(HOOKS_FILE);
        let mut settings = hook_settings(&hooks.program);
        // A status line is a shell command string. A bare name resolved through a session-local
        // PATH prefix needs no quoting in either Git Bash or PowerShell.
        let name = hooks
            .program
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let status_line = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if status_line {
            settings["statusLine"] =
                status_line_settings(name, status_line::user_status_line(None));
        } else {
            tracing::warn!("hook helper filename isn't shell-safe; usage footer off");
        }
        if let Err(e) = super::write_if_changed(&path, &settings.to_string()) {
            tracing::warn!(error = %e, "couldn't write Claude Code hook settings; attention hooks off");
            return AttentionSetup::default();
        }
        AttentionSetup {
            args: vec!["--settings".into(), path.to_string_lossy().into_owned()],
            path_prepend: status_line
                .then(|| hooks.program.parent().map(PathBuf::from))
                .flatten(),
            ..AttentionSetup::default()
        }
    }
    fn supports_organizer(&self) -> bool {
        true
    }
    /// A file, like the hooks, so no `"` reaches a `claude.cmd` shim (D7).
    fn organizer_setup(&self, launch: &OrganizerLaunch) -> Option<OrganizerSetup> {
        let path = launch.config_dir.join(MCP_FILE);
        if let Err(e) = super::write_if_changed(&path, &mcp_config(&launch.program).to_string()) {
            tracing::warn!(error = %e, "couldn't write the Claude Code MCP configuration");
            return None;
        }
        Some(OrganizerSetup {
            args: vec!["--mcp-config".into(), path.to_string_lossy().into_owned()],
        })
    }
}

/// The organizer server as a `--mcp-config` file. It holds no secret: the endpoint and token reach
/// the bridge through the environment, inherited or (if Claude Code filters it) through `${VAR}`
/// expansion into the bridge's fallback names. `--strict-mcp-config` is not passed, so the user's
/// own servers still load.
pub fn mcp_config(program: &Path) -> serde_json::Value {
    use crate::organizer::{
        ENDPOINT_VAR, EXPANDED_ENDPOINT_VAR, EXPANDED_TOKEN_VAR, SERVER_NAME, TOKEN_VAR,
    };
    serde_json::json!({ "mcpServers": { SERVER_NAME: {
        "type": "stdio",
        "command": program,
        "args": [crate::organizer::bridge::SUBCOMMAND],
        "env": {
            EXPANDED_ENDPOINT_VAR: format!("${{{ENDPOINT_VAR}}}"),
            EXPANDED_TOKEN_VAR: format!("${{{TOKEN_VAR}}}"),
        },
    } } })
}

/// Our status line, keeping the display options of the user's own (which it runs).
fn status_line_settings(program: &str, user: Option<serde_json::Value>) -> serde_json::Value {
    let mut settings = serde_json::json!({
        "type": "command",
        "command": format!("{program} {}", status_line::SUBCOMMAND),
    });
    for key in ["padding", "refreshInterval", "hideVimModeIndicator"] {
        if let Some(value) = user.as_ref().and_then(|u| u.get(key)) {
            settings[key] = value.clone();
        }
    }
    settings
}

/// Exec-form hooks (no shell, so no quoting) for every `Notification`, `Stop`, `SessionStart`
/// and `UserPromptSubmit` (D66). Claude
/// Code adds these to the user's own hooks.
pub fn hook_settings(program: &Path) -> serde_json::Value {
    let hooks = serde_json::json!([{
        "hooks": [{
            "type": "command",
            "command": program,
            "args": [SUBCOMMAND, "claude"],
            "timeout": 10,
        }]
    }]);
    serde_json::json!({ "hooks": {
        "Notification": hooks,
        "Stop": hooks,
        "SessionStart": hooks,
        "UserPromptSubmit": hooks,
    } })
}
