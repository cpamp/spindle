# Testing

This file has three parts:

1. **Full manual Windows checklist** (all phases). Run it before calling a build done.
2. **Phase 6 verification** (last full run). Phase 8's are in `docs/phase8a-report.md` and
   `docs/phase8b-report.md`, `docs/phase8c-report.md` and `docs/phase8d-report.md`.
3. **Per-phase records** (Phase 1–5) below them: what was run then, with versions.

## Full manual Windows checklist (Phases 1–6, 8a–8d)

**Setup.** Windows 11. Run `npm ci`, then `npm run tauri dev` (or a release build from
`npm run tauri build -- --no-bundle`). Use a throwaway data folder: `set
AGENT_ORGANIZER_DATA_DIR=%TEMP%\ao-check` before starting. Record the date, the Windows build and
`claude --version` / `codex --version` in the run log below. Use a scratch Git repository with
one commit, plus a local branch that isn't checked out, in a path **with spaces** (e.g.
`C:\ao check\repo`). `scripts/check-orphans.ps1` checks for leftover processes.

**Automated gates first (Windows):** `npm run check`, `npm run lint`, `npm test`, `npm run build`,
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (in `src-tauri`).
Optional installed-CLI smoke: `cargo test --test sessions phase2_installed_providers_share_directory -- --ignored`.

