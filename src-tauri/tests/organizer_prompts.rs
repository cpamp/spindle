//! Initial prompts reach every provider's CLI intact (D71): the real Claude Code, Codex and Cursor
//! providers, started through Organizer MCP, with stand-in executables that save the arguments
//! they get. Codex is installed the way npm does on Windows, as a `.cmd` shim around a script, so
//! a multi-line prompt must take the shim-resolution path rather than cmd.exe (which can't carry
//! it). Unix-only: the stand-ins are shell scripts.
#![cfg(unix)]

use agent_organizer_lib::agents::configuration::{AgentUpdate, NewAgent, StartMode};
use agent_organizer_lib::agents::hierarchy::NewRepo;
use agent_organizer_lib::agents::providers::ProviderRegistry;
use agent_organizer_lib::agents::{SessionEvents, SessionManager};
use agent_organizer_lib::domain::{AppSettings, ProviderId, ProviderSettings, SessionInfo};
use agent_organizer_lib::organizer::protocol::{self, Call, Reply};
use agent_organizer_lib::organizer::text;
use agent_organizer_lib::storage::Store;
use serde_json::json;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PROMPT: &str = "Line one\nLine \"two\" has % ^ & | < > ! ; ' $HOME `date` \\ and %PATH%\n\tindented ✓\n-starts with a dash";

struct NoEvents;
impl SessionEvents for NoEvents {
    fn sessions_changed(&self, _: Vec<SessionInfo>) {}
}

/// A stand-in CLI: saves its last two arguments, prints its token, then idles as a shell.
fn stand_in(path: &Path, out: &Path) {
    let script = format!(
        "#!/bin/sh\nprev=; last=\nfor a; do prev=$last; last=$a; done\n\
         printf '%s' \"$last\" > '{out}.prompt'\nprintf '%s' \"$prev\" > '{out}.before'\n\
         printf 'token=[%s]\\n' \"${{AGENT_ORGANIZER_MCP_TOKEN-none}}\"\nexec sh -i\n",
        out = out.display()
    );
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, script).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// npm's cmd-shim for a JS bin, with `node.exe` beside it (here: the stand-in).
const SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";

fn wait_for(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn multi_line_prompts_reach_every_provider_intact() {
    let dir = std::env::temp_dir().join(format!("ao prompts {}", uuid::Uuid::new_v4()));
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let bin = dir.join("bin");
    stand_in(&bin.join("claude"), &out.join("claude"));
    stand_in(&bin.join("cursor-agent"), &out.join("cursor"));
    let npm = dir.join("npm");
    stand_in(&npm.join("node.exe"), &out.join("codex"));
    std::fs::create_dir_all(npm.join("node_modules/@openai/codex/bin")).unwrap();
    std::fs::write(npm.join("node_modules/@openai/codex/bin/codex.js"), "").unwrap();
    std::fs::write(npm.join("codex.cmd"), SHIM).unwrap();
    std::fs::set_permissions(
        npm.join("codex.cmd"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();

    let store = Store::open(&dir.join("db.sqlite3")).unwrap();
    let manager = SessionManager::new(ProviderRegistry::builtin(), store, Box::new(NoEvents));
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_agent-organizer"));
    manager
        .enable_organizer(exe, dir.join("organizer"))
        .unwrap();
    manager
        .set_settings(AppSettings {
            provider_paths: ProviderSettings {
                claude_code: Some(bin.join("claude").to_string_lossy().into_owned()),
                codex: Some(npm.join("codex.cmd").to_string_lossy().into_owned()),
                cursor: Some(bin.join("cursor-agent").to_string_lossy().into_owned()),
            },
            ..manager.settings().unwrap()
        })
        .unwrap();
    let root = dir.join("repo");
    std::fs::create_dir_all(&root).unwrap();
    let repo = manager
        .create_repo(NewRepo {
            name: "Repo".into(),
            root_path: root.to_string_lossy().into_owned(),
            add_root_workspace: true,
            project_id: None,
        })
        .unwrap();
    let workspace = manager
        .tree()
        .unwrap()
        .workspaces
        .into_iter()
        .find(|w| w.repo_id.as_deref() == Some(&*repo.id))
        .unwrap();

    // A real Claude Code launch (its stand-in) with Organizer MCP, to call the tools as.
    let lead = manager
        .create_agent(NewAgent {
            name: "Lead".into(),
            provider: ProviderId::ClaudeCode,
            workspace_id: workspace.id.clone(),
            executable: None,
            extra_args: vec![],
            env_overrides: BTreeMap::new(),
            organizer_mcp_enabled: true,
        })
        .unwrap();
    let session = manager.start_agent(&lead.id, StartMode::New).unwrap();
    let token = {
        let mut token = String::new();
        wait_for("the lead's token", || {
            let read = manager.read_output(session.id, Some(0), 1 << 16).unwrap();
            let text = text::strip_terminal(&read.bytes);
            match text
                .split("token=[")
                .nth(1)
                .and_then(|t| t.split(']').next())
            {
                Some(t) if t.len() == 64 => {
                    token = t.to_string();
                    true
                }
                _ => false,
            }
        });
        token
    };
    let endpoint = manager.organizer_endpoint().unwrap();

    for (provider, name) in [
        ("claude_code", "claude"),
        ("codex", "codex"),
        ("cursor", "cursor"),
    ] {
        let reply = protocol::call(
            &endpoint,
            &token,
            &Call {
                tool: "start_agent".into(),
                arguments: json!({ "workspaceId": workspace.id, "prompt": PROMPT, "provider": provider }),
            },
        )
        .unwrap();
        assert!(matches!(reply, Reply::Ok { .. }), "{provider}: {reply:?}");
        let saved = out.join(format!("{name}.prompt"));
        wait_for(name, || saved.exists());
        // Give the script a moment to finish writing.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            std::fs::read_to_string(&saved).unwrap(),
            PROMPT,
            "{provider}"
        );
        let before = std::fs::read_to_string(out.join(format!("{name}.before"))).unwrap();
        assert_eq!(before, "--", "{provider}: the prompt follows `--`");
    }

    // Ordinary configuration is untouched: the setting can be turned off again.
    let saved = manager
        .tree()
        .unwrap()
        .agents
        .into_iter()
        .find(|a| a.id == lead.id)
        .unwrap();
    manager
        .update_agent(
            &lead.id,
            AgentUpdate {
                name: saved.name,
                executable: None,
                extra_args: vec![],
                env_overrides: BTreeMap::new(),
                last_provider_session_id: saved.last_provider_session_id,
                notifications_enabled: true,
                organizer_mcp_enabled: false,
            },
        )
        .unwrap();
    manager.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}
