# Architecture (Phase 6)

## Module layout

```
src-tauri/src/
  lib.rs              app setup: state, page-load hook, close/quit handling
  domain/             Project, Feature, Workspace, Agent, Tree, AppSettings; SessionInfo/Status
  storage/            SQLite: migrations (user_version) + repository functions; config only
  agents/
    configuration.rs    agent create/update/start(new|resume)/remove; settings
    hierarchy.rs        project/feature/workspace operations; reconciliation
    worktrees.rs        Git + saved workspace coordination under the lifecycle lock
    session_manager.rs  owns the Store and all running sessions; attach/input/resize/stop/close
    providers/          Provider trait + registry; custom.rs, claude.rs, codex.rs, cursor.rs
  git/                sole argument-array Git process boundary; porcelain parsers and DTOs
  notifications/
    events.rs           provider hook payloads → normalized attention events (pure parsers)
    hook.rs             `attention-hook` helper: run by provider hooks, forwards over IPC
    attention.rs        per-session attention tracker (raise/clear/quiet/debounce; pure)
    turns.rs            per-session turn state and final messages for the organizer (pure; D70)
    activity.rs         per-session working/idle tracker (hook edges + output timing; pure)
    bell.rs             BEL detector that skips OSC/DCS string terminators
    toast.rs            Windows toasts with click activation
  terminal/
    scrollback.rs       byte ring buffer with absolute offsets
    session.rs          spawn a PTY + child, reader/writer/waiter/flusher threads
    frame.rs            binary output frame encoding
    startup.rs          answers ConPTY's startup cursor query (Windows)
  platform/
    dialog.rs           native error box for startup failures (MessageBoxW on Windows)
    info.rs             per-OS UI defaults (terminal font, example paths/shell, settings limits)
    exe.rs              executable resolution (PATH + PATHEXT), .cmd/.bat launch wrapping
    process_tree.rs     Job Object (Windows) / process group (Unix) per session
    ipc.rs              local one-message IPC: named pipe (Windows) / Unix socket
    rpc.rs              local request/response IPC (framed, private endpoint, deadlines, cap)
  organizer/          Organizer MCP (D69): token.rs credentials, protocol.rs hello/call/reply,
                      tools.rs definitions, service.rs scope + dispatch, bridge.rs `organizer-mcp`,
                      text.rs ANSI stripping and paste-safe prompts
  commands/           thin #[tauri::command] layer; maps module errors to messages
src/
  services/           typed wrappers over Tauri commands + frame decoding
  state/              Svelte 5 rune stores: saved tree, sessions, settings, UI (selection, dialogs)
  terminal/           TerminalView.svelte (one xterm.js instance) + attach logic
  features/projects/  sidebar tree, project/feature/rename/delete dialogs, tree building
  features/workspaces/ workspace dialog (folder, create worktree, import worktree)
  features/git/       Git tab (sidebar, review view), Changes pane, patch parser and view rules (pure, tested),
                      highlighted diff (CodeMirror, its own chunk), removal and prune dialogs
  features/agents/    agent panel (Resume / New session / Stop), agent dialog, start options
  features/settings/  Settings tab (provider paths, worktrees, theme, terminal font, attention)
  features/layout/    split tree and docking rules for agent panes (pure, tested), pane grid, drag controller
  features/shortcuts/ shortcut matcher (pure, tested) and the shortcut list dialog
  features/sessions/  argument parsing and status formatting
  components/         generic UI (form dialog, context menu, quit dialog), mode strip, status bar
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
  Hierarchy deletes remove database rows and finished terminals only, never files. Phase 4 adds
  a separate, explicitly confirmed Git worktree removal operation (below).
- **Start / resume.** `start_agent(id, new|resume)` reads the agent, its workspace (folder must
  exist), and provider paths from settings. It calls `Provider::new_session` or `resume_session`,
  spawns, and then saves the session ID the spawn reported: Claude's assigned UUID, the resumed ID,
  or none initially for a new Codex session. Lifecycle hooks update the runtime and saved
  conversation ID, including `/clear`, interactive resume and forks. Only transcript-backed
  lifecycle events can replace an ID; Codex notify can also describe unsaved internal runs. Each provider's `SessionIdSupport` (assigned / reported / manual /
  unsupported) is exposed through `list_providers`. The UI uses it to offer Resume and to explain
  when it can't.
- **Settings** are JSON sections (`provider_paths`, `terminal`) with per-field defaults. The
  terminal view applies font changes live and refits, which resizes the PTY.


## Git and worktree lifecycle (Phase 4)

`commands/git.rs` dispatches blocking work to Tauri's blocking pool. `agents/worktrees.rs` coordinates
Git with SQLite and session guards. Reads share the lifecycle lock with mutations, avoiding
Windows cwd handle conflicts between status and removal. `git/` alone spawns Git, with argument arrays and no shell.
It parses NUL-delimited porcelain worktree/status output, including rename source paths,
untracked/conflicted files, detached/unborn HEAD and upstream counts. Git absence and repository
errors are visible; ordinary non-repo projects still support plain workspaces and agents.

Create validates the project, optional feature, literal branch and unused destination, runs Git,
then saves a `worktree` workspace. Import verifies that the directory is a linked worktree in the
project's Git repository. Git failure leaves records untouched; a save failure after creation keeps
the worktree and explains how to import it. Settings persist an optional worktree base directory.

Removal is distinct from database-only Forget. The preview includes ignored files as well as
tracked/untracked changes. Submission takes the lifecycle lock, verifies the reviewed status/HEAD,
checks all running/stopping sessions by physical cwd (also across project aliases), and rejects
main, bare, missing or locked trees. `--force` needs explicit file-deletion consent; branch `-D`
needs separate unmerged-commit consent. Git removes first, then saved records/finished terminals
are removed. Optional branch-deletion failure becomes a warning; it does not pretend the worktree
still exists. Filesystem and SQLite changes cannot form one atomic transaction, and external
programs can still edit files; failures are surfaced rather than rolling back by deleting data.

The Git sidebar shows each project's workspaces, reading Git only for expanded projects. It refreshes
on opening, focus and demand, never on a polling timer. Externally missing worktree registrations
are offered for explicit prune; the backend rechecks the reviewed paths, skips locked entries and
checks live sessions before pruning. Saved workspaces/agents remain visible as missing afterward.


## Attention and notifications (Phase 5)

```
Claude hook (Notification, Stop) ──┐
Codex notify (turn complete) ──────┴─→ agent-organizer.exe attention-hook ──→ named pipe ──┐
PTY output → BEL detector, unfocused byte count; 1 s ticker → quiet ───────────────────────┤
                                                                                           ▼
                                          SessionManager: per-session Tracker + focus + settings
                                            ├─ SessionInfo.attention → sessions-changed → sidebar badges
                                            └─ notify → Windows toast → click → focus window,
                                                                         emit attention-activate → select agent
