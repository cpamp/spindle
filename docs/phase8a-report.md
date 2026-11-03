# Phase 8a report — 2026-11-01

Phase 8a (the Git output view) is implemented. The Rust gates and frontend gates pass on Linux, apart
from one intermittent test failure that also happens without this change. The Git tests pass on
Windows. **The app itself was not run:** the UI was driven in headless Chromium against the real
backend through a stand-in for Tauri's IPC, so nothing has run in WebView2 and the manual checklist
is still open. The IPC test `delivers_messages_from_concurrent_clients` fails intermittently on
Windows; see "Test failures".

## Built

- **Scopes.** `uncommitted` compares against `HEAD`, or the empty tree with no commits. `branch`
  compares against the merge base with the main worktree's branch, and says why when it's unavailable
  (on that branch, detached, no merge base). Both include uncommitted work.
- **`workspace_changes`.** A sorted list of files with status, original path, line counts, binary flag
  and staged state, plus branch, upstream and ahead/behind. Stops at 2,000 files, with a notice.
- **`file_patch`.** Standard `git diff` output, with literal pathspecs, both paths for a rename, and
  `--no-index` for untracked files. Paths are validated, and symlinks aren't followed.
- **The capped runner.** Stops reading at 1 MiB on a line boundary, kills Git and drains stderr
  meanwhile. The UI shows a notice.
- **Changes pane.** Branch, ahead/behind, scope switch, file list, patch, Refresh. Read-only. Lines
  wrap in panes under 600 px and scroll sideways in wider ones, with the list above the patch or beside
  it to match. Drawn as text nodes only.
- **Pane model.** A pane shows an agent, a workspace's changes, or nothing. Saved as `{ changes: id }`;
  older layouts still load. Showing an agent doesn't replace a Changes pane. A focused Changes pane
  drives the Git panel and sidebar highlight. Deleted workspaces empty their panes.
- **Review changes** button in the Git panel, which stays as the summary.
- **`workspace-changed`.** Sent when a hook reports a finished turn, before D37's focus filter, through
  `SessionEvents`. The pane and Git panel refresh, coalesced over 250 ms.
- **Env hardening.** `GIT_OBJECT_DIRECTORY` and `GIT_ALTERNATE_OBJECT_DIRECTORIES` are also removed.
- **Docs.** D47, an architecture section, checklist rows 8.1–8.10.

No new dependencies. Bundle: 611.6 KB, 168.6 KB gzipped.

## Verification (what was actually run)

| Check | Linux (Git 2.43.0) | Windows (Git 2.51.0, via `scripts/win.sh`) |
|---|---|---|
| `npm run check`, `lint`, `test` (67), `build` | Pass | Not run |
| `cargo fmt --check`, `clippy --all-targets -D warnings` | Pass | Not run |
| Unit tests | 98 pass | 96 pass; 1 of the runs failed (see below) |
| `tests/git_changes.rs` (new) | 21 pass | 19 pass (2 are Unix-only) |
| `tests/attention.rs` | 8; 1 intermittent failure (see below) | 8 pass, in the one full run |
| `tests/git_worktrees.rs` | 8 pass | 8 pass |
| `tests/agents.rs`, `tests/sessions.rs` | 9 and 10 pass | Not run |

`git_changes.rs` covers both scopes with edits, deletes, renames, binary and untracked files; no
commits, detached HEAD, on main, no merge base; a subfolder workspace and a linked worktree;
`autocrlf`, `diff.external` and `color.ui=always`; literal pathspecs; path validation and symlinks;
truncation with no process left running (the process check is Linux-only); and the file limit.
`pathspecs_are_literal` does nothing on Windows, where `*` and `:` aren't valid in file names.

**UI, 35 checks, all passing, no console errors.** The real Svelte frontend in headless Chromium 156,
with IPC bridged over HTTP to the real `SessionManager` on real repositories. Only Tauri's transport
was replaced. It clicked through Review changes, file selection, both scopes, narrow and wide panes,
both themes, a 2×2 grid, a burst of events, a reload, a saved pane for a deleted workspace, and a file
containing `<img onerror>` and `<script>`. The harness isn't in the repo.

