//! The provider boundary (Spec §6). Everything provider-specific lives behind `Provider`;
//! adding a provider means adding a module here and registering it in `ProviderRegistry`.

pub mod claude;
pub mod codex;
pub mod cursor;
pub mod custom;

use std::path::{Path, PathBuf};

pub use crate::domain::SessionIdSupport;
use crate::domain::{ProviderId, ProviderInfo};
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
    /// A first prompt for the CLI's interactive session, placed after `--` so it can't be read
    /// as an option.
    pub initial_prompt: Option<String>,
}

/// A fully resolved launch: absolute program, final args and env overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub provider_session_id: Option<String>,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
}

/// Per-session settings that route attention events (Spec §7) back to the app.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttentionSetup {
    /// Makes a hook helper available to provider shells without embedding quoted paths in CLI arguments.
    pub path_prepend: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    /// Placed before every other argument.
    pub args: Vec<String>,
}

/// What a provider needs to give a session the Organizer MCP server. The endpoint and credential
/// travel in the environment (`organizer::ENDPOINT_VAR`, `organizer::TOKEN_VAR`), never here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrganizerLaunch {
    /// The app binary; `<program> organizer-mcp` is the stdio bridge.
    pub program: PathBuf,
    /// Where a provider may keep session-independent MCP configuration files (no secrets).
    pub config_dir: PathBuf,
}

/// Per-session arguments that register the organizer server with the CLI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrganizerSetup {
    /// Placed before every other argument.
    pub args: Vec<String>,
}

/// How provider hooks reach the app: they run `program attention-hook <provider>` (D35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCommand {
    pub program: PathBuf,
    /// Where a provider may keep session-independent hook configuration files.
    pub config_dir: PathBuf,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("Enter the executable to run.")]
    MissingExecutable,
    #[error("{0}")]
    InvalidArguments(String),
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

    /// Session-scoped hook configuration; must never change the user's global CLI config.
    fn attention_setup(&self, _hooks: &HookCommand) -> AttentionSetup {
        AttentionSetup::default()
    }

    /// Whether `organizer_setup` can succeed for this CLI at all (shown in the UI).
    fn supports_organizer(&self) -> bool {
        false
    }

    /// Session-scoped MCP configuration for the organizer server. `None` means unsupported: the
    /// launch goes ahead without it, and never falls back to the user's global configuration.
    fn organizer_setup(&self, _launch: &OrganizerLaunch) -> Option<OrganizerSetup> {
        None
    }
}

pub struct ProviderRegistry {
    providers: Vec<Box<dyn Provider>>,
}

impl ProviderRegistry {
    pub fn builtin() -> Self {
        Self {
            providers: vec![
                Box::new(custom::CustomCommand),
                Box::new(claude::ClaudeCode),
                Box::new(codex::Codex),
                Box::new(cursor::CursorAgent),
            ],
        }
    }

    pub fn all(&self) -> Vec<ProviderInfo> {
        self.providers
            .iter()
            .map(|p| ProviderInfo {
                id: p.id(),
                display_name: p.display_name(),
                session_ids: p.session_id_support(),
                organizer_mcp: p.supports_organizer(),
            })
            .collect()
    }

    /// The built-in providers, with each of `overrides` replacing the one with its ID. For tests
    /// that need a stand-in CLI.
    pub fn builtin_with(overrides: Vec<Box<dyn Provider>>) -> Self {
        let mut registry = Self::builtin();
        for provider in overrides {
            match registry
                .providers
                .iter_mut()
                .find(|p| p.id() == provider.id())
            {
                Some(slot) => *slot = provider,
                None => registry.providers.push(provider),
            }
        }
        registry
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
        for id in ProviderId::ALL {
            assert_eq!(registry.get(id).id(), id);
        }
        assert_eq!(registry.all().len(), ProviderId::ALL.len());
    }
}

/// Resolve against the environment the child will actually receive.
fn resolve_cli(request: &LaunchRequest, default: &str) -> Result<PathBuf, ProviderError> {
    let executable = request
        .executable
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default);
    let inherited = std::env::var_os("PATH");
    let path = request
        .env
        .iter()
        .rev()
        .find(|(k, _)| {
            if cfg!(windows) {
                k.eq_ignore_ascii_case("PATH")
            } else {
                k == "PATH"
            }
        })
        .map(|(_, v)| std::ffi::OsStr::new(v))
        .or(inherited.as_deref());
    Ok(crate::platform::exe::resolve(
        executable,
        &request.cwd,
        path,
    )?)
}

