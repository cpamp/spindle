//! Claude Code 2.1.316: interactive --session-id UUID, --resume UUID.
use super::{LaunchRequest, LaunchSpec, Provider, ProviderError, SessionIdSupport};
use crate::domain::ProviderId;
use std::path::PathBuf;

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
}