| # | Area | Step | Expected |
|---|---|---|---|
| **1** | **Terminal (Phase 1)** | | |
| 1.1 | Sessions | Project on `C:\ao check`, root workspace. Agents: custom `powershell.exe`, custom `cmd.exe`, custom `codex`. Start all three | Three running; each terminal usable; independent |
| 1.2 | Switching | `ping -t 127.0.0.1` in cmd; switch to PowerShell and back | Output complete; ping kept running |
| 1.3 | Reload | Ctrl+R with focus outside the terminal (dev build) | Same agents, same layout; history replayed; typing works |
| 1.4 | Resize | Resize the window during `ping -t` | Reflows; `mode con` matches |
| 1.5 | Ctrl+C | Ctrl+C in running `ping -t` (no selection) | Ping stops, prompt returns |
| 1.6 | Copy | Select text, Ctrl+C | Copies; doesn't interrupt |
| 1.7 | Paste | Paste 3 lines (Ctrl+V) into PowerShell | All three arrive, in order |
| 1.8 | Unicode/colour | `echo héllo 世界 🙂`; `Write-Host red -ForegroundColor Red` | Correct glyphs and colour |
| 1.9 | Flood | `1..100000 \| % { "line $_" }`; meanwhile type in another agent | UI responsive; other agent answers |
| 1.10 | Stop tree | cmd: `start /b ping -t 127.0.0.1`; `check-orphans.ps1 snapshot`; Stop; `check` | `OK` |
| 1.11 | Missing exe | Custom agent with executable `nope-not-real`, New session | Clear "not found on PATH" in the error bar; no blank terminal |
| **2** | **Agents and providers (Phase 2)** | | |
| 2.1 | Same folder | Two Claude Code agents + one Codex agent in the same workspace; start all | All three usable and independent |
| 2.2 | Status | One exits normally (`/exit`), one is stopped, one is killed in Task Manager | `exited (0)` grey dot; `stopped` hollow dot; `exited (n)` red diamond |
| 2.3 | Session IDs | Claude agent: Edit → Session ID shows the launch UUID; Codex: none (D21/D27) | As stated |
| 2.4 | Missing CLI | Settings → Codex path = a bad path; New session | Readable "not found" error; fixing the path makes it start |
| **3** | **Hierarchy, persistence, resume (Phase 3)** | | |
| 3.1 | Tree | Create project, feature, workspace in the feature, agents; rename via context menu and ⋯; keyboard context-menu key | All work; dialogs validate (relative path, duplicate folder) |
| 3.2 | Empty states | A project with no workspaces, a feature with none, a workspace with no agents | "No workspaces / No agents" rows with a create link |
| 3.3 | Restart | Quit, restart | Everything (tree, settings, layout, collapsed nodes) reappears exactly; all agents stopped |
| 3.4 | Missing | Quit, delete one workspace folder, restart | Workspace shows `missing`; its agents can't start (explained); Edit workspace → valid folder fixes it |
| 3.5 | Deletes | Delete agent, workspace (refused while running), feature (ungroups), project | Only app records go; folders untouched |
| 3.6 | Resume | Claude: New session, send a short prompt, `/exit`, Resume | Earlier exchange is shown. Codex: enter the conversation ID in Edit agent, Resume |
| **4** | **Git and worktrees (Phase 4)** | | |
| 4.1 | Create | New workspace → Create Git worktree → new branch `feature/check` (slash) | `…repo.worktrees\branch-feature-check`; branch shown in the Git tab |
| 4.2 | Existing branch | Create from the existing local branch; try a bad branch name and an existing destination | Created; bad inputs refused with messages; files intact |
| 4.3 | Import | Forget workspace, then Import existing Git worktree; import again | Imported; duplicate refused |
| 4.4 | Status | Agent in the worktree: `echo x>tracked.txt`, `echo y>"new file.txt"`; Refresh Git; edit a file outside the app, refocus | Both files listed; refresh on focus; no timer polling |
| 4.5 | Removal | Remove worktree while the agent runs; stop it; remove again | Refused while running; dirty warning lists files; needs the checkbox; removal deletes folder and records; branch kept unless chosen |
| 4.6 | External delete | Delete a worktree folder in Explorer; refocus the app | Missing flag + "Review stale worktrees…"; prune only on confirm |
| **5** | **Attention and notifications (Phase 5)** | | |
| 5.1 | Claude permission | Claude agent with `--permission-mode default`: ask it to run a shell command; switch to another agent | Solid `!` badge, roll-up counts, toast "needs your permission" |
| 5.2 | Codex turn | Codex agent: short prompt; switch away | Solid badge; toast "Finished its turn" |
| 5.3 | Toast click | Click a toast (banner or Win+N) | Window comes forward; that agent is shown and its badge clears |
| 5.4 | Fallbacks | Custom cmd agent: type `timeout 5 & echo `, press Ctrl+G, then Enter; switch away at once | Dashed (weak) badge "attention?" |
| 5.5 | Toggles | Global notifications off; per-agent off | Badges still show; no toasts |
| 5.6 | Global config | Hash `~/.claude/settings.json`, `~/.codex/config.toml` before and after | Unchanged |
| **6** | **Split view, keyboard, polish (Phase 6)** | | |
| 6.1 | Docking | Drag a sidebar agent to a pane's edge, its centre, the line between two panes, and the outer edge of the pane area; drag a pane by its header to each too; press Esc during one | A shaded preview and compass show the result, and the drop matches. Two columns plus the line between gives three columns; two columns plus the bottom edge gives a full-width row below. Esc changes nothing. Running terminals keep their scrollback |
| 6.2 | Fill panes | Four panes; click a pane, click an agent; repeat for four agents | Each pane shows its agent; focused pane has the accent edge; sidebar marks agents shown in other panes |
| 6.3 | One view per agent | Click an agent already shown in another pane | Focus moves to that pane; no duplicate |
| 6.4 | Heavy output, four panes | Four PowerShell agents in four panes; in each run `1..300000 \| % { "line $_" }` at once; type into each pane and switch panes during it | All four keep rendering; typing echoes in each pane within ~1 s; sidebar and dialogs stay usable |
| 6.5 | Resize panes | While output runs, drag a divider; focus one and press the arrow keys; press Esc during a drag; try to shrink a pane past its minimum | A guide line follows the drag and the panes change on release. Each terminal refits and `mode con` matches the pane. Esc changes nothing. Panes stop at their minimum |
| 6.6 | Close pane | × on a pane header | Pane closes; agent keeps running (sidebar dot green) |
| 6.7 | Persist layout | Quit and restart; also Ctrl+R. Then start from a layout saved by an older version | Same arrangement, sizes, pane contents and focused pane. An older columns, rows or 2×2 layout comes back as it was |
| 6.7a | Four-pane limit | With four panes, drag a fifth agent from the sidebar, then drag a pane by its header | The sidebar agent can only replace a pane (edge arrows dimmed; "Open to the right" disabled). The pane can still move anywhere |
| 6.7b | Locks | In three panes, lock two and focus one of them; click, Ctrl+number and drag other agents; try to lock the last unlocked pane; close the unlocked pane; restart | Agents go to the unlocked pane, marked with a dashed edge. An agent already showing just gets focus. The middle of a locked pane offers no drop, but its edges do. The last lock is disabled. Closing unlocks the most recently used pane. Locks survive the restart |
| 6.7c | Scoped locks | Right-click a pane's lock icon and lock it to its workspace, then its feature, then its project; each time, select agents inside and outside that scope and drag them from the sidebar onto the pane's middle; restart | The menu ticks the current scope; "Lock to feature" is disabled for a workspace outside a feature. The icon shows the scope's name. Agents inside the scope replace the pane's agent, keeping the lock, even while another pane is focused; agents outside go to the unlocked pane, and their drop on the middle isn't offered. The scope survives the restart |
| 6.8 | Deleted agent | Delete an agent shown in a pane | Pane becomes "Empty pane." |
| 6.9 | Ctrl+1..9 | Focus a terminal; press Ctrl+1, Ctrl+3, Ctrl+9 | The 1st/3rd/9th agent (sidebar order) is shown; nothing is typed into the terminal |
| 6.10 | Ctrl+Tab | Ctrl+Tab / Ctrl+Shift+Tab inside a terminal | Next/previous agent; collapsed tree nodes expand to it |
| 6.11 | Panes | Ctrl+Shift+] / Ctrl+Shift+[ in a split | Focus cycles panes; that terminal gets the keyboard |
| 6.12 | Split toggle | Ctrl+Shift+S twice | Single pane ↔ previous split |
| 6.13 | New agent | Select an agent; Ctrl+Shift+N | New agent dialog for its workspace; with nothing selected, a message in the error bar |
| 6.14 | Sidebar / help | Ctrl+Shift+E, then arrows/Tab/Enter; Ctrl+Shift+/ | Focus moves to the tree; shortcut list opens |
| 6.15 | Terminal keys win | In PowerShell: Ctrl+C, Ctrl+R (history search, PSReadLine), Ctrl+\ , Ctrl+Left/Right, Alt+F | All reach the terminal as before |
| 6.16 | Quit confirm | With 2 running agents, close the window | Dialog lists both; Cancel keeps running; Stop all and quit exits; `check-orphans` `OK` |
| 6.17 | Task Manager | `snapshot`, End task on `agent-organizer.exe`, `check` | `OK` |
| 6.18 | Theme | Settings → Theme: Light, Save; then Dark | UI and terminals switch immediately; persists across restart |
| 6.19 | Errors | Start an agent whose CLI path is wrong; stop an agent twice quickly; Remove worktree with a bad state | Readable message in the error bar or dialog every time; Dismiss clears it |
| 6.20 | Startup error | Quit; replace `agent-organizer.sqlite3` in the data folder with a text file; start a **release** build | Message box "Agent Organizer couldn't start" with the reason and path; exit; restore the file afterwards |
| 6.21 | Visual | Look at sidebar, panes, dialogs, review view in both themes and at ~1000×600 | Consistent spacing; readable dots/badges; headers wrap instead of clipping; empty states everywhere |

### 8a. Reviewing changes

| # | Area | Steps | Expected |
|---|---|---|---|
| 8.1 | Open | Select an agent in a Git workspace; click **Review**, then **Show agent**, then the Agents tab | The Git tab opens on that workspace and takes focus. The agent appears beside the changes with its scrollback, and returns to its pane in the Agents tab, still running |
| 8.2 | Speed | On a large repo on NTFS, with Defender on, press Refresh; time it | Record the time. It may be much slower than WSL's filesystem |
| 8.3 | Kinds of change | Edit, delete, rename (`git mv`) and add a file; change a binary file | Each is listed with its status and counts, and shows a patch |
| 8.4 | Uncommitted only | In a linked worktree with a commit and an uncommitted edit, open Changes | Only the uncommitted edit is listed. There's no scope switch |
| 8.5 | Width | Review at full width, with an agent docked, and in a window at minimum size | Narrow views stack the list above a wrapping patch and stack the agent below the changes; wide views put them side by side and scroll sideways |
| 8.6 | Turn end | Agent docked in a review. Ask Claude Code, then Codex, to create a file | The changes and workspace list update when the turn ends, with no click or refocus |
| 8.7 | Agents and panes | In the Git tab, press Ctrl+1; restart the app | The shortcut returns to the Agents tab and shows the agent. A restart returns to the Agents tab |
| 8.8 | Names | Paths with spaces and Unicode, and slash branch names | Listed and patched correctly; Unicode is readable in the patch header |
| 8.9c | Project fetch | In a project with two worktrees of one repository and a `plain` workspace in another, and two remotes on the first repository, click the project's Fetch; repeat with one remote unreachable | One fetch for the worktrees and one for the other repository, and both remotes update. Ahead and behind update on every row. A failure names its workspace |
| 8.9a | Workspace switching | Start a commit on a slow hook; switch workspaces while it's queued. Type a commit message, switch away and back | The commit lands in the original workspace. The typed message comes back |
| 8.9b | Git tab | Use **Review changes** on a workspace; on one inside a collapsed project; collapse a project, including an empty one; go to Agents and back | Opens on that workspace with the tree expanded down to it. Collapsing stops Git status calls for that project. Returning restores the workspace and any docked agent |
| 8.9 | Big patch | Add a text file over 1 MiB; select it | A notice says only the first 1 MiB is shown; the UI stays usable; Task Manager shows no `git.exe` left over |
| 8.10 | Themes | Both themes, with a patch showing | Readable additions, deletions and hunk headers in each |

### 8b. Highlighted diffs

| # | Area | Steps | Expected |
|---|---|---|---|
| 8.11 | CSP | In a **release** build, with DevTools open if available, open a highlighted diff in Unified and Split | Colours and collapsed regions appear; no Content-Security-Policy violation in the console |
| 8.12 | Default by width | Clear the saved choice (`localStorage` `diff-mode`). Review at full width, then with an agent docked, then in a small window | Wide: Unified, and Split is offered. Under 900 px: Unified, no Split. Under 600 px: Git output |
| 8.13 | Load on demand | Fresh start, small window, Changes under 600 px wide. In DevTools' Network tab, select files; then click **Unified** | No `DiffView` chunk until **Unified** is clicked |
| 8.14 | Views | Open a `.rs`, `.ts`, `.svelte`, `.md`, `.cs`, `.cshtml` and `web.config` file in Unified and Split; click an "unchanged lines" bar | Colours match the terminal's. Changes are red and green. The bar expands. Typing changes nothing. There are no accept/reject buttons |
| 8.15 | Remembered | Choose Split; restart the app. Then narrow the pane | Split comes back. Narrower than 900 px it's Unified; narrower than 600 px, Git output. Split returns when there's room |
| 8.16 | Fallbacks | Select a binary file, a file over 1 MiB, an LFS-tracked file, a line-ending-only change, a rename with no edit, and a symlink | Git output with one line saying why. An LFS file makes no network request (no `git-lfs.exe` in Task Manager) |
| 8.17 | Agent working | Scroll down a highlighted file with an agent beside it. Have the agent edit that file, then an unrelated one | The view updates at the end of the turn and stays near the same line. The unrelated edit doesn't disturb it |
| 8.18 | Line endings | With `core.autocrlf=true` and a CRLF file, change one line | One line is marked, not the whole file |
| 8.19 | Heavy change | Change thousands of scattered lines in a large file, with a terminal printing beside it. Select it, scroll it, then compare the counts in the list with the marked lines | The view opens within about a second, the terminal never visibly stalls, and the marks match Git's counts |
| 8.20 | Themes | Switch theme with a highlighted diff open, in Unified and Split | The open view restyles at once and stays readable |

### 8c. Local Git

| # | Area | Steps | Expected |
|---|---|---|---|
| 8.21 | Stage | Click the box on an edit, a deleted file, an untracked file and a rename; click a partly staged box | Each ticks at once and `git status` agrees. A partly staged file becomes fully staged. Clicking again unstages |
| 8.22 | Commit | Stage a file; type a message starting with `-`; press Ctrl+Enter | The commit has that exact message, the box empties, and the list and workspace row update |
| 8.23 | Refusals | Commit with nothing staged; with a failing `pre-commit`; during a merge conflict | Git's reason is shown, including the hook's output. During a conflict Commit is disabled, says why, and that file's box is disabled |
| 8.24 | Slow hook | Add a `pre-commit` that sleeps for 30 s. Commit, then start another agent and press Refresh | "Committing…" shows. The agent starts at once. Refresh works. Stage and branch controls wait |
| 8.25 | Signing | With `commit.gpgsign=true` and a key that needs a passphrase, commit | It works or fails with a readable error. It never waits silently past 10 minutes |
| 8.26 | Hook tools | Use a `pre-commit` that runs a real tool from your PATH, such as `npx lint-staged`, starting the app from the Start menu | It behaves as it does in a terminal, or the error says the tool wasn't found |
| 8.31 | Removal | During a slow hook in a worktree, choose Remove worktree | Refused with a message. It works once the hook finishes |
| 8.32 | Timeout | Add a `pre-commit` that sleeps for an hour, and commit; wait 10 minutes | It stops with a message. Task Manager shows no `git.exe` or `sh.exe` left from it |

### 8d. Send to agent

These rows are pending manual Windows verification; see `docs/phase8d-report.md` for automated checks.

| # | Area | Steps | Expected |
|---|---|---|---|
| 8.33 | Hunk and file | With one running agent, click a Git hunk's Send, then Send file | The terminal is focused with the path/range and a trailing space. Nothing is submitted |
| 8.34 | Selection | Select current lines in Unified, then the right side of Split; select only the left side; clear the selection | Send selection uses current lines. A selection ending at the next line's start excludes it. Left-only and empty selections send the whole file |
| 8.35 | Targets | Try with zero, one and several agents, including a stopping agent and an agent in another workspace | Zero disables with a reason; one sends directly; several offer a keyboard-accessible menu. Stopping and other-workspace agents are excluded |
| 8.36 | Hidden terminal | Send to an agent not in a pane, with substantial scrollback; close its pane or restart it while replay is pending | The agent docks beside Changes; delivery waits for replay and happens once. Closing or replacing the session reports failure and doesn't send to the replacement |
| 8.37 | Deleted hunks | Send a zero-current-line hunk to Claude Code, Codex, PowerShell and `cmd`; repeat with a hunk containing literal `ESC[201~`, CR, DEL and C1 bytes | Multiline text is refused when bracketed paste is off. When on, controls are stripped, the hunk is fenced, and nothing is submitted. An oversized hunk is capped at 16 KiB with a notice |
| 8.38 | Paths | Send from a subfolder workspace, a linked worktree and a UNC folder; use spaces and Unicode; test a control-character filename on a filesystem supporting it | Paths resolve from the target session's folder, using `../` as needed. Control-character paths are refused |
| 8.39 | Docking and errors | With one agent docked, Send to another; then simulate a failed attachment or input write | The target replaces the docked agent. Delivery failures remain visible in the app's error bar |

### 8e. Network Git and cancellation

These rows require manual Windows desktop verification. Automated local remotes, HTTP authentication
challenges, credential-helper waits and SSH command shims are recorded in `docs/phase8e-report.md`.
Use throwaway repositories for cancellation and divergence tests.

| # | Area | Steps | Expected |
|---|---|---|---|
| 8.40 | Fetch and pull | Push a commit from a second clone; Fetch, then Pull | Fetch updates behind count only; Pull fast-forwards files and clears behind count |
| 8.41 | Pull guards | Pull with a running agent; cancel, then Pull anyway. Repeat after diverging branches and with overlapping dirty edits | Names the agent; Cancel changes nothing. Confirmed clean pull works; divergence/overwrites are refused, without auto-stash or rebase |
| 8.42 | First push | Push a new branch with origin, a sole differently named remote, no remote, two non-origin remotes, then detached HEAD | First two set upstream. Others refuse with a readable reason. Non-fast-forward rejection stays rejected |
| 8.43 | HTTPS credentials | From a Start-menu launch, fetch/pull/push an HTTPS test remote with cached credentials, then an account needing Git Credential Manager's own window | Works or shows Git's reason and terminal hint. The app never asks for a password. Record GCM window behavior |
| 8.44 | SSH credentials | Fetch/pull/push over SSH using a passphrase-protected key, an unknown host and a configured core.sshCommand | Existing SSH config is respected. Each works or errors clearly. A wait always responds to Cancel |
| 8.45 | Cancel tree | Run a hanging pre-push/pre-commit hook or filter that starts a child; Cancel | Git and its children exit; UI stays responsive. Files/remote refs may already have changed. A leftover lock is reported, never deleted automatically |
| 8.46 | Left the tab | Go to the Agents tab during a slow action; use the global Cancel control; reopen Changes | The action remains listed until cleanup, cancels once and the reopened pane refreshes |
| 8.47 | Quit | With Git actions in two worktrees and a running agent, close the app; dismiss, then close and confirm. Repeat with no sessions | Dialog lists action/workspace/path and sessions. Dismiss leaves work running. Confirm stops the trees before exit |
| 8.48 | Completion race | Let an action finish while the quit dialog is open; dismiss or confirm. Start a new action after a previous cancellation completed | No stuck dialog or accidental cancellation of the new action; all controls recover |

### Run log

| Date | Machine | CLI versions | Result |
|---|---|---|---|
| 2026-10-31 | — | — | **Not run on Windows in Phase 6.** The session ran on a native Ubuntu 24.04 machine with no Windows host or `cmd.exe` (see "Phase 6 verification"). Rows 1–5 were exercised on Windows in Phases 1–5 (records below); rows in section 6 and a complete pass are pending. |

## Phase 6 verification — 2026-10-31

Environment: **Ubuntu 24.04 (native Linux), not Windows.** Earlier phases ran from WSL with a
Windows host via `scripts/win.sh`; this machine has none. Rust 1.99.1, Node 26.7.0 (Linux),
webkit2gtk 4.1 dev packages installed for the build. CLIs present on this Linux machine:
`claude` 2.1.316, `codex-cli 0.166.0`. Not used: no provider flags changed in this phase.
The Windows CLI versions were not re-checked (last: Claude Code 2.1.316, codex-cli 0.159.2, Phase 5).

### Automated checks (Linux)

| Check | Result |
|---|---|
| `npm run check` (svelte-check, fail on warnings) | Pass, 0 errors / 0 warnings |
| `npm run lint` | Pass |
| `npm test` | Pass, 47 tests (new: pane layout ×9, shortcuts ×3, agent order, status dots) |
| `npm run build` | Pass |
| `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` | Pass |
| `cargo test` | Pass: 86 unit, 9 agents, 7 attention, 8 Git, 10 sessions |
| `cargo test --test sessions four_flooding_sessions_with_views_stay_responsive` | Pass ×4 runs: four shells, each flooding (`yes \| head -n 4000000`) with an acking view attached (a 2×2 split); each answered a command in 12–46 ms while 6–8 MiB per pane flowed and the floods continued |

**Not compiled for Windows in this phase:** the new `platform/dialog.rs` `MessageBoxW` call (checked
against the `windows-sys` 0.61.2 source: signature, `HWND = *mut c_void`, `MB_*` constants and the
`Win32_UI_WindowsAndMessaging` feature), and the Windows branch of the new flood test (`start /b
powershell …`). Run the Windows gates above first.

### Visual check (Linux, mocked backend)

No Windows window and no Linux screenshot tool was available (GNOME on Wayland). The **real
frontend** was served by Vite with `@tauri-apps/api/mocks` standing in for the backend (sample
tree, sessions with every status and both attention strengths). Headless Firefox captured
screenshots: 2×2, two stacked, three side by side at 1100×600, light theme, no projects.
This found and fixed three bugs before they shipped:
- every arrangement used the 2×2 template (a `.grid.grid` selector matched all layouts);
- sidebar leaf rows were taller than branch rows (glyph fallback metrics in the hidden chevron);
- narrow pane headers clipped their buttons (now they wrap).

The mock harness was deleted afterwards. Terminal content didn't render in that harness, so
xterm.js inside panes, focus handling, the shortcuts and the WebView2 behaviour are **not**
covered by it. They are covered only by unit tests until the Windows checklist runs.


---

# Per-phase records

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

## Phase 4 verification — 2026-10-31

Git 2.43.0 on WSL; Windows Git version and UI results are recorded below. Agent lifecycle checks
use the existing custom-command provider (`sh` on WSL, `cmd.exe /d /q` on Windows), with real PTYs
and real temporary repositories. No Claude/Codex flags changed and no model prompts were sent;
provider CLI versions were not re-tested in this phase (last checked in Phase 3 above).

### Automated checks

- Frontend: `npm run check`, `npm run lint`, `npm test` (30 tests), `npm run build`.
- Rust: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Windows equivalents run via `scripts/win.sh` in the existing Windows checkout.
- Parser fixtures: captured Git 2.43.0 NUL-delimited porcelain, stored as escaped text under
  `src-tauri/src/git/fixtures/`, plus conflict, ignored, detached/unborn and newline/tab cases.
- Eight real-repository integration tests in `src-tauri/tests/git_worktrees.rs` cover:
  - new branch + existing branch; optional feature; configurable/default/explicit destinations;
    spaces in paths and slashes in branches; listing, import, duplicate refusal, persistence;
  - real status: modified, renamed and Unicode untracked files; diverged upstream ahead/behind;
    detached HEAD; ignored-file removal protection;
  - running-agent refusal even through another project's alias of the same folder; shell writes
    visible in status; stop, confirm, then remove;
  - changed-preview refusal, dirty confirmation, deletion of saved agents only after Git succeeds;
  - external deletion, no automatic prune, explicit reviewed prune, saved missing records kept;
  - merged-only branch deletion by default; unmerged branch kept with warning or deleted with
    separate consent; main/locked trees, invalid refs and existing destinations protected;
  - slug collisions refused without overwriting files.

### Manual Windows checklist

Use a disposable repository with one commit and a local branch not currently checked out.

1. Create a project rooted in a path containing spaces. Add a feature, then New workspace →
   Create Git worktree → new branch `feature/phase4`; leave destination blank. Check the sibling
   `<repo>.worktrees/branch-feature-phase4` folder, feature grouping and current branch in the panel.
2. Create another worktree using an existing local branch. Verify checked-out branches are disabled.
   Try a bad branch name and an existing destination: files should remain intact and errors appear.
3. Forget that workspace (files remain), then import it from New workspace → Import existing Git
   worktree. Try importing it twice; the duplicate must be refused. Check non-Git project modes
   disable Create/Import while normal folder workspaces still work.
4. Add a custom `cmd.exe` agent to a worktree and start it. Type
   `echo changed>tracked.txt` and `echo new>"untracked file.txt"`. Refresh Git: both appear. Edit
   a file outside the app, switch back, and verify focus refresh. No periodic refresh should run.
5. Remove worktree while its agent runs: refusal. Stop it and open removal again: verify the dirty
   warning lists the tracked and untracked files. Cancel; files must remain. Submit without checking
   confirmation; removal must not proceed. Check consent and remove: folder, saved workspace and
   its agents disappear. The branch remains unless its deletion was explicitly selected.
6. For a branch with unmerged commits, select branch deletion without the extra consent: the
   worktree is removed, but the branch remains with a warning. Recreate a worktree from it and
   repeat with unmerged-branch consent: branch deletion succeeds.
7. Delete another worktree outside the app. Return to the app: missing flag and stale-worktree
   review are offered. Cancel pruning and verify Git still lists it. Confirm pruning: only stale
   unlocked registrations disappear; saved workspaces/agents remain missing; branches remain.
8. Set a worktree base path in Settings, restart, create another tree, and verify the setting is
   used. Try a locked worktree: the app must refuse disk removal and must not silently unlock it.

Automated UI execution and remaining limitations are recorded in the Phase 4 report.

### Results and actual Windows UI run

All checks above passed on WSL and Windows. Final counts: 58 WSL / 59 Windows Rust unit tests,
9 agent/persistence integration tests, 8 Git/worktree integration tests, 9 WSL / 13 Windows
terminal/process integration tests, and 30 frontend tests. Windows retains the two existing opt-in
ignored tests. After the final Git read/removal coordination change, Rust lint and the eight Git
integration tests were rerun on both platforms; Windows unit tests and the debug build also passed.

Windows Git: **2.51.0.windows.1**. An ad hoc Node/CDP driver (outside the repository) exercised the
real debug app with a throwaway SQLite data directory and Git repo; no mocked Tauri commands:

- Created project → feature → new worktree `feature/ui-slash` from dialogs. Both repo and parent
  temporary paths contained spaces. Added `cmd.exe /d /q` through the agent dialog, started it,
  and typed tracked/untracked file writes through xterm's browser input events.
- Git panel displayed the branch and changed files. Removal while running showed the backend
  refusal. After Stop, the dialog showed both filenames and the explicit uncommitted-changes
  warning. Submit without consent and Cancel preserved the directory. Consent + Remove deleted
  the folder and saved workspace/agent. Screenshot inspected.
- Created from `feature/existing`, forgot the saved workspace (folder stayed), and imported it
  through the existing-worktree selector. Deleted that folder outside the app, dispatched window
  focus, observed missing/stale detection, then confirmed prune. Git kept only the main worktree;
  the saved imported workspace remained missing.
- Final driver exited successfully. Temporary artifacts were under
  `C:\Users\cpamp\AppData\Local\Temp\ao phase4 UI UdY2Ec`; screenshot `dirty-warning.png`.
  The test app and its Vite server were stopped. Earlier driver attempts were corrected for
  terminal-attachment timing and a transient Windows cwd handle during external deletion.
  That handle observation also led to serializing app Git reads with disk removal.
- A Windows build initially hit an executable file lock while the UI probe was running. It passed
  after the probe closed. No such failure remains in the final checks.

Not verified: a human keyboard/Alt-Tab walkthrough (focus was dispatched by CDP), packaged release
installation/Explorer launch, network-drive paths, or an authenticated Claude/Codex conversation
inside a worktree. The custom-command agent exercised the shared real ConPTY/session path.

## Phase 5 verification — 2026-10-31

| CLI | Windows executable | Version / evidence |
|---|---|---|
| Claude Code | `C:\Users\cpamp\.local\bin\claude.exe` | `2.1.316 (Claude Code)`; `--help` (`--settings`), hooks reference, `-p` probe |
| Codex CLI | `C:\nvm4w\nodejs\codex.cmd` | `codex-cli 0.159.2`; `--help` (`-c`), binary strings (`notify` payload), `exec` probe |

Findings and probes are in decisions (Phase 5 findings, D35–D40). Model prompts were sent on the
user's accounts only where the exit criteria require them: one `claude -p --model haiku` probe,
one `codex exec` probe, two short Claude Haiku turns and one Codex turn in the app.

### Automated checks (Windows and WSL)

| Check | Result |
|---|---|
| `npm run check`, `npm run lint`, `npm run build` | Pass |
| `npm test` | Pass, 33 tests (tree attention roll-ups, attention labels) |
| `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` | Pass |
| `cargo test --lib` | Pass, 86 Windows / 85 WSL |
| `cargo test --test attention` | Pass, 7 (Windows: named pipe + ConPTY; WSL: Unix socket + PTY) |
| `cargo test --test agents` / `git_worktrees` / `sessions` | Pass, 9 / 8 / 13 Windows (2 opt-in ignored), 9 WSL |

New coverage:

| Area | Tests |
|---|---|
| Hook payload parsing (`notifications/events.rs`) | captured Claude `Stop` and Codex `agent-turn-complete` payloads; documented `permission_prompt`; every notification type mapped or ignored; malformed input; message cleanup |
| State transitions (`notifications/attention.rs`) | raise on unfocused, ignore focused, clear on focus, fallback can't replace hook, hook upgrades fallback, same-strength replacement, repeats ignored, 10 s debounce across episodes, quiet only after ≥ 4 KiB unfocused output, focused output resets, setting off |
| BEL detection (`notifications/bell.rs`) | plain bells; OSC title/hyperlink/OSC 9 terminators; ST; DCS/APC; chunk boundaries; CAN |
| IPC (`platform/ipc.rs`) | 8 concurrent clients; oversized message dropped; unique endpoints; missing endpoint fails |
| Providers | Claude settings file (exec-form hooks, no `"` in args, idempotent); Codex `-c notify` TOML literal; `'` in path refused; custom has none |
| End to end (`tests/attention.rs`, real helper binary) | hook typed **inside** a session's shell reaches the app (env inheritance) and notifies; focus clears; focused agent ignored; background window counts as unfocused; debounce; per-agent and global toggles keep badges; unknown/stopped/malformed events ignored; BEL through a real PTY (ConPTY on Windows), upgraded by a hook, ignored when disabled; quiet after activity, not for the focused agent; hook args placed before `--session-id` and before Codex `resume` |

### Actual Windows app run

Debug build, Windows Vite server, throwaway `AGENT_ORGANIZER_DATA_DIR`, WebView2 debug port and an
ad hoc CDP driver (outside the repository; it clicked sidebar rows and buttons and sent terminal
input through `write_input`). Artifacts and screenshots are in
`C:\Users\cpamp\AppData\Local\Temp\ao-phase5\ui`. The app window was not in the foreground for most
of the run (`document.hasFocus()` false), so every agent counted as unfocused.

1. **Claude Code permission prompt.** Claude agent (`--model haiku --permission-mode default`) in
   `ui\claude work`. Prompted "Use the Bash tool to run exactly this command: echo again >
   phase5b.txt", then selected another agent. Result: `attention = {reason: permission, strength:
   hook, message: "Claude needs your permission"}`. The sidebar showed `!` "needs attention" on the
   agent and a count of 1 on its workspace and project. A toast "Claude — Claude needs your
   permission" appeared in Windows' toast history; `phase5b.txt` was not created while the prompt
   waited. A first attempt ran in the account's default *auto* mode, so no permission was asked.
   That run still produced a `Stop` → `turn_complete` badge and a "Finished its turn" toast.
2. **Codex turn completion.** Codex agent in `C:\Users\cpamp` (already trusted in the user's config,
   see below), prompted "Reply with just the word hi", then another agent selected. Result:
   `turn_complete`/`hook` attention, badges (project count 2), toast "Codex home — Finished its turn".
   Earlier, a Codex session left at its trust prompt with the window in the background produced the
   weaker `quiet` signal ("Output went quiet (may be waiting)").
3. **Global config unchanged.** A baseline of SHA-256 hashes and copies was taken at 11:02, before
   any probe. After the run: `~/.claude/settings.json`, `~/.codex/config.toml` and `config.toml.bak`
   hashes identical; `diff` against the copies empty; `~/.claude/settings.local.json` and
   `~/.codex/hooks.json` still don't exist. `~/.claude.json` (Claude Code's state file, rewritten on
   every run) changed only in counters/caches and one `projects` entry for `ui\claude work` with
   `hasTrustDialogAccepted`, from accepting Claude's own folder-trust dialog. Its hook-named keys
   are feature-flag cache entries, identical to the baseline. Codex's trust prompt for `ui\codex
   work` says "Your trust decision will be saved", so it was quit without answering and Codex was
   run in an already-trusted folder instead.
4. **Focus clears attention.** With the window focused, selecting the flagged Claude agent cleared
   its attention (`attention: null`, badge gone). Emitting `attention-activate` (what a toast click
   sends) expanded the collapsed workspace and selected the agent.

### Not verified

| Item | Why | How to check |
|---|---|---|
| Clicking a real toast focuses the app and agent | Toast banners didn't appear on this machine during the run (likely Do Not Disturb; toasts went straight to Notification Center). The user chose to skip clicking. The UI half (event → reveal + select → clear) was exercised; the WinRT `Activated` → window focus path was not. | Run `npm run tauri dev`, start an agent, send a prompt, switch to another agent and another app. Click the toast (or open it from Win+N): the window comes forward with that agent selected and its badge cleared. |
| Activation from Notification Center after the banner is gone | Dev builds use PowerShell's AUMID (D40). | Same as above, clicking from Win+N. |
| Installed (bundled) build's toast identity | Not packaged this phase. | Install a bundle, trigger a notification, check the app name shown and the click. |


## Session tracking — 2026-11-05

- `cargo test --manifest-path src-tauri/Cargo.toml`: **221 tests passed**, including real
  PTYs, the hook helper binary, local IPC, SQLite persistence, early startup hooks, `/clear`
  lifecycle payloads, interactive resume, concurrent agents, retired-ID completion events,
  ignored exited-session events, and stale running-agent edits. Provider executables are
  stand-ins; these tests do not require accounts or model calls.
- Frontend: **160 tests passed**; `npm run check`, `npm run lint`, and `npm run build` passed.
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`, targeted
  rustfmt checks for changed Rust files, and `git diff --check` passed.
