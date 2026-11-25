//! Organizer MCP end to end (docs/orchestration-plan.md, "V1 acceptance"): a real SQLite file, real
//! PTY sessions and the real IPC endpoint. A POSIX shell stands in for the provider CLIs, so the
//! test is Unix-only; the transport's own tests (`platform::rpc`) run on every OS.
#![cfg(unix)]

use agent_organizer_lib::agents::configuration::{AgentUpdate, NewAgent, StartMode};
use agent_organizer_lib::agents::hierarchy::{NewProject, NewRepo};
use agent_organizer_lib::agents::providers::{
    LaunchRequest, LaunchSpec, OrganizerLaunch, OrganizerSetup, Provider, ProviderError,
    ProviderRegistry,
};
use agent_organizer_lib::agents::{SessionEvents, SessionManager};
use agent_organizer_lib::domain::{
    Agent, AppSettings, AttentionReason, OrganizerState, ProviderId, SessionId, SessionInfo,
    SessionStatus, Workspace,
};
use agent_organizer_lib::notifications::events::HookEvent;
use agent_organizer_lib::notifications::hook;
use agent_organizer_lib::organizer::protocol::{self, Call, Reply, UNAUTHORIZED};
use agent_organizer_lib::organizer::{TOKEN_VAR, text};
use agent_organizer_lib::platform::ipc;
use agent_organizer_lib::storage::Store;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(20);
/// Inherited by the test process, to prove launches never pass it on.
const CANARY: &str = "canary-token-from-the-app-environment";

/// Prints its prompt and whether it got a token, then becomes an interactive shell.
struct FakeCli(ProviderId);

const SCRIPT: &str = r#"printf 'started prompt=[%s] token=[%s]\n' "$1" "${AGENT_ORGANIZER_MCP_TOKEN-none}"; exec sh -i"#;

impl Provider for FakeCli {
    fn id(&self) -> ProviderId {
        self.0
    }
    fn display_name(&self) -> &'static str {
        "Fake CLI"
    }
    fn resolve_executable(&self, _: &LaunchRequest) -> Result<PathBuf, ProviderError> {
        Ok("/bin/sh".into())
    }
    fn new_session(&self, request: &LaunchRequest) -> Result<LaunchSpec, ProviderError> {
        Ok(LaunchSpec {
            provider_session_id: None,
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                SCRIPT.into(),
                "fake".into(),
                request.initial_prompt.clone().unwrap_or_default(),
            ],
            env: request.env.clone(),
            cwd: request.cwd.clone(),
        })
    }
    fn supports_organizer(&self) -> bool {
        true
    }
    fn organizer_setup(&self, _: &OrganizerLaunch) -> Option<OrganizerSetup> {
        Some(OrganizerSetup::default())
    }
}

struct NoEvents;
impl SessionEvents for NoEvents {
    fn sessions_changed(&self, _: Vec<SessionInfo>) {}
}

struct Env {
    dir: PathBuf,
    manager: SessionManager,
}

impl Env {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("ao organizer {}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("agent-organizer.sqlite3")).unwrap();
        let registry = ProviderRegistry::builtin_with(vec![
            Box::new(FakeCli(ProviderId::ClaudeCode)),
            Box::new(FakeCli(ProviderId::Codex)),
        ]);
        let manager = SessionManager::new(registry, store, Box::new(NoEvents));
        let bin = PathBuf::from(env!("CARGO_BIN_EXE_agent-organizer"));
        manager
            .enable_attention_hooks(bin.clone(), dir.join("attention"))
            .unwrap();
        manager
            .enable_organizer(bin, dir.join("organizer"))
            .unwrap();
        let settings = AppSettings {
            feature_location: Some(dir.join("features").to_string_lossy().into_owned()),
            ..manager.settings().unwrap()
        };
        manager.set_settings(settings).unwrap();
        Self { dir, manager }
    }

    fn folder(&self, name: &str) -> String {
        let dir = self.dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }

