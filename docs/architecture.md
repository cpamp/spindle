# Architecture (Phase 3)

## Module layout

```
src-tauri/src/
  lib.rs              app setup: state, page-load hook, close/quit handling
  domain/             Project, Feature, Workspace, Agent, Tree, AppSettings; SessionInfo/Status
  storage/            SQLite: migrations (user_version) + repository functions; config only
  agents/
    configuration.rs    agent create/update/start(new|resume)/remove; settings
    hierarchy.rs        project/feature/workspace operations; reconciliation
    session_manager.rs  owns the Store and all running sessions; attach/input/resize/stop/close
    providers/          Provider trait + registry; custom.rs, claude.rs, codex.rs
  terminal/
    scrollback.rs       byte ring buffer with absolute offsets
    session.rs          spawn a PTY + child, reader/writer/waiter/flusher threads
    frame.rs            binary output frame encoding
    startup.rs          answers ConPTY's startup cursor query (Windows)
  platform/
    exe.rs              executable resolution (PATH + PATHEXT), .cmd/.bat launch wrapping
    process_tree.rs     Job Object (Windows) / process group (Unix) per session
  commands/           thin #[tauri::command] layer; maps module errors to messages
src/
  services/           typed wrappers over Tauri commands + frame decoding
  state/              Svelte 5 rune stores: saved tree, sessions, settings, UI (selection, dialogs)
  terminal/           TerminalView.svelte (one xterm.js instance) + attach logic
  features/projects/  sidebar tree, project/feature/rename/delete dialogs, tree building
  features/workspaces/ workspace dialog
  features/agents/    agent panel (Resume / New session / Stop), agent dialog, start options
  features/settings/  settings dialog (provider paths, terminal font)
  features/sessions/  argument parsing and status formatting
  components/         generic UI (form dialog, context menu, quit dialog)
```

## PTY output flow (Rust → xterm.js)

1. A **reader thread** per session blocks on the PTY output pipe and appends every chunk to the
   session's **scrollback ring** (2 MiB, absolute byte offsets). It never blocks on the UI, so
   ConPTY is always drained.
2. Each attached view is a **subscriber**: a Tauri `Channel<InvokeResponseBody>` plus two cursors,
   `sent` and `acked`. Attaching starts `sent` at the ring's start, so replaying scrollback and
   streaming live output use the same path.
3. A **flusher thread** per session wakes when data or acks arrive. It sends binary frames
   (`[kind u8][offset u64 LE][payload]`, ≤ 64 KiB each) while `sent − acked` < 1 MiB, then sleeps
   ~16 ms. The first chunk after idle goes out immediately, so typing echo stays low-latency.
4. The frontend writes each frame to xterm.js and acks `offset + len` in the write callback. A slow
   view stalls only its own stream. The process keeps running and the ring keeps the newest
   2 MiB. A subscriber that falls behind the ring gets a `reset` frame and a replay of the
   current ring.
5. Frames below the attach-time `replayEnd` are replay. While replay is being parsed, the view
   drops xterm's `onData`, so query responses in old output aren't sent back to the process.
6. Process exit appends an `[exited …]` banner to the ring, so the banner survives reattach.
   List/status changes go out separately as a global `sessions-changed` event.

Switching sessions creates a fresh xterm.js instance and re-attaches, which replays the ring.
Webview reload: the page-load hook detaches every subscriber, then the new page calls
`list_sessions` and re-attaches.

## Session ownership and stopping

`SessionManager` (Tauri managed state) owns a map of sessions. Each `TerminalSession` owns
the PTY master, an input queue (writer thread, so a full input pipe never blocks a command), the
child's **process tree** handle (a Job Object on Windows, `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`,
assigned right after spawn), and its output state.

- **Stop**: send Ctrl+C → wait 500 ms → close the pseudoconsole (`CTRL_CLOSE_EVENT` to console
  clients) → wait 2.5 s → `TerminateJobObject` (the whole tree). Runs on a worker thread; the
  status goes `running → stopping → exited`.
- **Natural exit**: the waiter thread records the exit code, waits until output has been idle for
  50 ms (max 500 ms) so the final output isn't lost, terminates the job (leftover descendants), closes
  the PTY, then publishes `exited(code)`.
- **App quit**: the page's close handler lists running sessions for confirmation, then
  `quit_app` stops them all (console close, then kill). `RunEvent::Exit` kills anything left.
- **Crash / Task Manager kill**: the OS closes our job handles and kill-on-close takes down every
  session tree.

## Top technical risks

