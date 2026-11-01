# Phase 6 report — 2026-10-31

Phase 6 (split view, keyboard navigation, polish) is implemented, and all automated gates pass
**on Linux**. This session ran on a native Ubuntu 24.04 machine with no Windows host, so **none of
the exit criteria were verified on Windows**: the full checklist was written but not run on
Windows, and the Windows build was not compiled. Details below.

## Built

- **Split view (D41).** 1–4 panes: side by side, stacked, or 2×2. Six toolbar presets and
  Ctrl+Shift+S to toggle. Each pane shows any agent or is empty. The focused pane has an accent edge
  and its agent is "the selected agent": it receives sidebar clicks, attention focus and the Git
  panel. An agent is shown in at most one pane (one PTY size). Closing a pane never stops its agent.
  Panes of deleted agents empty themselves. The layout persists across reloads and restarts. The
  layout rules are a pure module with 9 unit tests.
- **Keyboard (D42).** Ctrl+1…9, Ctrl+Tab / Ctrl+Shift+Tab (agents), Ctrl+Shift+] / [ (panes),
  Ctrl+Shift+S (split), Ctrl+Shift+N (new agent), Ctrl+Shift+E (sidebar), Ctrl+Shift+/ (shortcut list,
  also a `?` button). They work while a terminal is focused, because each chord sends the process
  nothing, or only a byte another key also produces. This was checked against xterm.js's key
  encoder. Every other key goes to the terminal.
- **Quit confirmation** already existed (Phase 1) and lists running and stopping agents; unchanged.
- **Error handling (D44).** One dismissible error bar instead of per-panel error text. No more
  silently swallowed failures: terminal input, resize and clipboard failures show in the pane, and
  focus/refresh failures go to the bar. A global handler catches unhandled promise rejections and
  errors. A startup failure (e.g. a bad database) no longer panics: it shows a native error box with
  the reason and database path, then exits 1. A panic hook logs panics. An audit found no
  panic-prone code reachable from commands.
- **Visual pass.** Spacing scale tokens. A light theme next to the default dark (Settings →
  Appearance, D43; Spec §9 listed it and no phase had delivered it). Status dots now differ by shape
  as well as colour: running filled green, stopping square, stopped hollow, clean exit grey, failure
  red diamond. Shared badge styles. Empty states for: no projects (sidebar and pane), project or
  feature without workspaces, workspace without agents, empty pane, agent not running. Pane
  headers wrap in narrow panes. Dialogs scroll when taller than the window.
- **docs/testing.md** now starts with a complete manual Windows checklist for Phases 1–6
  (54 steps) and a run log. decisions D41–D44; architecture Phase 6 section.

## Verification (what was actually run)

- Linux: `npm run check` (0 errors/warnings), `npm run lint`, `npm test` (47), `npm run build`,
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
  (86 unit + 9 + 7 + 8 + 10 integration). All pass.
- **Exit criterion 2 (backend half), Linux PTYs:** new test
  `four_flooding_sessions_with_views_stay_responsive`. Four shells each run a large flood with an
  acking view attached, as a 2×2 split would. Every pane answered a typed command in 12–46 ms while
  6–8 MiB per pane flowed and the floods kept running. Passed 4 runs of 4.
- **UI rendering:** the real Svelte frontend, served by Vite against mocked Tauri commands and
  captured with headless Firefox. Inspected 2×2, stacked, three-column (1100×600), light theme and
  no-projects screenshots. This caught and fixed three bugs: all arrangements rendered as 2×2,
  leaf rows in the sidebar were too tall, and narrow headers clipped buttons. The harness was
  removed afterwards.

## Not verified

| Exit criterion | Status |
|---|---|
| 1. Full checklist passes on Windows, with date and CLI versions | **Not run.** No Windows machine in this session. The run log in testing.md says so. Sections 1–5 were exercised on Windows in earlier phases; section 6 has never run. |
| 2. Four agents in a 2×2 split stay responsive under heavy output | **Backend verified on Linux** (test above). **Not verified:** four xterm.js/WebGL views rendering at once in WebView2. Checklist row 6.4. |
| 3. No open TODOs affecting correctness | Met: `grep` finds no TODO/FIXME in `src/` or `src-tauri/src/`. Known issues are listed below. |
| 4. Lint, typecheck, tests pass | Met on Linux. **Not run on Windows.** The new Windows-only code (`MessageBoxW` error box, the Windows branch of the flood test) was never compiled: no Windows target or toolchain here. I checked the API against the `windows-sys` 0.61.2 source instead. |

Also unverified: real keyboard behaviour in WebView2 (Ctrl+Tab and Ctrl+Shift+N are not expected to
be taken by the browser after `preventDefault`, but that wasn't observed). Terminal focus moving
between panes. Toast click-through (still open from Phase 5).

## Known issues and limitations

1. Pane sizes are equal; there is no splitter dragging (D41).
2. The same agent can't be shown in two panes at once (deliberate, D41).
3. Light theme: CLI output that hard-codes 24-bit light-on-dark colours will be hard to read; the
   ANSI palette itself is adjusted.
4. A startup error box appears only on Windows; Linux/macOS print to stderr (Spec §12 scope).
5. Carried over: toast click and Notification Center activation unverified (Phase 5). Codex
   approvals rely on the quiet fallback. Codex session IDs are entered manually (D27). Database
   open failures now show a box, but only in builds where setup runs (verified on Linux only).
6. The Windows Codex version in use is 0.159.2 as of Phase 5; this Linux machine has 0.166.0. Flags
   and `notify` behaviour were not re-checked against newer versions.

## Deviations from the spec

- §9 keyboard: Ctrl+1..9 and Ctrl+Tab also work while a terminal is focused. A literal "terminal
  wins" reading would make them unusable, because a terminal nearly always has focus. They only take
  chords whose terminal input is redundant (D42). New agent / toggle split use Ctrl+Shift+N / S; the
  spec gave no keys for them.
- No other deviations. The §9 theme setting is now implemented.

## Open questions

1. Is the D42 reading of "terminal keystrokes win" what you intended? The alternative is to disable
   all app shortcuts while a terminal is focused and add one escape chord.
2. Do you want draggable pane splitters? It's a moderate addition: sizes would join the saved layout.
3. Please run the Windows gates and the section 6 checklist on the Windows machine (`scripts/win.sh`
   from WSL), especially rows 6.4, 6.9–6.15 and 6.20.

Stop here.
