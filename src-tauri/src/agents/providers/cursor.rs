//! Cursor Agent CLI: launched fresh each time, with fallback attention signals only (D57).
use super::{LaunchRequest, LaunchSpec, Provider, ProviderError};
use crate::domain::ProviderId;
use std::path::PathBuf;

pub struct CursorAgent;

impl Provider for CursorAgent {
    fn id(&self) -> ProviderId {
        ProviderId::Cursor
    }
    fn display_name(&self) -> &'static str {
        "Cursor Agent"
    }
    fn resolve_executable(&self, request: &LaunchRequest) -> Result<PathBuf, ProviderError> {
        super::resolve_cli(request, "cursor-agent")
    }
    fn new_session(&self, request: &LaunchRequest) -> Result<LaunchSpec, ProviderError> {
        super::reject_flags(
            &request.args,
            &[
                "--resume",
                "--continue",
                "resume",
                "--print",
                "-p",
                "--workspace",
                "--worktree",
                "-w",
            ],
        )?;
        let mut args = request.args.clone();
        super::push_prompt(&mut args, request);
        Ok(LaunchSpec {
            provider_session_id: None,
            program: self.resolve_executable(request)?,
            args,
            env: request.env.clone(),
            cwd: request.cwd.clone(),
        })
    }
}
