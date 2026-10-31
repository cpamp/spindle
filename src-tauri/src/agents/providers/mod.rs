//! The provider boundary (Spec §6). Everything provider-specific lives behind `Provider`;
//! adding a provider means adding a module here and registering it in `ProviderRegistry`.

pub mod custom;

use std::path::PathBuf;

use crate::domain::{ProviderId, SessionId};
use crate::platform::exe::ExeError;

/// What the user (later: a saved agent) asked to launch.
#[derive(Debug, Clone, Default)]
pub struct LaunchRequest {
    /// Executable override. Required for the custom provider.
    pub executable: Option<String>,
    pub args: Vec<String>,
    /// Already validated working directory.
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

/// A fully resolved launch: absolute program, final args and env overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
}

/// How a provider's own session (conversation) ID can be obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionIdSupport {
    /// The CLI offers no reliable way; sessions always start fresh.
    Unsupported,
}

/// Per-session settings that route attention events (Spec §7) back to the app.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttentionSetup {
    pub env: Vec<(String, String)>,
    pub args: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("Enter the executable to run.")]
    MissingExecutable,
    #[error(transparent)]
    Executable(#[from] ExeError),
    #[error("{provider} can't resume a previous session.")]
    ResumeUnsupported { provider: &'static str },
}

pub trait Provider: Send + Sync {
    fn id(&self) -> ProviderId;

    fn display_name(&self) -> &'static str;

    fn resolve_executable(&self, request: &LaunchRequest) -> Result<PathBuf, ProviderError>;

    fn new_session(&self, request: &LaunchRequest) -> Result<LaunchSpec, ProviderError>;

    fn resume_session(
        &self,
        _request: &LaunchRequest,
        _provider_session_id: &str,
    ) -> Result<LaunchSpec, ProviderError> {
        Err(ProviderError::ResumeUnsupported {
            provider: self.display_name(),
        })
    }

    fn session_id_support(&self) -> SessionIdSupport {
        SessionIdSupport::Unsupported
    }

    fn attention_setup(&self, _session: SessionId) -> AttentionSetup {
        AttentionSetup::default()
    }
}

pub struct ProviderRegistry {
    providers: Vec<Box<dyn Provider>>,
}

impl ProviderRegistry {
    pub fn builtin() -> Self {
        Self {
            providers: vec![Box::new(custom::CustomCommand)],
        }
    }

    pub fn get(&self, id: ProviderId) -> &dyn Provider {
        self.providers
            .iter()
            .find(|p| p.id() == id)
            .map(AsRef::as_ref)
            .expect("every ProviderId has a registered provider")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_every_provider() {
        let registry = ProviderRegistry::builtin();
        assert_eq!(registry.get(ProviderId::Custom).id(), ProviderId::Custom);
    }
}
