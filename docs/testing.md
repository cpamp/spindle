# Testing

## Environment tested (Phase 1, 2026-10-31)

| Item | Version |
|---|---|
| Windows | 11 Home 24H2, build 26100 |
| WebView2 Runtime | 156.0.4314.56 |
| Rust | 1.99.1 (`x86_64-pc-windows-msvc`, VS 2022 Build Tools) |
| Node | 22.19.0 (Windows), 22.22.0 (WSL) |
| Tauri | crate 2.12.5, `@tauri-apps/api` / CLI 2.12.4 |
| Codex CLI | `codex-cli 0.159.2` (npm `.cmd` shim at `C:\nvm4w\nodejs\codex.cmd`) |
| Claude Code | not installed on the test machine (not needed in Phase 1) |

Source lives in WSL. `scripts/win.sh` mirrors it to `%USERPROFILE%\dev\agent-organizer` and
runs Windows commands there (decisions D12).

## Automated checks

Run on **Windows** (`scripts/win.sh "<cmd>"`), and on Linux/WSL where noted.

| Check | Command | Result |
|---|---|---|
| Frontend typecheck | `npm run check` (svelte-check, fail on warnings) | pass (Windows, Linux) |
| Frontend lint | `npm run lint` (ESLint + typescript-eslint + svelte) | pass (Windows, Linux) |
| Frontend unit tests | `npm test` (Vitest, 16 tests) | pass (Windows, Linux) |
| Rust format | `cargo fmt --check` | pass |
| Rust lint | `cargo clippy --all-targets -- -D warnings` | pass (Windows, Linux) |
| Rust unit tests | `cargo test --lib` (31 on Windows, 30 on Linux) | pass |
| Rust integration tests | `cargo test --test sessions` (13 on Windows, 9 on Linux) | pass |
| Release build | `npm run tauri build -- --no-bundle` | pass (Windows) |

Integration tests (`src-tauri/tests/sessions.rs`) drive the real session manager against real
processes under ConPTY:

| Test | Covers |
|---|---|
| `reports_output_and_exit_code` | output reaches a view; exit code 3 reported; exit banner |
| `missing_executable_is_a_clear_error_and_creates_nothing` | "'x' was not found on PATH…"; nothing listed |
| `missing_working_directory_is_a_clear_error` | cwd validation |
| `concurrent_sessions_are_independent` | 3 shells, no cross-talk; stopping one leaves the others running |
| `reattach_replays_scrollback` | detach-all (what a webview reload does) + re-attach replays history |
| `unicode_round_trips` | `héllo-世界-ünï` typed and echoed |
| `ctrl_c_interrupts_the_foreground_process` | `ping -t` interrupted by `\x03`; shell keeps running (regression test for D13) |
| `resize_reaches_the_process` | `mode con` reports the new width |
| `flooding_session_does_not_starve_others` | 100k-line flood: another session answers in < 3 s; a view that never acks gets ≤ 1 MiB; the flooder still finishes |
| `windows::stop_kills_the_whole_process_tree` | Stop kills the main process **and** a detached, hidden grandchild |
| `windows::killing_the_host_process_kills_session_trees` | Hard-killing the owning process (`TerminateProcess`, like Task Manager) kills 2 sessions' main processes and detached grandchildren |
| `windows::batch_file_in_path_with_spaces_gets_exact_args` | `.cmd` in a folder with spaces gets `"a b"`, `x&y\|z`, `100%` intact |
| `windows::npm_cmd_shim_on_path_launches` | `codex --version` via PATH resolves to `codex.cmd` and runs |

## How orphans are verified

- **Automated:** the two `windows::` process-tree tests above. The host-kill test re-runs the
  test binary as a child "host" (`host_role`), reads the PIDs it prints, kills it with
  `TerminateProcess`, and asserts every recorded PID is gone within 10 s (via `sysinfo`).
- **Manual, real app:** `scripts/check-orphans.ps1`. Run `snapshot` while sessions are running.
  It records every descendant of `agent-organizer.exe` except WebView2, with creation times to
  guard against PID reuse. Then stop a session, quit, or End task, and run `check`. It prints `OK`
  or lists survivors.

## Manual Windows checklist — Phase 1

Run with `npm run tauri dev` on Windows. **Status: not yet run.** The app was built and launched
under `tauri dev` on 2026-10-31 and started without errors, but nobody has looked at or used the
window yet.