    /// A project with one (non-Git) repo; returns the repo's root workspace.
    fn project(&self, name: &str) -> Workspace {
        let project = self
            .manager
            .create_project(NewProject { name: name.into() })
            .unwrap();
        let repo = self
            .manager
            .create_repo(NewRepo {
                name: format!("{name} repo"),
                root_path: self.folder(name),
                add_root_workspace: true,
                project_id: Some(project.id),
            })
            .unwrap();
        self.manager
            .tree()
            .unwrap()
            .workspaces
            .into_iter()
            .find(|w| w.repo_id.as_deref() == Some(&*repo.id))
            .unwrap()
    }

    fn agent(&self, workspace: &Workspace, name: &str) -> Agent {
        self.manager
            .create_agent(NewAgent {
                name: name.into(),
                provider: ProviderId::ClaudeCode,
                workspace_id: workspace.id.clone(),
                executable: None,
                extra_args: vec![],
                env_overrides: BTreeMap::new(),
                organizer_mcp_enabled: false,
            })
            .unwrap()
    }

    fn set_organizer(&self, agent: &Agent, enabled: bool) {
        let agent = self.saved(&agent.id);
        self.manager
            .update_agent(
                &agent.id,
                AgentUpdate {
                    name: agent.name.clone(),
                    executable: agent.executable.clone(),
                    extra_args: agent.extra_args.clone(),
                    env_overrides: agent.env_overrides.clone(),
                    last_provider_session_id: agent.last_provider_session_id.clone(),
                    notifications_enabled: agent.notifications_enabled,
                    organizer_mcp_enabled: enabled,
                },
            )
            .unwrap();
    }

    fn saved(&self, id: &str) -> Agent {
        self.manager
            .tree()
            .unwrap()
            .agents
            .into_iter()
            .find(|a| a.id == id)
            .unwrap()
    }

    fn session(&self, agent_id: &str) -> SessionInfo {
        self.manager
            .list()
            .into_iter()
            .filter(|s| s.agent_id.as_deref() == Some(agent_id))
            .max_by_key(|s| s.id)
            .unwrap()
    }

    fn text(&self, session: SessionId) -> String {
        let read = self.manager.read_output(session, Some(0), 1 << 20).unwrap();
        text::strip_terminal(&read.bytes)
    }

