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