```

- **Setup.** At startup `lib.rs` calls `SessionManager::enable_attention_hooks(current_exe, <data>/attention)`.
  This starts the IPC listener. Each agent session then gets `AGENT_ORGANIZER_ENDPOINT` and
  `AGENT_ORGANIZER_SESSION` in its environment, plus the provider's `attention_setup` arguments
  prepended: Claude `--settings <data>/attention/claude-hooks.json`; Codex
  `-c notify=['<exe>','attention-hook','codex']`. Nothing outside the app's data folder is written
  (decisions D35–D36).
- **Helper.** `main` checks for `attention-hook` before starting Tauri. It parses the provider payload
  (stdin for Claude, last argument for Codex) into `{session, reason, message}`, sends one JSON
  message, prints nothing and exits 0.
- **State.** Each session entry owns a `Tracker` (shared with its PTY output observer). Raising
  ignores the focused agent, never lets a fallback replace a hook event, and returns whether a
  notification is due (entering attention or fallback→hook, at most once per 10 s per session).
  `set_focus(window_focused, agent_id)` comes from the UI on selection and window focus changes,
  and clears the focused agent. Snapshots show attention only while `running`.
- **Fallbacks.** The PTY reader passes each chunk to an observer that counts unfocused bytes and
  feeds a BEL detector. A 1 s ticker raises `quiet` after ≥ 4 KiB of unfocused output followed by
  `quietSeconds` of silence. Bytes are never interpreted as text.
- **Notifications.** `SessionManager` checks the global `notifications.enabled` setting and the
  agent's `notificationsEnabled`, then calls `SessionEvents::notify`. The Tauri implementation
  shows a WinRT toast. Its click handler restores and focuses the main window and emits
  `attention-activate`; the page expands the tree to that agent and selects it, and the focus
  report then clears the attention.
- **Working / idle (D66).** Each entry also owns an `ActivityTracker`. Claude `UserPromptSubmit`
  sets `working`; Claude `Stop` and Codex `notify` set `idle`. The output observer and the 1 s
  ticker fill the gaps: output not within 500 ms of input or a resize, in 3 of the last 4 ticks,
  means `working`; 10 s of silence means `idle`. `SessionInfo.activity` is shown only while
  `running` and is `null` until there is evidence. The UI labels running agents "working" / "idle"
  (hollow dot for idle) and the status bar counts both.


## Split view, keyboard and errors (Phase 6)

```
ui.layout = { root: split tree, panes: [{id, agentId|null}…1–4], focused, lastSplit }
   │  persisted to localStorage "pane-layout" on every change (decisions D41, D62)
   ├─ PaneGrid: one AgentPanel per pane, keyed by pane.id and positioned from measure(root) → TerminalView(sessionId, active)
   ├─ dockDrag (header or sidebar row) → dropTargetAt → dropPreview, then ui.dock → applyDrop
   ├─ ui.selectedAgentId = panes[focused].agentId → set_attention_focus, sidebar highlight (the Git tab uses its docked agent instead)
   └─ window keydown (capture) → matchShortcut → select / cycle / arrange / open dialog (D42)
