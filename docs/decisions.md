# Decisions

Short entries: decision, alternatives, reason. Newest at the bottom of each phase.

## Phase 1

### D1. Plain Svelte 5 + Vite, no SvelteKit
- **Alternatives:** SvelteKit with the static adapter; React.
- **Reason:** A single-window desktop app needs no routing or SSR. SvelteKit adds config and
  build modes that do nothing here.

### D2. npm as the package manager
- **Alternatives:** pnpm (installed on Windows only), yarn.
- **Reason:** Ships with Node on both WSL and Windows, so no extra setup in either environment.

### D3. One xterm.js instance; switching replays from the Rust ring buffer
- **Alternatives:** One live xterm.js instance per session, hidden when inactive.
- **Reason:** The Rust ring is the single source of truth (Spec §5) and is needed for webview
  reload anyway. Hidden sessions then cost the UI nothing, which matters for floods: a chatty
  background session never touches the webview. Cost: a switch re-parses up to 2 MiB in xterm.js
  (sub-second).

### D4. Ack-based flow control per attached view
- **Alternatives:** Fire-and-forget batching; blocking the PTY reader when the view lags.
- **Reason:** Without acks, xterm.js's write queue grows without bound during a flood. Blocking
  the reader would stall the process and risk the `ClosePseudoConsole` drain deadlock. Instead,
  each view has a cursor into the ring and at most 1 MiB in flight. A view that falls behind the
  ring gets a reset plus replay.

### D5. Binary frames over `Channel<InvokeResponseBody::Raw>`
- **Alternatives:** JSON `Vec<u8>` (number arrays), base64 strings, Tauri events.
- **Reason:** Raw bytes avoid JSON encoding of every byte. Tauri delivers large raw payloads via
  fetch, which is faster on WebView2. Frame header: kind (u8) + absolute offset (u64 LE).

### D6. Backend answers ConPTY's startup cursor query
- **Alternatives:** Let xterm.js answer it.
- **Reason:** portable-pty 0.9 creates the pseudoconsole with `PSEUDOCONSOLE_INHERIT_CURSOR`,
  which blocks until `ESC[6n` is answered. Sessions must start without a view attached (and
  during suppressed replay), so the backend replies `ESC[1;1R` to the first query and strips it.