- Installed **Codex CLI 0.159.2** recognizes the session-only `hooks.SessionStart` override;
  `hooks/list` reports it as requiring trust. A separate isolated TUI probe confirmed a
  `SessionStart` payload with `source: startup`, followed by a different UUID with
  `source: clear` when the first prompt after `/clear` was submitted. `/clear` alone produced
  no new lifecycle payload. The probe used a helper directory with spaces, a temporary
  `CODEX_HOME`, a local dummy HTTP endpoint, and test-only hook-trust bypass for its fixed
  script. It used no account credentials or real model service. The app injects no bypass.
- Live Claude CLI and native Windows desktop verification remain manual; Claude is not
  installed in this environment. Real provider conversation resume was not exercised.

Manual follow-up on Windows with both CLIs:

1. Start an agent; for Codex, review and trust the organizer's `SessionStart` hook in `/hooks`.
2. Send a prompt and check that Edit agent shows the conversation UUID, even while focused
   and with notifications disabled. The live ID field is read-only.
3. Use `/clear`, then send a prompt; check that the new conversation ID replaces the old ID.
4. Stop the agent and Resume; verify that the post-clear conversation is restored. Repeat
   after restarting the organizer, and with two agents sharing one workspace.
5. For Codex without trusting hooks, verify that completed-turn notifications do not enable
   Resume. Trust the hook and send a prompt to capture the root ID. Exit after `/clear` before
   the next conversation reports an ID: the previous saved ID remains.


