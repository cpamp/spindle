# Phase Prompts

Put `SPEC.md` at `docs/SPEC.md` in the repo first. Then paste one prompt per session, in order. Each prompt is self-contained apart from the spec. Start a new session for each phase, or use `/clear`, so earlier context doesn't crowd the current one.

---

## Phase 1 — Project setup and terminal foundation

```
Read docs/SPEC.md fully before doing anything. Follow its working rules (Section 2).

This is a new, empty project. Implement Phase 1: project setup and the terminal foundation.

Before writing code, write docs/architecture.md (one page or less): module layout, how PTY output flows from Rust to xterm.js, how sessions are owned and stopped, and the top 5 technical risks with a mitigation for each. Start docs/decisions.md and docs/testing.md. Then build.

Scope:
- Tauri 2 app scaffold with the stack in Section 3 and the layout in Section 10.
- Session manager meeting every requirement in Section 5, including the Windows specifics.
- Provider trait from Section 6, with only the "Custom command" provider implemented.
- Minimal UI: a list of running sessions, a "new session" control (executable + args + working directory), one terminal view, switching between sessions, stop/close.
- No database, no hierarchy, no Git yet. Sessions are in memory only.

Note: a throwaway prototype already showed that embedded terminals with typing, scrolling, and switching work on Windows. Don't re-investigate feasibility; build the production version.

Done when, verified on Windows:
1. Three concurrent sessions (PowerShell, cmd, and `codex` launched via Custom command) run independently.
2. Switching between them preserves full output and keeps them running.
3. Reloading the webview (Ctrl+R in dev) reattaches every session with its scrollback.
4. Resize, Ctrl+C, multi-line paste, Unicode, and colors work.
5. A flood of output (e.g. a loop printing 100k lines) doesn't freeze the UI or other sessions.
6. Stopping a session that spawned children leaves no orphans; quitting the app (and killing it from Task Manager) leaves no orphans. Verify with a script or Task Manager and record how.
7. A missing executable shows a clear error instead of a blank terminal.
8. Lint, typecheck, and tests pass.

Finish with the end-of-phase report and stop.
```

---

## Phase 2 — Agents and providers

```
Read docs/SPEC.md, docs/architecture.md, and docs/decisions.md. Follow the working rules (Section 2). Phase 1 is complete.

Implement Phase 2: agents and the Claude Code and Codex providers.

Scope:
- An Agent concept (Section 4): name, provider, working directory, extra args, env overrides. In memory for now; design the types so Phase 3 can persist them without reshaping.
- Claude Code and Codex providers (Section 6): executable resolution (including .cmd shims), launch args, per-provider executable path overrides.
- Investigate session-ID handling for both CLIs against the installed versions: can we assign or capture a session ID at launch, and resume by it? Implement capture where reliable. Record findings and versions in docs/decisions.md. Resume UI comes in Phase 3.
- UI: create, rename, start, stop, and remove agents; provider picker; status dot for running / exited(code) / stopped.
- Multiple agents, including different providers, may use the same directory.

Done when, verified on Windows:
1. Two Claude Code agents and one Codex agent run in the same directory at once, each usable and independent.
2. Status is correct after each exits normally, is stopped, or crashes.
3. Session IDs are captured for each provider where the CLI supports it, or the report explains why not.
4. A clear error appears when a provider's CLI isn't installed or not on PATH, and the path override fixes it.
5. Unit tests cover provider argument building and executable resolution.
6. Lint, typecheck, and tests pass.

Finish with the end-of-phase report and stop.
```

---

## Phase 3 — Hierarchy, persistence, and resume

```
Read docs/SPEC.md, docs/architecture.md, and docs/decisions.md. Follow the working rules (Section 2). Phases 1–2 are complete.

Implement Phase 3: the project hierarchy, SQLite persistence, and session resume.

Scope:
- SQLite with migrations for the full data model in Section 4 (Project, Feature, Workspace, Agent) plus app settings.
- Keep saved configuration (database) strictly separate from running sessions (memory).
- Startup reconciliation as described in Section 4.
- Sidebar tree (Section 9): Project → optional Feature → Workspace → Agent, with create/rename/delete via dialogs and context menus. Workspaces in this phase are plain directories or the project root; Git comes in Phase 4.
- Deleting a project, feature, or workspace must not delete anything on disk. Deleting a workspace with running agents is refused.
- Resume: for agents with a stored session ID, offer "Resume" and "New session"; for providers that can't resume, say so.
- Settings screen for provider paths and terminal font/size, persisted.

Done when, verified on Windows:
1. After a restart, all projects, features, workspaces, agents, and settings reappear exactly.
2. Resume restores the previous conversation for each provider that supports it.
3. A workspace whose folder was deleted while the app was closed shows as missing, and its agents can't start until fixed or removed.
4. Unit tests cover migrations, repository functions, and reconciliation.
5. Lint, typecheck, and tests pass.

Finish with the end-of-phase report and stop.
```

