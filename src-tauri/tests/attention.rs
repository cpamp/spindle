//! Attention detection end to end (Spec §7): the real hook helper binary → local IPC → session
//! manager → session state and notifications, plus the BEL and quiet fallbacks from real PTYs.

use agent_organizer_lib::agents::configuration::{AgentUpdate, NewAgent, StartMode};
use agent_organizer_lib::agents::hierarchy::NewProject;
use agent_organizer_lib::agents::{SessionEvents, SessionManager, providers::ProviderRegistry};
use agent_organizer_lib::domain::{
    Agent, AttentionReason, ProviderId, SessionId, SessionInfo, Strength,
};
use agent_organizer_lib::notifications::Notification;
use agent_organizer_lib::notifications::hook::{ENDPOINT_VAR, SESSION_VAR};
use agent_organizer_lib::storage::Store;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HELPER: &str = env!("CARGO_BIN_EXE_agent-organizer");
const CODEX_TURN: &str = r#"{"type":"agent-turn-complete","thread-id":"t","turn-id":"u","cwd":"/w","client":"codex-tui","input-messages":["hi"],"last-assistant-message":"done"}"#;
const CLAUDE_PERMISSION: &str = r#"{"session_id":"s","hook_event_name":"Notification","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash","title":"Permission needed"}"#;
const CLAUDE_STOP: &str = r#"{"session_id":"s","hook_event_name":"Stop","stop_hook_active":false,"last_assistant_message":"done"}"#;

#[derive(Default)]
struct Recorder {
    notifications: Mutex<Vec<Notification>>,
    workspaces_changed: Mutex<Vec<String>>,
}

struct Events(Arc<Recorder>);
impl SessionEvents for Events {
    fn sessions_changed(&self, _: Vec<SessionInfo>) {}
    fn notify(&self, notification: Notification) {
        self.0.notifications.lock().unwrap().push(notification);
    }
    fn workspace_changed(&self, workspace_id: String) {
        self.0.workspaces_changed.lock().unwrap().push(workspace_id);
    }
}

struct Env {
    dir: PathBuf,
    manager: SessionManager,
    recorder: Arc<Recorder>,
    workspace_id: String,
}

impl Env {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("ao attention {}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("agent-organizer.sqlite3")).unwrap();
        let recorder = Arc::new(Recorder::default());
        let manager = SessionManager::new(
            ProviderRegistry::builtin(),
            store,
            Box::new(Events(recorder.clone())),
        );
        manager
            .enable_attention_hooks(HELPER.into(), dir.join("attention"))
            .unwrap();
        let project = manager
            .create_project(NewProject {
                name: "Project".into(),
                root_path: dir.to_string_lossy().into_owned(),
                add_root_workspace: true,
            })
            .unwrap();
        let workspace_id = manager
            .tree()
            .unwrap()
            .workspaces
            .into_iter()
            .find(|w| w.project_id == project.id)
            .unwrap()
            .id;
        // The window is focused, but no agent is selected.
        manager.set_focus(true, None);
        Self {
            dir,
            manager,
            recorder,
            workspace_id,
        }
    }

    fn agent(&self, name: &str, executable: &str, args: &[&str]) -> Agent {
        self.manager
            .create_agent(NewAgent {
                name: name.into(),
                provider: ProviderId::Custom,
                workspace_id: self.workspace_id.clone(),
                executable: Some(executable.into()),
                extra_args: args.iter().map(|a| a.to_string()).collect(),
                env_overrides: BTreeMap::new(),
            })
            .unwrap()
    }

    fn shell_agent(&self, name: &str) -> Agent {
        if cfg!(windows) {
            self.agent(name, "cmd.exe", &["/d", "/q"])
        } else {
            self.agent(name, "sh", &[])
        }
    }

    /// A process that prints `script`'s output and then stays running.
    fn script_agent(&self, name: &str, windows: &str, unix: &str) -> Agent {
        if cfg!(windows) {
            self.agent(name, "powershell.exe", &["-NoProfile", "-Command", windows])
        } else {
            self.agent(name, "sh", &["-c", unix])
        }
    }

    fn start(&self, agent: &Agent) -> SessionId {
        self.manager
            .start_agent(&agent.id, StartMode::New)
            .unwrap()
            .id
    }