### Follow-up: Windows internal-run UUID regression (D65)

The initial session-tracking suite allowed notify-based ID capture; a real Windows report
exposed that assumption as unsafe. Windows Codex 0.166.0 logs contained the reported bad UUID
for an internal run, while the saved thread index and transcript contained a different main
conversation UUID. Neither the real thread nor its transcript was deleted or modified during
diagnosis. The regression suite now rejects unknown/mismatched notify IDs and transcript-less
lifecycle events. The user can recover the existing conversation by entering its saved root
UUID in Edit agent, then enabling the trusted SessionStart hook for future tracking.


Validation after D65: **121 Rust unit/attention integration tests passed**, including the
new ephemeral-session regression; **160 frontend tests passed**. Svelte/type checks, ESLint,
production build, Clippy with warnings denied, targeted rustfmt, and diff whitespace checks
also passed. Existing Windows user data was inspected read-only and left unchanged.

## Bundled ConPTY and multi-line paste (D67)

| # | Area | Steps | Expected |
|---|------|-------|----------|
| 9.1 | Windows 10 paste | On Windows 10, paste a multi-line stack trace into Claude Code with Ctrl+V and with right-click Paste | The whole trace arrives as one paste; no dialog |
| 9.2 | Bundled ConPTY in use | Start a session, then check its process tree in Task Manager or Process Explorer | `OpenConsole.exe` (not `conhost.exe`) hosts the session |
| 9.3 | Paste guard | Paste multi-line text into PowerShell or `cmd` | Dialog shows the line count. Cancel sends nothing, Paste as one line sends the joined text with no Enter, Paste anyway sends it as-is |
| 9.4 | Single line | Paste one line with no line break into any session | Pasted directly; no dialog |