---

## Phase 4 — Git and worktrees

```
Read docs/SPEC.md, docs/architecture.md, and docs/decisions.md. Follow the working rules (Section 2). Phases 1–3 are complete.

Implement Phase 4: Git and worktree management, exactly as scoped in Section 8. Nothing from its out-of-scope list.

Scope:
- Repo detection for projects; branch and worktree listing.
- Create a worktree (new or existing branch) as a new workspace, optionally under a feature.
- Import existing worktrees as workspaces.
- Git panel: branch, ahead/behind, changed files; refresh on focus and on demand.
- Safe removal flow with all the guards in Section 8.
- Detection of externally deleted worktrees with an offered (never automatic) prune.
- All Git calls go through one module using argument arrays.

Done when:
1. Integration tests against temporary real repos cover: create worktree with a new branch, create from an existing branch, list, status parsing, refusal to remove with running agents, the dirty-tree confirmation path, and an externally deleted worktree.
2. On Windows, I can create a worktree from the UI, run an agent in it, see changed files, and remove it safely, with the uncommitted-changes warning shown.
3. Paths with spaces and branch names with slashes work.
4. Lint, typecheck, and tests pass.

Finish with the end-of-phase report and stop.
```

---

## Phase 5 — Attention and notifications

```
Read docs/SPEC.md, docs/architecture.md, and docs/decisions.md. Follow the working rules (Section 2). Phases 1–4 are complete.

Implement Phase 5: attention detection and notifications (Section 7).

Start by investigating, against the installed CLI versions, what hook or notify mechanisms Claude Code and Codex offer, and how to configure them per session without changing the user's global config. Write the findings and the chosen design to docs/decisions.md before implementing. If any approach requires touching global config, stop and ask me.

Scope:
- The event path from provider hook → helper → local IPC → session manager → UI.
- needs_attention state, with sidebar badges and roll-ups.
- OS notifications for unfocused agents; clicking focuses the app and the agent.
- Fallback signals (BEL, quiet-after-activity), shown as weaker than hook events.
- Per-agent and global notification toggles; debouncing.

Done when, verified on Windows:
1. A Claude Code permission prompt in an unfocused agent produces a badge and an OS notification that navigates to it.
2. A Codex turn completion in an unfocused agent does the same.
3. The user's global Claude Code and Codex config files are unchanged afterward (show how you checked).
4. Focusing the agent clears its attention state.
5. Tests cover the event parsing and state transitions.
6. Lint, typecheck, and tests pass.

Finish with the end-of-phase report and stop.
```

---

## Phase 6 — Split view, polish, and Windows test pass

```
Read docs/SPEC.md, docs/architecture.md, and docs/decisions.md. Follow the working rules (Section 2). Phases 1–5 are complete.

Implement Phase 6: split view, keyboard navigation, and a polish pass.

Scope:
- Split view with 2–4 panes (horizontal/vertical), each showing any agent; layout persisted.
- Keyboard shortcuts from Section 9; terminal keystrokes win while a terminal is focused.
- Quit confirmation listing running agents (if not already done).
- Error-handling pass: every command failure surfaces a readable message; no silent failures; no panics reachable from the UI.
- Visual pass: consistent spacing, dark theme, readable status indicators, empty states for each view.
- Bring docs/testing.md to a complete manual Windows checklist covering every phase, and run it.

Done when:
1. The full checklist in docs/testing.md passes on Windows, with date and CLI versions recorded.
2. Four agents in a 2×2 split all stay responsive under heavy output.
3. No open TODOs that affect correctness; remaining known issues are listed in the report.
4. Lint, typecheck, and tests pass.

Finish with the end-of-phase report and stop.
```