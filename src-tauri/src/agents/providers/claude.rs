//! Claude Code 2.1.316: interactive --session-id UUID, --resume UUID; attention hooks through
//! `--settings <file>` (D36).
use super::{
    AttentionSetup, HookCommand, LaunchRequest, LaunchSpec, Provider, ProviderError,
    SessionIdSupport,
};
use crate::domain::ProviderId;
use crate::notifications::hook::SUBCOMMAND;
use std::path::{Path, PathBuf};

const HOOKS_FILE: &str = "claude-hooks.json";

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
        let settings = hook_settings(&hooks.program).to_string();
        if let Err(e) = super::write_if_changed(&path, &settings) {
            tracing::warn!(error = %e, "couldn't write Claude Code hook settings; attention hooks off");
            return AttentionSetup::default();
        }
        AttentionSetup {
            args: vec!["--settings".into(), path.to_string_lossy().into_owned()],
            ..AttentionSetup::default()
        }
    }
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