/// Writes `contents` unless the file already holds exactly that.
fn write_if_changed(path: &Path, contents: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("tmp");
    std::fs::write(&partial, contents)?;
    std::fs::rename(&partial, path)
}

/// Appends the initial prompt as the final positional argument, after `--`.
fn push_prompt(args: &mut Vec<String>, request: &LaunchRequest) {
    if let Some(prompt) = request
        .initial_prompt
        .as_deref()
        .filter(|p| !p.trim().is_empty())
    {
        args.push("--".into());
        args.push(prompt.into());
    }
}

/// A TOML literal string (`'…'`), which needs no `"` and so survives `.cmd` shims (D7). `None`
/// when the value can't be written as one.
fn toml_literal(value: &str) -> Option<String> {
    (!value.contains(['\'', '\n', '\r'])).then(|| format!("'{value}'"))
}

fn validate_id(id: &str) -> Result<(), ProviderError> {
    uuid::Uuid::parse_str(id).map(|_| ()).map_err(|_| {
        ProviderError::InvalidArguments("The provider session ID must be a UUID.".into())
    })
}

fn reject_flags(args: &[String], flags: &[&str]) -> Result<(), ProviderError> {
    for arg in args {
        let flag = arg.split('=').next().unwrap_or(arg);
        if flags
            .iter()
            .any(|f| flag == *f || (f.len() == 2 && !arg.starts_with("--") && arg.starts_with(f)))
        {
            return Err(ProviderError::InvalidArguments(format!(
                "'{flag}' conflicts with an independent, foreground agent session. Remove it from extra arguments."
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod cli_tests {
    use super::*;
    fn request() -> LaunchRequest {
        LaunchRequest {
            executable: Some(
                std::env::current_exe()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
            ),
            args: vec!["--model".into(), "two words".into()],
            cwd: std::env::temp_dir(),
            env: vec![("TEST_PROVIDER_ENV".into(), "a=b".into())],
            initial_prompt: None,
        }
    }
    #[test]
    fn claude_assigns_unique_ids_and_preserves_options() {
        let request = request();
        let a = claude::ClaudeCode.new_session(&request).unwrap();
        let b = claude::ClaudeCode.new_session(&request).unwrap();
        let id = a.provider_session_id.as_deref().unwrap();
        assert!(uuid::Uuid::parse_str(id).is_ok());
        assert_ne!(a.provider_session_id, b.provider_session_id);
        assert_eq!(a.args, vec!["--session-id", id, "--model", "two words"]);
        assert_eq!(a.env, request.env);
        assert_eq!(a.cwd, request.cwd);
        assert_eq!(a.program, std::env::current_exe().unwrap());
        let resumed = claude::ClaudeCode.resume_session(&request, id).unwrap();
        assert_eq!(resumed.args, vec!["--resume", id, "--model", "two words"]);
        assert_eq!(resumed.provider_session_id.as_deref(), Some(id));
    }
    #[test]
    fn resume_support_matches_the_installed_clis() {
        let registry = ProviderRegistry::builtin();
        let support = |id| registry.get(id).session_id_support();
        assert_eq!(support(ProviderId::ClaudeCode), SessionIdSupport::Assigned);
        assert_eq!(support(ProviderId::Codex), SessionIdSupport::Reported);
        assert_eq!(support(ProviderId::Cursor), SessionIdSupport::Unsupported);
        assert_eq!(support(ProviderId::Custom), SessionIdSupport::Unsupported);
        assert!(support(ProviderId::Codex).can_resume());
        assert!(!support(ProviderId::Custom).can_resume());
    }
    #[test]
    fn codex_uses_foreground_mode_and_explicit_resume_id() {
        let request = request();
        let fresh = codex::Codex.new_session(&request).unwrap();
        assert_eq!(fresh.args, vec!["--no-daemon", "--model", "two words"]);
        assert_eq!(fresh.provider_session_id, None);
        assert_eq!(fresh.env, request.env);
        assert_eq!(fresh.cwd, request.cwd);
        let id = uuid::Uuid::new_v4().to_string();
        let resumed = codex::Codex.resume_session(&request, &id).unwrap();
        assert_eq!(
            resumed.args,
            vec!["--no-daemon", "resume", &id, "--model", "two words"]
        );
        assert_eq!(resumed.provider_session_id, Some(id));
    }
    #[test]
    fn cursor_passes_options_through_and_has_no_session_id() {
        let request = request();
        let fresh = cursor::CursorAgent.new_session(&request).unwrap();
        assert_eq!(fresh.args, vec!["--model", "two words"]);
        assert_eq!(fresh.provider_session_id, None);
        assert_eq!(fresh.env, request.env);
        assert_eq!(fresh.cwd, request.cwd);
        assert!(cursor::CursorAgent.resume_session(&request, "x").is_err());
    }
    #[test]
    fn rejects_conflicting_session_and_directory_options() {
        for (provider, flags) in [
            (
                ProviderId::ClaudeCode,
                vec![
                    "--session-id=x",
                    "--resume",
                    "-rabc",
                    "--continue",
                    "--bg",
                    "--print",
                    "--worktree",
                ],
            ),
            (
                ProviderId::Codex,
                vec![
                    "resume",
                    "fork",
                    "--remote=x",
                    "--cd",
                    "-Celsewhere",
                    "--worktree",
                ],
            ),
            (
                ProviderId::Cursor,
                vec![
                    "--resume=x",
                    "--continue",
                    "resume",
                    "--print",
                    "-pabc",
                    "--workspace=x",
                    "--worktree",
                    "-w",
                ],
            ),
        ] {
            for flag in flags {
                let mut r = request();
                r.args = vec![flag.into()];
                assert!(
                    ProviderRegistry::builtin()
                        .get(provider)
                        .new_session(&r)
                        .is_err(),
                    "{flag}"
                );
            }
        }
    }
    #[test]
    fn claude_hooks_come_from_a_session_settings_file() {
        let dir = std::env::temp_dir().join(format!("ao hooks {}", uuid::Uuid::new_v4()));
        let hooks = HookCommand {
            program: PathBuf::from(r"C:\Program Files\Agent Organizer\agent-organizer.exe"),
            config_dir: dir.clone(),
        };
        let setup = claude::ClaudeCode.attention_setup(&hooks);
        let file = dir.join("claude-hooks.json");
        assert_eq!(
            setup.args,
            vec![
                "--settings".to_string(),
                file.to_string_lossy().into_owned()
            ]
        );
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let expected = serde_json::json!([{ "hooks": [{
            "type": "command",
            "command": r"C:\Program Files\Agent Organizer\agent-organizer.exe",
            "args": ["attention-hook", "claude"],
            "timeout": 10,
        }]}]);
        assert_eq!(written["hooks"]["Notification"], expected);
        assert_eq!(written["hooks"]["Stop"], expected);
        assert_eq!(written["hooks"]["UserPromptSubmit"], expected);
        assert_eq!(written["hooks"].as_object().unwrap().len(), 4);
        // Exec form: no shell, so no quoting, and no `"` reaches a `.cmd` shim's command line.
        assert!(setup.args.iter().all(|a| !a.contains('"')));
        // Idempotent.
        assert_eq!(claude::ClaudeCode.attention_setup(&hooks), setup);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn codex_notify_is_a_per_session_config_override() {
        let hooks = HookCommand {
            program: PathBuf::from(r"C:\Program Files\Agent Organizer\agent-organizer.exe"),
            config_dir: std::env::temp_dir(),
        };
        let setup = codex::Codex.attention_setup(&hooks);
        assert_eq!(
            setup.args,
            vec![
                "-c",
                r"notify=['C:\Program Files\Agent Organizer\agent-organizer.exe','attention-hook','codex']",
                "-c",
                "hooks.SessionStart=[{hooks=[{type='command',command='agent-organizer.exe attention-hook codex-session',timeout=10}]}]"
            ]
        );
        assert!(setup.env.is_empty());
        let quoted = HookCommand {
            program: PathBuf::from(r"C:\Users\O'Brien\agent-organizer.exe"),
            config_dir: std::env::temp_dir(),
        };
        assert_eq!(
            codex::Codex.attention_setup(&quoted),
            AttentionSetup::default()
        );
        assert_eq!(
            custom::CustomCommand.attention_setup(&hooks),
            AttentionSetup::default()
        );
    }

    #[test]
    fn invalid_resume_ids_rejected() {
        for id in ["", "--last", "not-a-uuid"] {
            assert!(claude::ClaudeCode.resume_session(&request(), id).is_err());
            assert!(codex::Codex.resume_session(&request(), id).is_err());
        }
    }
    #[test]
    fn provider_path_override_recovers_missing_path() {
        for id in [
            ProviderId::ClaudeCode,
            ProviderId::Codex,
            ProviderId::Cursor,
        ] {
            let mut r = request();
            r.env = vec![(
                "PATH".into(),
                std::env::temp_dir()
                    .join("ao-no-clis")
                    .to_string_lossy()
                    .into_owned(),
            )];
            r.executable = None;
            let registry = ProviderRegistry::builtin();
            let err = registry.get(id).new_session(&r).unwrap_err().to_string();
            assert!(err.contains("was not found on PATH"), "{err}");
            r.executable = request().executable;
            assert!(registry.get(id).new_session(&r).is_ok());
        }
    }

    #[test]
    fn initial_prompts_follow_a_separator() {
        let mut r = request();
        r.initial_prompt = Some("-p looks like a flag".into());
        let claude = claude::ClaudeCode.new_session(&r).unwrap();
        assert_eq!(
            claude.args[claude.args.len() - 2..],
            ["--", "-p looks like a flag"]
        );
        let codex = codex::Codex.new_session(&r).unwrap();
        assert_eq!(
            codex.args,
            vec![
                "--no-daemon",
                "--model",
                "two words",
                "--",
                "-p looks like a flag"
            ]
        );
        let cursor = cursor::CursorAgent.new_session(&r).unwrap();
        assert_eq!(cursor.args[2..], ["--", "-p looks like a flag"]);
        r.initial_prompt = Some("  ".into());
        assert!(
            !claude::ClaudeCode
                .new_session(&r)
                .unwrap()
                .args
                .contains(&"--".to_string())
        );
    }

    #[test]
    fn organizer_mcp_is_per_session_and_holds_no_secret() {
        use crate::organizer::{ENDPOINT_VAR, EXPANDED_TOKEN_VAR, SERVER_NAME, TOKEN_VAR};
        let dir = std::env::temp_dir().join(format!("ao mcp {}", uuid::Uuid::new_v4()));
        let launch = OrganizerLaunch {
            program: PathBuf::from(r"C:\Program Files\Agent Organizer\agent-organizer.exe"),
            config_dir: dir.clone(),
        };
        let claude = claude::ClaudeCode.organizer_setup(&launch).unwrap();
        let file = dir.join("claude-mcp.json");
        assert_eq!(
            claude.args,
            vec![
                "--mcp-config".to_string(),
                file.to_string_lossy().into_owned()
            ]
        );
        assert!(claude.args.iter().all(|a| !a.contains('"')));
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let server = &written["mcpServers"][SERVER_NAME];
        assert_eq!(server["command"], launch.program.to_string_lossy().as_ref());
        assert_eq!(server["args"], serde_json::json!(["organizer-mcp"]));
        assert_eq!(
            server["env"][EXPANDED_TOKEN_VAR],
            format!("${{{TOKEN_VAR}}}")
        );
        std::fs::remove_dir_all(dir).unwrap();

        let codex = codex::Codex.organizer_setup(&launch).unwrap();
        assert_eq!(
            codex.args,
            vec![
                "-c".to_string(),
                format!(
                    r"mcp_servers.{SERVER_NAME}.command='C:\Program Files\Agent Organizer\agent-organizer.exe'"
                ),
                "-c".into(),
                format!("mcp_servers.{SERVER_NAME}.args=['organizer-mcp']"),
                "-c".into(),
                format!("mcp_servers.{SERVER_NAME}.env_vars=['{ENDPOINT_VAR}','{TOKEN_VAR}']"),
                "-c".into(),
                format!("mcp_servers.{SERVER_NAME}.tool_timeout_sec=330"),
            ]
        );
        assert!(codex.args.iter().all(|a| !a.contains('"')));
        let quoted = OrganizerLaunch {
            program: PathBuf::from(r"C:\Users\O'Brien\agent-organizer.exe"),
            config_dir: std::env::temp_dir(),
        };
        assert_eq!(codex::Codex.organizer_setup(&quoted), None);

        let registry = ProviderRegistry::builtin();
        for id in [ProviderId::Cursor, ProviderId::Custom] {
            assert!(!registry.get(id).supports_organizer());
            assert_eq!(registry.get(id).organizer_setup(&launch), None);
        }
        assert!(registry.get(ProviderId::ClaudeCode).supports_organizer());
        assert!(registry.get(ProviderId::Codex).supports_organizer());
    }
}