## Organizer MCP (D69) — 2026-11-24

### Automated (WSL2 Linux)
- `cargo test`: unit tests for the transport (`platform::rpc`: round trip, oversized frames,
  slow clients timing out without blocking others, connection cap, `0700`/`0600` modes), tokens,
  protocol, bridge JSON-RPC handling, tool schemas, ANSI stripping and prompt sanitizing,
  provider MCP arguments and the `--` prompt separator, migration 0004.
- `cargo test --test organizer` (Unix only): a shell stands in for the CLIs. Covers default off,
  the token canary in the app's environment never reaching a launch, reserved names refused,
  scope and identical not-found errors on every ID-taking tool, unknown argument fields refused,
  feature creation, `start_agent` with a prompt starting with `-`, children without tokens,
  `send_prompt` busy/delivered/user-typing, "not started by you", both limits, `stop_agent`, the
  real `organizer-mcp` binary run from inside the CLI's shell, toggle-off revocation, stale tokens
  after relaunch, and no token in SQLite or the organizer config folder.
- `rpc.rs` type-checks and passes clippy for `x86_64-pc-windows-msvc` (in a scratch crate; the
  full crate's C dependencies don't cross-compile here).

### Manual checklist (not yet run)
Use a throwaway `AGENT_ORGANIZER_DATA_DIR`, a project with two Git repos, and record CLI versions.
1. Claude Code agent: Edit agent → Organizer MCP on → status "On from the next launch" → start.
   Status "Active"; `/mcp` lists `agent_organizer`. Ask it to call `get_context`.
