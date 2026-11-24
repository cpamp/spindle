# Agent Manager — Project Spec

This file is the standing reference for the project. Keep it at `docs/SPEC.md` in the repo. Phase prompts refer to its sections by number. When a decision changes something here, update this file in the same change.

## 1. What we are building

A lightweight, Windows-first desktop app that organizes and runs multiple AI coding-agent CLIs (Claude Code and Codex CLI first) in embedded terminals, grouped by project, repo, feature, and Git worktree.

This is an **organizer, not an agent harness**. The CLIs keep full ownership of their AI behavior, authentication, subscriptions, and conversations. The app owns:

- where and how each CLI process is launched (directory, arguments, environment),
- the terminal session it runs in,
- how sessions are grouped, persisted, resumed, and surfaced when they need attention.

If a feature would require re-implementing something a CLI already does, don't build it.

**Prior work.** A throwaway prototype (not part of this codebase) already confirmed that the core terminal approach works on Windows: embedded PTY terminals with typing, scrolling, and switching between multiple concurrent terminals. Don't spend time re-proving feasibility. Build the production version of that foundation properly, to the requirements in Section 5.

## 2. Working rules

- **One phase at a time.** Each phase prompt defines its scope and exit criteria. Don't build ahead into later phases, but don't make choices that block them.
- **End-of-phase report.** Finish every phase with: what was built, how you verified it (commands run, what you observed), what you could not verify, deviations from this spec, and open questions. Then stop.
- **Decisions.** Where this spec fixes a choice, use it. Where it leaves one open, pick the simplest reasonable option, add a short entry to `docs/decisions.md` (decision, alternatives, reason), and continue. Ask only when a choice is costly to reverse or conflicts with this spec.
- **Honest verification.** Never describe something as working on a platform or with a provider unless you ran it. Mark unverified behavior as unverified.
- **CLI facts drift.** Flags, hook names, config keys, and session-ID behavior for Claude Code and Codex change between versions. Check them against the installed CLI (`--help`, official docs, config files) before relying on them, and record the version tested in `docs/testing.md`.

## 3. Stack