```

- **Views.** Every visible pane attaches its own subscriber (Phase 1 flow control is per view), so
  four flooding panes each have their own 1 MiB ack window. Only the focused pane's terminal takes
  keyboard focus. An agent is shown in at most one pane, so one view owns a PTY's size. Hidden agents
  still cost the UI nothing.
- **Docking (D62).** `layout.ts` owns the tree and `dock.ts` decides what a pointer position means and
  what a drop does; both are pure. Panes render as a flat list positioned from the tree, and `panes`
  never reorders, so docking or resizing changes a terminal's size but never re-attaches it. A divider
  drag shows a guide and applies on release, so a PTY isn't resized on every frame.
- **Selection.** `ui.select(agent)` focuses the pane that already shows the agent, or replaces the
  agent in `selectionTarget(layout)`: a pane locked to the agent's workspace, feature or project (narrowest first), else the focused pane, or the last used unlocked one if it's locked (D63). Clicking or tabbing into a pane focuses it. A clicked workspace stays selected
  until an agent or pane is focused again.
- **Errors.** Command failures → `ui.error` → one error bar. Terminal I/O failures show in the pane's
  terminal. Unhandled promise rejections are caught by a window handler. Startup failures in Rust
  show a native message box (D44).
- **Theme.** `settings.appearance.theme` → `data-theme` on `<html>` (CSS variables) and
  `terminal.options.theme` (xterm palette), both applied live.


## Reviewing changes (Phase 8a)

```
AgentPanel "Review" / workspace menu → ui.openReview(workspace); strip / Ctrl+Shift+G → ui.openGit() → ReviewView → ChangesPane
   ├─ workspace_changes(id) → Git::at_toplevel().changes()
   │     status + HEAD + diff --name-status + diff --numstat → sorted file list (max 2,000)
   ├─ file_patch(id, path, originalPath) → check_path, diff; if empty and untracked, --no-index
   │     capped(): stops reading and kills Git at 1 MiB, draining stderr meanwhile
   └─ PatchView: parsePatch (pure) → one text node per line, never HTML

provider hook → Inner::raise → (TurnComplete) SessionEvents::workspace_changed, before the focus filter
   → "workspace-changed" → watchWorkspace → coalesced refresh of that workspace's views