2. Ask it to create a feature over both repos, start a Codex agent in the feature folder with a
   prompt, wait for idle, read its output, send a follow-up, then stop it. The sidebar shows each
   step live.
3. Repeat 1–2 with a Codex coordinator (check that `env_vars` passes the token: `get_context`
   succeeds).
4. Turn the setting off while it runs: the next call fails, status "Revoked". Restart: the tools
   are gone.
5. `send_prompt` while the target is at a permission prompt → `busy`.
6. Windows: run `cargo test` (rpc, protocol) natively; repeat 1–2 with `claude.cmd`/`codex.cmd`
   shims and with native executables.

### Follow-up: results, waiting, Windows prompts (D70, D71) — 2026-11-24
- Unit: `TurnLog` transitions, hook final messages and the idle reminder, npm shim parsing.
- `tests/organizer.rs` now also covers: prompted launch `working`; `wait_for_agent` timing out,
  reaching `attention` for a permission request while the target is focused, and waking on a later
  turn-complete event with its result; `get_agent_result` (count, `maxBytes`); `send_prompt` busy on
  permission; `contextFromAgentId` handoff and the size limit; `stop_agent` waiting until `exited`.
- `tests/organizer_prompts.rs` (Unix): real providers, multi-line special-character prompt, Codex
  through a `.cmd` shim.
- Manual (Windows, not yet run): repeat the original P0 with `C:\nvm4w\nodejs\codex.cmd` and a
  multi-line prompt; a non-npm `.cmd` wrapper to exercise the prompt file; Claude Code permission
  prompt → `waiting_permission`; Codex long turn → `wait_for_agent` beyond 60 s.