| # | Step | Expected | Status |
|---|---|---|---|
| 1 | Start PowerShell, cmd, and `codex` with the presets | Three sessions listed as running; each terminal usable | ☐ |
| 2 | Run `ping -t 127.0.0.1` in cmd, switch to PowerShell and back | cmd output complete; ping kept running while hidden | ☐ |
| 3 | Ctrl+R in the webview | Same sessions listed; the active one shows its history; typing works | ☐ |
| 4a | Resize the window during `ping -t` | Terminal reflows; no garbage; `mode con` matches | ☐ |
| 4b | Ctrl+C in a running `ping -t` | Ping stops, prompt returns | ☐ |
| 4c | Paste 3 lines into PowerShell (Ctrl+V) | All three lines arrive, in order | ☐ |
| 4d | `echo héllo 世界 🙂` and `Write-Host red -ForegroundColor Red` | Characters and colors correct | ☐ |
| 4e | Select text, Ctrl+C | Copies; does not interrupt | ☐ |
| 5 | In PowerShell: `1..100000 \| % { "line $_" }`; meanwhile type in another session and switch | UI stays responsive; other session responds | ☐ |
| 6a | In cmd: `start /b ping -t 127.0.0.1`, `snapshot`, Stop the session, `check` | `OK` | ☐ |
| 6b | With sessions running: `snapshot`, close the window → confirm dialog lists them → Stop all and quit, `check` | Dialog shown; `OK` | ☐ |
| 6c | With sessions running: `snapshot`, Task Manager → Details → End task on `agent-organizer.exe`, `check` | `OK` | ☐ |
| 7 | Start executable `nope-not-real` | Clear "not found on PATH" message under the form; no blank terminal | ☐ |
| 7b | Start with a working directory that doesn't exist | Clear "does not exist" message | ☐ |

## Phase 2 verification — 2026-10-31

Installed CLI versions were queried again, rather than inherited from Phase 1:

| CLI | Windows executable | Version / evidence |
|---|---|---|
| Claude Code | `C:\Users\cpamp\.local\bin\claude.exe` | `2.1.316 (Claude Code)`; `--version`, `--help` |
| Codex CLI | `C:\nvm4w\nodejs\codex.cmd` | `codex-cli 0.159.2`; `--version`, `--help`, `resume --help` |
| Codex CLI (WSL) | npm installation on PATH | `codex-cli 0.159.2`; also inspected `exec --help`, `features list`, `debug --help` |
| Claude Code (WSL) | absent | Not tested on Linux |

Session-ID findings, alternatives, and official documentation links are in decisions D20–D21.
No model prompt was submitted during automated checks; authentication and paid model responses are
not implied by CLI startup.

### Automated results

| Check | Command | Result |
|---|---|---|
| Frontend typecheck | `npm run check` | Pass, Windows and WSL; 0 errors/warnings |
| Frontend lint | `npm run lint` | Pass, Windows and WSL |
| Frontend tests | `npm test` | Pass, 19 tests on both |
| Frontend production build | `npm run build` | Pass, Windows and WSL |
| Rust format | `cargo fmt --check` | Pass |
| Rust lint | `cargo clippy --all-targets -- -D warnings` | Pass, Windows and WSL |
| Rust unit tests | `cargo test --lib` (also included in `cargo test`) | Pass, 36 Windows / 35 WSL |
| Agent integration tests | `cargo test --test agents` | Pass, 4 Windows / 4 WSL |
| Terminal/process integration tests | `cargo test --test sessions` | Pass, 13 Windows / 9 WSL; opt-in tests ignored by default |
| Installed-provider ConPTY smoke | `cargo test --test sessions phase2_installed_providers_share_directory -- --ignored --nocapture` | Pass on Windows, 1 test |

Windows commands ran through `scripts/win.sh`. One verification pass unexpectedly selected zero
smoke tests: rsync had preserved source timestamps older than the preceding in-progress compile.
Ran `cargo clean -p agent-organizer`, then reran formatting, clippy, all tests, and the explicit smoke
test. The clean run listed the new test and actually executed it (1 passed); the zero-test run is
not counted as verification.

New coverage:

- Provider argument arrays, UUID uniqueness/validation, explicit-ID resume construction, environment
  passthrough, registry completeness, incompatible options, missing CLI messages, and path overrides.