| Concern | Choice |
|---|---|
| Desktop shell | Tauri 2 |
| Backend | Rust, Tokio |
| Frontend | TypeScript + Svelte 5 (React acceptable if there's a concrete reason; record it) |
| Terminal UI | xterm.js + fit addon (WebGL addon optional) |
| PTY | `portable-pty` (ConPTY on Windows) |
| Persistence | SQLite (`rusqlite` or `sqlx`) with migrations |
| Git | `git` CLI, invoked with argument arrays, never shell strings |
| Highlighted diffs | CodeMirror 6 with `@codemirror/merge`, read-only and loaded on demand |
| OS notifications | `tauri-winrt-notification` on Windows (click activation; `tauri-plugin-notification` has no desktop click callback, decisions D40) |

Add a dependency only when it removes real work, and record non-trivial ones in `docs/decisions.md`.

## 4. Data model

```
Project 0..1──* Repo            (repo.project_id is NULLABLE: top-level repos)
Project 1──* Feature
Repo 1──* Workspace             (workspace.feature_id is NULLABLE; a feature of the repo's project)
Feature 1──1 Workspace          (its folder: kind `feature`, no repo)
Workspace 1──* Agent
```

- **Project**: a named group of repos (a customer, domain, or product). Optional: a repo can sit at the top level.
- **Repo**: name + root path + optional default branch, preselected as the base of new worktrees. Non-Git folders are allowed; Git features are then disabled.
- **Feature**: one branch worked on across some of a project's repos. It has a folder holding a worktree per repo on that branch; feature-level agents run in the folder and see all of them. A repo's workspace can be in at most one feature, of the repo's own project; one with no feature appears directly under its repo.
- **Workspace**: a directory agents run in. Has name, path, kind (`main` | `worktree` | `plain` | `feature`), optional branch, and a derived `missing` flag.
- **Agent**: saved configuration: name, provider, workspace, extra args, env overrides, last known provider session ID, notification preference.

Rules:

- Multiple agents, including different providers, may share a workspace. They share files, never conversations.
- Worktrees are independent of agents. Deleting an agent never deletes a worktree.
- **Saved agents (SQLite) are separate from running sessions (in memory).** A running session references an agent ID and is never the source of truth for configuration.
- On startup, reconcile: mark workspaces whose paths no longer exist as `missing` (show them, don't delete them) and show all agents as stopped.

## 5. Terminal and process lifecycle

Each running session has its own PTY and child process, owned by a session manager in Rust.

- Stream PTY output to the frontend with Tauri **channels**, batched (e.g. flush every ~16 ms or at 64 KB) so a chatty process can't flood the UI.
- Keep a bounded scrollback ring buffer per session in Rust (1–5 MB) so switching sessions, closing a split pane, or reloading the webview re-attaches with history intact. Processes keep running when not visible.
- Resize the PTY whenever the terminal viewport changes size.
- Detect process exit and report the exit code. One session failing must not affect others or the app.
- Stop = graceful interrupt/exit first, then terminate the **whole process tree** after a timeout. On Windows, put each session in a Job Object with kill-on-close so subprocesses never orphan, even if the app crashes.
- Quitting the app with running sessions or Git actions shows a confirmation listing them. Git actions include their workspace and path; confirmed quit cancels their process trees before exit.

Windows specifics:

- npm-installed CLIs are usually `.cmd` shims (`claude.cmd`, `codex.cmd`). Resolve executables explicitly (PATH + PATHEXT, e.g. the `which` crate) and launch them correctly under ConPTY.
- When launched from Explorer, the app may see a different PATH than a developer shell. Executable paths must be overridable per provider in settings, with a clear error when a CLI isn't found.
- Must work: Unicode and colors, Ctrl+C reaching the process, multi-line paste, resize during heavy output, paths with spaces.

## 6. Providers

A small Rust trait (or enum with per-provider modules) covering:

- resolve the executable,
- build arguments and environment for a new session,
- build arguments to resume a session from a stored session ID,
- discover or assign a session ID,
- set up attention detection for a session (Section 7).

Everything provider-specific stays behind this boundary. Adding a provider means adding one module and registering it. No plugin system.

Providers:

- **Custom command** — any executable + args. Used for shells and testing.
- **Claude Code**
- **Codex CLI**
- **Cursor Agent CLI** — launched fresh, with fallback attention signals only (D57).

Session resumption: where the installed CLI lets you set or read a session ID and resume by it, store it on the agent and offer "Resume" vs "New session". Where it can't be done reliably, launch fresh and say so in the UI.

## 7. Attention and notifications

Session states: `stopped`, `running`, `needs_attention`, `exited(code)`. A running agent is also
shown as `working` (busy with a turn) or `idle` (at its prompt) when that is known (D66).

Detection, in priority order:

1. **Provider hooks (preferred).** Both initial CLIs can run a command on events (e.g. Claude Code hooks for notification/permission prompts and turn completion; Codex's notify setting). Route these back to the app — e.g. a small helper (a subcommand of the app binary) invoked by the hook with the agent ID, forwarding the event over a local named pipe / Unix socket. Inject configuration per session (env vars, CLI flags, or session-scoped settings files), not by editing the user's global CLI config. If global changes are unavoidable, ask first and make them reversible.
2. **Fallback, best-effort:** terminal bell (BEL), and "output went quiet after activity for N seconds" — shown as a weaker signal than a confirmed hook event.

Never parse terminal text to infer state.

UI: attention badge on the agent with roll-ups on its workspace, feature, and project; an OS notification when an agent needs attention and isn't the focused terminal; clicking it focuses the app and that agent. Debounced; can be disabled per agent and globally.

## 8. Git and worktrees

- Detect whether a project root is a repo; list branches and worktrees (`git worktree list --porcelain`).
- Create a worktree with a new or existing branch. Default location: sibling directory `<repo>.worktrees/<branch-slug>` (configurable). Validate names with `git check-ref-format`.
- Import existing worktrees as workspaces.
- Workspace status: branch, ahead/behind when an upstream exists, changed files (`git status --porcelain=v2`). Refresh on focus and on demand; no constant polling.
- Remove a worktree: refuse while any agent in it is running; show uncommitted and untracked changes and require explicit confirmation; never use `--force` without it. Optional branch deletion only if merged, unless explicitly confirmed.
- Worktrees deleted outside the app: detect and offer `git worktree prune`; never run it automatically.
- Review changes (Phase 8, `docs/phase8-plan.md`): uncommitted work against `HEAD`, shown as standard `git diff` output or, in wide views, as a highlighted diff. Refresh as above, plus when a provider hook reports a finished turn.
- Git actions (Phase 8): stage, unstage, commit, check out a local branch, new branch, `fetch --all`, `pull --ff-only`, push. Never force. Confirm before a pull or checkout changes files under a running agent.
- Send to agent (Phase 8): add a file and line reference to a running agent's prompt in the same workspace. Never submit it.
  Hunk buttons use current line numbers; highlighted selections use the working-tree side. Deleted
  hunks send a sanitized, fenced excerpt (at most 16 KiB) and require bracketed paste. References use
  the session's working folder and wait for terminal replay to finish (D52).

Out of scope: per-agent diffs, editing files, discarding changes, merge, rebase, conflict resolution, stash, force push, amend, PRs, staging single hunks, IntelliSense.

## 9. UI

- Left sidebar: tree of Project → (Feature | Repo) → Workspace → Agent, with repos outside any project at the top level; status marks (spinner while working, attention mark in place of the dot), the agent's provider, attention badges, and context menus. Repos drag into and out of projects and onto features; workspaces drag into and out of features.
- Main area: the focused terminal; optional split view of 2–4 panes, docked by dragging and resizable, layout remembered.
- Dialogs: new project, new/edit repo, new feature (name, branch, repos, folder), add repo to feature, new workspace (create worktree by default in a repository, existing worktree, existing directory, or repo root), new/edit agent.
- A thin strip switches between the Agents and Git tabs. The Git tab has a collapsible tree of projects and repos, each repo listing all its workspaces (including those in features), where selecting a workspace shows its changes and optionally one of its agents beside them. Fetch is on the repo, Pull and Push on the selected workspace.
- A status bar always spans the bottom of the window: agents running, agents needing attention (click to jump to the longest waiting), running Git actions with Cancel, the last Git success, and the focused workspace's branch and changes.
- Settings: provider executable paths, worktree location, notifications, terminal font/size, theme (dark default).
- Keyboard: switch agents (e.g. Ctrl+1..9, Ctrl+Tab), new agent, toggle split. Terminal keystrokes win while a terminal is focused.

Dense and fast, like a developer tool, not a dashboard.

## 10. Code organization

Backend `src-tauri/src/`: `domain/`, `agents/` (session manager, `providers/`), `terminal/`, `git/`, `storage/`, `notifications/`, `platform/` (Job Objects, executable resolution, local IPC), `commands/` (thin Tauri command layer, no business logic).

Frontend `src/`: `components/`, `features/` (projects, workspaces, agents, git), `terminal/`, `services/` (typed wrappers over Tauri commands), `state/`.

Start with fewer files and split as modules grow; this is a target, not a checklist. One error type per module (`thiserror`), mapped to user-readable messages at the command layer. `tracing` for logs; never log terminal contents or environment variables.

Keep Unix-specific assumptions out of shared code so macOS/Linux can follow later, but don't spend time verifying them now.

## 11. Quality bar

- Unit tests for domain logic, reconciliation, provider argument building, and Git output parsing (from captured fixtures).
- Integration tests against temporary real repos and real process trees where relevant.
- A manual Windows checklist in `docs/testing.md`, updated each phase with the date and CLI versions tested.
- `cargo fmt`, `cargo clippy -- -D warnings`, and frontend lint + typecheck pass before each phase report.

## 12. Later (not scheduled)

macOS/Linux verification; agents that survive app restarts (background daemon); Git tooling beyond Section 8.
