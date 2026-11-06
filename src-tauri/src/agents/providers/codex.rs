//! Codex: resume by UUID; transcript-backed lifecycle hooks identify conversations.
//! Turn completion reaches the app through a per-session `-c notify=[…]` override (D36).
use super::{
    AttentionSetup, HookCommand, LaunchRequest, LaunchSpec, Provider, ProviderError,
    SessionIdSupport,
};
use crate::domain::ProviderId;
use crate::notifications::hook::SUBCOMMAND;
use std::path::PathBuf;

pub struct Codex;

impl Codex {
    fn build(
        &self,
        request: &LaunchRequest,
        id: Option<&str>,
    ) -> Result<LaunchSpec, ProviderError> {
        super::reject_flags(
            &request.args,
            &["--cd", "-C", "--worktree", "--remote", "--last"],
        )?;
        // A bare subcommand would replace the interactive new-session flow. Prompt text is
        // still accepted; use custom command for other CLI modes.
        if request.args.iter().any(|a| {
            matches!(
                a.as_str(),
                "resume" | "fork" | "exec" | "e" | "app-server" | "remote-control" | "agents"
            )
        }) {
            return Err(ProviderError::InvalidArguments("Use extra arguments for interactive Codex options, not session or server subcommands.".into()));
        }
        let mut args = vec!["--no-daemon".into()];
        if let Some(id) = id {
            super::validate_id(id)?;
            args.extend(["resume".into(), id.into()]);
        }
        args.extend(request.args.clone());
        Ok(LaunchSpec {
            program: self.resolve_executable(request)?,
            args,
            env: request.env.clone(),
            cwd: request.cwd.clone(),
            provider_session_id: id.map(String::from),
        })
    }
}

impl Provider for Codex {
    fn id(&self) -> ProviderId {
        ProviderId::Codex
    }
    fn display_name(&self) -> &'static str {
        "Codex CLI"
    }
    fn resolve_executable(&self, request: &LaunchRequest) -> Result<PathBuf, ProviderError> {
        super::resolve_cli(request, "codex")
    }
    fn new_session(&self, request: &LaunchRequest) -> Result<LaunchSpec, ProviderError> {
        self.build(request, None)
    }
    fn resume_session(
        &self,
        request: &LaunchRequest,
        id: &str,
    ) -> Result<LaunchSpec, ProviderError> {
        self.build(request, Some(id))
    }
    /// Trusted lifecycle hooks identify resumable conversations; notify is only an attention signal.
    fn session_id_support(&self) -> SessionIdSupport {
        SessionIdSupport::Reported
    }
    /// TOML literal strings, so the argument has no `"` and survives `codex.cmd` (D7).
    fn attention_setup(&self, hooks: &HookCommand) -> AttentionSetup {
        let program = hooks.program.to_string_lossy();
        if program.contains(['\'', '\n', '\r']) {
            tracing::warn!(
                "the app's path can't be written as a TOML literal string; Codex notify off"
            );
            return AttentionSetup::default();
        }
        let mut setup = AttentionSetup {
            args: vec![
                "-c".into(),
                format!("notify=['{program}','{SUBCOMMAND}','codex']"),
            ],
            ..AttentionSetup::default()
        };
        // Hook commands run through a shell. Resolve the helper through a session-local PATH
        // prefix so paths with spaces need no quotes in arguments sent through codex.cmd.
        let name = program.rsplit(['/', '\\']).next().unwrap_or_default();
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        {
            setup.args.extend([
                "-c".into(),
                format!("hooks.SessionStart=[{{hooks=[{{type='command',command='{name} {SUBCOMMAND} codex-session',timeout=10}}]}}]"),
            ]);
            setup.path_prepend = hooks.program.parent().map(PathBuf::from);
        } else {
            tracing::warn!("hook helper filename isn't shell-safe; Codex lifecycle tracking off");
        }
        setup
    }
}