```

- **Base.** Changes compare `HEAD`, or the empty tree with no commits, to the working tree (D50).
  Untracked files come from `git status`.
- **Git tab (D54, D55).** `ui.review` is set while it shows, and replaces the project tree and pane
  area. The grid stays mounted but hidden, so its terminals don't replay on the way back. A docked
  agent's terminal moves from the grid to the tab, because a session has one view. Only the docked
  agent counts as looked at for attention. Showing an agent by shortcut or notification returns to the
  Agents tab. The Changes pane owns the action queue; `gitStore.reviewControls` lets the sidebar's
  Pull and Push run through it. Project Fetch runs from the sidebar, once per distinct repository.
- **Width.** Wrapping and the list's position follow the Changes pane's width (600 px), through a CSS
  container query, not the window's. A docked agent narrows it.
- **Locks.** Reads hold the lifecycle lock, like `workspace_git` (D31).

## Highlighted diffs (Phase 8b)

```
ChangesPane: resolveMode(saved choice, pane width) → git | unified | split
   git ───────────────→ file_patch → PatchView
   unified | split ───→ import("./DiffView.svelte") + file_sides(id, path, originalPath)
      ├─ available ───→ DiffView: both sides in CodeMirror, read-only, with Git's hunks as its changes
      └─ unavailable, or anything fails ─→ file_patch → PatchView, plus one line saying why