- Two configurations sharing one workspace, independent PTYs, normal exit code 7, stop state,
  restart replacement, live-removal rejection, rename, retained configuration, preserved directory,
  invalid environment/name rejection, and simultaneous starts (exactly one succeeds).
- The installed-provider smoke launches **two Claude Code instances and one Codex instance in the
  same temporary directory**. All three produce startup output and remain running with different
  PIDs. Claude launch UUIDs differ; Codex ID is unset. Codex resolves to its `.cmd` shim. Stopping one
  Claude leaves the other two running. Force-killing the second Claude reports a nonzero natural
  exit (not user-stopped), while Codex remains running. Shutdown cleans up the remaining process.
- Existing tests still cover Windows batch arguments/paths with spaces, normal exit, Ctrl+C,
  Unicode, resizing, output floods, independent shells, and kill-on-close process-tree cleanup.

The provider smoke deliberately stops at CLI startup/onboarding. It does **not** establish that an
authenticated model conversation or actual saved-session resume works.

### Windows acceptance checklist

| Step | Expected | Status |
|---|---|---|
| Start two Claude agents and one Codex agent in one directory | Independent processes and startup output; unique Claude UUIDs | Automated ConPTY pass |
| Stop first Claude, force-kill second | Stopped vs exited(nonzero); Codex keeps running | Automated ConPTY pass |
| Type different prompts into all three authenticated CLIs; switch repeatedly | Independent conversations, normal interaction | Pending interactive acceptance |
| Exit each provider through its normal interactive quit action | Correct exit state/code | Pending for interactive CLIs; normal shell exit automated |
| Confirm saved Claude conversation can resume using its assigned UUID | Correct conversation restored | Pending; provider resume argument builder tested |
| Exercise create/rename/start/stop/remove and provider paths in the desktop window | Correct controls, status dots, errors, selection | See UI verification below |
| Reload webview while several providers run | Agent configs, selection and history preserved | Backend supported; multi-provider visual check pending |

### Actual Windows UI verification

`cargo build` succeeded on Windows. Started the debug desktop executable with the Windows Vite
server (`npm run dev -- --host 127.0.0.1`) and a temporary local WebView debug port. An ad hoc Node 22
CDP driver exercised the real Svelte forms and xterm keyboard events (not mocked Tauri responses):

- Agent form rendered correctly; screenshot inspected.
- Created a custom `cmd.exe` agent in stopped state, clicked Start new, observed running.
- Typed `echo PHASE2_UI_KEYBOARD` through xterm; inspected the echoed output in the terminal.
- Typed `exit 9`; sidebar changed to `exited (9)`.
- Renamed, restarted, stopped; sidebar changed to stopped. Reloaded WebView; name/config survived.
- Removed the stopped agent; empty-agent state appeared.
- Created a Codex agent with `--version`. Saved a nonexistent provider path through settings and
  clicked Start new; UI displayed `was not found on PATH`.
- Changed the setting to `C:\nvm4w\nodejs\codex.cmd`, clicked Start new again; Codex exited normally
  with code 0. This exercises the actual settings/command/provider/PTY/status path.

All assertions passed. Initial UI-probe attempts needed the Vite server (debug builds use `devUrl`)
and complete keydown/keyup pairs; the final driver used both. No application fix was needed for
those automation errors. This is automated interaction with the actual Windows window, not a human
visual acceptance pass or an authenticated-provider conversation test.

## Phase 3 verification — 2026-10-31

Installed CLIs re-checked on Windows: `claude --version` → `2.1.316 (Claude Code)`, `codex --version`
→ `codex-cli 0.159.2` (both unchanged from Phase 2). `claude --help` and `codex resume --help`
still document resume by session ID (decisions D27). No model prompt was submitted.

### Automated results

| Check | Command | Result |
|---|---|---|
| Frontend typecheck | `npm run check` | Pass, Windows and WSL |
| Frontend lint | `npm run lint` | Pass, Windows and WSL |
| Frontend tests | `npm test` | Pass, 30 tests (Windows and WSL) |
| Frontend production build | `npm run build` | Pass, Windows and WSL |
| Rust format | `cargo fmt --check` | Pass |
| Rust lint | `cargo clippy --all-targets -- -D warnings` | Pass, Windows and WSL |
| Rust unit tests | `cargo test --lib` | Pass, 56 Windows / 55 WSL |
| Agent + persistence integration | `cargo test --test agents` | Pass, 9 Windows / 9 WSL |
| Terminal/process integration | `cargo test --test sessions` | Pass, 13 Windows / 9 WSL (2 opt-in ignored) |
| Installed-provider smoke (opt-in) | `cargo test --test sessions phase2_installed_providers_share_directory -- --ignored` | Pass on Windows: 2× Claude + Codex started through project → root workspace → agent |

