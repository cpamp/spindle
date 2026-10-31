//! "Custom command": any executable plus arguments. Used for shells and testing.

use std::path::PathBuf;

use super::{LaunchRequest, LaunchSpec, Provider, ProviderError};
use crate::domain::ProviderId;
use crate::platform::exe;

pub struct CustomCommand;

impl Provider for CustomCommand {
    fn id(&self) -> ProviderId {
        ProviderId::Custom
    }

    fn display_name(&self) -> &'static str {
        "Custom command"
    }

    fn resolve_executable(&self, request: &LaunchRequest) -> Result<PathBuf, ProviderError> {
        let executable = request
            .executable
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .ok_or(ProviderError::MissingExecutable)?;
        let path = std::env::var_os("PATH");
        Ok(exe::resolve(executable, &request.cwd, path.as_deref())?)
    }

    fn new_session(&self, request: &LaunchRequest) -> Result<LaunchSpec, ProviderError> {
        Ok(LaunchSpec {
            program: self.resolve_executable(request)?,
            args: request.args.clone(),
            env: request.env.clone(),
            cwd: request.cwd.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::providers::SessionIdSupport;

    fn request(executable: Option<&str>) -> LaunchRequest {
        LaunchRequest {
            executable: executable.map(String::from),
            args: vec!["-a".into(), "two words".into()],
            cwd: std::env::temp_dir(),
            env: vec![("K".into(), "V".into())],
        }
    }

    #[test]
    fn requires_an_executable() {
        for exe in [None, Some(""), Some("   ")] {
            let err = CustomCommand.new_session(&request(exe)).unwrap_err();
            assert!(matches!(err, ProviderError::MissingExecutable));
        }
    }

    #[test]
    fn passes_args_env_and_cwd_through() {
        // The test binary itself is a real executable at an absolute path.
        let me = std::env::current_exe().unwrap();
        let spec = CustomCommand
            .new_session(&request(Some(me.to_str().unwrap())))
            .unwrap();
        assert_eq!(spec.program, me);
        assert_eq!(spec.args, vec!["-a".to_string(), "two words".to_string()]);
        assert_eq!(spec.env, vec![("K".to_string(), "V".to_string())]);
        assert_eq!(spec.cwd, std::env::temp_dir());
    }

    #[test]
    fn missing_executable_is_a_clear_error() {
        let err = CustomCommand
            .new_session(&request(Some("no-such-program-xyz")))
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("'no-such-program-xyz' was not found on PATH")
        );
    }

    #[test]
    fn cannot_resume_or_capture_session_ids() {
        assert!(matches!(
            CustomCommand.resume_session(&request(Some("x")), "id"),
            Err(ProviderError::ResumeUnsupported { .. })
        ));
        assert_eq!(
            CustomCommand.session_id_support(),
            SessionIdSupport::Unsupported
        );
    }
}
