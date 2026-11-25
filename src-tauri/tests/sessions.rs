//! Integration tests against real processes and real PTYs (ConPTY on Windows).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use agent_organizer_lib::agents::providers::{LaunchRequest, ProviderRegistry};
use agent_organizer_lib::agents::{CreateSession, SessionEvents, SessionManager};
use agent_organizer_lib::domain::{ProviderId, SessionId, SessionInfo, SessionStatus};
use agent_organizer_lib::storage::Store;
use agent_organizer_lib::terminal::frame;
use agent_organizer_lib::terminal::{OutputSink, TermSize};

const TIMEOUT: Duration = Duration::from_secs(20);

struct NoEvents;
impl SessionEvents for NoEvents {
    fn sessions_changed(&self, _sessions: Vec<SessionInfo>) {}
}

fn manager() -> SessionManager {
    SessionManager::new(
        ProviderRegistry::builtin(),
        Store::open_in_memory().unwrap(),
        Box::new(NoEvents),
    )
}

/// Collects frames like the frontend does: data is appended, a reset clears.
#[derive(Default)]
struct Collector {
    output: Mutex<Vec<u8>>,
    end: Mutex<u64>,
    frames: Mutex<usize>,
}

impl OutputSink for Collector {
    fn send(&self, f: Vec<u8>) -> bool {
        let offset = u64::from_le_bytes(f[1..frame::HEADER_LEN].try_into().unwrap());
        let mut output = self.output.lock().unwrap();
        match f[0] {
            frame::KIND_DATA => {
                output.extend_from_slice(&f[frame::HEADER_LEN..]);
                *self.end.lock().unwrap() = offset + (f.len() - frame::HEADER_LEN) as u64;
            }
            frame::KIND_RESET => output.clear(),
            kind => panic!("unknown frame kind {kind}"),
        }
        *self.frames.lock().unwrap() += 1;
        true
    }
}

impl Collector {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.output.lock().unwrap()).into_owned()
    }
}

/// An attached view that acknowledges everything it receives.
struct View {
    manager: SessionManager,
    id: SessionId,
    subscriber: u64,
    collector: Arc<Collector>,
}

impl View {
    fn attach(manager: &SessionManager, id: SessionId) -> Self {
        let collector = Arc::new(Collector::default());
        let info = manager.attach(id, collector.clone()).unwrap();
        Self {
            manager: manager.clone(),
            id,
            subscriber: info.subscriber,
            collector,
        }
    }

    fn ack(&self) {
        let end = *self.collector.end.lock().unwrap();
        let _ = self.manager.ack(self.id, self.subscriber, end);
    }

    fn wait_for(&self, needle: &str) {
        self.wait_until(&format!("output containing {needle:?}"), |text| {
            text.contains(needle)
        });
    }

    fn wait_until(&self, what: &str, predicate: impl Fn(&str) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            self.ack();
            let text = self.collector.text();
            if predicate(&text) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}; output so far:\n{text}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn type_line(&self, line: &str) {
        self.manager
            .write(self.id, format!("{line}\r").into_bytes())
            .unwrap();
    }
}

fn start(manager: &SessionManager, program: &str, args: &[&str]) -> SessionId {
    try_start(manager, program, args).unwrap().id
}

fn try_start(
    manager: &SessionManager,
    program: &str,
    args: &[&str],
) -> Result<SessionInfo, String> {
    manager
        .create(CreateSession {
            provider: ProviderId::Custom,
            title: None,
            launch: LaunchRequest {
                executable: Some(program.to_string()),
                args: args.iter().map(|a| a.to_string()).collect(),
                cwd: std::env::temp_dir(),
                env: Vec::new(),
                initial_prompt: None,
            },
            size: TermSize {
                cols: 120,
                rows: 30,
            },
        })
        .map_err(|e| e.to_string())
}

fn status(manager: &SessionManager, id: SessionId) -> Option<SessionStatus> {
    manager
        .list()
        .into_iter()
        .find(|s| s.id == id)
        .map(|s| s.status)
}