The screenshots caught two bugs the checks had missed, both fixed: the header read `root· main`, and
the Git panel kept listing a removed file after the pane's Refresh.

New probes found two cases the plan didn't cover: `--no-index` on a nested repository exits 1 with
only an error, and `git rm --cached` lists one path as both deleted and untracked. Both are handled
and tested (D47).

## Test failures

Neither failure is caused by this change, as far as measured, but neither is resolved.

| Test | Result | Evidence |
|---|---|---|
| `attention::bell_is_a_weak_signal_that_a_hook_event_upgrades` (Linux) | Intermittent: `no Bell attention: None` | 3 of 10 runs with this change; **4 of 15 on unmodified `HEAD`**. Passes alone (3 of 3). |
| `platform::ipc::tests::delivers_messages_from_concurrent_clients` (Windows) | Intermittent: `Timeout` at `ipc.rs:271` | 2 failures in 5 runs, some under build load. `platform/` is unchanged by this phase. **Not measured on unmodified `HEAD`.** |

Likely cause of the bell failure, from reading the code but not confirmed: the script rings the bell at
once, and `Inner::raise` drops a signal whose session isn't registered yet. If so, it's a real but
small bug: a bell in the first moments of a session is lost.

The IPC test covers the path hook events take, so a real lost or delayed message there would mean
missed attention and missed `workspace-changed`. That is worth checking.

## Not verified

- **Anything in the real app or WebView2:** checklist rows 8.1–8.10, including production CSP.
- **Tauri's command layer for the new commands.** The bridge called `SessionManager` directly, so the
  `git_command!` wrappers, handler registration and `originalPath` argument mapping compiled but never
  ran. They follow the same pattern as existing commands.
- **The real `workspace-changed` path end to end.** The backend half ran with the real hook helper and
  a recording `SessionEvents`. The frontend half ran with a synthetic event. `TauriEvents`' `emit`
  between them didn't run, and neither did real Claude Code or Codex turns.
- **Speed on Windows.** `workspace_changes` runs about 7 Git processes. NTFS and Defender timings are
  row 8.2. Rendering a full 1 MiB patch (about 10,000 lines in the test) worked but wasn't timed.
- **Windows symlink behaviour, and non-UTF-8 file names end to end.** The symlink test is Unix-only;
  non-UTF-8 output is only tested in the parsers.

## Known issues and limitations

1. **The branch scope depends on what the main worktree has checked out** (plan rule). With a single
   checkout on a feature branch, or a main worktree on a feature branch, there's no comparison with
   `main`. See question 1.
2. Reads have no timeout, like the existing status read. A hung Git process, such as a stuck
   `textconv`, would hold the lifecycle lock and block agent starts.
3. In the 280 px file list, a long row's counts can wrap to a second line. Cosmetic; 8c replaces the
   staged label with a checkbox.
4. Status and file-list output isn't capped while being read, only after merging. Very large untracked
   folders cost memory briefly.

## Deviations from the plan

- `ChangesPane` has no branch menu, commit box or action line (8c), or view switch (8b), as those
  sub-phases add them. Staged state shows as a label until 8c's checkboxes.
- Additions, all in D47: `-c core.quotepath=off` on patches, `U` for conflicts, `refreshWorkspace`, and
  extra fields in the `workspace_changes` result.
- `node_modules` lacked `@tauri-apps/plugin-dialog`, which already failed `npm run check`. `npm ci`
  fixed it; no tracked files changed.

## Open questions

1. Should the branch scope compare against something steadier than the main worktree's checkout? I'd
   suggest `origin/HEAD`, falling back to today's rule. It's a small change, and better made before 8c
   adds checkout, which makes a main worktree on a feature branch more likely.
2. Do you want the bell race fixed now? It's small and makes the Linux suite reliable, but it's outside
   8a, so I left it.
3. Please run rows 8.1–8.10 on Windows, and look at the IPC test's failure rate on the commit before
   this one.

Stop here.
