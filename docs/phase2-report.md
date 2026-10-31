# Phase 2 report — 2026-10-31

Implemented Phase 2. Automated Windows checks and actual-window UI checks pass. Full authenticated
provider interaction and saved-conversation resume remain unverified; those acceptance items are
not claimed complete.

## Built

- In-memory serializable agents with stable UUIDs, shared workspace references, names, providers,
  extra argument arrays, environment overrides, notification preference, and last launch-known
  provider session ID. Configuration remains separate from transient PTYs and survives webview reload.
- Claude Code and Codex provider modules, existing custom commands retained. PATH/PATHEXT lookup,
  `.cmd` wrapping, per-provider executable overrides, and clear launch errors use Phase 1 infrastructure.
- Claude gets a unique assigned session UUID at each new launch. Both providers build explicit-ID
  resume commands; the UI intentionally only starts fresh sessions in this phase.
- Create, rename, start, stop, remove, provider picker, environment/argument controls, executable-path
  settings, and running/exited(code)/stopped labels and dots. Live agents must be stopped before removal.
- Duplicate-start protection, failed-launch config/history retention, shared-directory support, and
  ordered session-event publication. Removing agents never deletes directories.

## Verification

Executed on Windows through `scripts/win.sh`:

- `npm run check`, `npm run lint`, `npm test` (19 passing), `npm run build`.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
  (36 unit + 4 agent integration + 13 terminal/process integration passing).
- `cargo test --test sessions phase2_installed_providers_share_directory -- --ignored --nocapture`
  (1 passing): two installed Claude 2.1.316 instances and one Codex 0.159.2 instance launched together
  in the same directory; different PIDs, distinct Claude UUIDs, startup output from all three.
  Stopping one and force-killing another produced the correct statuses without interrupting Codex.
- `cargo build`; actual Windows WebView/CDP UI checks: create/start, xterm typing, normal exit 9,
  rename/restart/stop/remove, webview reload, missing-provider message, and correction using the real
  Codex `.cmd` override (normal exit 0).
- WSL frontend checks also passed; Rust checks passed with 35 unit, 4 agent, and 9 terminal tests.

A preserved-timestamp build-cache issue was caught because an explicit test run selected zero tests.
Cleaned this crate's Windows artifacts and reran the Rust checks; the actual new test then ran and
passed. Details and the remaining manual checklist are in [testing.md](testing.md).

## Limits and deviations

- Codex launch IDs remain unset. Interactive 0.159.2 has no direct assignment/structured-output flag.
  SessionStart hooks can expose IDs, but require hook trust and integration not implemented here.
  The UI explicitly reports automatic capture unavailable. This uses the scope's permitted fallback;
  it does not claim Codex lacks session IDs or resume support. See [D21](decisions.md#d21-codex-explicit-foreground-launch-no-automatic-id-capture-in-phase-2).
- Claude IDs are assigned at launch, not confirmation of successful transcript persistence. Actual
  saved-conversation resumption and tracking in-terminal conversation changes are unverified.
- The real-provider smoke checks startup/process isolation, not authenticated prompt/response use.
  A human acceptance run of three independent conversations, normal interactive provider quit,
  and multi-provider terminal switching/reload is still needed.
- Persistence, resume UI, attention hooks, notifications, grouping, and worktrees were not added.
  No other scope deviations; no user-global provider configuration was modified.

## Open questions

No unresolved implementation choice blocks review. Before declaring all Windows acceptance criteria
met, complete the remaining interactive checklist. Revisit Codex SessionStart capture with the hook
transport/trust design in the attention phase.