file_sides: diff --raw (is it changed? modes, a rename's old name; else ls-files for untracked)
   → check-attr filter → cat-file --filters <base>:<path> → the file on disk, without following links
   → diff -U0: the hunks. hunks.ts passes them to the merge view through diffConfig.override
```

- **Chunks.** `DiffView.svelte` is the only way into CodeMirror, and only ChangesPane's dynamic
  `import()` reaches it. Each language is a further chunk (`languages.ts`). Nothing downloads until
  a pane shows the highlighted view.
- **Changes come from Git.** CodeMirror's own diff is too slow for the UI thread on big changes (D48).
  It only marks the changed words inside small hunks, for at most 100 ms per view.
- **Colours.** `diffTheme.ts` is all CSS variables. Chrome and diff colours come from `app.css`.
  Syntax colours come from `terminal/theme.ts`, set as `--syntax-*` on the view. Changing theme
  restyles an open view without rebuilding it.
- **Refresh.** The same text keeps the same view. Different text rebuilds it at the same line.

## Local Git actions (Phase 8c)

```
ChangesPane: checkbox, commit box, network buttons → act(): one at a time, in click order → refreshWorkspace
   ↓
SessionManager::git_action
   ├─ with the lifecycle lock: at_toplevel, then mark the work tree busy (or refuse)
   └─ without it: git/actions.rs → run_action → hooks may run here
         spawn in a ProcessTree; poll for exit; kill the tree at 10 minutes
         keep the last 16 KiB of each stream; give up on output 1 s after exit
```

- **Busy guard.** `Inner::git_busy` holds canonical work trees. It's set with the lifecycle lock held and
  removal checks it under that lock, so neither can slip past the other. Reads and agent starts ignore it.
- **Running agents.** `switch_branch` answers `AgentsRunning` until `confirmRunning` is set, and asks
  again on each request. `commit` and `create_branch` don't change working files, so they skip this.
- **Early signals.** A bell or hook event from a session still being registered waits in
  `Inner::starting` and is replayed afterwards (D51).
- **Saved branch.** Written after a successful switch or new branch, with the lifecycle lock held.
- **Refresh.** A refresh that started before a queued action finished is discarded, so it can't undo a
  checkbox. The one after the queue drains shows what Git did, including after a failure.

## Send to agent (Phase 8d)

`PatchView` extracts the current range from each Git hunk header. `DiffView` reports only working-tree
selections; `ChangesPane` also offers the whole file. `SendToAgent` lists running sessions belonging to
agents in that workspace, uses the existing context menu for multiple targets, and captures the file,
range and session when clicked. It opens/focuses the agent with `ui.select`, waits for Svelte to mount
its terminal, then uses `terminal/references.ts` to deliver to that exact session.

- `workspace_changes.repoRoot` supplies the absolute work-tree root, even for a subfolder workspace.
  `features/git/references.ts` converts Git paths relative to `SessionInfo.cwd`, including Windows drive,
  UNC and verbatim paths. Paths containing control characters are refused, never silently changed.
- Single-line references end with a space and no newline. Zero-current-line hunks send a fenced copy,
  sanitized and capped at 16 KiB. The terminal strips C0 (except LF/TAB), DEL and C1 again before paste.
- `TerminalView` registers `{ ready, paste }` per session. `OutputStream.whenReady()` waits for attach
  and parsed replay, including queued reset frames. Disposal or failed attachment rejects waiters.
  Before pasting, the registry rechecks that the view and running session are still the same.
- The paste handle checks bracketed-paste mode at delivery time and refuses multiline input when it
  is off. It calls xterm's `paste` and awaits the resulting input IPC promise. No Enter is appended.
- All-four-Changes layouts refuse Send until room is made for a terminal. Errors use the app's error
  bar, so they remain visible if the originating view is closed while replay is pending.


## Network Git and cancellation (Phase 8e)

`Inner::git_busy` maps canonical work-tree paths to `RunningGit` (operation ID, workspace name and ID,
action label, path, cancellation flag). `GitBusy` releases it on every exit and emits both
`git-operations-changed` and `workspace-changed`. The flag follows the `Git` handle into the shared
runner. Cancellation and the 10-minute timeout both terminate the whole process tree and reap Git.

`fetch`, `pull`, and `push` use the same blocking-pool command boundary and busy guard as local writes.
Pull rechecks running agents under the lifecycle lock, then releases it before network work. Agent
starts and reads continue. Worktree removal still refuses while any action holds its guard.

`state/git.svelte.ts` subscribes before taking its initial snapshot and rejects late snapshots. The
Changes pane and the global action list share it. Cancel uses operation IDs to avoid affecting a
replacement operation. On close, the app reads the list again and the quit dialog lists both sessions
and Git actions. Backend shutdown cancels Git first and waits for the guards to be released, including
when the page itself is unavailable.

## Organizer MCP (D69)

```
Agent CLI ── MCP stdio ──> <app exe> organizer-mcp            (bridge.rs; env: endpoint + token)
                               │ platform::rpc: [hello{token}] [call{tool, arguments}] → [reply]
                               ▼
               organizer::protocol::serve → Registry.resolve(token) → Caller{agent, session}
                               ▼
               organizer::service::dispatch: scope from the caller's workspace, ID checks,
               limits → SessionManager (create_feature, create_worktree, create_agent_by +
               start_agent_with(prompt), read_output, deliver_prompt, stop) → events
```

- **Launch.** `start_agent` passes `organizer_mcp_enabled` to `create_for_agent`. With the runtime
  enabled (`SessionManager::enable_organizer` at startup) and a provider `organizer_setup`, the
  registry issues a token for (agent, session); the provider's arguments are prepended and the
  endpoint and token are added to the child's environment. Every launch first drops all
  `AGENT_ORGANIZER_MCP_*` variables. `SessionInfo.organizer` reports `active`, `unsupported` or
  `unavailable`; a toggle-off while running revokes the agent's tokens and shows `revoked`.
- **Revocation.** `stop`, `close`, the exit callback, a failed spawn, `remove_agent` and `shutdown`
  remove grants. Nothing is persisted, so an app restart invalidates every token.
- **Prompts.** Initial prompts go after `--` as the CLI's last argument. Follow-ups use
  `deliver_prompt`: bracketed paste + CR in one PTY write, only when `ActivityTracker` was put at
  the prompt by a provider event (`SessionStart` or turn complete) with nothing sent since.
- **UI.** Organizer mutations emit `tree-changed` (sidebar reload); new sessions arrive through
  `sessions-changed` as usual.
- **Turns (D70).** `Entry.turns` (`TurnLog`) is fed by `handle_hook` (provider events, any focus)
  and by the ticker's working/idle changes; `SessionInfo.turn` carries its summary. Final messages
  stay in the log (`turn_results`). `publish` bumps a generation counter and notifies a condvar, so
  `wait_for(timeout, predicate)` wakes on every session change; `wait_for_agent` and `stop_agent`
  use it.
- **Launch arguments (D71).** A batch file that can't take an argument is read as an npm shim and
  its target run directly; otherwise the initial prompt goes to a file under `organizer/prompts`.
