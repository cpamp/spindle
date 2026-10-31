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