| # | Risk | Mitigation |
|---|---|---|
| 1 | ConPTY is opened with `INHERIT_CURSOR`, so it sends `ESC[6n` at startup and waits for a reply. With no view attached, or with the query inside suppressed replay, the session hangs. | Backend answers the first `ESC[6n` itself (`ESC[1;1R`) and strips it from the stream. This also makes headless integration tests possible. |
| 2 | Output floods freeze the UI (IPC overhead, unbounded xterm write queue). | Binary frames, not JSON arrays. 64 KiB frames, 16 ms cadence, 1 MiB ack window per view. Hidden sessions cost the UI nothing. Ring is bounded. |
| 3 | Orphaned grandchildren after stop, app crash, or Task Manager kill. | Per-session kill-on-close Job Object; terminate the job on stop and on exit. Remaining gap: a descendant spawned in the microseconds before job assignment. Covered by an integration test that hard-kills a host process. |
| 4 | npm `.cmd` shims mis-launched or mis-quoted (cmd.exe re-parses the line; "BatBadBut"). | Resolve via PATH + PATHEXT. Run batch files as `cmd.exe /d /v:off /c %AO_LAUNCH%`, with a cmd-safe quoted line in that env var. Args cmd can't represent (`"`, CR/LF) are rejected with a clear error. |
| 5 | `ClosePseudoConsole` can block until output is drained, and closing too early drops the final output. | Reader never blocks. Close runs on a worker thread after an output-idle drain wait. The pseudoconsole is dropped only after slave and master are both released. |

Found in testing: a session inherits the app's "ignore Ctrl+C" flag, so it is cleared before the
first spawn (decisions D13).


## Agent configuration and provider launches (Phase 2)

`SessionManager` owns two separate stores: serializable configuration (agents, workspaces, provider
settings) and transient terminal entries. `configuration.rs` implements the agent operations under
one configuration mutex, so concurrent starts cannot create two PTYs for an agent. Workspace paths
are canonicalized and reused; many agents may reference the same workspace. Windows verbatim path
prefixes are converted back to ordinary paths before use as a CLI cwd.

Create makes a stopped record without resolving the CLI. Start resolves the CLI using the current
provider override and creates a new terminal with `agent_id`; failure leaves configuration and any
old terminal intact. After success, it records the provider ID and removes the old exited terminal.
Stop retains configuration/history. Remove requires the agent to have stopped and deletes only
its record and terminal; directories and workspace records survive. Agent records have no PID,
terminal size, status, or live-session identifier to migrate into SQLite.

Claude receives a unique `--session-id` UUID. Codex receives `--no-daemon`; its launch-known ID is
unset (D21). Both implement explicit-ID resume argument building, with no resume UI yet. Provider
code does not inspect terminal output, alter global CLI config, or send model requests.

The UI loads agent records through typed commands and refreshes them after mutations. It joins them
with `sessions-changed` snapshots for runtime status (no session means stopped). Session snapshots
are serialized during publication to avoid an older snapshot overtaking a concurrent exit event.
Webview reload restores records from Rust and terminal history from the existing ring buffers.


## Persistence, hierarchy and resume (Phase 3)

```
SessionManager
 ├─ store: Store ──────────── SQLite file: projects, features, workspaces, agents, settings
 ├─ lifecycle: Mutex<()> ──── serializes config changes with agent starts
 └─ sessions: map<SessionId, Entry> ── in memory only; Entry.info.agent_id → agents.id
```

- **Store.** One `rusqlite` connection behind a mutex. The file lives in the app data folder,
  or under `AGENT_ORGANIZER_DATA_DIR`. Migrations are numbered SQL files, applied in a transaction
  with their `user_version` bump. A newer schema is refused. The schema holds configuration only:
  no PID, status, terminal size or session handle. Foreign keys cascade project → features,
  workspaces → agents. A feature delete sets `workspaces.feature_id` to NULL.
- **Reads.** `get_tree` returns flat lists, and the frontend builds the tree with running roll-ups
  from `sessions-changed`. `missing` is computed on every read (`hierarchy::reconcile`) and never
  stored. The app logs a reconciliation summary at startup. The UI re-reads on window focus. After
  a restart no sessions exist, so every agent shows as stopped.
- **Guards.** Every mutation that depends on run state holds the lifecycle lock: deleting a
  project or workspace, moving a folder, deleting an agent, starting. The lock is held from the
  "nothing running" check through the database write, so a concurrent start can't slip in between.
  Deletes remove database rows and finished terminals only, never files.
- **Start / resume.** `start_agent(id, new|resume)` reads the agent, its workspace (folder must
  exist), and provider paths from settings. It calls `Provider::new_session` or `resume_session`,
  spawns, and then saves the session ID the spawn reported: Claude's assigned UUID, the resumed ID,
  or none for a new Codex session. Each provider's `SessionIdSupport` (assigned / manual /
  unsupported) is exposed through `list_providers`. The UI uses it to offer Resume and to explain
  when it can't.
- **Settings** are JSON sections (`provider_paths`, `terminal`) with per-field defaults. The
  terminal view applies font changes live and refits, which resizes the PTY.