    fn session(&self, id: SessionId) -> SessionInfo {
        self.manager
            .list()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
    }

    fn wait_attention(&self, id: SessionId, reason: AttentionReason) -> SessionInfo {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let session = self.session(id);
            if session
                .attention
                .as_ref()
                .is_some_and(|a| a.reason == reason)
            {
                return session;
            }
            assert!(
                Instant::now() < deadline,
                "no {reason:?} attention: {:?}",
                session.attention
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Runs the hook helper the way a provider would, with the session's environment.
    fn hook(&self, session: SessionId, provider: &str, payload: &str) {
        let mut command = Command::new(HELPER);
        command
            .args(["attention-hook", provider])
            .env(ENDPOINT_VAR, self.manager.attention_endpoint().unwrap())
            .env(SESSION_VAR, session.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if provider == "codex" {
            command.arg(payload);
        }
        let mut child = command.spawn().unwrap();
        if provider == "claude" {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(payload.as_bytes())
                .unwrap();
        }
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty(), "the helper must print nothing");
    }

    fn notifications(&self) -> Vec<Notification> {
        self.recorder.notifications.lock().unwrap().clone()
    }

    /// Notifications are sent just after the state change is published.
    fn wait_notifications(&self, count: usize) -> Vec<Notification> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.notifications().len() < count {
            assert!(Instant::now() < deadline, "{:?}", self.notifications());
            std::thread::sleep(Duration::from_millis(20));
        }
        self.notifications()
    }

    /// Lets any in-flight event arrive before asserting that nothing happened.
    fn settle(&self) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        self.manager.shutdown();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_finished_turn_reports_the_workspace_even_for_the_focused_agent() {
    let env = Env::new();
    let agent = env.shell_agent("Shell agent");
    let id = env.start(&agent);
    env.manager.set_focus(true, Some(agent.id.clone()));
    let changed = || env.recorder.workspaces_changed.lock().unwrap().clone();

    env.hook(id, "claude", CLAUDE_PERMISSION);
    env.settle();
    assert_eq!(changed(), Vec::<String>::new());

    env.hook(id, "claude", CLAUDE_STOP);
    env.hook(id, "codex", CODEX_TURN);
    env.settle();
    assert_eq!(
        changed(),
        [env.workspace_id.clone(), env.workspace_id.clone()]
    );
    // The focus filter still applies to attention.
    assert_eq!(env.session(id).attention, None);
    assert!(env.notifications().is_empty());
}

#[test]
fn hook_from_inside_a_session_raises_attention_and_notifies() {
    let env = Env::new();
    let agent = env.shell_agent("Shell agent");
    let id = env.start(&agent);
    // The hook runs inside the session, so it must find the endpoint in the inherited env.
    let line = if cfg!(windows) {
        format!(
            "\"{HELPER}\" attention-hook codex \"{}\"\r",
            CODEX_TURN.replace('"', "\\\"")
        )
    } else {
        format!("'{HELPER}' attention-hook codex '{CODEX_TURN}'\r")
    };
    env.manager.write(id, line.into_bytes()).unwrap();
    let session = env.wait_attention(id, AttentionReason::TurnComplete);
    let attention = session.attention.unwrap();
    assert_eq!(attention.strength, Strength::Hook);
    assert_eq!(attention.message, None);
    assert_eq!(
        env.wait_notifications(1),
        vec![Notification {
            agent_id: agent.id.clone(),
            title: "Shell agent".into(),
            body: "Finished its turn".into(),
        }]
    );
}

#[test]
fn focus_clears_attention_and_focused_agents_are_not_flagged() {
    let env = Env::new();
    let agent = env.shell_agent("Claude-like");
    let id = env.start(&agent);

    env.hook(id, "claude", CLAUDE_PERMISSION);
    let attention = env
        .wait_attention(id, AttentionReason::Permission)
        .attention
        .unwrap();
    assert_eq!(
        attention.message.as_deref(),
        Some("Claude needs your permission to use Bash")
    );
    assert_eq!(
        env.wait_notifications(1)[0].body,
        "Claude needs your permission to use Bash"
    );

    // Selecting the agent in a focused window clears it.
    env.manager.set_focus(true, Some(agent.id.clone()));
    assert_eq!(env.session(id).attention, None);

    // While focused, events are ignored.
    env.hook(id, "claude", CLAUDE_STOP);
    env.settle();
    assert_eq!(env.session(id).attention, None);

    // Selected but the window is in the background: not focused, so flagged again. The second
    // notification is debounced (within 10 s of the first).
    env.manager.set_focus(false, Some(agent.id.clone()));
    env.hook(id, "claude", CLAUDE_STOP);
    env.wait_attention(id, AttentionReason::TurnComplete);
    env.settle();
    assert_eq!(env.notifications().len(), 1);

    // Focusing the window with the agent still selected clears it.
    env.manager.set_focus(true, Some(agent.id.clone()));
    assert_eq!(env.session(id).attention, None);
}

#[test]
fn notification_toggles_keep_badges() {
    let env = Env::new();
    let muted = env.shell_agent("Muted");
    let mut update = AgentUpdate {
        name: muted.name.clone(),
        executable: muted.executable.clone(),
        extra_args: muted.extra_args.clone(),
        env_overrides: muted.env_overrides.clone(),
        last_provider_session_id: None,
        notifications_enabled: false,
    };
    env.manager.update_agent(&muted.id, update).unwrap();
    let muted_id = env.start(&muted);
    env.hook(muted_id, "codex", CODEX_TURN);
    env.wait_attention(muted_id, AttentionReason::TurnComplete);
    env.settle();
    assert!(env.notifications().is_empty());

    // Globally disabled: still flagged, still silent.
    let mut settings = env.manager.settings().unwrap();
    settings.notifications.enabled = false;
    env.manager.set_settings(settings).unwrap();
    let loud = env.shell_agent("Loud");
    let loud_id = env.start(&loud);
    env.hook(loud_id, "codex", CODEX_TURN);
    env.wait_attention(loud_id, AttentionReason::TurnComplete);
    env.settle();
    assert!(env.notifications().is_empty());

    // Re-enabled per agent: saved and reported.
    update = AgentUpdate {
        name: muted.name.clone(),
        executable: muted.executable.clone(),
        extra_args: muted.extra_args.clone(),
        env_overrides: muted.env_overrides.clone(),
        last_provider_session_id: None,
        notifications_enabled: true,
    };
    let saved = env.manager.update_agent(&muted.id, update).unwrap();
    assert!(saved.notifications_enabled);
}

#[test]
fn unknown_stopped_and_malformed_events_are_ignored() {
    let env = Env::new();
    let agent = env.shell_agent("Agent");
    let id = env.start(&agent);
    env.hook(id + 1000, "codex", CODEX_TURN);
    env.hook(id, "codex", r#"{"type":"something-else"}"#);
    env.hook(id, "claude", "not json");
    env.hook(id, "cursor", CODEX_TURN);
    env.settle();
    assert_eq!(env.session(id).attention, None);

    env.manager.stop(id).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while env.session(id).status == agent_organizer_lib::domain::SessionStatus::Stopping {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    }
    env.hook(id, "codex", CODEX_TURN);
    env.settle();
    assert_eq!(env.session(id).attention, None);
    assert!(env.notifications().is_empty());
}

#[test]
fn bell_is_a_weak_signal_that_a_hook_event_upgrades() {
    let env = Env::new();
    let agent = env.script_agent(
        "Bell",
        "[Console]::Write([char]7); Start-Sleep 60",
        "printf '\\a'; sleep 60",
    );
    let id = env.start(&agent);
    let attention = env
        .wait_attention(id, AttentionReason::Bell)
        .attention
        .unwrap();
    assert_eq!(attention.strength, Strength::Fallback);
    assert_eq!(
        env.wait_notifications(1)[0].body,
        "Rang the terminal bell (may need attention)"
    );

    env.hook(id, "codex", CODEX_TURN);
    let attention = env
        .wait_attention(id, AttentionReason::TurnComplete)
        .attention
        .unwrap();
    assert_eq!(attention.strength, Strength::Hook);

    // With bells turned off, a ringing agent isn't flagged.
    let mut settings = env.manager.settings().unwrap();
    settings.notifications.bell = false;
    env.manager.set_settings(settings).unwrap();
    let quiet_bell = env.script_agent(
        "Bell off",
        "[Console]::Write([char]7); Start-Sleep 60",
        "printf '\\a'; sleep 60",
    );
    let quiet_id = env.start(&quiet_bell);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(env.session(quiet_id).attention, None);
}

#[test]
fn a_bell_rung_as_soon_as_a_session_starts_is_not_lost() {
    let env = Env::new();
    // Each script rings at once, so its output can arrive before the session is registered.
    let ids: Vec<_> = (0..12)
        .map(|i| {
            let agent = env.script_agent(
                &format!("Early bell {i}"),
                "[Console]::Write([char]7); Start-Sleep 60",
                "printf '\\a'; sleep 60",
            );
            env.start(&agent)
        })
        .collect();
    for id in ids {
        env.wait_attention(id, AttentionReason::Bell);
    }
}

#[test]
fn output_going_quiet_after_unfocused_activity_is_a_weak_signal() {
    let env = Env::new();
    let mut settings = env.manager.settings().unwrap();
    settings.notifications.quiet_seconds = 1;
    env.manager.set_settings(settings).unwrap();
    let agent = env.script_agent(
        "Chatty",
        "1..80 | % { [Console]::WriteLine('x' * 70) }; Start-Sleep 60",
        "i=0; while [ $i -lt 80 ]; do printf '%070d\\n' 0; i=$((i+1)); done; sleep 60",
    );
    let id = env.start(&agent);
    let attention = env
        .wait_attention(id, AttentionReason::Quiet)
        .attention
        .unwrap();
    assert_eq!(attention.strength, Strength::Fallback);

    // The same output while the agent is focused doesn't count.
    let watched = env.script_agent(
        "Watched",
        "1..80 | % { [Console]::WriteLine('x' * 70) }; Start-Sleep 60",
        "i=0; while [ $i -lt 80 ]; do printf '%070d\\n' 0; i=$((i+1)); done; sleep 60",
    );
    env.manager.set_focus(true, Some(watched.id.clone()));
    let watched_id = env.start(&watched);
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(env.session(watched_id).attention, None);
}

#[test]
fn provider_hooks_are_injected_before_other_arguments() {
    let env = Env::new();
    let shell = if cfg!(windows) { "cmd.exe" } else { "sh" };
    // Stands in for both CLIs: only the arguments are checked.
    let mut settings = env.manager.settings().unwrap();
    settings.provider_paths.claude_code = Some(shell.into());
    settings.provider_paths.codex = Some(shell.into());
    env.manager.set_settings(settings).unwrap();
    let provider_agent = |provider| {
        env.manager
            .create_agent(NewAgent {
                name: format!("{provider:?}"),
                provider,
                workspace_id: env.workspace_id.clone(),
                executable: None,
                extra_args: vec!["--model".into(), "m".into()],
                env_overrides: BTreeMap::new(),
            })
            .unwrap()
    };

    let claude = provider_agent(ProviderId::ClaudeCode);
    let session = env.manager.start_agent(&claude.id, StartMode::New).unwrap();
    let settings = env.dir.join("attention").join("claude-hooks.json");
    assert_eq!(
        session.args[..2],
        [
            "--settings".to_string(),
            settings.to_string_lossy().into_owned()
        ]
    );
    assert_eq!(session.args[2], "--session-id");
    assert!(settings.is_file());

    let codex = provider_agent(ProviderId::Codex);
    let id = uuid::Uuid::new_v4().to_string();
    env.manager
        .update_agent(
            &codex.id,
            AgentUpdate {
                name: codex.name.clone(),
                executable: codex.executable.clone(),
                extra_args: codex.extra_args.clone(),
                env_overrides: codex.env_overrides.clone(),
                last_provider_session_id: Some(id.clone()),
                notifications_enabled: true,
            },
        )
        .unwrap();
    let session = env
        .manager
        .start_agent(&codex.id, StartMode::Resume)
        .unwrap();
    assert_eq!(
        session.args,
        vec![
            "-c".to_string(),
            format!("notify=['{HELPER}','attention-hook','codex']"),
            "--no-daemon".into(),
            "resume".into(),
            id,
            "--model".into(),
            "m".into(),
        ]
    );
}
