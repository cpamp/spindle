# Phase 8e report — 2026-11-02

Phase 8e is implemented. Automated checks pass on Linux, and the Git-action integration suite passes
with Windows Git. Real Credential Manager windows and SSH passphrase/unknown-host interactions remain
manual checks; they have not been claimed as tested.

## Built

- Fetch, fast-forward-only Pull, and Push in the Changes pane, including when the working tree is clean.
- Pull requires an upstream and reuses the running-agent confirmation. It explicitly disables rebase
  and auto-stash even when configured in the repository. Divergence and overlapping dirty work refuse.
- Push refuses detached HEAD. With no upstream, it chooses origin or the sole remote and sets upstream;
  absent or ambiguous remotes give a terminal instruction. Rejected pushes retain Git's reason.
- Cancel for every tracked local and network Git write, including hooks and filters. Unique operation
  IDs keep a delayed cancellation from cancelling a later action in the same work tree.
- A global running-action list, with workspace names and Cancel, survives closing Changes. The pane
  also shows the current action and cancellation control. State refreshes on events, without polling.
- Quit reads the backend list and warns with both running sessions and Git actions, including their
  workspaces and paths. Backend shutdown cancels operations and waits for process cleanup before exit.
- Completion emits workspace refresh events on both success and error. Existing busy/removal guards,
  the ten-minute timeout, and independent agent starts remain in place.
- Network errors include a terminal hint for credentials or SSH confirmation. Git's credential helpers
  and core.sshCommand are preserved; terminal prompting remains disabled.

## Verification

| Check | Result |
|---|---|
| `npm run check` | Pass; no errors or warnings |
| `npm run lint` | Pass |
| `npm run test` | 113 tests pass across 19 files |
| `npm run build` | Pass; diff viewer remains a separate lazy chunk |
| `cargo fmt --check` | Pass |
| `cargo clippy --all-targets -- -D warnings` | Pass |
| Full `cargo test`, Linux / Git 2.43.0 | Pass: 107 unit, 9 agents, 9 attention, 35 Git actions, 37 changes, 8 worktrees, 10 sessions |
| `cargo test --offline --test git_actions`, Windows / Git 2.51.0.windows.1 | 34 pass; the literal-star filename test is Unix-only |
| `git diff --check` | Pass |

Linux's first full suite was blocked by the sandbox's socket restrictions in existing IPC tests.
The suite passed with local sockets enabled. The credential tests also need a loopback TCP listener.
Windows ran from an isolated temporary source copy using the installed Windows toolchain.

The new integration tests use temporary local bare remotes and a second checkout. They cover first-push
upstream selection, fetch without working-tree changes, fast-forward pull, divergence, auto-stash
configuration, running agents, non-fast-forward rejection, errors, operation listing, busy exclusion,
stale cancellation IDs, and shutdown with Git running but no sessions.

Credential coverage uses a local HTTP 401 challenge, with no real account or external server. Missing
credentials fail with terminal prompts disabled. A simulated waiting credential helper and its child
are killed by Cancel. An SSH command shim confirms core.sshCommand is honored and that cancellation
kills its descendants. These tests passed on Linux and Windows. A waiting pre-push hook and its child
also disappear, and a subsequent push succeeds. Frontend tests cover stale snapshots, cancellation
state, event-driven refresh and cancellation failure reporting.

## Bundle

No dependencies were added. Main app: 632.86 kB minified / 175.86 kB gzip. DiffView: 302.20 kB /
98.84 kB gzip; language modules remain separately loaded.

## Limits and manual follow-up

- Rows 8.40–8.48 in `docs/testing.md` cover actual Windows UI interactions, HTTPS with GCM, SSH keys and
  unknown hosts, cancellation after closing a pane, and the quit dialog. No phase 8e WebView2 UI run
  or real authenticated remote was used in this verification.
- Cancellation stops execution; it cannot undo files or remote refs already changed. The app leaves
  any leftover Git lock alone and lets Git report it on the next action.
- The existing Windows interval between spawning Git and assigning its Job Object remains (D49).
  The process-tree tests passed, but they cannot prove that this race never occurs.
- Short repository-discovery/validation reads retain the existing synchronous read runner. Cancellation
  applies to the long-running action runner, not those preflight reads.
- Remote-browser write permissions remain Phase 7 work.

The operation list and cancellation ID are small additions to the planned command surface. D53 records
these choices. Existing phase 8 work was preserved; no commit was created.