    fn wait_text(&self, session: SessionId, needle: &str) -> String {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let text = self.text(session);
            if text.contains(needle) {
                return text;
            }
            assert!(Instant::now() < deadline, "no {needle:?} in:\n{text}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Starts the agent and returns its session and the token its launch got ("none" if none).
    fn start(&self, agent: &Agent) -> (SessionId, String) {
        let session = self.manager.start_agent(&agent.id, StartMode::New).unwrap();
        let text = self.wait_text(session.id, "token=[");
        let token = text
            .split("token=[")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .unwrap()
            .to_string();
        (session.id, token)
    }

    fn stop(&self, session: SessionId) {
        self.manager.stop(session).unwrap();
        let deadline = Instant::now() + TIMEOUT;
        while !self
            .manager
            .list()
            .iter()
            .any(|s| s.id == session && matches!(s.status, SessionStatus::Exited { .. }))
        {
            assert!(Instant::now() < deadline, "session {session} didn't exit");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn call(&self, token: &str, tool: &str, arguments: Value) -> Reply {
        protocol::call(
            &self.manager.organizer_endpoint().unwrap(),
            token,
            &Call {
                tool: tool.into(),
                arguments,
            },
        )
        .unwrap()
    }

    fn ok(&self, token: &str, tool: &str, arguments: Value) -> Value {
        match self.call(token, tool, arguments) {
            Reply::Ok { result } => result,
            Reply::Error { message } => panic!("{tool} failed: {message}"),
        }
    }

    fn err(&self, token: &str, tool: &str, arguments: Value) -> String {
        match self.call(token, tool, arguments) {
            Reply::Error { message } => message,
            Reply::Ok { result } => panic!("{tool} succeeded: {result}"),
        }
    }

    /// What a provider hook reports when the agent finishes a turn.
    fn turn_complete(&self, session: SessionId, text: Option<&str>) {
        send_hook(
            &self.manager.attention_endpoint().unwrap(),
            session,
            AttentionReason::TurnComplete,
            None,
            text,
        );
        // Hook messages are handled asynchronously.
        std::thread::sleep(Duration::from_millis(300));
    }

    fn permission_prompt(&self, session: SessionId, what: &str) {
        send_hook(
            &self.manager.attention_endpoint().unwrap(),
            session,
            AttentionReason::Permission,
            Some(what),
            None,
        );
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn send_hook(
    endpoint: &str,
    session: SessionId,
    reason: AttentionReason,
    message: Option<&str>,
    last_message: Option<&str>,
) {
    let event = HookEvent {
        reason: Some(reason),
        message: message.map(String::from),
        provider_session_id: None,
        session_start: false,
        turn_started: false,
        usage: None,
        last_message: last_message.map(String::from),
        at_prompt: false,
    };
    ipc::send(
        endpoint,
        &hook::message(session, ProviderId::ClaudeCode, event),
    )
    .unwrap();
}

impl Drop for Env {
    fn drop(&mut self) {
        self.manager.shutdown();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn an_enabled_agent_coordinates_others_within_its_project() {
    // SAFETY: set before any thread of this test binary reads the environment; it is the only
    // test in this binary.
    unsafe { std::env::set_var(TOKEN_VAR, CANARY) };
    let env = Env::new();
    let home = env.project("Home");
    let away = env.project("Away");
    let lead = env.agent(&home, "Lead");
    let stranger = env.agent(&away, "Stranger");
    let neighbour = env.agent(&home, "Neighbour");

    // It can be on from creation, for supported providers only.
    let mut eager = NewAgent {
        name: "Eager".into(),
        provider: ProviderId::ClaudeCode,
        workspace_id: home.id.clone(),
        executable: None,
        extra_args: vec![],
        env_overrides: BTreeMap::new(),
        organizer_mcp_enabled: true,
    };
    let created = env.manager.create_agent(eager.clone()).unwrap();
    assert!(created.organizer_mcp_enabled);
    env.manager.remove_agent(&created.id).unwrap();
    eager.provider = ProviderId::Custom;
    eager.executable = Some("/bin/sh".into());
    let refused = env.manager.create_agent(eager).unwrap_err().to_string();
    assert!(
        refused.contains("can't be given Organizer MCP"),
        "{refused}"
    );

    // Off by default: no organizer state and no token, not even the app's own.
    assert!(!lead.organizer_mcp_enabled);
    let (session, token) = env.start(&lead);
    assert_eq!(token, "none");
    assert_eq!(env.session(&lead.id).organizer, None);
    env.stop(session);

    // Reserved variables can't be smuggled in through the agent's environment.
    let saved = env.saved(&lead.id);
    let smuggled = env.manager.update_agent(
        &lead.id,
        AgentUpdate {
            name: saved.name.clone(),
            executable: None,
            extra_args: vec![],
            env_overrides: BTreeMap::from([("agent_organizer_mcp_token".into(), "x".into())]),
            last_provider_session_id: None,
            notifications_enabled: true,
            organizer_mcp_enabled: true,
        },
    );
    assert!(smuggled.unwrap_err().to_string().contains("reserved"));

    env.set_organizer(&lead, true);
    let (lead_session, token) = env.start(&lead);
    assert_eq!(token.len(), 64);
    assert_ne!(token, CANARY);
    assert_eq!(
        env.session(&lead.id).organizer,
        Some(OrganizerState::Active)
    );
    assert!(
        env.session(&lead.id)
            .args
            .iter()
            .all(|a| !a.contains(&token))
    );

    // Context and tree are the caller's project only.
    let context = env.ok(&token, "get_context", json!({}));
    assert_eq!(context["agent"]["id"], lead.id);
    assert_eq!(context["scope"]["kind"], "project");
    assert_eq!(context["scope"]["name"], "Home");
    let providers: Vec<&str> = context["providers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(providers, ["claude_code", "codex", "cursor"]);
    let tree = env.ok(&token, "list_tree", json!({}));
    let agent_ids: Vec<&str> = tree["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert_eq!(agent_ids, [&*lead.id, &*neighbour.id]);
    assert_eq!(tree["repos"].as_array().unwrap().len(), 1);
    assert!(tree["agents"][0].get("envOverrides").is_none());

    // Out-of-scope and unknown IDs fail the same way, on every tool that takes one.
    for (tool, key, out_of_scope) in [
        ("get_agent_status", "agentId", &*stranger.id),
        ("read_agent_output", "agentId", &*stranger.id),
        ("send_prompt", "agentId", &*stranger.id),
        ("stop_agent", "agentId", &*stranger.id),
        ("start_agent", "workspaceId", &*away.id),
        (
            "create_worktree",
            "repoId",
            away.repo_id.as_deref().unwrap(),
        ),
    ] {
        let mut arguments = json!({ key: out_of_scope });
        let mut missing = json!({ key: "missing-id" });
        for args in [&mut arguments, &mut missing] {
            match tool {
                "send_prompt" => args["text"] = json!("hi"),
                "start_agent" => args["prompt"] = json!("hi"),
                "create_worktree" => {
                    args["branch"] = json!("b");
                    args["newBranch"] = json!(true);
                }
                _ => {}
            }
        }
        let a = env.err(&token, tool, arguments);
        let b = env.err(&token, tool, missing);
        assert_eq!(
            a.replace(out_of_scope, "ID"),
            b.replace("missing-id", "ID"),
            "{tool}"
        );
        assert!(a.contains("is in your scope"), "{tool}: {a}");
    }
    let foreign_feature = env.err(
        &token,
        "add_repo_to_feature",
        json!({ "featureId": "missing", "repoId": home.repo_id }),
    );
    assert!(foreign_feature.contains("No feature"), "{foreign_feature}");
    // Unknown fields (an executable, an environment) are refused, not ignored.
    let smuggled = env.err(
        &token,
        "start_agent",
        json!({ "workspaceId": home.id, "prompt": "x", "executable": "/bin/evil" }),
    );
    assert!(smuggled.contains("Invalid arguments"), "{smuggled}");

    // A worktree in a non-Git repo fails cleanly; a feature (no repos, so no Git) works.
    let not_git = env.err(
        &token,
        "create_worktree",
        json!({ "repoId": home.repo_id, "branch": "x", "newBranch": true }),
    );
    assert!(not_git.contains("not a Git repository"), "{not_git}");
    let feature = env.ok(
        &token,
        "create_feature",
        json!({ "name": "Search", "branch": "feature/search", "repoIds": [] }),
    );
    let folder = feature["workspaces"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(feature["workspaces"][0]["kind"], "feature");

    // Start a worker there with a prompt. It never inherits a token.
    let started = env.ok(
        &token,
        "start_agent",
        json!({ "workspaceId": folder, "prompt": "-look for bugs" }),
    );
    let worker_id = started["agentId"].as_str().unwrap().to_string();
    let worker = env.saved(&worker_id);
    assert_eq!(worker.created_by_agent_id.as_deref(), Some(&*lead.id));
    assert!(!worker.organizer_mcp_enabled);
    assert_eq!(worker.name, "Lead worker 1");
    let worker_session = env.session(&worker_id);
    assert_eq!(worker_session.organizer, None);
    env.wait_text(worker_session.id, "started prompt=");
    let output = env.ok(&token, "read_agent_output", json!({ "agentId": worker_id }));
    assert!(
        output["text"]
            .as_str()
            .unwrap()
            .contains("started prompt=[-look for bugs] token=[none]"),
        "{output}"
    );
    let cursor = output["cursor"].as_u64().unwrap();
    let status = env.ok(&token, "get_agent_status", json!({ "agentId": worker_id }));
    // A prompted launch is working until the CLI reports the turn finished.
    assert_eq!(status["status"]["state"], "working");
    assert_eq!(status["status"]["confirmed"], false);
    assert_eq!(status["startedByYou"], true);
    let early = env.ok(
        &token,
        "wait_for_agent",
        json!({ "agentId": worker_id, "timeoutMs": 200 }),
    );
    assert_eq!(early["reached"], false, "{early}");
    assert_eq!(early["status"]["state"], "working");
    assert!(early["waitedMs"].as_u64().unwrap() >= 200);

    // Follow-ups need a provider-confirmed idle prompt; nothing is queued.
    let busy = env.ok(
        &token,
        "send_prompt",
        json!({ "agentId": worker_id, "text": "echo early" }),
    );
    assert_eq!(busy["result"], "busy", "{busy}");
    assert!(busy["reason"].as_str().unwrap().contains("working"));

    // A permission request is a wait, whoever is looking at the terminal.
    env.manager.set_focus(true, Some(worker_id.clone()));
    env.permission_prompt(worker_session.id, "Bash: rm -rf build");
    let asking = env.ok(&token, "get_agent_status", json!({ "agentId": worker_id }));
    assert_eq!(asking["status"]["state"], "waiting_permission", "{asking}");
    assert_eq!(asking["status"]["message"], "Bash: rm -rf build");
    let attention = env.ok(
        &token,
        "wait_for_agent",
        json!({ "agentId": worker_id, "until": "attention", "timeoutMs": 5000 }),
    );
    assert_eq!(attention["reached"], true);
    let refused = env.ok(
        &token,
        "send_prompt",
        json!({ "agentId": worker_id, "text": "echo no" }),
    );
    assert!(
        refused["reason"].as_str().unwrap().contains("permission"),
        "{refused}"
    );
    env.manager.set_focus(true, None);

    // The finished turn's final message comes from the CLI's own event, not the screen.
    env.turn_complete(worker_session.id, Some("Found 3 bugs:\n1. a\n2. b\n3. c"));
    let done = env.ok(&token, "wait_for_agent", json!({ "agentId": worker_id }));
    assert_eq!(done["reached"], true);
    assert_eq!(done["status"]["state"], "turn_complete");
    assert_eq!(done["status"]["confirmed"], true);
    assert_eq!(done["status"]["completedTurns"], 1);
    assert_eq!(done["result"]["text"], "Found 3 bugs:\n1. a\n2. b\n3. c");
    let result = env.ok(&token, "get_agent_result", json!({ "agentId": worker_id }));
    assert_eq!(result["results"][0]["turn"], 1);
    assert_eq!(result["results"][0]["truncated"], false);
    let cut = env.ok(
        &token,
        "get_agent_result",
        json!({ "agentId": worker_id, "maxBytes": 5 }),
    );
    assert_eq!(cut["results"][0]["text"], "Found");
    assert_eq!(cut["results"][0]["truncated"], true);
    let sent = env.ok(
        &token,
        "send_prompt",
        // `sh` doesn't understand bracketed paste: `;` runs the echo after the paste marker, and
        // the comment swallows the (defused) attempt to end the paste early.
        json!({ "agentId": worker_id, "text": "x; echo follow-up-$((40+2)) #\u{1b}[201~" }),
    );
    assert_eq!(sent["result"], "delivered", "{sent}");
    assert_eq!(sent["status"]["state"], "working");
    // Waiting now waits for this turn, not the one already finished; it wakes on the event.
    let endpoint = env.manager.attention_endpoint().unwrap();
    let session = worker_session.id;
    let finisher = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        send_hook(
            &endpoint,
            session,
            AttentionReason::TurnComplete,
            None,
            Some("second result"),
        );
    });
    let again = env.ok(
        &token,
        "send_prompt",
        json!({ "agentId": worker_id, "text": "echo twice" }),
    );
    assert_eq!(again["result"], "busy", "{again}");
    let second = env.ok(
        &token,
        "wait_for_agent",
        json!({ "agentId": worker_id, "timeoutMs": 20000 }),
    );
    finisher.join().unwrap();
    assert_eq!(second["reached"], true, "{second}");
    assert_eq!(second["result"]["text"], "second result");
    assert_eq!(second["result"]["turn"], 2);
    let waited = second["waitedMs"].as_u64().unwrap();
    assert!((400..15_000).contains(&waited), "{waited}");
    let both = env.ok(
        &token,
        "get_agent_result",
        json!({ "agentId": worker_id, "turns": 5 }),
    );
    assert_eq!(both["results"].as_array().unwrap().len(), 2);
    env.wait_text(worker_session.id, "follow-up-42");

    // Handoff: another agent's latest result goes in front of a new agent's prompt.
    let reviewer = env.ok(
        &token,
        "start_agent",
        json!({ "workspaceId": folder, "prompt": "Review this.", "contextFromAgentId": worker_id, "name": "Reviewer" }),
    );
    let reviewer_session = env.session(reviewer["agentId"].as_str().unwrap()).id;
    let shown = env.wait_text(reviewer_session, "Review this.");
    assert!(
        shown.contains("Context: the final message of agent \"Lead worker 1\" (turn 2)"),
        "{shown}"
    );
    assert!(shown.contains("second result"), "{shown}");
    let no_result = env.err(
        &token,
        "start_agent",
        json!({ "workspaceId": folder, "prompt": "x", "contextFromAgentId": neighbour.id }),
    );
    assert!(no_result.contains("no reported result"), "{no_result}");
    let huge = env.err(
        &token,
        "send_prompt",
        json!({ "agentId": worker_id, "text": "x".repeat(32 * 1024 - 10), "contextFromAgentId": worker_id }),
    );
    assert!(huge.contains("too long"), "{huge}");
    let after = env.ok(
        &token,
        "read_agent_output",
        json!({ "agentId": worker_id, "cursor": cursor }),
    );
    assert!(after["text"].as_str().unwrap().contains("follow-up"));
    assert!(!after["text"].as_str().unwrap().contains("started prompt="));

    // The user typing into the terminal holds organizer prompts back.
    env.turn_complete(worker_session.id, None);
    env.manager
        .write(worker_session.id, b"# typing".to_vec())
        .unwrap();
    let typing = env.ok(
        &token,
        "send_prompt",
        json!({ "agentId": worker_id, "text": "echo nope" }),
    );
    assert_eq!(typing["result"], "busy");
    assert!(typing["reason"].as_str().unwrap().contains("typed"));

    // Only agents this agent started can be prompted or stopped.
    for (tool, arguments) in [
        (
            "send_prompt",
            json!({ "agentId": neighbour.id, "text": "x" }),
        ),
        ("stop_agent", json!({ "agentId": neighbour.id })),
        ("stop_agent", json!({ "agentId": lead.id })),
    ] {
        let message = env.err(&token, tool, arguments);
        assert!(message.contains("wasn't started by you"), "{message}");
    }

    // Limits: running agents this agent started, and workspaces per session.
    for _ in 2..6 {
        env.ok(
            &token,
            "start_agent",
            json!({ "workspaceId": folder, "prompt": "wait" }),
        );
    }
    let limited = env.err(
        &token,
        "start_agent",
        json!({ "workspaceId": folder, "prompt": "one too many" }),
    );
    assert!(limited.contains("Limit reached"), "{limited}");
    for n in 0..7 {
        env.ok(
            &token,
            "create_feature",
            json!({ "name": format!("F{n}"), "branch": format!("f{n}"), "repoIds": [] }),
        );
    }
    let limited = env.err(
        &token,
        "create_feature",
        json!({ "name": "F9", "branch": "f9", "repoIds": [] }),
    );
    assert!(limited.contains("Limit reached"), "{limited}");

    let stopped = env.ok(&token, "stop_agent", json!({ "agentId": worker_id }));
    assert_eq!(stopped["result"], "stopped", "{stopped}");
    assert_eq!(stopped["status"]["state"], "exited");
    assert_eq!(stopped["status"]["stoppedByRequest"], true);
    assert_eq!(stopped["status"]["crashed"], false);
    assert_eq!(stopped["status"]["completedTurns"], 3);
    let exited = env.ok(
        &token,
        "wait_for_agent",
        json!({ "agentId": worker_id, "timeoutMs": 10000 }),
    );
    assert_eq!(
        exited["reached"], false,
        "an exited agent can't become idle"
    );
    assert!(exited["waitedMs"].as_u64().unwrap() < 5000);
    let stopped = env.ok(&token, "stop_agent", json!({ "agentId": worker_id }));
    assert_eq!(stopped["result"], "not_running");

    // The bridge, run by the CLI with the CLI's environment, speaks MCP to the same endpoint.
    let requests = env.dir.join("requests.jsonl");
    let responses = env.dir.join("responses.jsonl");
    std::fs::write(
        &requests,
        [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "get_context", "arguments": {} } }),
        ]
        .map(|m| m.to_string())
        .join("\n"),
    )
    .unwrap();
    let command = format!(
        "'{}' organizer-mcp < '{}' > '{}'; echo bridge-done-$((1+1))\r",
        env!("CARGO_BIN_EXE_agent-organizer"),
        requests.display(),
        responses.display()
    );
    env.manager
        .write(lead_session, command.into_bytes())
        .unwrap();
    env.wait_text(lead_session, "bridge-done-2");
    let responses: Vec<Value> = std::fs::read_to_string(&responses)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(responses.len(), 3, "{responses:?}");
    assert_eq!(
        responses[0]["result"]["serverInfo"]["name"],
        "agent_organizer"
    );
    assert_eq!(
        responses[1]["result"]["tools"].as_array().unwrap().len(),
        12
    );
    assert_eq!(responses[2]["result"]["isError"], false, "{}", responses[2]);
    let context: Value = serde_json::from_str(
        responses[2]["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(context["agent"]["id"], lead.id);

    // Turning the setting off revokes now; turning it back on waits for the next launch.
    env.set_organizer(&lead, false);
    assert_eq!(env.err(&token, "get_context", json!({})), UNAUTHORIZED);
    assert_eq!(
        env.session(&lead.id).organizer,
        Some(OrganizerState::Revoked)
    );
    env.set_organizer(&lead, true);
    assert_eq!(env.err(&token, "get_context", json!({})), UNAUTHORIZED);
    env.stop(lead_session);

    // A new launch gets a new token; the old one stays dead.
    let (relaunched, fresh) = env.start(&lead);
    assert_ne!(fresh, token);
    assert_eq!(env.err(&token, "get_context", json!({})), UNAUTHORIZED);
    env.ok(&fresh, "get_context", json!({}));
    env.stop(relaunched);
    assert_eq!(env.err(&fresh, "get_context", json!({})), UNAUTHORIZED);

    // Neither token was ever saved.
    for file in ["agent-organizer.sqlite3", "agent-organizer.sqlite3-wal"] {
        if let Ok(bytes) = std::fs::read(env.dir.join(file)) {
            let bytes = String::from_utf8_lossy(&bytes);
            assert!(!bytes.contains(&token) && !bytes.contains(&fresh), "{file}");
        }
    }
    for entry in walk(&env.dir.join("organizer")) {
        let contents = std::fs::read_to_string(&entry).unwrap_or_default();
        assert!(!contents.contains(&token) && !contents.contains(&fresh));
    }
}

fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    entries
        .flatten()
        .flat_map(|e| {
            let path = e.path();
            if path.is_dir() {
                walk(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}
