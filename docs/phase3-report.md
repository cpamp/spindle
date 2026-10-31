# Phase 3 report — 2026-10-31

Phase 3 is implemented. Exit criteria 1, 3, 4 and 5 are verified on Windows, in automated tests
and in the real app window. Criterion 2 (resume restores the previous conversation) is verified up
to the CLI boundary: Resume launches each provider with the right ID, and the IDs persist across
restarts. That an actual conversation comes back is **unverified**, because checking it means
sending a prompt on the user's Claude/Codex account.

## Built

- **SQLite persistence** (`storage/`): `rusqlite` with bundled SQLite and versioned SQL migrations.
  Each migration is transactional, and a newer schema is refused. Tables: projects, features,
  workspaces, agents, settings. The database lives in the app data folder (overridable with
  `AGENT_ORGANIZER_DATA_DIR`).
- **Config vs. runtime:** `SessionManager` owns the store (saved configuration) and the in-memory
  session map. Nothing runtime is stored. A lifecycle lock keeps "nothing is running" checks and
  their writes atomic with respect to starts.
- **Startup reconciliation:** workspaces whose folders are gone are flagged `missing`, shown,
  never deleted. The flag is derived on every read, so restoring a folder clears it (the UI
  re-reads on focus). After a restart every agent is stopped. Starting an agent in a missing
  folder is refused in the UI and the backend.
- **Sidebar tree:** Project → optional Feature → Workspace → Agent, with status dots, running
  roll-ups on collapsed nodes, and a missing tag. Context menus (right-click, context-menu key, ⋯)
  offer create, rename, edit and delete. Dialogs: new/edit project (optional root workspace),
  new/rename feature, new/edit workspace (project root or existing folder, feature, relocate),
  new/edit agent, rename, and delete confirmation stating that nothing on disk is deleted.
- **Delete rules:** nothing on disk is ever deleted. Deleting a workspace, or a project, with
  running agents is refused. Deleting a feature ungroups its workspaces.
- **Resume:** agents with a stored session ID and a resumable provider offer **Resume** and **New
  session**. Claude's ID is assigned at each new session. Codex can't report its ID, so the
  UI says so, and the user may enter one in Edit agent, which enables Resume. Custom commands
  say they can't resume. Support levels come from the provider boundary (`list_providers`).
- **Settings dialog:** Claude/Codex executable paths and terminal font family/size, persisted.
  Font changes apply live to the open terminal.

## Verification

Windows (via `scripts/win.sh`) and WSL. Details are in [testing.md](testing.md#phase-3-verification--2026-10-31).

- `npm run check`, `npm run lint`, `npm test` (30), `npm run build`; `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test` (Windows: 56 unit, 9 agent/persistence,
  13 terminal/process). All pass on Windows. WSL also passes, with fewer Windows-only tests.
- The opt-in installed-provider smoke test passes on Windows through the new hierarchy path.
- Real app on Windows, driven over CDP against a throwaway data folder: built a full hierarchy
  through the dialogs and menus, ran a shell via xterm input, quit, deleted a workspace folder,
  and relaunched. The tree and settings came back identical, the folder showed as missing, and its
  agent couldn't start. Fixing the folder via Edit workspace let it start. Delete refusals,
  Resume/New session per provider, live font change, and on-disk preservation were all checked.
  Screenshots inspected.
- Criterion mapping: **1** restart test (integration + real app); **2** argument/ID flow tested,
  real conversation unverified; **3** integration + real app; **4** migrations, repository and
  reconciliation unit tests; **5** gates above.

## Not verified

- A real resumed conversation for Claude Code 2.1.316 or Codex 0.159.2 (needs a prompt on the
  user's account). Steps are in testing.md.
- Where Codex displays its session ID for the user to copy.
- How a database open failure looks in a release build (no console; it's logged and the app exits).
- A human visual/keyboard pass. The UI checks were automated against the real window.

## Deviations from the spec

- **Workspace has a name** (added to Spec §4; the tree needs labels).
- **Deleting a project with running agents is refused**, extending the spec's workspace rule,
  because a project contains workspaces.
- **Codex session IDs can be entered manually.** The spec says to launch fresh and say so where
  capture isn't reliable. The app still does that by default, but also lets the user supply an ID,
  because Codex resumes by ID reliably (D27).
- Agent edit (args, env, executable, session ID) goes slightly beyond "rename", matching Spec §9's
  "new/edit agent" dialog.

No other deviations. No user-global CLI configuration was touched.

## Open questions

1. **Resume acceptance:** may I send a short test prompt to Claude Code and Codex on this
   machine to verify criterion 2 end to end? Alternatively, you can run the two steps in testing.md.
2. **Startup failure UX:** if the database can't be opened (corrupt file, newer schema), the
   release app exits with only a log line. Should it show a native message box (a few lines of
   Windows API code), or wait for a later phase?
3. **Folder picker:** paths are typed or pasted (D29). Should Phase 4 add `tauri-plugin-dialog` for
   a Browse button alongside the worktree dialogs?
