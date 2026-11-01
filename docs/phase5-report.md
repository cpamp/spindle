# Phase 5 report — 2026-10-31

Phase 5 (attention detection and notifications, Spec §7) is implemented. Exit criteria 2–6 are
verified on Windows. Criterion 1 is verified up to the toast; **clicking a real toast was not
verified** (details below). One spec deviation: the notification library (D40).

## Built

- **Investigation first** (decisions, "Phase 5 findings"). Against Claude Code 2.1.316 and codex-cli
  0.159.2: Claude `--settings <file>` with exec-form `Notification`/`Stop` hooks, and Codex
  `-c notify=[…]`. Both were probed on Windows: they ran, inherited the session environment, and
  left global config untouched. Codex `hooks` were rejected because they need trust state in the
  user's config. No approach required global config changes.
- **Event path:** provider hook → `agent-organizer.exe attention-hook <claude|codex>`, a helper mode
  of the app binary that parses the payload and exits 0 silently → per-run named pipe (Unix socket
  elsewhere) → `SessionManager` → `SessionInfo.attention` → `sessions-changed` → UI.
  Hook configuration is session-scoped: env vars, prepended arguments, and one file in the app's
  data folder.
- **Attention state:** `permission`, `input`, `turn_complete` (hook strength) and `bell`, `quiet`
  (fallback strength) as an overlay on running sessions. Focused agents are ignored. Focusing
  clears attention, and so do stop and exit. A fallback never replaces a hook event.
- **Fallbacks:** BEL detection that skips OSC/DCS terminators, and quiet-after-unfocused-activity
  (≥ 4 KiB, then N s of silence, default 20 s). Shown with hollow badges and "may…" wording.
- **UI:** a solid or hollow `!` badge with a tooltip and "needs attention" on agents, and count
  roll-ups on workspace, feature and project. Focus reporting covers selection and window
  focus/blur. A notification click reveals and selects the agent. Settings gain an Attention
  section (notifications on/off, bell on/off, quiet seconds); Edit agent gains a notifications
  checkbox (the existing per-agent flag).
- **OS notifications:** Windows toasts with click activation that restores and focuses the window.
  Sent on entering attention or on a fallback→hook upgrade, only for unfocused agents, at most once
  per 10 s per session, and subject to the global and per-agent toggles.
- Docs: decisions D35–D40, SPEC §3 row, architecture (Phase 5 section), testing.md (Phase 5).

## Verification

- Windows and WSL: `npm run check`, `npm run lint`, `npm test` (33), `npm run build`,
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (Windows: 86 unit,
  7 attention, 9 agents, 8 Git, 13 sessions + 2 opt-in ignored). All pass.
- Real Windows app (debug build, CDP driver, throwaway data folder), as recorded in testing.md:
  1. Claude Code permission prompt in a non-selected agent → `permission`/`hook` attention,
     badge + roll-ups, and a toast "Claude — Claude needs your permission" in Windows' toast history.
  2. Codex turn completion in a non-selected agent → `turn_complete`/`hook`, badges, and a toast
     "Codex home — Finished its turn".
  3. Global config: SHA-256 baseline taken before any probe. Afterwards, `~/.claude/settings.json`,
     `~/.codex/config.toml` and `config.toml.bak` were identical (hash and `diff`), and
     `settings.local.json` and `hooks.json` were still absent. `~/.claude.json` is Claude's state file
     and changed only in its own caches/counters, plus the folder-trust acceptance for the test
     folder. A key-level diff showed no hook configuration.
  4. Selecting the flagged agent with the window focused cleared its attention. Emitting the click
     event revealed a collapsed workspace and selected the agent.
  5. Parsing and transitions: unit tests (captured payloads, tracker, BEL, IPC) and 7 integration
     tests through the real helper binary, ConPTY/PTY and IPC.
  6. Gates above.

## Not verified

- **Toast click → app and agent focus (part of criteria 1–2).** No toast banner appeared on this
  machine (likely Do Not Disturb), and the user chose to skip clicking in Notification Center. The
  frontend half was exercised by emitting the same event. The WinRT `Activated` callback and
  window raising were not. Also unknown: whether clicking from Notification Center reaches the
  running app in dev builds, which borrow PowerShell's AUMID (D40).
- Codex approval prompts: `notify` only reports turn completion, so approvals rely on the quiet
  fallback. This was observed once with a Codex trust prompt, not with an actual approval.
- Installed/bundled build identity for toasts; human Alt-Tab focus behavior.

## Deviations from the spec

- **§3 OS notifications:** `tauri-winrt-notification` instead of `tauri-plugin-notification`.
  Version 2.4.0 of the plugin has no desktop click callback, which Spec §7 needs. It is the same
  WinRT toast crate the plugin uses internally. SPEC §3 updated (D40). Non-Windows platforms show
  badges only.
- **§7 states:** `needs_attention` is an overlay on `running` (`SessionInfo.attention`), not a
  separate status variant (D37). The UI shows it as the agent's state.

## Open questions

1. Is replacing `tauri-plugin-notification` acceptable, or would you rather keep the plugin and
   accept no click-through (or add a COM activator later)?
2. Codex `notify` payloads carry `thread-id`, which looks like the resumable session ID that D21
   couldn't capture. Should the app record it on the agent (enabling Resume without manual entry)?
   Not done here, to stay in scope.
3. Running Codex in a new folder shows a trust prompt that saves the answer to the user's global
   `config.toml`. That is Codex's own behavior on a user choice, not app config injection, but it
   matters if you want global config to stay untouched in normal use.

Stop here; later phases are not implemented.