### D7. Batch files (`.cmd`/`.bat`) launched via `cmd.exe /d /v:off /c %AO_LAUNCH%`
- **Alternatives:** Pass the `.cmd` straight to `CreateProcessW` (portable-pty's default);
  `cmd /s /c "<line>"`; parse npm shims and run `node` directly.
- **Reason:** portable-pty quotes arguments MSVC-style, and cmd.exe parses them with its own rules,
  so quoted paths and arguments break. `%AO_LAUNCH%` contains no spaces or quotes, so it passes
  through unchanged. cmd expands it once and parses the quoted line we built. Arguments containing
  `"`, CR, LF or NUL can't be passed safely to a batch file and are rejected with a clear error.
  `AO_LAUNCH` is visible in the child's environment; it holds only the command line.

### D8. Job Object assigned immediately after spawn; leftover descendants killed when the main process exits
- **Alternatives:** Spawn suspended (not possible through portable-pty); put the whole app in
  a job.
- **Reason:** Spec §5 asks for one job per session. The gap is a descendant created before
  assignment (microseconds, while the child is still loading). When the main process exits,
  remaining descendants are terminated, because the session owns everything it started.

### D9. Dedicated std threads for PTY I/O; Tauri's Tokio runtime for commands
- **Alternatives:** Tokio tasks with `spawn_blocking` for reads.
- **Reason:** portable-pty is blocking I/O. Four threads per session (reader, writer, waiter,
  flusher) are simple and isolate sessions from each other. Commands are `async` so they never
  run on the main (UI) thread.

### D10. Scrollback: 2 MiB per session, trimmed at line boundaries
- **Alternatives:** 1 MiB or 5 MiB; trimming at raw byte positions.
- **Reason:** 2 MiB is mid-range in the spec's 1–5 MB and replays quickly. Trimming advances to the
  next `\n` (within 4 KiB), so replay rarely starts inside an escape sequence or a UTF-8 character.

### D11. Quit confirmation: in-app modal driven by the frontend's `onCloseRequested`
- **Alternatives:** `tauri-plugin-dialog`; intercepting `CloseRequested` in Rust.
- **Reason:** Listing the sessions needs app state anyway, and a modal avoids a dependency. With
  the hook in the page, a broken or unloaded page can never trap the window open. Whatever path
  ends the app, `RunEvent::Exit` still stops every session.

### D12. Development: source in WSL, mirrored to Windows for build and test
- **Alternatives:** Run Windows cargo/npm directly on a `\\wsl$` path.
- **Reason:** Windows tools on UNC paths are slow and break file watching and some build scripts.
  `scripts/win.sh` rsyncs the source to `C:\Users\<user>\dev\spindle` and runs a command
  there.

### D13. Clear the inherited "ignore Ctrl+C" flag before spawning sessions
- **Alternatives:** Send Ctrl+C as a win32-input-mode key sequence; document it as a limitation.
- **Reason:** Found during testing. Windows keeps a per-process "ignore Ctrl+C" flag that child
  processes inherit. The app inherited it when launched through WSL interop, so every session
  ignored Ctrl+C regardless of encoding (`\x03` and win32-input-mode sequences both failed).
  `SetConsoleCtrlHandler(NULL, FALSE)` once before the first spawn fixed it. The app has no
  console in release builds, so nothing else changes. `ctrl_c_interrupts_the_foreground_process`
  is the regression test. It only catches the bug when the test runner itself inherited the flag,
  as it does when run from WSL.

### D14. A fresh xterm.js instance per attachment (refines D3)
- **Alternatives:** Reuse one instance and call `reset()` on switch.
- **Reason:** xterm.js can't discard writes already queued, so after a `reset()` the previous
  session's pending bytes would land in the new one. The view component is keyed by session ID.
  Resets *within* a session are written in-band as RIS (`ESC c`) so they stay ordered with data.

### D15. Terminal key handling: Ctrl+C copies when text is selected; Ctrl+V pastes
- **Alternatives:** Send every Ctrl+key to the process.
- **Reason:** Matches Windows Terminal. Ctrl+Shift+C/V also work. Without a selection, Ctrl+C is
  sent to the process as an interrupt.

### D16. `COLORTERM=truecolor` for every session (and `TERM=xterm-256color` on Unix)
- **Alternatives:** Leave the environment untouched.
- **Reason:** These describe the terminal (xterm.js), not the provider. Many CLIs check them to
  decide on color output.

### D17. Dependencies added in Phase 1
- Rust: `portable-pty`, `tauri`, `serde` (stack); `which` (PATH + PATHEXT resolution);
  `windows-sys` (Job Objects, console flag); `libc` (Unix process groups); `thiserror`;
  `tracing` + `tracing-subscriber`; `sysinfo` (dev only, process liveness in tests).
- Frontend: `@xterm/xterm`, `@xterm/addon-fit` (stack); `@xterm/addon-webgl` (renderer for heavy
  output, with DOM fallback); `@xterm/addon-unicode11` (wide-character widths closer to ConPTY's).
- `tauri` is pinned to `2.12` so the crate matches `@tauri-apps/api` 2.12 (Tauri warns on
  mismatched minors).

## Phase 2 (2026-10-31)

### D18. Stable agent/workspace records, separate from PTY sessions
- **Decision:** Rust owns serializable `Agent` and minimal `Workspace` records in memory. Agents
  reference workspace UUIDs; sessions reference agent UUIDs. Configuration includes extra args,
  environment overrides, last provider session ID, and notification preference. Provider executable
  overrides are separate app settings. Webview reload preserves all of these; app exit does not.
- **Alternatives:** Store config on sessions; persist immediately; store only a directory on each agent.
- **Reason:** Phase 3 can store these records without changing their identities or separating runtime
  data later. Canonical directory paths are reused without an exclusive-directory constraint.
  Workspace grouping/Git fields remain later work. `uuid` (already a transitive dependency) is now a
  direct dependency with v4 support for durable identities and Claude's required session UUIDs.

### D19. Explicit fresh launches; one live PTY per agent
- **Decision:** Create produces a stopped agent. Start new launches a fresh provider conversation;
  stopped/exited agents retain their terminal until a successful replacement start or removal.
  Serialize configuration mutations and starts, rejecting duplicate starts and removal of a live
  agent. Rename updates terminal titles too. Removing an agent never deletes its directory.
- **Alternatives:** Multiple live sessions per agent; implicitly stop when removing; auto-resume.
- **Reason:** Predictable lifecycle and no ambiguous stop target. Resume UI is Phase 3. Options that
  select prior sessions, background/remote operation, or another workspace are rejected with an
  explanation. Custom command remains available for other CLI modes.

### D20. Claude Code: assign a UUID at launch
- **Installed version inspected:** **2.1.316**, Windows native
  `C:\Users\cpamp\.local\bin\claude.exe`; `claude --version` and `claude --help`.
- **Decision:** Generate a new UUID and pass `--session-id <uuid>` on every fresh start. Record it on
  both the session and agent after successful process spawn. The provider also builds
  `--resume <uuid>` for Phase 3. Do not use `--continue` (shared-directory ambiguity).
- **Evidence:** Installed help documents both flags; the
  [official CLI reference](https://code.claude.com/docs/en/cli-reference) agrees.
- **Alternatives:** SessionStart hook; parsing terminal text; watching the newest transcript file.
- **Reason:** Assignment is deterministic even for simultaneous starts in one directory, with no
  output parsing or hook installation. An assigned ID is not proof of a saved conversation: the CLI
  may exit during onboarding or before persistence. UI labels this limitation. In-terminal commands
  that create/fork conversations are not tracked; this field is the last launch-known ID.

### D21. Codex: explicit foreground launch; no automatic ID capture in Phase 2
- **Installed version inspected:** **codex-cli 0.159.2**, Windows npm shim
  `C:\nvm4w\nodejs\codex.cmd`, also 0.159.2 in WSL. Inspected `--help`, `resume --help`,
  `exec --help`, and `features list` (the latter two in WSL).
- **Decision:** Launch `codex --no-daemon <extra args>` so the session's process tree owns the
  foreground CLI and its server rather than reusing the shared daemon. Fresh launches leave the
  provider session ID unset; the UI says automatic capture is unavailable. Build
  `codex --no-daemon resume <uuid> <extra args>` when an ID is supplied to the provider boundary.
- **Evidence:** Installed interactive help has no session-ID assignment flag or structured event
  output. `resume` accepts a UUID. JSON events belong to non-interactive `exec --json`, which would
  change this app into a harness. See [CLI reference](https://learn.chatgpt.com/docs/cli/reference).
  `features list` reports hooks stable and enabled. Official
  [hooks documentation](https://learn.chatgpt.com/docs/hooks) exposes `session_id` in SessionStart,
  but new/changed non-managed hooks are skipped until reviewed and trusted. Thus hooks are a possible
  future capture route, **not an absent CLI capability**, but are not an unconditional launch-ID
  channel under an unchanged user configuration. No hook-trust bypass is injected.
- **Alternatives:** Inject hooks now; parse `/status`/exit text; select the newest saved thread for
  the directory; isolate `CODEX_HOME`; use app-server protocol.
- **Reason:** No demonstrated automatic per-launch ID channel for the interactive TUI without
  additional integration/trust state. File-time/cwd matching is ambiguous with concurrent sessions;
  terminal parsing violates the spec; isolated homes change auth/config; app-server would require a
  harness. Defer the hook transport/trust integration to the attention phase and report the current
  limitation explicitly. Resume argument construction is tested; actual conversation resume remains
  unverified for both providers.

### D22. Reuse Phase 1 executable and process infrastructure
- **Decision:** Both providers resolve defaults or per-provider path overrides with the existing
  PATH/PATHEXT resolver and `.cmd` launch wrapper. An agent PATH override participates in lookup;
  other environment overrides are passed unchanged to the child. No shell command concatenation.
- **Alternatives:** npm-shim parsing; provider-specific process spawning.
- **Reason:** Keeps quoting, ConPTY, Job Objects, output, and stopping behavior in one place.
  Batch arguments containing literal double quotes/line breaks still receive the Phase 1 clear
  error; use the native executable override for such arguments.

## Phase 3 (2026-10-31)

### D23. SQLite through `rusqlite` (bundled), with a small `user_version` migration runner
- **Decision:** One `rusqlite` connection behind a mutex (`storage::Store`). SQLite is compiled in
  (`bundled`). Migrations are SQL files applied in order. Each migration runs in one transaction
  together with its `PRAGMA user_version` bump, so a failed migration leaves the previous schema
  intact. A database with a newer schema than the app understands is refused, not modified.
  Foreign keys on, WAL journal.
- **Alternatives:** `sqlx` (async, compile-time query checking needs a database or offline data at
  build time); `rusqlite_migration`/`refinery`; the system SQLite.
- **Reason:** Writes are few and small, so synchronous calls are simplest. Bundling avoids a SQLite DLL
  on Windows. The runner is about 20 lines and fully unit-tested, so a migration crate adds little.
  `rusqlite` 0.41 needs Rust 1.89, so `rust-version` moved from 1.85 to 1.89 (both test machines run 1.99).

### D24. Database location and startup failure
- **Decision:** `%APPDATA%\dev.spindle.app\spindle.sqlite3` (Tauri's app data
  folder), overridable with `SPINDLE_DATA_DIR` for test instances. If the database can't be
  opened, setup fails and the app exits with the error logged. It never falls back to an empty
  in-memory store.
- **Alternatives:** A folder next to the executable; an in-memory fallback.
- **Reason:** The per-user app data folder is the platform convention. A silent fallback would appear
  to lose all projects, and the user's next edits would then be lost too. Known gap: a release
  build has no console, so this failure is visible only in logs (see open questions in the phase report).

### D25. The store is the only copy of configuration; `missing` is derived on every read
- **Decision:** `SessionManager` owns the `Store` (saved configuration) and the in-memory session
  map (runtime). Configuration reads go to SQLite, with no cached copy. Sessions reference agents by
  ID and nothing runtime (PID, status, size) is stored. A lifecycle mutex serializes configuration
  changes with agent starts, so checks like "no agent in this workspace is running" hold until the write.
  Reconciliation (`hierarchy::reconcile`) runs at startup (logged) and on every tree read, and on
  window focus in the UI. A missing folder is flagged, never deleted, and starting an agent re-checks
  its folder.
- **Alternatives:** An in-memory cache with write-through; storing `missing` in the database.
- **Reason:** A single copy can't drift. A stored flag would go stale as soon as the user restored
  a folder. The data is tiny, so reading it is cheap.

### D26. Hierarchy rules not fixed by the spec
- **Workspace names:** workspaces have a user-editable name, because the tree needs a label. It
  defaults to the folder name, or `root` for the project root.
- **Root workspace:** a project has at most one `main` workspace. "New project" adds it by default
  (checkbox). Its path follows the project root and changes only through Edit project.
- **One workspace per folder per project** (unique index). The same folder may appear in different
  projects.
- **Deleting a feature ungroups** its workspaces (`ON DELETE SET NULL`) instead of deleting them.
- **Deleting a project or workspace** removes only database records (cascading to agents) and
  their finished terminals. It is refused while any affected agent is running. Spec §4 requires
  this for workspaces; it extends to projects because they contain workspaces. Changing a workspace
  folder or project root is also refused while affected agents run. Renames and regrouping are
  always allowed.
- **Agent edit:** name, executable (custom), arguments, environment and session ID are editable.
  Provider and workspace are fixed, because a stored session ID belongs to one provider and
  directory. Edits apply to the next start.
- **Alternatives:** Cascading feature deletes; implicit root workspaces; moving agents between workspaces.
- **Reason:** The least destructive choice everywhere. Nothing is created, moved or deleted on disk.

### D27. Resume
- **Installed versions re-checked:** Claude Code 2.1.316, codex-cli 0.159.2 (unchanged from
  Phase 2). `claude --help`: `--resume <session-id>` continues that session, and only
  `--fork-session` creates a new ID. `codex resume --help`: `[SESSION_ID]` is a UUID or name.
- **Decision:** `start_agent(id, "new" | "resume")`. Resume passes the stored ID through
  `Provider::resume_session`. The stored ID is unchanged after Resume, and New replaces it: a new
  UUID for Claude, cleared for Codex, because the new Codex conversation's ID is unknown. Session-ID
  support is part of the provider boundary (`SessionIdSupport`: `assigned` for Claude, `manual` for
  Codex, `unsupported` for custom commands) and the UI reads it through `list_providers`. Codex
  agents may have a user-entered session ID (UUID, validated) in Edit agent, which enables Resume.
  The UI states when a provider can't resume, or can't report its ID.
- **Alternatives:** `codex resume --last` (ambiguous with concurrent sessions in one directory,
  D21); hiding Resume for Codex entirely.
- **Reason:** Codex resumes by ID reliably, and only capture is missing. Manual entry makes that
  usable without parsing output or installing hooks. Where Codex displays the ID was not
  verified, so the UI doesn't claim a location.

### D28. Settings: JSON per section in a key/value table
- **Decision:** `settings(key, value)` rows `provider_paths` and `terminal`, each a JSON object
  deserialized with defaults. A missing or unreadable section falls back to defaults with a warning.
  Terminal font family and size (6–40) apply live to the open terminal and refit the PTY.
- **Alternatives:** One column per setting; a single JSON blob.
- **Reason:** Sections can gain fields (worktree location, notifications, theme) without migrations,
  and one bad value can't stop the app from starting.

### D29. Folders are typed, no native folder picker yet
- **Decision:** Project and workspace dialogs take a full folder path (pasting from Explorer works).
  It is validated as absolute and existing, then canonicalized.
- **Alternatives:** `tauri-plugin-dialog` for a Browse button.
- **Reason:** It adds a Rust crate, an npm package and a capability. Typed paths already cover the
  scope. Worth adding with the Phase 4 worktree dialogs if wanted.

### D30. UI state: agent selection and collapsed nodes in `localStorage`
- **Decision:** The sidebar selects agents, not sessions. The selected agent ID and collapsed tree
  nodes persist in `localStorage`, so they survive reloads and restarts (agent IDs are stable).
  Context menus open on right-click, the context-menu key, or a row's ⋯ button.
- **Alternatives:** Persisting UI state in SQLite; selecting sessions (Phase 1–2).
- **Reason:** These are per-window conveniences, and losing them is harmless. An agent is the
  stable thing a user returns to; its session comes and goes.

## Phase 4 (2026-10-31)

### D31. One argument-array Git boundary, with NUL-delimited porcelain
- **Decision:** `git/` owns every Git process invocation and parser. It runs `git` directly with
  argument arrays, suppresses console windows on Windows, removes inherited repository/index
  overrides, disables optional status locks and interactive credential prompts, and reports errors.
  Worktree lists use `--porcelain -z`; status uses `--porcelain=v2 --branch -z --untracked-files=all`.
  Local branches come from `for-each-ref`. No fetch or network operation is added (reversed by D46).
- **Alternatives:** A Git library; shell commands; parsing human-readable output.
- **Reason:** The spec requires the CLI. NUL records preserve spaces, tabs, newlines and Unicode
  paths, including both paths in a rename. Ahead/behind is local information from the upstream
  tracking ref. Non-UTF-8 paths produce an error instead of a potentially destructive lossy match.
  Git commands run on Tauri's blocking pool. Reads share the lifecycle lock with removals so
  a Windows status process cannot hold the target cwd open during app-initiated removal.
  No new dependencies.

### D32. Worktree creation/import and configurable destination
- **Decision:** The existing workspace dialog adds Create and Import modes, disabled for non-repos.
  Create accepts a new branch from the project's current HEAD or an existing local branch.
  Default destination is `<main-repo>.worktrees/branch-<slug>`; non-ASCII-alphanumeric characters
  other than `-` and `_` become `-`. The prefix avoids Windows device names. Settings can override
  the base directory; the dialog can override a single full destination. Existing destinations and
  slug collisions are refused. Branches are checked by `git check-ref-format --branch`, with
  option-like names, HEAD and checkout shorthand rejected first.
- **Alternatives:** Nested directories for slash branches; automatic numeric collision suffixes;
  native folder picker; remote branch checkout.
- **Reason:** Flat portable names work on Windows and never overwrite existing folders. Typed paths
  continue D29. Import validates membership in the selected repo, reuses no duplicate folder within
  that project, and supports detached linked worktrees. The main repo remains a root workspace.
  Worktree folder edits are refused; rename/regroup still work. If saving after Git creation fails,
  keep the files and tell the user to import them rather than attempt destructive rollback.

### D33. Separate forgetting a workspace from removing a worktree on disk
- **Decision:** Keep database-only deletion as **Forget workspace**. **Remove worktree from disk**
  reviews the live branch, HEAD and changed-file list, including ignored files. Removal rechecks
  that preview under the lifecycle lock shared with starts; a changed preview requires review again.
  Running/stopping sessions in that folder or its children block removal, including aliases in
  another project and legacy sessions. Main, bare and locked worktrees are refused. Missing trees
  are directed to explicit prune. Dirty removal requires a checkbox; only that consent permits
  `--force`. Ordinary Git checks still apply.
- **Alternatives:** One deletion action; trusting only the UI; excluding ignored files from review.
- **Reason:** Prevent unintended data loss and start/remove races. Git can delete ignored files even
  without `--force`, so ignored contents also need confirmation. Optional branch deletion uses
  `branch -d`; a separate unmerged-commits checkbox permits `-D`. If that optional step fails, report
  successful worktree removal with a warning that the branch was kept. Other saved aliases remain
  visible as missing. External programs are not locked by the app; they can still change files.

### D34. Git panel selection, refresh and explicit pruning
- **Decision:** Selecting a workspace shows its Git panel even when it has no agents. Selecting an
  agent shows its workspace's panel. Refresh on selection, window focus, tree mutations and the
  Refresh Git button; no timer. Late responses from an obsolete panel are discarded. Missing
  unlocked linked worktrees are offered for review from the panel and workspace dialog. Prune
  rechecks the reviewed missing paths and running sessions, then runs `worktree prune --expire now`
  only on submission. Saved records and branches stay intact; locked registrations are kept.
- **Alternatives:** Polling; automatically prune missing folders; automatically remove saved records.
- **Reason:** Matches Section 8 and keeps external deletion visible. Workspace selection is transient;
  the existing persisted agent selection remains unchanged. A `worktree_location` settings row uses
  D28's section mechanism, so no schema migration is needed.

## Phase 5 (2026-10-31)

### Findings: provider hook and notify mechanisms (installed CLIs)
- **Versions:** Claude Code **2.1.316** (`C:\Users\cpamp\.local\bin\claude.exe`), codex-cli **0.159.2**
  (`C:\nvm4w\nodejs\codex.cmd`; also 0.159.2 in WSL). Unchanged since Phase 3.
- **Claude Code.** `claude --help` lists `--settings <file-or-json>` ("load additional settings").
  [Hooks reference](https://code.claude.com/docs/en/hooks): `Notification` (input `message`, `title`,
  `notification_type`: `permission_prompt`, `idle_prompt`, `elicitation_dialog`, `agent_needs_input`,
  …) and `Stop` (turn finished; `last_assistant_message`, `stop_hook_active`). A command hook with
  `args` is spawned directly ("no shell involved"), and hooks inherit the CLI's environment.
  **Probed on Windows** (`claude -p --model haiku --settings <file>`, one short prompt): an exec-form
  `Stop` hook from `--settings` ran, received an argument containing spaces intact and the session
  environment, and got the documented JSON on stdin. `--bare`/`--safe-mode` and a `disableAllHooks`
  or `allowManagedHooksOnly` setting would disable these hooks.
- **Codex.** `codex -c key=value` overrides any config key for one invocation without reading or
  writing `~/.codex/config.toml`. The 0.159.2 binary still contains the legacy `notify` program
  (payload `agent-turn-complete` with `thread-id`, `turn-id`, `cwd`, `input-messages`,
  `last-assistant-message`). **Probed on Windows** (`codex exec -c "notify=['…node.exe','…log.js','arg']"`):
  the program ran with its own arguments, the session environment and the JSON as its last argument.
  `notify` reports turn completion only. Codex's newer `hooks` (with `PermissionRequest`) still require
  a trust step recorded in the user's config (D21), so they are not used.
- **Global config check:** the user has no Claude `hooks`, no `settings.local.json`, and no Codex
  `notify`/`[hooks]`, so per-session injection shadows nothing. After both probes,
  `~/.claude/settings.json`, `~/.codex/config.toml` and `config.toml.bak` hashed identically to the
  baseline. `~/.claude.json` changed, but only in keys Claude Code rewrites itself on every run
  (experiment caches, timestamps). That file is CLI state, not configuration the app edits.
- **OS notifications.** `tauri-plugin-notification` 2.4.0 (latest stable) shows desktop
  notifications through `notify-rust` and exposes no click callback on desktop. Spec §7 requires
  a click to focus the agent. `tauri-winrt-notification` 0.8.1 (the crate `notify-rust` uses on
  Windows) has `Toast::on_activated`. A throwaway probe showed a toast delivered to the Windows
  notification history. Clicking it was not automated (see D40).

### D35. Attention events: the app binary is the hook helper; one local IPC endpoint per app run
- **Decision:** `spindle attention-hook <claude|codex> [payload]` is handled in `main`
  before Tauri starts. It parses the provider payload into a small normalized event (pure,
  unit-tested functions). It sends one JSON line to the app, always exits 0, prints nothing, and
  gives up after ~2 s. The app listens on a named pipe `\\.\pipe\spindle-<pid>-<uuid>`
  (Unix: a socket in the temp folder), one listener thread, one short thread per connection, 64 KiB
  message cap. Each session gets `SPINDLE_ENDPOINT` and `SPINDLE_SESSION` in its
  environment. Hooks inherit them, so the hook command itself is identical for every session. Events
  for unknown, exited or agent-less sessions are dropped.
- **Alternatives:** A separate helper executable; loopback TCP; parsing provider payloads in the app;
  passing the agent ID on the hook command line.
- **Reason:** One binary means helper and app always agree on the protocol, and no extra file has
  to be shipped. A named pipe needs no port and no firewall rule. Its default ACL lets only the owner
  write, and the random name keeps instances apart. The app session ID (not the agent ID) means a
  late event from a previous run of the same agent can't mark the new one.

### D36. Per-session provider configuration; nothing global is written
- **Claude Code:** prepend `--settings <file>`. The file is written once per app start to the
  data folder (`attention/claude-hooks.json`) with exec-form hooks for `Notification` (all types)
  and `Stop` that run `<app exe> attention-hook claude`. A file path, not inline JSON, because
  `claude.cmd` shims can't receive `"` (D7). Claude merges these hooks with the user's own.
- **Codex:** prepend `-c notify=['<app exe>','attention-hook','codex']` (TOML literal strings, so no
  `"`; a `'` in the exe path makes the app skip `notify` and log it). It goes before `resume` so it
  applies to resumed sessions too. A user-configured `notify` would be replaced for app sessions
  only; this user has none.
- **Alternatives:** Edit `~/.claude/settings.json` / `config.toml`; a project `.claude/settings.local.json`
  in the workspace; Codex `hooks` (needs trust state in global config); isolated `CODEX_HOME`.
- **Reason:** Session-scoped, nothing on disk outside the app's data folder, nothing to undo. Workspace
  files would show up in the user's Git status. Known gaps: an extra `--settings` in the agent's own
  arguments wins over the app's (Claude keeps one value), and `--bare`/`--safe-mode` skip hooks.
  Those sessions fall back to D38.

### D37. Attention is an overlay on running sessions, with a strength
- **Decision:** `SessionInfo.attention: { reason, strength, message, sinceMs } | null`. Reasons:
  `permission` (Claude `permission_prompt`), `input` (other Claude notifications such as
  `idle_prompt` or elicitation), `turn_complete` (Claude `Stop`, Codex `agent-turn-complete`),
  `bell`, `quiet`. Strength is `hook` for the first three, `fallback` for the last two. The UI shows
  `needs_attention` for a running session with attention set. Transitions:
  - an event for the **focused** agent (app window focused and the agent selected) is ignored;
  - otherwise it sets attention when there is none, or replaces it when at least as strong
    (`hook` beats `fallback`; a fallback never replaces a hook);
  - focusing the agent clears it, and so does leaving `running` (stopping/exited).
- **Alternatives:** A fourth `SessionStatus` variant; per-agent attention stored in SQLite.
- **Reason:** Stop/exit already have their own states; an overlay can't conflict with them, and it
  disappears with the session (attention is runtime state, never saved).

### D38. Fallback signals: BEL and quiet-after-activity, weaker than hooks
- **Decision:** The PTY reader passes output to an observer. A small escape-sequence state machine
  counts `BEL` only outside OSC/DCS/APC/PM/SOS strings, where `BEL` is a terminator, not a bell.
  **Quiet:** while an agent is not focused, at least 4 KiB of output followed by N seconds without
  output (setting, default 20 s, 0 disables) raises `quiet` once; the counter resets on focus and on
  firing. Bytes are counted, never inspected for text. Both are shown with a hollow badge and
  "possibly" wording.
- **Alternatives:** Parse provider prompts from screen text (forbidden by the spec); count output
  produced while focused.
- **Reason:** Spec §7. Counting only unfocused output avoids flagging a session just because the
  user typed into it and switched away. Quiet covers Codex approval prompts, which `notify` does not
  report.

### D39. OS notifications: when, debounce and toggles
- **Decision:** A notification is sent when a session enters attention, or when attention moves from
  `fallback` to `hook`, and only if: the agent isn't focused; notifications are enabled globally;
  the agent's `notificationsEnabled` is on; and that agent hasn't been notified in the last 10 s.
  Badges are always shown. Settings gain a `notifications` section
  (`enabled`, `bell`, `quietSeconds`); the agent dialog edits the existing per-agent flag.
  The frontend reports focus (`set_attention_focus`: window focused + selected agent) on selection
  change and window focus/blur.
- **Alternatives:** Deciding in the frontend; disabling detection along with notifications.
- **Reason:** The backend has the session state, the focus and the timers in one place. Disabling
  notifications shouldn't hide badges.

### D40. Windows toasts through `tauri-winrt-notification`, not `tauri-plugin-notification` (spec deviation)
- **Decision:** On Windows, show toasts with `tauri-winrt-notification` 0.8 and handle
  `on_activated`. A click restores and focuses the main window and emits `attention-activate`
  (agent ID); the frontend selects that agent, which clears its attention. Like the plugin, dev builds
  (exe under `target\debug|release`) use PowerShell's AppUserModelID; others use the bundle
  identifier. Other platforms show no OS notification yet (badges only; Spec §12). SPEC §3 updated.
- **Alternatives:** `tauri-plugin-notification` (no desktop click handling); a COM activator plus a
  registered AUMID (installer work, global registration).
- **Reason:** Spec §7 requires that clicking focuses the agent, and the plugin can't report clicks
  on desktop. This is the crate the plugin already uses underneath. Limitations: the in-process
  `Activated` event needs the app running. Clicking a toast later from Notification Center routes
  through the AUMID: in dev that is PowerShell, and in an installed build the app relaunches
  (unverified).

## Phase 6 (2026-10-31)

### D41. Split view: one ordered list of panes; the focused pane is the selection
- **Decision:** The main area holds 1–4 panes, arranged side by side (`columns`), stacked (`rows`)
  or 2×2 (`grid`, four panes only). The toolbar offers six presets (1; 2 and 3 side by side or
  stacked; 2×2). Panes have equal sizes. Each pane shows one agent or is empty. The **focused
  pane's agent is "the selected agent"**: sidebar clicks put an agent into the focused pane, and
  attention focus (D37/D39) is reported for that agent only. An agent can be in one pane at a
  time: selecting an agent that another pane already shows focuses that pane instead. Closing
  a pane never stops its agent. The layout (arrangement, pane contents, focused pane, last split
  for the toggle) is saved in `localStorage` as `pane-layout`. The Phase 3 `selected-agent` key
  only seeds the first layout. Panes whose agent is deleted become empty.
- **Alternatives:** Resizable splitters; a binary split tree (any nesting); the same agent in two
  panes; saving the layout in SQLite.
- **Reason:** Spec §9 asks for 2–4 panes, horizontal or vertical, remembered. A flat list with
  presets covers that with far less state than a split tree. One view per session matters because
  a PTY has one size: two panes of different sizes would fight over it. The layout is a per-window
  convenience like the selection and collapsed nodes (D30), so it lives in the same place. Panes are
  keyed by a stable ID, so opening or closing one pane doesn't re-attach the others. Splitter dragging
  is a known gap (report). **Superseded in part by D62:** panes now form a split tree, with no presets.

### D42. Keyboard shortcuts: only chords a terminal gets nothing distinct from
- **Decision:** One capture-phase `keydown` listener on the window handles a fixed set of chords
  everywhere, including while a terminal has focus. Every other key goes to the terminal:
  | Keys | Action |
  |---|---|
  | Ctrl+1 … Ctrl+9 | Show the Nth agent in sidebar order (collapsed nodes included; the tree expands to it) |
  | Ctrl+Tab / Ctrl+Shift+Tab | Next / previous agent |
  | Ctrl+Shift+] / [ | Next / previous pane |
  | Ctrl+Shift+S | Toggle split (single ↔ last split) |
  | Ctrl+Shift+N | New agent in the selected workspace or the focused agent's workspace |
  | Ctrl+Shift+E | Move focus to the sidebar |
  | Ctrl+Shift+/ | Shortcut list (also the `?` toolbar button) |
  Digits and letters are matched by physical key (`KeyboardEvent.code`), so the chords stay in place
  on other layouts. Modal dialogs, context menus and the quit dialog disable them.
- **How "terminal keystrokes win" is met:** checked against xterm.js 6's key encoder
  (`Keyboard.ts`). For Ctrl+1, Ctrl+9, Ctrl+Shift+letter, Ctrl+Shift+[ ] / it sends **nothing**.
  For Ctrl+3…8 it sends ESC, FS, GS, RS, US, DEL, and Ctrl+Tab sends HT. Those bytes come from Esc,
  Ctrl+\, Ctrl+], Ctrl+^, Ctrl+_, Backspace and Tab, which stay with the terminal. So no input
  that only one of these chords could produce is lost. Ctrl+C/V/letters, Ctrl+\ (SIGQUIT), Alt
  chords and function keys are never taken.
- **Alternatives:** App shortcuts only while no terminal is focused (the literal reading). A
  terminal is focused almost all the time, so Ctrl+1..9 would almost never work, and the user
  would need the mouse to leave it. Windows Terminal-style Ctrl+Alt+digits conflict with AltGr on
  European layouts.
- **Reason:** Spec §9 names Ctrl+1..9 and Ctrl+Tab as examples. This keeps them useful without
  taking anything from the process. It matches D15 (Ctrl+Shift+C/V already belong to the app).

### D43. Theme setting: dark (default) and light
- **Decision:** Settings gain an `appearance` section (`theme`: `dark` | `light`, default dark).
  It is stored as a D28 JSON section, so no migration is needed. An unknown value falls back to dark.
  The page sets `data-theme` on the root element; CSS variables and the xterm.js palette both
  switch live.
- **Alternatives:** Follow the OS theme; dark only.
- **Reason:** Spec §9 lists theme (dark default) under Settings, and no earlier phase delivered it.
  Following the OS can be added later as a third value.

### D44. Error-handling pass
- **Decision:**
  - One **error bar** at the top of the main area shows the last failed action, load failures and
    quit failures, with a Dismiss button. It replaces the per-panel error text, which would have
    repeated in every split pane.
  - No more empty `catch` blocks for user-visible effects. Failed terminal input or resize, and
    clipboard copy failures, show a dismissible line in that terminal. Attention-focus and
    focus-refresh failures go to the error bar. A window `unhandledrejection`/`error` handler sends
    anything missed to the error bar. Three swallowed failures remain, each commented: detaching a
    view from a session that is already gone, an ack to a closed session, and WebGL being unavailable.
  - **Startup:** a setup failure (e.g. an unreadable or newer-schema database, D24) used to `panic`
    via `.expect` and was only visible in logs. It now shows a native error box with the message
    and database path (Windows: `MessageBoxW`; elsewhere stderr) and exits with code 1.
    `windows-sys` gains the `Win32_UI_WindowsAndMessaging` feature for it.
  - A panic hook logs any panic (thread or command) through `tracing` with its location.
- **Audit:** no `unwrap`/`expect`/indexing on command paths outside tests (searched). Locks recover
  from poisoning. Resize sizes are clamped, scrollback reads are clamped, unknown session and agent
  IDs return errors, and Git status field indexing is length-checked first.
- **Reason:** Phase 6 scope: every command failure gives a readable message, with no silent
  failures and no panics reachable from the UI.

### D45. Native folder picker for folder fields
- **Decision:** Folder fields (project root, existing-folder workspace, worktree base folder in
  Settings) get a **Browse…** button that opens the OS folder picker through
  `tauri-plugin-dialog` (`dialog:allow-open` only). The text field stays editable so paths can
  still be typed or pasted. The worktree *destination* stays text-only: it must name a folder
  that does not exist yet, which a folder picker cannot choose.
- **Alternatives:** An HTML `<input type="file" webkitdirectory>` gives no real path in a
  webview. A custom Rust command around `rfd` would duplicate what the official plugin does.
- **Reason:** Typing full paths was error-prone; the official plugin is small and permission-scoped.

## Phase 8 plan (2026-11-01)

### D46. Reverse the Git scope limit: review changes and basic Git actions, before Phase 7
- **Decision:** Spec §8 no longer rules out commit, push and diff viewers, and D31's "no network
  operation" no longer holds. In scope: viewing changes (uncommitted only, since D50), stage,
  unstage, commit, checkout, new branch, fetch, `pull --ff-only`, push, and sending a file and line
  reference to a running agent's prompt. Phase 8 ships before Phase 7. Phase 7 gains a phone layout,
  and Git write commands start as desktop-only there. Design: `docs/phase8-plan.md`. Dependencies and
  implementation decisions are recorded here as each sub-phase lands.
- **Alternatives:** Per-agent diffs from working-tree snapshots, dropped to keep to what Git already
  knows. In-app editing, language servers and discard, all considered and left out. Leaving Git to the
  agents and terminals, which leaves no way to review what they did.
- **Reason:** Reviewing and landing agents' work is part of organizing them, and doing it requires
  leaving the app today. Merging, rebasing and resolving conflicts stay with the CLIs and terminals
  (Spec §1).

## Phase 8a (2026-11-01)

### D47. Git output view: how the plan's rules landed
- **Decision:** `git/changes.rs` holds scopes, `changes` and `file_patch`, and stays inside the one
  Git process boundary. Beyond what `docs/phase8-plan.md` states:
  - `workspace_changes` also returns the branch, upstream, ahead/behind, the main branch and the
    reason the branch scope is unavailable, so one call draws the pane. A non-repository is `None`.
    The pane falls back to `uncommitted` if the branch scope stops being available.
  - `file_patch` works out by itself whether a path is untracked: plain diff first, then
    `ls-files --others --exclude-standard`, then `--no-index`. So the frontend can't use it to read
    ignored files or anything under `.git`, whatever path it sends.
  - `--no-index` exit 1 doesn't always mean "differences": an unreadable path also exits 1, with only
    stderr. A nested repository (`? name/`) makes `--no-index` fail, so it gets an empty patch.
  - `git rm --cached` makes one path both deleted and untracked. It's listed once, as the deletion.
  - A conflict shows as `U` from `git status`, because `diff <rev>` reports it as `M`.
  - Patches add `-c core.quotepath=off`. Without it, Unicode paths in headers are octal-escaped.
    Headers are display text only (the plan's lossy-decoding rule).
  - A symlink as the last path component is allowed, since Git shows its target as text. A symlinked
    folder earlier in the path must stay inside the repo.
  - `Layout.lastAgentPane` (per-run, not saved) is how `showAgent` finds "the most recent agent or
    empty pane" while Changes has focus. After a restart it falls back to the first such pane.
  - `refreshWorkspace` refreshes every view of a workspace, so the Git panel and a Changes pane can't
    disagree after one's Refresh. 8c's "refresh after each Git action" should use it too.
  - `workspace-changed` is coalesced in the frontend (250 ms, per watcher), not the backend. One
    Changes pane per workspace makes that per workspace.
- **Alternatives:** A separate `scope_info` command, which adds a round trip for no benefit. Passing
  an "untracked" flag from the frontend, which would make the check depend on what the frontend says.
  Coalescing in the backend, which would delay Phase 7's fan-out for every client's sake.
- **Reason:** Each comes from a test in throwaway repos or from running the pane; see
  `docs/phase8a-report.md`. No new dependencies.
- **Superseded:** D50 removed the branch scope, and with it this decision's scope and main-branch rules.

## Phase 8b (2026-11-01)

### D48. Highlighted diffs: the CodeMirror dependency and how the plan's rules landed
- **Decision:** Add CodeMirror 6 as the plan decided: `@codemirror/merge`, `state`, `view` and
  `language`, `@lezer/highlight`, language packs for JavaScript/TypeScript, Rust, Python, HTML, CSS,
  JSON, Markdown, Go, C/C++, YAML and XML, and `@codemirror/legacy-modes` for C# and TOML, which have
  no first-party pack. `.config` and `.csproj` files use XML. `.svelte`, `.aspx`, `.ascx`, `.master`,
  `.cshtml` and `.razor` use HTML, which colours their markup but leaves embedded C# plain, because no
  pack exists. Not the `codemirror` meta-package, whose `basicSetup` brings editing features
  a read-only view doesn't use. Beyond what `docs/phase8-plan.md` states:
  - **CodeMirror draws; Git decides what changed.** This reverses the plan's "highlighting from
    CodeMirror's own diff". `file_sides` also returns the hunks from `git diff -U0`, and `hunks.ts`
    gives them to the merge view through `diffConfig.override`. Marking the changed words inside a
    small hunk (up to 2 KB a side) still uses the library's `diff`, and stops after 100 ms, after which
    the remaining hunks mark whole lines. Marking whole lines is the same result Git reports, so the
    view and the counts in the list agree.
    The library's diff was too slow to keep. It runs on the UI thread, so it would stall every
    terminal, and the plan's 1 MiB limit doesn't bound it, because the cost grows with the square of
    what changed. Measuring `Chunk.build` in Node, against the same call with Git's hunks:

    | Change | Library's diff | Git's hunks |
    |---|---|---|
    | 1 line edited, 915 KB file | 9 ms | not measured |
    | 100 lines edited, 915 KB file | 270–450 ms | not measured |
    | 1,000 lines edited, 3,000-line file | 18 s | 13–83 ms |
    | 2,143 lines edited, 915 KB file | 76 s | 29–112 ms |
    | 7,500 lines edited, 915 KB file | Over 7 s, and every line marked | 55 ms to 1.1 s |
    | 24 KB replaced by different text, in one place | 13.6 s | 3 ms |
    | 1 MiB of identical lines, 100 small edits | 14.6 s | 100 ms |

    Each range for Git's hunks is whole-line marking to word marking with no time limit. Its options
    can't bound it: `scanLimit: 20000` took 211 s on a case that takes 18 s without it, `timeout` took
    73 s with a 2 s limit, and with `timeout` the identical-lines case ran past 60 s. Its default
    `scanLimit: 500` marks scattered edits in a big file as one replaced block.
    In the browser, drawing the result stayed quick: the longest UI task was 283 ms across 75, 2,143
    and 19,000 hunks, identical lines and a full rewrite, in Unified and Split (figures in
    `docs/phase8b-report.md`).
  - **Three cases hunks couldn't serve fall back to Git output.** More than 20,000 hunks
    (`HUNK_LIMIT`); a lone CR, which CodeMirror counts as a line break and Git doesn't; and a file Git
    won't show as text, such as one marked `-diff`, which has no hunks. A hunk outside the text, if
    the file changes mid-read, also falls back, until the next refresh.
  - **The hunk call turns off what would shift its lines:** `--no-textconv` and
    `--inter-hunk-context=0`, and `-U0` overrides `diff.context`. It takes both paths only for a rename
    Git itself reports, since a stale old name would add a deletion's hunks to this file.
  - **`file_sides` uses `diff --raw -z` first**, in place of the plan's `name-status` and a tree
    lookup. One record gives the modes (symlink, submodule), the old name of a rename, and whether Git
    reports a change at all. The plan's "reads the file on disk" would otherwise let any path through,
    so as in D47 the frontend can't use it to read ignored files or anything under `.git`. A path
    `git rm --cached` left on disk has no current side, matching the patch.
  - **Text that wouldn't show as changed falls back.** A change to only the name, the mode or the line
    endings would look empty, because CodeMirror splits on any line ending. The comparison normalizes
    line endings first, so Git output explains these. When other text changed too, lines whose only
    change is their ending are still marked, as Git counts them.
  - **Split needs 900 px, not 600.** With the file list beside it, a 600 px pane leaves each side about
    175 px of code. A saved Split shows as that pane's default in a smaller pane and returns when
    there's room.
  - **The saved view is one value** (`localStorage` `diff-mode`), shared by all panes on `UiStore`. No
    entry until the user chooses, so the default keeps following width.
  - **A rebuild keeps the top line, not the pixel offset,** because the new view only estimates the
    height of lines it hasn't drawn; that was about 5 lines off. Identical text keeps the same view.
  - **Syntax colours are CSS variables set from `terminalTheme`,** so a theme change restyles an open
    view without a rebuild. The collapsed-lines marks are removed: their `⦚` draws as an empty box in
    fonts without it.
  - **A language that fails to load shows plain text,** with no notice. The diff still reads correctly.
- **Bundle, from `npm run build` (`vite` 8.3.5):**

  | Chunk | Minified | Gzipped | Loaded |
  |---|---|---|---|
  | Main app (611.6 KB and 168.6 KB before this change) | 616.3 KB | 170.4 KB | At startup |
  | `DiffView`: CodeMirror core and the diff view | 301.8 KB | 98.7 KB | When a pane first needs it |
  | Language chunks, 15 in all, shared code included | 533.2 KB | 203.6 KB | Per file type |
  | All of the above | 1,451.3 KB | 472.6 KB | |

- **Alternatives:** Monaco, ruled out by the plan on size and mobile support. Git output alone, which
  loses syntax colours, Split and expanding context. The library's diff behind a 16 KB limit on
  `diff -U0`, built first: it still froze for 1.5 s, sent large agent edits to Git output, and missed
  identical lines. A Web Worker, which adds a bundle and solves less. Drawing the changes ourselves,
  which `override` makes unnecessary.
- **Reason:** Git has already worked out the changes, in milliseconds. Asking it avoids the cost and
  the disagreement, and keeps everything the library gives us for drawing them.
- **Known limit:** Deleted blocks over 3,000 characters have no syntax colours (the library's default),
  so a full rewrite shows its old side in plain text.

## Phase 8c (2026-11-02)

### D49. Local Git actions: how the plan's rules landed
- **Decision:** `git/actions.rs` holds `stage`, `unstage`, `commit`, `switch_branch`, `create_branch` and
  their runner, inside the one Git process boundary. Beyond what `docs/phase8-plan.md` states:
  - **Unstage is `reset -q -- <paths>`,** not `restore --staged` with `rm --cached` for no commits.
    `rm --cached` refuses a staged file that was edited since, and `restore --staged` fails on a name
    that neither side has, which a stale list can send. `reset` handles all of them. It runs no hooks.
  - **Stage leaves out a name in neither the index nor the folder.** After `git mv`, naming the old
    path makes `git add` fail with nothing staged, and the frontend sends both names of a rename.
  - **Every write takes the long-running path, not just the plan's list.** `switch -c` runs
    `post-checkout`, and `add` can run a slow `clean` filter. Under the lifecycle lock, either would
    block agent starts, with no timeout. So stage, unstage and new branch also refuse while another
    action runs, which the plan didn't ask for. The pane queues its own clicks, so quick clicks work.
  - **The busy guard is keyed by the canonical work tree, not the workspace.** A subfolder workspace or
    an alias under another project shares a work tree, and with it the risk.
  - **The runner waits for the child, not its pipes.** A process a hook leaves running holds them open,
    and `Command::output` would hang with it. Output gets 1 s more after exit. It keeps the last 16 KiB
    of each stream, because a hook's reason is usually at the end.
  - **`ProcessTree::release` after a normal exit.** Otherwise the job's kill-on-close or the Unix drop
    would kill what a hook deliberately left running, such as a daemon, which a terminal wouldn't.
  - **Hooks get the user's `LC_ALL`.** They're the user's programs, and nothing parses this output, so
    Git's own messages can also be translated here.
  - **The running-agent check is a result, not an error:** `GuardedAction::AgentsRunning { agents }`.
    Commands return errors as plain text, so a "specific error" would mean matching on words. The check
    covers the whole work tree, since a switch changes files in all of it. 8e's `pull` should reuse this.
  - **`workspace_branches` is an added read,** so the backend can compare paths with `same_path` and
    name the workspace holding a branch. `workspace_changes` gains `stagedFiles` and `conflicts`, taken
    from all of `git status`, because `files` can be cut off.
  - **Commit stays enabled with nothing staged,** beside a "Nothing staged" hint. A list that's stale
    after a `git add` in a terminal mustn't block a commit, and Git's reason is readable.
  - **A conflicted file's checkbox is disabled,** because staging marks it resolved whatever it contains.
  - **A refresh started before a queued action finishes is discarded,** or it would undo a box just
    clicked. The refresh after the queue drains shows the result.
- **Alternatives:** The plan's two unstage commands, which the probes above ruled out. Keying the guard by
  workspace ID, which lets two workspaces in one work tree run together. Cancel in 8c: the plan puts it
  in 8e, so a hung hook holds its work tree for up to 10 minutes until then.
- **Reason:** Each comes from a probe in a throwaway repo or from running the release app; see
  `docs/phase8c-report.md`. No new dependencies.
- **Known limit:** on Windows, a child's own children started before `AssignProcessToJobObject` stay
  outside the job. The assignment comes straight after the spawn, and the tree-kill test passes on Windows,
  but `std::process` can't start a child suspended to rule the race out.

### D50. Remove the branch scope: Changes only compares against `HEAD`
- **Decision:** Changes shows uncommitted work and nothing else. The `Scope` type, the `scope` argument of
  `workspace_changes`, `file_patch` and `file_sides`, `mainBranch`, `branchUnavailable` and the switch in the
  pane are all gone. With no commits yet, the base is still the empty tree. This narrows D46 and Spec §8.
- **Alternatives:** Comparing against `origin/HEAD` with today's rule as a fallback, as 8a's report
  suggested. It would fix the case where the main worktree is on a feature branch, but it keeps a feature
  that isn't wanted.
- **Reason:** The user's decision: only the current changes matter, not what's already committed. It also
  removes the problem of what a branch should compare against, which 8c's checkout made more likely.

### D51. Signals during a session's startup wait for its registration
- **Decision:** `Inner::starting` holds attention signals for a session between its spawn and its entry
  being registered, and `create` replays them afterwards. Before this, `Inner::raise` dropped them.
- **Alternatives:** Holding the `sessions` lock across the spawn, which would stall every session listing
  for as long as a spawn takes. Blocking the PTY reader until registration, which covers bells but not hook
  events, and needs a way out when a spawn fails.
- **Reason:** A process can ring a bell the moment it spawns. `tests/attention.rs` failed in 12 of 20 runs
  on Linux before this and in 0 of 20 after it, on the same code otherwise.

## Phase 8d (2026-11-02)

### D52. Send references through the mounted terminal after replay
- **Decision:** Send uses plain relative paths and current line ranges, with a trailing space and no
  submission. Deleted-only hunks use sanitized fenced text, capped at 16 KiB. Live targets are running
  (not stopping) sessions of agents in the selected workspace. Multiple targets use the existing menu.
  The whole-file action is available in both views, including for files with no text preview.
- **Delivery:** Register a `{ ready, paste }` handle per mounted session. Wait for attachment and replay
  parsing, recheck the session identity and running state, then use xterm's `paste`. Refuse multiline
  input without bracketed paste, strip C0 except LF/TAB plus DEL/C1, and report failed input delivery.
  Pending requests fail when their terminal closes or attachment fails, rather than moving to a new
  session. Send refuses when all four panes show Changes, preserving every Changes pane.
- **Backend addition:** `workspace_changes` gains `repoRoot`, the absolute work-tree root. The plan's
  "frontend-only" action couldn't resolve repo-relative paths from a subfolder workspace with the old
  response. Path conversion uses the session's actual startup `cwd`, not a possibly edited workspace.
- **Alternatives:** Writing straight to the PTY would bypass xterm's bracketed paste mode. Treating the
  workspace path as the repo root sends incorrect paths from subfolders. Provider mentions remain out
  of scope; nothing depends on CLI-specific syntax.
- **Limit:** A custom shell can change directory after launch. The app doesn't track that; references
  remain relative to the recorded session folder. Remote Take control checks belong to Phase 7.


## Phase 8e (2026-11-02)

### D53. Network Git shares the cancellable local-action lifecycle
- **Decision:** Add fetch, fast-forward-only pull, and push. Pull uses the existing running-agent
  confirmation and requires an upstream. Push refuses detached HEAD; without an upstream it picks
  `origin`, otherwise the sole remote, and runs `push -u <remote> HEAD`. Ambiguity is a readable refusal.
- **Configuration:** Pull explicitly disables rebase and both merge/rebase auto-stash settings, so
  user configuration cannot silently change the UI's fast-forward-only contract. `core.sshCommand`
  and credential helpers stay intact; `GIT_TERMINAL_PROMPT=0` remains. Network failures retain Git's
  reason and suggest one terminal run if authentication or SSH confirmation is needed.
- **Cancellation:** The busy map now holds operation metadata and a cancellation flag. Every local
  and network write uses it. The runner checks cancellation every 20 ms and kills/reaps its process
  tree before releasing the guard. Cancel takes a unique operation ID, not a workspace ID: a delayed
  click must never cancel the next operation. Cancellation is not rollback.
- **Lifecycle:** `git-operations-changed` invalidates a runtime frontend snapshot; no polling. A global
  list keeps cancellation available after closing a pane. Completion emits `workspace-changed` even
  after an error. Quit reads the backend list and names running Git actions alongside sessions;
  shutdown refuses new Git writes, cancels active ones and waits for cleanup before exiting.
- **Verification and limits:** See `docs/phase8e-report.md`. The existing Windows spawn-to-job assignment
  race from D49 remains. Actual Credential Manager windows and passphrase/unknown-host dialogs require
  a manual Windows desktop check; simulated helper and SSH waits are automated.

## Review view (2026-11-02)

### D54. Reviews get their own view, with a rail and an optional docked agent
- **Decision:** Remove the bottom Git panel and Changes panes in the grid. A review covers the pane area
  and shows a rail of the project's workspaces (by agent or branch), the Changes pane, and optionally one
  of the workspace's agents beside it. It opens from an agent's **Review** button, a workspace's menu or
  Ctrl+Shift+G. This supersedes the plan's "Changes opens in a pane" and D52's refusal when all panes
  show Changes.
- **Details:**
  - The grid stays mounted but hidden, so leaving a review doesn't re-attach every terminal. A docked
    agent's terminal unmounts from the grid and mounts in the review, keeping one view per session.
  - Only the docked agent counts as looked at, so hidden agents can still raise attention.
  - Send docks its target, replacing any other docked agent.
  - The rail is one row per workspace, since Git state belongs to the workspace. The branch view lists
    only checked-out branches, because Changes shows uncommitted work (D50).
  - `ChangesPane` pins its workspace ID when created. Rail switches re-create it, and a queued commit
    reading the live prop could otherwise run in the newly selected repo. Commit drafts are kept per
    workspace for the same reason.
  - The rail covers the reviewed project only, to bound the Git status calls. Clicking a workspace in
    the sidebar moves the review to it, including across projects.
- **Alternatives:** An OS window, which needs state synced across webviews, Send across windows and a
  fallback for remote browsers; declined by the user. Keeping Changes panes too, which leaves two ways
  to review and the layout rules that came with them.
- **Reason:** The panel was too cramped and a pane in a split too narrow for diffs. The user still wants
  an agent beside the changes on request.

### D55. Thin tab strip, workspaces only, and no branch UI
- **Decision:** A thin strip at the far left switches between Agents and Git. The Git tab replaces the
  project tree with a project dropdown and a list of that project's workspaces, and the pane area with
  the review. The rail, its Agent/Branch switch and the branch dropdown are gone. Fetch, Pull and Push
  sit on the selected workspace's row. **Review** on an agent and **Review changes** on a workspace open
  the tab on that workspace. The strip and Ctrl+Shift+G return to where the tab was left. This
  supersedes the rail and sidebar-click details in D54.
- **Details:**
  - A row's dot shows whether any of its agents is running, and its tooltip names them.
  - Network buttons still run through the Changes pane's queue, so they can't overlap staging or a
    commit. Their prompts and errors show above the changes.
  - Switching and creating branches is removed from the frontend only. `switch_branch`, `create_branch`
    and `workspace_branches` stay in the backend unused, with their tests, in case this returns.
- **Alternatives:** A Branches list, where a stray click could check out a branch under a running
  agent, and which fits a workspace-centred app poorly. Workspaces from every project, which costs a
  Git status per workspace on each refresh.
- **Reason:** The user's decision: review is per workspace and scoped by project.

### D56. The Git tab uses the agents' tree, with Fetch on the project
- **Decision:** The Git sidebar is the same collapsible Project → (Feature) → Workspace tree as the Agents
  tab, sharing its collapsed state. Selecting a workspace loads its changes. The project dropdown is gone.
  Fetch, Pull and Push are small icon buttons: Fetch on the project row, Pull and Push on the selected
  workspace. This supersedes D55's dropdown, button placement and project scoping.
- **Details:**
  - Only expanded projects read Git, so collapsing one stops its status calls.
  - Fetch is now `git fetch --all`. A plain fetch only reaches the checked-out branch's remote, so with
    two remotes the result would depend on which worktree it ran in. One unreachable remote now reports
    a failure even if the others updated.
  - Worktrees of the project's repository share remote-tracking refs, so project Fetch runs in one of
    them, and once in each workspace of any other repository. It then refreshes every workspace in the
    project. Failures name the workspace.
  - Project Fetch can't join a Changes pane's action queue, so the backend's refusal can surface if a
    commit is running in the workspace it fetches in. The button is disabled while a project's workspace
    has a running Git action, which covers most of that.
- **Alternatives:** Fetching in every workspace, which repeats network calls for worktrees of one
  repository. A `fetch_project` command, which adds backend surface for no behaviour the frontend lacks.
- **Reason:** The user's decision: the Git tab should work like the Agents tab, and fetching updates a
  whole repository rather than one workspace.

### D57. Cursor Agent is a provider, without Resume or hooks
- **Decision:** Add a Cursor provider that runs `cursor-agent` (or the path in Settings) in the
  workspace folder. It starts fresh every time and uses only the bell and quiet attention signals.
- **Details:** Options that would resume a chat, leave the foreground or change the folder are rejected
  like the other CLIs' (`--resume`, `--continue`, `--print`, `--workspace`, `--worktree`).
- **Alternatives:** Manual-ID Resume through `--resume <chatId>` and Cursor hooks. Both can follow once
  they are tested against an installed CLI, as Claude Code's and Codex's were.
- **Reason:** The user's decision to offer Cursor when creating an agent. No Cursor CLI was available
  to verify against, and Spec §6 says to launch fresh where resuming can't be done reliably.

### D58. The new-agent dialog leads with a generated name and provider tiles
- **Decision:** The name starts as a generated `adjective-noun`, the provider is one of four square
  tiles, and everything else sits behind an Advanced options link. Custom forces that section open.
  Workspace rows gain Review changes and New agent buttons on hover, selection or keyboard focus.
- **Details:**
  - Names come from two word lists in `names.ts` and avoid names already in the tree when they can.
  - Editing an agent starts with the section open, since that is why the dialog was opened.
  - Leaving Custom with extra arguments or environment entries keeps the section open, because those
    values are still submitted.
- **Alternatives:** A name-generator package, which adds a dependency for a few lines and two lists.
- **Reason:** The user's decision: creating an agent should take a click or two.


### D59. Git progress lives in an always-visible status bar
- **Decision:** A fixed-height bar spans the bottom of the window. It replaces the bar that appeared
  above the panes and the progress and success rows in the Changes pane. Failures and the Pull
  confirmation stay in the pane, because they need reading or a decision.
- **Details:**
  - Every Git write registers a backend operation, so the bar reads only that list. Staging also
    registers one, which is why the old rows kept appearing and moving the panes.
  - One action shows inline with Cancel. Several collapse to one button that opens a menu of Cancels,
    so the height never changes.
  - Success notes moved to `gitStore`, so a note survives switching workspace.
  - The focused workspace's status reloads through `watchWorkspace`: no polling (D34, D47).
- **Alternatives:** Reserving space above the panes, which spends height on something usually empty.
- **Reason:** The user's decision: the popping-up bar was jarring.

### D60. Projects choose a default branch, and new workspaces start on a worktree
- **Decision:** A project can save a default branch, preselected as the base of new worktrees. The
  new-workspace dialog opens on New worktree and picks its folder type from tiles like the provider
  tiles of D58, now shared as `ChoiceTiles`.
- **Details:**
  - Without a default, or once that branch is gone, the base is the checked-out branch as before.
    The base stays editable in the dialog, so this only changes the starting selection.
  - The default is set in Edit project, because the branch list needs a saved project to read from.
    A deleted default stays set with a note, so saving the dialog doesn't silently clear it.
  - A folder that isn't a repository falls back to what the dialog offered before: the project root,
    or an existing folder once the root is added.
- **Alternatives:** Detecting the remote's default branch, which isn't always the branch work starts from.
- **Reason:** The user's decision: most new workspaces are worktrees off one known branch.

### D61. Branch dropdowns are searchable
- **Decision:** Every branch choice uses `BranchInput`: a text field that opens a filtered list.
  Only a listed branch, or nothing, becomes the value; other text is put back when the field settles.
- **Details:**
  - Opening shows every branch; typing filters by any part of the name, ignoring case.
  - Escape closes only the list, and Enter submits the form only while the list is closed.
  - The list is `position: fixed`, so a scrolling dialog can't clip it.
- **Alternatives:** `<datalist>`, whose support and styling vary across the webviews Tauri uses.
- **Reason:** The user's decision: repositories can have too many branches to scroll through.

### D62. Panes are docked by dragging, in a split tree
- **Decision:** A tree of splits replaces the columns, rows and 2×2 presets and the layout bar. Drag an
  agent's header, or an agent in the sidebar, to dock it. The four-pane limit stays.
- **Targets:**
  | Pointer over | Result |
  |---|---|
  | The outer 12 px of the pane area | A full-width or full-height pane on that side |
  | Within 14 px of a divider | A new pane between its neighbours, taking a third from each |
  | The outer 30% of a pane | A new pane sharing that pane's room |
  | The middle of a pane | Swaps the panes; from the sidebar, replaces what the pane shows |
- **Details:**
  - With four panes, a new agent can only replace a pane, but an existing pane can still move anywhere.
  - A sidebar agent that a pane already shows moves that pane, because a session has one view.
  - A lone pane can be dragged too: docking it opens an empty pane on the opposite side, so any first
    drag can start a split. The compass and outline show from the start of every drag, even where a
    drop would change nothing, because a drag with no feedback looked like docking didn't exist.
  - Dividers resize with the mouse or arrow keys. A drag shows a guide and applies on release, so a
    PTY isn't resized on every frame. Panes stop at 160×90 px when a divider moves.
  - Panes render as a flat list positioned from the tree. A nested pane would be re-created, and its
    terminal re-attached, whenever docking gave it a new parent. A swap moves panes, not agents.
  - Dragging uses pointer events with a 5 px threshold, and Esc cancels.
  - Without a mouse: Ctrl+Shift+D and Ctrl+Shift+B open an empty pane to the right and below (xterm.js
    sends nothing for Ctrl+Shift+letter, D42), and the sidebar's agent menu has Open to the right and
    Open below. The `?` button moved to the status bar.
  - Ctrl+Shift+S still keeps only the focused pane, and restores the last split's shape with its other
    panes empty. Layouts saved by older versions are converted when read.
- **Alternatives:** Tabs in each pane, which a one-agent pane doesn't need. A compass with small buttons
  as the only targets, which are harder to hit than whole zones. A docking library, which would own
  the panes' DOM and could re-attach terminals. Resizing live during the drag.
- **Reason:** The user's decision: arrange agents directly instead of choosing from fixed presets, and
  allow layouts the presets can't express, such as two columns over one full-width row.

### D63. Panes can be locked to keep their agent
- **Decision:** A locked pane keeps its agent when another is selected or dropped. At least one pane
  always stays unlocked, so a selection always has somewhere to go.
- **Details:**
  - A selection (sidebar click, Ctrl+1…9, Ctrl+Tab, notification click) goes to the focused pane, or
    if that is locked, to the most recently focused unlocked pane. That pane is marked with a dashed
    edge while the focused pane is locked, and focus moves to it on selection.
  - An agent already showing focuses its pane, locked or not.
  - Dropping on the middle of a locked pane isn't offered, from the sidebar or from another pane. Docking
    beside it still is, because that doesn't change its agent. A locked pane can itself be moved or
    swapped onto an unlocked pane, because the lock protects its agent, not its position.
  - Lock with the header's icon, the header's menu, or Ctrl+Shift+L. The icon is disabled on the last
    unlocked pane. Lone and empty panes can't be locked.
  - If the only unlocked pane closes, the most recently used pane unlocks. Ctrl+Shift+S's collapse to
    one pane and a deleted agent also unlock. Locks and recency are saved with the layout.
  - A lock has a scope: the agent (the default, from the icon and Ctrl+Shift+L), or the agent's
    workspace, feature or project, chosen by right-clicking the icon or from the header's menu. A
    scoped lock admits any agent inside it, from selection or a sidebar drop, and keeps the pane locked
    to the same workspace, feature or project as its agent changes. A selected agent goes first to a
    pane whose scoped lock contains it, even over the focused pane (the narrowest scope, then the most
    recently used), since otherwise an agent lock would do. Agents outside every scoped lock go to the
    focused or last used unlocked pane as above. A workspace outside any feature can't be locked by feature. Swapping another pane onto a
    locked pane is still refused whatever the scope. A wider lock names its target beside the icon.
- **Alternatives:** Marking one pane as the target, which adds a second "current pane" next to the
  focused one and needs setting up before it does anything.
- **Reason:** The user's decision: agents being watched shouldn't be replaced by browsing the sidebar.


### D64. Track reported conversation IDs independently of attention
- **Decision:** Extend hook IPC with provider identity, an optional conversation UUID, and a
  lifecycle marker. Claude's injected settings also register `SessionStart`. Codex gets a
  session-only `hooks.SessionStart` override; its helper is resolved through a session PATH
  prefix so no double quotes need to pass through the Windows npm shim. The hook definition
  stays constant across starts; IDs and IPC endpoints come from the inherited environment.
- **Trust:** Codex requires the user to review and trust this hook through `/hooks`. No trust
  bypass or global configuration change is injected. Automatic capture requires this trusted
  lifecycle hook. The initial notify capture fallback was removed by D65 because notifications
  can originate from internal unsaved runs.
  A live Codex 0.159.2 TUI probe also showed that `SessionStart` is deferred until the first
  prompt of a new conversation, including after `/clear`; trusting hooks does not create a
  resumable ID for an empty conversation.
- **Persistence:** Hook handling shares the lifecycle lock with launch persistence, so an early
  hook can't be overwritten by the launch-known ID. Live runtime snapshots and SQLite are
  updated together, and `agent-session-changed` refreshes saved agents in the frontend. Focus
  and notification preferences never suppress ID capture. Running-agent edits preserve the
  provider-owned ID rather than restoring a stale dialog value.
- **Late events:** Ignore invalid UUIDs, unknown/exited app sessions, and IDs from a mismatched
  provider. Completion events cannot change conversation identity (D65); only transcript-backed
  lifecycle events can do so, including an explicit resume of an earlier conversation.
- **Scope:** Session tracking only; no agent messaging protocol or terminal-output parsing.
- **Supersedes:** D21/D27's manual-only Codex capture limitation and D20's launch-only tracking.


### D65. Completion notifications cannot select a resumable conversation
- **Observed failure:** Windows Codex 0.166.0 reported an unsaved internal run's UUID through
  inherited notification configuration. The organizer saved it over the real conversation ID;
  Resume then failed with "No saved session found". The bad UUID was present in Codex run logs
  but absent from saved threads and transcripts. The main conversation had its own saved UUID.
- **Decision:** Only a `SessionStart` payload with a valid UUID and nonempty `transcript_path`
  can change the saved identity. Ignore lifecycle payloads without a transcript. Completion
  notifications never choose an ID, including on a fresh agent with no known conversation.
  When a main ID is known, discard completion events for any other ID entirely.
- **Trust:** Codex automatic tracking requires reviewing/trusting the organizer hook in `/hooks`.
  Notifications remain useful for attention, but are not evidence of a resumable conversation.
  Claude keeps its assigned launch ID until a transcript-backed lifecycle event reports a change.
- **Regression coverage:** An internal event after a valid root session, an internal lifecycle
  payload with no transcript, and a notification received before any root ID must all leave
  saved/runtime conversation identity unchanged. Explicit `/clear` and resume events still update it.
- **Supersedes:** D64's original notification-based ID fallback and retired-ID tracking.


### D66. Running agents show working or idle
- **Decision:** `SessionInfo.activity: "working" | "idle" | null`, a runtime overlay on `running`
  like attention (D37), tracked per session by a pure `ActivityTracker`.
  - **Hook edges (exact):** Claude's injected settings also register `UserPromptSubmit` → working.
    Claude `Stop` and Codex `notify` (`agent-turn-complete`) → idle. Completion events from Codex
    internal runs are already discarded before this point (D65).
  - **Output timing (fallback):** both CLIs animate a spinner/timer during a turn and are silent at
    their prompt. Output arriving more than 500 ms after the last input write or resize, in at
    least 3 of the last 4 one-second ticks, → working. 10 s without output → idle. Only arrival
    times are used; bytes are never read as text (Spec §7).
  - Unknown (`null`) until the first evidence; reported only while `running`.
- **Alternatives:** Codex `hooks.UserPromptSubmit` (exact turn start, but each new Codex hook must be
  reviewed and trusted in `/hooks`, D21/D64); Claude `PreToolUse`/`PostToolUse` (a helper process
  per tool call); a fourth `SessionStatus` variant.
- **Reason:** No new trust prompts or global configuration. Silence also ends turns the hooks don't
  report: Claude's `Stop` doesn't fire on a user interrupt, and Codex `notify` reports completion only.
- **Known limits (unverified against live CLIs):** a Claude permission prompt is silent, so after
  10 s the agent shows idle (its attention badge still says it needs permission) until output
  resumes. A CLI that stops animating during a long tool call would read as idle until it outputs
  again. Thresholds are constants in `notifications/activity.rs`.

### D67. Bundle ConPTY; confirm multi-line pastes without bracketed paste
- **Decision:** Windows installs Microsoft's `conpty.dll` and `OpenConsole.exe`
  (`Microsoft.Windows.Console.ConPTY`, `src-tauri/vendor/conpty`) next to the executable through
  `tauri.windows.conf.json`. portable-pty loads a side-by-side `conpty.dll` in preference to the
  built-in one. The terminal also holds back a paste that contains a line break while bracketed
  paste is off, and offers Cancel, Paste as one line, or Paste anyway (`terminal/paste.ts`).
- **Alternatives:** Always wrap pastes in `ESC[200~`/`ESC[201~` (programs that never asked for it,
  like PowerShell and `cmd`, would get the markers as text, and Windows 10's ConPTY can't report
  whether one did); chunk PTY writes (doesn't address the cause).
- **Reason:** Found on Windows 10. Its built-in ConPTY doesn't forward `DECSET 2004`, so xterm.js
  never enables bracketed paste. Every line break in a paste reaches Claude Code as Enter, and a
  pasted stack trace arrived starting midway. Windows 11's built-in ConPTY and the bundled one forward
  it. The confirmation covers programs that never enable bracketed paste and installs where the
  bundled files are missing. Refresh with `scripts/update-conpty.sh`.

### D68. Projects group repos; features span a project's repos
- **Decision:** What was a project (one root folder) is now a **repo**. A new **project** is a named
  group of repos, which may also sit outside any project. **Features** moved from repos to projects:
  a feature is one branch plus a folder. Creating one (or adding a repo to it) puts a worktree of
  each chosen repo on that branch into the folder: the repo's saved worktree on the branch if it has
  one, else an existing Git worktree of the branch (imported), else a new one, checking the branch
  out or creating it from the repo's default branch. A repo that fails is reported, and the feature
  is kept. The folder is a `feature` workspace with no repo, so feature-level agents are ordinary
  agents that see every repo of the feature. Migration 0003 renames `projects` to `repos`, drops
  the old per-repo features (their workspaces stay, ungrouped), and keeps every ID, so a saved pane
  lock on a "project" becomes a repo lock on load. Pane locks gain a `repo` scope.
- **Rules:** a repo's workspace joins only features of the repo's project; moving a repo to another
  project (or out of one) takes its workspaces out of the old features. Deleting a feature or project
  forgets its folders' agents (refused while they run) and leaves repos, worktrees and files alone.
  Migrations now run with foreign keys off, so a table rebuild doesn't cascade, and must pass
  `PRAGMA foreign_key_check`.
- **Alternatives:** features matched by branch name across repos with no record (breaks on
  slightly different names, and can't hold a repo before its branch exists); a feature that groups
  repos rather than workspaces (a feature is the work on one branch, which lives in worktrees);
  dropping workspaces as a level (a repo still needs several working directories).
- **Reason:** Per-repo features weren't used. Work for one customer or product spans repos, and an
  agent that sees all of a feature's worktrees side by side needs a shared parent folder.

## Organizer MCP (2026-11-24)

### D69. Organizer MCP v1: a per-agent MCP server backed by the app's own operations
- **Decision:** Implements `docs/orchestration-plan.md` v1. `agents.organizer_mcp_enabled`
  (migration 0004, default off; the New agent and Edit agent dialogs set it, above Advanced
  options; organizer-created agents are always off, whatever the request says) and `agents.created_by_agent_id` (`ON DELETE SET NULL`).
  - **Bridge.** `<app exe> organizer-mcp` is the stdio MCP server the CLI runs. It speaks a
    hand-written subset of MCP (newline-delimited JSON-RPC 2.0: `initialize` with protocol
    versions 2025-06-18 / 2025-03-26 / 2024-11-05, `ping`, `tools/list`, `tools/call`) and
    forwards each call over `platform::rpc`. It never opens the database.
  - **Transport (`platform/rpc.rs`).** Separate from the attention channel: u32-LE length-prefixed
    frames both ways; Unix socket in a fresh `0700` directory (`$XDG_RUNTIME_DIR`, else temp) with
    a `0600` socket; Windows named pipe with a protected DACL granting only the current user's SID,
    remote clients rejected. Total read deadline per frame (Unix: re-armed socket timeout; Windows:
    `CancelIoEx` watchdog), frame caps, at most 16 concurrent connections. One call per
    connection: a hello frame carrying the token, then the call, then one reply. Bad tokens are
    answered before the call frame is read.
  - **Credential.** 256-bit token from the OS CSPRNG (`getrandom`) per MCP-enabled launch, stored
    as a SHA-256 digest mapped to (agent, runtime session), compared over every grant in constant
    time. Revoked on stop, close, exit, agent removal, toggle off, failed spawn and shutdown;
    nothing persists. Passed only as `SPINDLE_MCP_TOKEN` (endpoint:
    `SPINDLE_MCP_ENDPOINT`) in the CLI's environment. Every launch removes all
    `SPINDLE_MCP_*` variables first (`SpawnSpec.env_remove`), and agents can't set them.
  - **Providers.** `Provider::organizer_setup`, launch time only, `None` = unsupported (launch
    proceeds; `SessionInfo.organizer = unsupported`). Claude Code: `--mcp-config
    <data>/organizer/claude-mcp.json` (no `--strict-mcp-config`); the file holds no secret, so it is
    shared and written only when it changes. Its server `env` maps `${SPINDLE_MCP_*}` to
    `…_FROM_CONFIG` names, which the bridge uses only if the inherited variables are missing, so it
    works whether or not Claude Code passes its environment to stdio servers. Codex: `-c
    mcp_servers.spindle.{command,args,env_vars}` with TOML literal strings (no `"`, D7);
    `env_vars` forwards the two variables (parsing checked with Codex 0.159.2 `codex mcp list`).
    Cursor and custom: unsupported.
  - **Scope and tools.** `organizer/service.rs` derives scope from the token only: the caller's
    workspace's repo's project (or feature's project), or just the repo if it has no project
    (no feature tools). Every ID is checked; out-of-scope and missing IDs give the same message.
    Ten allowlisted tools call the existing `SessionManager` methods (lifecycle lock included);
    arguments reject unknown fields. `send_prompt`/`stop_agent` need `created_by_agent_id` = caller.
    Agent views never include executable, arguments or environment. Limits: 6 running agents per
    caller, 8 workspaces per session (a feature folder counts), 32 KiB prompts, 64 KiB reads.
  - **Prompts.** Initial prompt: the last argument after `--` (`LaunchRequest.initial_prompt`).
    `send_prompt` types one bracketed paste plus CR in one write, after stripping every control
    character but `\n`/`\t` (so the text can't end the paste). It requires a running session with
    no permission attention, no user typing in the last 5 s, and `ActivityTracker::ready_for_prompt`:
    set by a provider `SessionStart` or turn-complete hook, cleared by a turn start or a delivered
    prompt, never by output timing alone. Returns `delivered` or `busy` with a reason; never queues.
  - **UI.** `SessionInfo.organizer`: `active | revoked | unsupported | unavailable`. The agent
    dialog shows the toggle (disabled for unsupported providers), the effective status and what
    enabling allows. Organizer mutations emit `tree-changed`; the sidebar reloads.
- **Alternatives:** `rmcp` (pulls an async runtime into a helper that needs three methods; the
  subset is ~150 lines with unit tests); a persistent bridge connection (idle connections and
  deadlines get harder); peer-PID caller identification (plan: PID reuse, Windows parent PIDs);
  per-session config files for Claude Code (no secret to protect, so one shared file suffices);
  allowing `send_prompt` on silence-detected idle (could type into a running turn).
- **Reason:** The plan's v1, with the smallest new surface: one new module, one transport, no new
  async runtime, and the UI's own operations behind every tool.
- **Known limits (unverified against live CLIs):** an end-to-end call from real Claude Code and
  Codex sessions, and the Windows transport, have not been run yet (`docs/testing.md`). An agent
  started without a prompt can't take `send_prompt` until its CLI reports `SessionStart` (Claude
  Code does at startup; Codex only with its trusted hook). The text from `read_agent_output` is a
  best-effort rendering of a full-screen TUI; D70 adds clean results. (The `.cmd` prompt limit
  noted here originally is fixed by D71.)

### D70. Organizer turn state and results come from provider events, not the screen or the UI
- **Decision:** Each agent session keeps a `TurnLog` (`notifications/turns.rs`, pure): a state
  (`unknown`, `ready`, `working`, `turn_complete`, `waiting_permission`, `waiting_input`, `idle`),
  whether a provider event set it (`confirmed`), the count of finished turns, and the final messages
  of the last 10 turns. Provider events set it: Claude `SessionStart`/`UserPromptSubmit`/`Stop`/
  `Notification` (permission, question, and the `idle_prompt` reminder as "at prompt"), Codex
  `notify`. Output timing (D66) only moves it to `working` when output resumes and to `idle` when a
  turn nobody reported finishing goes silent. A prompted launch and a delivered prompt start in
  `working`, so a wait never returns the previous turn. It is independent of focus: the attention
  badge (D37) stays a UI concept and is no longer what the organizer reports. Final messages are the
  hooks' own `last_assistant_message` / `last-assistant-message` (capped at 256 KiB; the attention IPC
  cap rises to 2 MiB to carry them), kept in memory only and never sent in `sessions-changed`
  (`SessionInfo.turn` carries the state only).
- **Tools:** one flat status everywhere (`state`, `confirmed`, `completedTurns`, `message`; for
  `exited`: `exitCode`, `stoppedByRequest`, `crashed`), documented in the tool descriptions.
  `get_agent_result` (final messages); `wait_for_agent(until: idle|attention|exited|any,
  timeoutMs ≤ 300 s)` blocks on a change counter and condvar in `SessionManager::publish`, returns
  early if the agent stops, and includes the result when the turn completed; `stop_agent` waits for
  the exit (≤ 15 s) by default; `start_agent` and `send_prompt` take `contextFromAgentId` (that
  agent's latest result quoted before the prompt; total ≤ 32 KiB). `send_prompt` accepts only
  `ready`/`turn_complete` (permission and question waits now block it even while the agent is
  focused, which the attention badge didn't). Codex gets `tool_timeout_sec=330` for its organizer
  server; the RPC connection cap rises to 64 because waits hold connections.
- **Alternatives:** Parse transcript files (`transcript_path` from hooks; richer, but the hook
  channel is unauthenticated, so the app would read paths any local process can name); scrape the
  screen better (can't recover collapsed TUI sections); keep attention as the state (focus-dependent).
- **Known limits:** Codex reports neither permission requests nor questions (D21: its `hooks` need
  trust), so a Codex agent waiting on approval reads `working`, then `idle`. Cursor has no hooks:
  states are inferred and there are no results. Errors inside a turn appear as `turn_complete` with
  the error as the final message; crashes as `exited` with `crashed`. Results last as long as the
  session (a restarted agent starts a new log).

### D71. Initial prompts with any characters, on every OS
- **Decision:** When cmd.exe can't carry an argument to a batch file (`"`, line breaks; D7),
  `exe::launch_command` reads the file as an npm `cmd-shim` and runs its target directly: the last
  line forwarding `%*`, after the last unquoted `&`, with only `%dp0%`/`%~dp0` (the shim's folder)
  and `%_prog%`/`node` (`node.exe` beside the shim, else `node` on the child's PATH) expanded. Every
  named script must exist; any other variable or operator means "not a shim". Ordinary arguments
  still go through cmd.exe as before. If the file isn't such a shim, `start_agent_with` saves the
  prompt to `<data>/organizer/prompts/<id>.md` (cleared at app start) and passes a one-line prompt
  pointing to it.
- **Alternatives:** Always bypass shims (changes every manual launch); type the prompt after launch
  (Codex reports no ready signal); always use a prompt file (the agent sees an indirection for every
  task).
- **Tested:** unit tests with npm's shim text (JS and native targets, node on PATH, non-shims
  refused); `tests/organizer_prompts.rs` starts the real Claude Code, Codex (through a `.cmd` shim)
  and Cursor providers via `start_agent` with a multi-line prompt containing `" % ^ & | < > ! ; ' $
  \` and a leading `-`, and checks each CLI got it byte for byte after `--`. The cmd.exe side and the
  prompt-file fallback need a Windows run.

### D72. Staging: an app-side list, two Git locks, two lists, line staging and editing
- **Decision:** The Changes pane keeps its own copy of what's staged (`StagingModel`). A click
  changes the lists at once and queues the Git work. One call runs at a time, and file clicks waiting
  next to each other go to Git as one `add` and one `reset`. Each click has an epoch, and Git's
  answer to a read started after a click finished replaces the drawn copy of it. A failed action
  drops just its own clicks, shows Git's reason, and reads Git again. Rows and bulk buttons are
  never disabled while Git works.
  - **Locks:** a work tree has an index lock (stage, unstage, line staging, commit, switch,
    create branch, pull) and a network lock (fetch, push, pull). Staging runs beside a push. Index
    actions are "quiet": they aren't listed in `git_operations`, and they wait for their turn
    (`git_released` condvar, without `lifecycle`) instead of being refused. A listed action that
    meets a quiet one waits too.
  - **Two lists:** staged (HEAD → index) and unstaged (index → work tree, untracked files and
    conflicts), each with its own diff. Status letters come from `status --porcelain=v2`, and counts
    from `diff --cached --numstat` and `diff --numstat`. That's three processes, as before.
  - **Stage all:** `add -A`, or the explicit non-conflict paths when there are conflicts.
    **Unstage all** always resets by path, because a bare `git reset` ends a merge in progress and
    resets conflicts.
  - **Line and hunk staging:** writes the new index copy whole (`hash-object -w --path` then
    `update-index --cacheinfo`), worked out in `lineStaging.ts` from the two sides on screen. It is
    not a patch, so context and whitespace settings can't make it fail. `set_index_text` refuses
    unless the index copy's hash still matches what was shown (FNV-1a over the filtered text,
    `content_hash`). Picking every line stages the file the ordinary way.
  - **Editing:** only the unstaged side's disk copy can be edited, and not when the file mixes line
    endings. CRLF is restored on save. `write_file` only writes files with unstaged changes and
    refuses if the disk copy changed since it was opened, unless the user chooses to overwrite.
    While edited, CodeMirror works out the changes itself (D48's override applies only to the text
    Git's hunks came with). Staging a file with unsaved edits asks first: Save and stage (default),
    Stage without saving (throws the edits away), or Cancel. For picked lines only Save and stage
    or Cancel is offered: the lines exist only in the edited text.
- **Alternatives:** Disabling controls while Git works (the old behaviour, which dropped clicks);
  `git apply --cached` for line staging; libgit2 or gitoxide in process (faster index writes, but a
  large dependency, and hooks and filters behave differently).
- **Tested:** `staging.test.ts`, `stagingModel.test.ts` (batching, ordering, rollback, chained line
  changes) and `lineStaging.test.ts`; `tests/git_actions.rs` checks staging waits for a commit and
  runs during a push, stage all and unstage all with conflicts and a merge in progress,
  `set_index_text` with autocrlf and stale hashes, and `write_file`. Needs a Windows run of the
  manual checklist: rapid staging of 20+ files, line staging in Unified and Split, and editing a
  CRLF file.