New tests by area:

| Area | Tests |
|---|---|
| Migrations (`storage/mod.rs`) | fresh schema + foreign keys; reopen keeps data without re-running; step-by-step upgrade; failing migration rolls back fully; newer schema refused |
| Repository (`storage/repository.rs`) | exact round trip of every record type; display order; updates (root workspace follows project root); feature delete ungroups; workspace/project delete cascade only to their own records; constraints (one root, unique folder, FK, transactional insert); settings defaults/persist/partial/corrupt; unknown provider reported |
| Reconciliation (`agents/hierarchy.rs`) | missing flags computed, stale flags recomputed, agents kept; real file system (folder, deleted folder, file); folder validation |
| End to end (`tests/agents.rs`, real SQLite file reopened = restart, real PTYs) | everything reappears exactly after restart; resume args and saved IDs across restart for Claude (assigned), Codex (entered ID; New clears it) and custom (refused); missing folder blocks start until restored or relocated; deletes refused while running, never touch disk; hierarchy rules; Phase 2 lifecycle, launch failure, validation and double-start tests ported |
| Frontend | tree building and running roll-ups; start/resume options per provider; args and env round-trip for editing |

### Actual Windows app check (restart, missing folder, UI)

An ad hoc driver (not in the repo) ran the real debug build (`cargo build` + Windows Vite) with
`AGENT_ORGANIZER_DATA_DIR` pointing at a throwaway folder and a local WebView2 debug port. It
drove the real Svelte dialogs, context menus and xterm input through CDP:

1. **Setup run:** set provider path + terminal font (Consolas 15) in Settings. A relative root
   was rejected with its message. Created a project with a root workspace, a feature, and a
   workspace in that feature (`scratch B`). A duplicate folder was rejected. Created four agents
   (custom cmd with args and env, Claude, Codex, custom PowerShell), set Claude's session ID in
   Edit agent, and renamed one agent via the context menu. Started the cmd agent from the panel and
   typed `echo %AO_PHASE3% in %CD%> out.txt`: the file read `hello world in …\scratch B`.
   "Delete workspace…" was disabled while it ran, and the backend refused workspace and project
   deletes. Typed `exit 5`: the sidebar showed `exited (5)`. Quit through `quit_app`.
2. **While closed:** deleted the `scratch B` folder.
3. **Verify run** (same database): `get_tree` equal to the pre-quit snapshot apart from the
   `missing` flag; settings equal; no sessions (all stopped); `missing` tag in the sidebar; the
   selected agent was restored. In the missing workspace, New session was disabled with an
   explanation, and the backend start was refused ("…is missing. Restore it, or change the
   workspace's folder."). Claude's panel offered **Resume** and **New session**. Codex and the
   custom command showed their can't-resume notes. Edit workspace → new folder cleared `missing`;
   the agent then started there (`cd` output matched). Changing the font size 15 → 18 refit the live
   terminal (`mode con`: 123 → 109 columns) and was saved. Stop → stopped. Deleting the feature
   ungrouped its workspace. Deleting the project removed it from the app, with all folders and
   files still on disk.

Screenshots were inspected for layout. This is automated interaction with the real window, not
a human visual acceptance pass.

### Not verified

| Item | Why | How to check |
|---|---|---|
| Resume restores a real conversation (Claude, Codex) | Needs an authenticated conversation, i.e. sending a prompt on the user's account. Not done without permission. Resume argument building and the stored-ID flow are tested. | Claude agent → New session → send a short prompt → `/exit` → Resume: the earlier exchange is shown. Codex: start, prompt, quit, then copy that conversation's ID from Codex (where Codex displays it was not verified; `codex resume` lists sessions) into Edit agent → Session ID → Resume. |
| Database open failure UX in a release build | Release builds have no console; the error is only logged (D24). | Start with a read-only or newer-schema database. |
| Keyboard-only use of context menus (context-menu key) | Implemented, not driven by the harness. | Focus a tree row, press the context-menu key, use arrows/Enter/Escape. |