fn wait_exited(manager: &SessionManager, id: SessionId) -> SessionStatus {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match status(manager, id) {
            Some(s @ SessionStatus::Exited { .. }) => return s,
            other => assert!(Instant::now() < deadline, "session still {other:?}"),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// An interactive shell: cmd.exe on Windows, sh elsewhere.
fn shell() -> (&'static str, Vec<&'static str>) {
    if cfg!(windows) {
        ("cmd.exe", vec!["/d", "/q"])
    } else {
        ("sh", vec![])
    }
}

fn run_and_exit(code: u32) -> (&'static str, Vec<String>) {
    if cfg!(windows) {
        (
            "cmd.exe",
            vec![
                "/d".into(),
                "/c".into(),
                format!("echo hello-ao & exit {code}"),
            ],
        )
    } else {
        (
            "sh",
            vec!["-c".into(), format!("echo hello-ao; exit {code}")],
        )
    }
}

#[test]
fn reports_output_and_exit_code() {
    let manager = manager();
    let (program, args) = run_and_exit(3);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let id = start(&manager, program, &args);
    let view = View::attach(&manager, id);
    view.wait_for("hello-ao");
    assert_eq!(
        wait_exited(&manager, id),
        SessionStatus::Exited {
            code: Some(3),
            stopped: false
        }
    );
    view.wait_for("[process exited with code 3]");
}

#[test]
fn missing_executable_is_a_clear_error_and_creates_nothing() {
    let manager = manager();
    let err = try_start(&manager, "definitely-missing-ao-tool", &[]).unwrap_err();
    assert!(
        err.contains("'definitely-missing-ao-tool' was not found on PATH"),
        "{err}"
    );
    assert!(manager.list().is_empty());

    let err = try_start(&manager, "./no/such/tool.exe", &[]).unwrap_err();
    assert!(err.contains("does not exist"), "{err}");
}

#[test]
fn missing_working_directory_is_a_clear_error() {
    let manager = manager();
    let (program, args) = shell();
    let err = manager
        .create(CreateSession {
            provider: ProviderId::Custom,
            title: None,
            launch: LaunchRequest {
                executable: Some(program.into()),
                args: args.iter().map(|a| a.to_string()).collect(),
                cwd: PathBuf::from("/definitely/missing/ao dir"),
                env: Vec::new(),
                initial_prompt: None,
            },
            size: TermSize { cols: 80, rows: 24 },
        })
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "{err}");
}

#[test]
fn concurrent_sessions_are_independent() {
    let manager = manager();
    let (program, args) = shell();
    let ids: Vec<_> = (0..3).map(|_| start(&manager, program, &args)).collect();
    let views: Vec<_> = ids.iter().map(|&id| View::attach(&manager, id)).collect();
    for (i, view) in views.iter().enumerate() {
        view.type_line(&format!("echo marker-{i}-ok"));
    }
    for (i, view) in views.iter().enumerate() {
        view.wait_for(&format!("marker-{i}-ok"));
        for j in 0..3 {
            if j != i {
                assert!(
                    !view.collector.text().contains(&format!("marker-{j}-ok")),
                    "output leaked between sessions"
                );
            }
        }
    }

    manager.stop(ids[0]).unwrap();
    assert!(matches!(
        wait_exited(&manager, ids[0]),
        SessionStatus::Exited { stopped: true, .. }
    ));
    views[1].type_line("echo still-alive-1");
    views[1].wait_for("still-alive-1");
    views[2].type_line("echo still-alive-2");
    views[2].wait_for("still-alive-2");
    assert_eq!(status(&manager, ids[1]), Some(SessionStatus::Running));
    manager.shutdown();
}

#[test]
fn reattach_replays_scrollback() {
    let manager = manager();
    let (program, args) = shell();
    let id = start(&manager, program, &args);
    let first = View::attach(&manager, id);
    first.type_line("echo replay-marker");
    first.wait_for("replay-marker");

    manager.detach_all();
    let second = View::attach(&manager, id);
    second.wait_for("replay-marker");
    second.type_line("echo after-reattach");
    second.wait_for("after-reattach");
    manager.shutdown();
}

#[test]
fn unicode_round_trips() {
    let manager = manager();
    let (program, args) = shell();
    let id = start(&manager, program, &args);
    let view = View::attach(&manager, id);
    view.type_line("echo héllo-世界-ünï");
    view.wait_until("echoed unicode", |t| {
        t.matches("héllo-世界-ünï").count() >= 2
    });
    manager.shutdown();
}

#[test]
fn ctrl_c_interrupts_the_foreground_process() {
    let manager = manager();
    let (program, args) = shell();
    let id = start(&manager, program, &args);
    let view = View::attach(&manager, id);
    if cfg!(windows) {
        view.type_line("ping -t 127.0.0.1");
        view.wait_until("ping replies", |t| t.matches("127.0.0.1").count() >= 3);
    } else {
        view.type_line("sleep 30; echo sleep-finished");
        std::thread::sleep(Duration::from_millis(300));
    }
    manager.write(id, vec![0x03]).unwrap();
    view.type_line("echo after-ctrl-c");
    view.wait_until("prompt after Ctrl+C", |t| {
        t.matches("after-ctrl-c").count() >= 2
    });
    // Only the echoed command line, never the output of the interrupted command.
    assert!(view.collector.text().matches("sleep-finished").count() <= 1);
    assert_eq!(status(&manager, id), Some(SessionStatus::Running));
    manager.shutdown();
}

#[test]
fn resize_reaches_the_process() {
    let manager = manager();
    let (program, args) = shell();
    let id = start(&manager, program, &args);
    let view = View::attach(&manager, id);
    manager.resize(id, TermSize { cols: 97, rows: 33 }).unwrap();
    if cfg!(windows) {
        view.type_line("mode con");
        view.wait_until("mode con output", |t| {
            t.contains("97") && t.contains("Columns")
        });
    } else {
        view.type_line("stty size");
        view.wait_for("33 97");
    }
    manager.shutdown();
}

#[test]
fn flooding_session_does_not_starve_others() {
    let manager = manager();
    let flood: (&str, Vec<&str>) = if cfg!(windows) {
        (
            "powershell.exe",
            vec![
                "-NoProfile",
                "-Command",
                "foreach ($i in 1..100000) { [Console]::Out.WriteLine(\"flood line $i\") }",
            ],
        )
    } else {
        (
            "sh",
            vec![
                "-c",
                "i=0; while [ $i -lt 100000 ]; do i=$((i+1)); echo \"flood line $i\"; done",
            ],
        )
    };
    let flooder = start(&manager, flood.0, &flood.1);
    // A view that never acks must not stall the process...
    let stalled = Arc::new(Collector::default());
    manager.attach(flooder, stalled.clone()).unwrap();
    // ...while a live view keeps up.
    let live = View::attach(&manager, flooder);

    let (program, args) = shell();
    let other = start(&manager, program, &args);
    let other_view = View::attach(&manager, other);
    live.wait_for("flood line 100");
    let started = Instant::now();
    other_view.type_line("echo responsive-during-flood");
    other_view.wait_for("responsive-during-flood");
    let latency = started.elapsed();
    assert!(
        latency < Duration::from_secs(3),
        "other session took {latency:?} to respond during a flood"
    );

    assert!(matches!(
        wait_exited(&manager, flooder),
        SessionStatus::Exited { code: Some(0), .. }
    ));
    live.wait_for("flood line 100000");
    let stalled_bytes = stalled.output.lock().unwrap().len();
    assert!(
        stalled_bytes <= 1024 * 1024,
        "unacked view received {stalled_bytes} bytes"
    );
    manager.shutdown();
}

/// Counts bytes and keeps only a short tail, so a multi-megabyte flood stays cheap to search.
#[derive(Default)]
struct TailSink {
    state: Mutex<TailState>,
}

#[derive(Default)]
struct TailState {
    end: u64,
    received: u64,
    tail: Vec<u8>,
    found: Option<Instant>,
    needle: Vec<u8>,
}

impl OutputSink for TailSink {
    fn send(&self, f: Vec<u8>) -> bool {
        let offset = u64::from_le_bytes(f[1..frame::HEADER_LEN].try_into().unwrap());
        let mut s = self.state.lock().unwrap();
        if f[0] == frame::KIND_DATA {
            let data = &f[frame::HEADER_LEN..];
            s.end = offset + data.len() as u64;
            s.received += data.len() as u64;
            s.tail.extend_from_slice(data);
            if s.found.is_none()
                && !s.needle.is_empty()
                && s.tail.windows(s.needle.len()).any(|w| w == s.needle)
            {
                s.found = Some(Instant::now());
            }
            let keep = s.tail.len().saturating_sub(256);
            s.tail.drain(..keep);
        }
        true
    }
}

/// Exit criterion for Phase 6: four agents in a 2×2 split, all flooding, all stay responsive.
/// Each session runs a large output flood in the background while its shell answers a command;
/// four views (one per pane) acknowledge output the way xterm.js does.
#[test]
fn four_flooding_sessions_with_views_stay_responsive() {
    const PANES: usize = 4;
    let manager = manager();
    let (program, args) = shell();
    let ids: Vec<SessionId> = (0..PANES)
        .map(|_| start(&manager, program, &args))
        .collect();
    let sinks: Vec<Arc<TailSink>> = (0..PANES).map(|_| Arc::default()).collect();
    let subscribers: Vec<u64> = ids
        .iter()
        .zip(&sinks)
        .map(|(&id, sink)| manager.attach(id, sink.clone()).unwrap().subscriber)
        .collect();

    // Views ack continuously, like four xterm.js instances in the same window.
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ackers: Vec<_> = (0..PANES)
        .map(|i| {
            let (manager, sink, done) = (manager.clone(), sinks[i].clone(), done.clone());
            let (id, subscriber) = (ids[i], subscribers[i]);
            std::thread::spawn(move || {
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let end = sink.state.lock().unwrap().end;
                    let _ = manager.ack(id, subscriber, end);
                    std::thread::sleep(Duration::from_millis(5));
                }
            })
        })
        .collect();

    for (i, &id) in ids.iter().enumerate() {
        let flood = if cfg!(windows) {
            format!(
                "start /b powershell.exe -NoProfile -Command \"foreach ($i in 1..400000) {{ [Console]::Out.WriteLine('flood-{i} line') }}\"\r"
            )
        } else {
            format!("yes 'flood-{i} line' | head -n 4000000 &\r")
        };
        manager.write(id, flood.into_bytes()).unwrap();
    }
    // Wait until every pane is receiving its flood.
    let deadline = Instant::now() + TIMEOUT;
    while sinks
        .iter()
        .any(|s| s.state.lock().unwrap().received < 1024 * 1024)
    {
        assert!(Instant::now() < deadline, "floods didn't start");
        std::thread::sleep(Duration::from_millis(20));
    }

    // The typed text differs from the output (`^` / `printf` formats are consumed), so the
    // terminal's echo of the command line can't satisfy the check.
    let started = Instant::now();
    for (i, &id) in ids.iter().enumerate() {
        sinks[i].state.lock().unwrap().needle = format!("answer-{i}-ok").into_bytes();
        let line = if cfg!(windows) {
            format!("echo answer-{i}^-ok\r")
        } else {
            format!("printf 'answer-%s-%s\\n' {i} ok\r")
        };
        manager.write(id, line.into_bytes()).unwrap();
    }
    let deadline = started + Duration::from_secs(10);
    loop {
        let pending: Vec<usize> = (0..PANES)
            .filter(|&i| sinks[i].state.lock().unwrap().found.is_none())
            .collect();
        if pending.is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "panes {pending:?} didn't answer within 10 s during the flood"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let received_at_answer: Vec<u64> = sinks
        .iter()
        .map(|s| s.state.lock().unwrap().received)
        .collect();
    for (i, sink) in sinks.iter().enumerate() {
        let latency = sink.state.lock().unwrap().found.unwrap() - started;
        eprintln!("pane {i}: answered after {latency:?}");
        assert!(
            latency < Duration::from_secs(3),
            "pane {i} took {latency:?}"
        );
    }
    // The floods were still going when the panes answered.
    std::thread::sleep(Duration::from_millis(300));
    for (i, sink) in sinks.iter().enumerate() {
        let now = sink.state.lock().unwrap().received;
        eprintln!("pane {i}: {} MiB received", now / (1024 * 1024));
        assert!(
            now > received_at_answer[i],
            "pane {i}'s flood had already stopped"
        );
    }

    done.store(true, std::sync::atomic::Ordering::Relaxed);
    for a in ackers {
        a.join().unwrap();
    }
    manager.shutdown();
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use sysinfo::{Pid, ProcessesToUpdate, System};

    fn alive(pids: &[u32]) -> Vec<u32> {
        let mut sys = System::new().unwrap();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        pids.iter()
            .copied()
            .filter(|&pid| sys.process(Pid::from_u32(pid)).is_some())
            .collect()
    }

    fn wait_all_gone(pids: &[u32]) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let remaining = alive(pids);
            if remaining.is_empty() {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "processes still alive: {remaining:?}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// PowerShell that starts a hidden, detached `ping -t` (its own console, so console close
    /// doesn't reach it), prints its PID, then blocks in a foreground `ping -t`.
    const SPAWN_DETACHED_CHILD: &str = "$p = Start-Process -FilePath ping.exe \
        -ArgumentList '-t','127.0.0.1' -WindowStyle Hidden -PassThru; \
        Write-Output ('GRANDCHILD=' + $p.Id); ping.exe -t 127.0.0.1";

    fn grandchild_pid(text: &str) -> Option<u32> {
        let rest = &text[text.find("GRANDCHILD=")? + "GRANDCHILD=".len()..];
        rest.split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok()
    }

    #[test]
    fn stop_kills_the_whole_process_tree() {
        let manager = manager();
        let id = start(
            &manager,
            "powershell.exe",
            &["-NoProfile", "-Command", SPAWN_DETACHED_CHILD],
        );
        let view = View::attach(&manager, id);
        view.wait_until("grandchild pid", |t| {
            grandchild_pid(t).is_some() && t.matches("127.0.0.1").count() >= 2
        });
        let grandchild = grandchild_pid(&view.collector.text()).unwrap();
        let main = manager.list()[0].pid.unwrap();
        assert_eq!(alive(&[main, grandchild]).len(), 2);

        manager.stop(id).unwrap();
        assert!(matches!(
            wait_exited(&manager, id),
            SessionStatus::Exited { stopped: true, .. }
        ));
        wait_all_gone(&[main, grandchild]);
    }

    #[test]
    fn killing_the_host_process_kills_session_trees() {
        let mut host = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "windows::host_role", "--ignored", "--nocapture"])
            .env("AO_TEST_HOST", "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(host.stdout.take().unwrap());
        let pids: Vec<u32> = stdout
            .lines()
            .map_while(Result::ok)
            .find_map(|line| {
                line.strip_prefix("HOST_PIDS=")
                    .map(|rest| rest.split(',').map(|p| p.trim().parse().unwrap()).collect())
            })
            .expect("host reported its session pids");
        assert_eq!(alive(&pids).len(), pids.len(), "all session processes up");

        // TerminateProcess: what Task Manager's "End task" does to a hung app.
        host.kill().unwrap();
        host.wait().unwrap();
        wait_all_gone(&pids);
    }

    /// Runs inside the child process spawned by `killing_the_host_process_kills_session_trees`.
    #[test]
    #[ignore = "helper process for killing_the_host_process_kills_session_trees"]
    fn host_role() {
        if std::env::var_os("AO_TEST_HOST").is_none() {
            return;
        }
        let manager = manager();
        let mut pids = Vec::new();
        for _ in 0..2 {
            let id = start(
                &manager,
                "powershell.exe",
                &["-NoProfile", "-Command", SPAWN_DETACHED_CHILD],
            );
            let view = View::attach(&manager, id);
            view.wait_until("grandchild pid", |t| grandchild_pid(t).is_some());
            pids.push(
                manager
                    .list()
                    .iter()
                    .find(|s| s.id == id)
                    .unwrap()
                    .pid
                    .unwrap(),
            );
            pids.push(grandchild_pid(&view.collector.text()).unwrap());
        }
        let list: Vec<String> = pids.iter().map(u32::to_string).collect();
        println!("HOST_PIDS={}", list.join(","));
        std::thread::sleep(Duration::from_secs(120));
    }

    #[test]
    fn batch_file_in_path_with_spaces_gets_exact_args() {
        let dir = std::env::temp_dir().join(format!("ao shim test {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("show args.cmd");
        std::fs::write(&shim, "@echo off\r\necho ARGS=[%1] [%2] [%3] [%4]\r\n").unwrap();
        let manager = manager();
        let id = start(
            &manager,
            shim.to_str().unwrap(),
            &["a b", "x&y|z", "100%", "plain"],
        );
        let view = View::attach(&manager, id);
        view.wait_for(r#"ARGS=["a b"] ["x&y|z"] ["100%"] [plain]"#);
        assert!(matches!(
            wait_exited(&manager, id),
            SessionStatus::Exited { code: Some(0), .. }
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn npm_cmd_shim_on_path_launches() {
        // Uses the installed Codex CLI when present (an npm `.cmd` shim).
        let manager = manager();
        let Ok(info) = try_start(&manager, "codex", &["--version"]) else {
            eprintln!("codex not on PATH; skipping");
            return;
        };
        assert!(info.program.to_ascii_lowercase().ends_with("codex.cmd"));
        let view = View::attach(&manager, info.id);
        view.wait_for("codex-cli");
        assert!(matches!(
            wait_exited(&manager, info.id),
            SessionStatus::Exited { code: Some(0), .. }
        ));
    }
}

/// Opt-in: starts installed real CLIs, without sending a model prompt. This verifies ConPTY
/// startup and independent process ownership, not account login or model responses.
#[cfg(windows)]
#[test]
#[ignore = "requires installed Claude Code and Codex; run explicitly on Windows"]
fn phase2_installed_providers_share_directory() {
    use agent_organizer_lib::agents::configuration::{NewAgent, StartMode};
    use agent_organizer_lib::agents::hierarchy::NewRepo;
    let manager = manager();
    let cwd = std::env::temp_dir().join(format!("ao-phase2-providers-{}", std::process::id()));
    std::fs::create_dir_all(&cwd).unwrap();
    manager
        .create_repo(NewRepo {
            name: "Provider probe".into(),
            root_path: cwd.to_string_lossy().into_owned(),
            add_root_workspace: true,
            project_id: None,
        })
        .unwrap();
    let workspace_id = manager.tree().unwrap().workspaces[0].id.clone();
    let mut sessions = Vec::new();
    let mut views = Vec::new();
    for (index, provider) in [
        ProviderId::ClaudeCode,
        ProviderId::ClaudeCode,
        ProviderId::Codex,
    ]
    .into_iter()
    .enumerate()
    {
        let agent = manager
            .create_agent(NewAgent {
                name: format!("Provider probe {index}"),
                provider,
                workspace_id: workspace_id.clone(),
                executable: None,
                extra_args: vec![],
                env_overrides: Default::default(),
                organizer_mcp_enabled: false,
            })
            .unwrap();
        let session = manager.start_agent(&agent.id, StartMode::New).unwrap();
        views.push(View::attach(&manager, session.id));
        sessions.push(session);
    }
    for view in &views {
        view.wait_until("interactive startup output", |s| s.len() > 100);
    }
    // Startup UI may be onboarding or a trust prompt. Do not accept those automatically.
    std::thread::sleep(Duration::from_secs(3));
    for session in &sessions {
        assert_eq!(status(&manager, session.id), Some(SessionStatus::Running));
    }
    assert_ne!(sessions[0].pid, sessions[1].pid);
    assert_ne!(sessions[1].pid, sessions[2].pid);
    assert_ne!(
        sessions[0].provider_session_id,
        sessions[1].provider_session_id
    );
    assert!(sessions[0].provider_session_id.is_some());
    assert!(sessions[2].provider_session_id.is_none());
    assert!(sessions[2].program.to_lowercase().ends_with("codex.cmd"));
    manager.stop(sessions[0].id).unwrap();
    assert!(matches!(
        wait_exited(&manager, sessions[0].id),
        SessionStatus::Exited { stopped: true, .. }
    ));
    assert_eq!(
        status(&manager, sessions[1].id),
        Some(SessionStatus::Running)
    );
    assert_eq!(
        status(&manager, sessions[2].id),
        Some(SessionStatus::Running)
    );
    // Force a real provider crash; other sessions must keep running.
    let killed = std::process::Command::new("taskkill.exe")
        .args(["/F", "/PID", &sessions[1].pid.unwrap().to_string()])
        .output()
        .unwrap();
    assert!(killed.status.success());
    assert!(
        matches!(wait_exited(&manager, sessions[1].id), SessionStatus::Exited { stopped: false, code: Some(code) } if code != 0)
    );
    assert_eq!(
        status(&manager, sessions[2].id),
        Some(SessionStatus::Running)
    );
    manager.shutdown();
    std::fs::remove_dir_all(cwd).unwrap();
}
