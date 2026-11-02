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
  `scripts/win.sh` rsyncs the source to `C:\Users\<user>\dev\agent-organizer` and runs a command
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
- **Decision:** `%APPDATA%\dev.agent-organizer.app\agent-organizer.sqlite3` (Tauri's app data
  folder), overridable with `AGENT_ORGANIZER_DATA_DIR` for test instances. If the database can't be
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
- **Decision:** `agent-organizer attention-hook <claude|codex> [payload]` is handled in `main`
  before Tauri starts. It parses the provider payload into a small normalized event (pure,
  unit-tested functions). It sends one JSON line to the app, always exits 0, prints nothing, and
  gives up after ~2 s. The app listens on a named pipe `\\.\pipe\agent-organizer-<pid>-<uuid>`
  (Unix: a socket in the temp folder), one listener thread, one short thread per connection, 64 KiB
  message cap. Each session gets `AGENT_ORGANIZER_ENDPOINT` and `AGENT_ORGANIZER_SESSION` in its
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
  is a known gap (report).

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
  operation" no longer holds. In scope: viewing changes (uncommitted, or branch vs main), stage,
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
