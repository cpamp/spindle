# Phase 4 report — 2026-10-31

Phase 4 is implemented. All four exit criteria are verified through automated tests and the real
Windows debug app. No Section 8 out-of-scope Git operations were added.

## Built

- One Git CLI module with argument arrays, NUL-delimited worktree/status parsing, repo detection,
  local branch/worktree listing, and readable errors. Non-Git folders remain usable.
- Create a new/existing-branch worktree as a workspace, optionally under a feature; import existing
  linked worktrees. Default sibling worktree directory, configurable base and per-create destination.
  Branch validation and refusal to overwrite existing paths, including slug collisions.
- Workspace selection and Git panel: current branch, upstream ahead/behind, changed files; refresh
  on selection, focus and demand, with no timer. Rename/conflict/untracked/detached cases supported.
- Separate **Forget workspace** (records only) and **Remove worktree from disk**. Backend guards
  reject running/stopping agents, including other saved aliases of the same folder, and reject
  main/bare/locked trees. Removal reviews tracked, untracked and ignored files and rechecks status
  before acting. `--force` requires explicit file-deletion consent. Branch deletion defaults to
  merged-only; deleting unmerged commits requires separate consent.
- Externally deleted worktrees remain visible. Prune is offered for explicit review/submission,
  never automatic; saved records and branches remain afterward.
- Decisions D31–D34, architecture updates, captured parser fixtures, integration tests and the
  Windows checklist in [testing.md](testing.md#phase-4-verification--2026-10-31).

## Verification

Commands run on WSL and Windows (Windows via `scripts/win.sh`):

- `npm run check`, `npm run lint`, `npm test` (30 tests), `npm run build` — passed.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` — passed.
  Final test inventory: 58 WSL / 59 Windows unit tests, 9 agent/persistence tests, 8 new Git tests,
  9 WSL / 13 Windows terminal/process tests. The two existing Windows opt-in tests remain ignored.
  Final relevant checks were rerun after the last changes; Windows `cargo build` also passed.
- `git diff --check` — passed. Git versions: WSL 2.43.0; Windows 2.51.0.windows.1.
- The eight temporary-real-repository tests cover every requested scenario: new/existing branches,
  listing, status, running-agent refusal, dirty confirmation, external deletion; also import,
  upstream divergence, optional branch-deletion guards, ignored files, locks, path collisions,
  configurable locations and saved-state persistence. Paths contain spaces; branch names contain
  slashes; a real shell writes a file from its worktree.
- The real Windows UI passed the create → start shell agent → xterm file writes → changed files →
  running refusal → Stop → dirty warning → cancel/no-consent preservation → confirmed removal flow.
  Screenshot inspected. It also passed existing-branch creation, forget/import, external deletion,
  focus-event refresh and explicit prune while retaining the saved missing workspace. The UI
  driver used disposable state and was stopped afterward. Details are in testing.md.

Exit criteria: **1** real Git integration suite; **2** Windows UI flow; **3** integration + UI paths
and branches; **4** quality gates above.

## Not verified and limitations

- Human keyboard/Alt-Tab walkthrough, packaged release/Explorer launch, and network-drive paths.
- Authenticated Claude/Codex conversations inside a worktree were not rerun; the shared agent path
  was exercised with a custom shell under real ConPTY. No provider flags or global CLI config changed.
- External editors/processes can change files outside the app's lifecycle lock. Removal rechecks
  the reviewed Git status, but it cannot freeze external writers or atomically combine Git and
  SQLite. A post-create save failure keeps the worktree and explains how to import it.
- An optional branch-deletion failure keeps the branch and reports a warning after successful
  worktree removal. Git's existing safety checks remain active.

## Deviations from the spec

None. Portable branch slugs, local-branch selection, typed destination paths and conservative
ignored/locked-file handling are documented implementation choices within Section 8. No new
dependencies, schema migrations, commit/merge/rebase/push/PR operations or diff viewer were added.

## Open questions

None blocking Phase 4. Stop here; later phases are not implemented.
