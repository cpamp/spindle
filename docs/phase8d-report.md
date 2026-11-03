# Phase 8d report — 2026-11-02

Phase 8d (Send to agent) is implemented. Automated frontend and Rust checks pass on Linux.
The Windows/manual UI checks in `docs/testing.md` rows 8.33–8.39 have not been run in this phase.

## Built

- **Git hunks:** a Send button on each standard `@@` header, using its current-side line range.
- **Highlighted selections:** Send selection uses the working-tree lines in Unified or Split.
  Empty selections and base-side-only selections use the whole file. A selection ending at the
  next line's start excludes that line.
- **Whole files:** Send file is available above either view, including binary files and deletions.
- **Targets:** running agents in the workspace. No targets disables with a reason; one sends
  directly; several open the existing keyboard-accessible menu. Stopping sessions are excluded.
- **Paths:** references use the session's recorded working folder, including `../` for subfolders,
  spaces, Unicode, Windows separators, drive casing, UNC and verbatim prefixes. Paths containing
  control characters are refused. Ordinary references end in a space, with no newline.
- **Deleted-only hunks:** the path and a fenced copy, sanitized and capped at 16 KiB with a
  truncation notice. Unicode isn't split at the byte limit.
- **Safe delivery:** xterm's paste API, with C0 except LF/TAB, DEL and C1 stripped before delivery.
  Multiline text is refused unless bracketed paste is enabled at delivery time. No Enter is added.
- **Replay:** mounted terminals register a handle per session. Sending waits for attachment and
  parsed replay, including empty reset frames. Closure, failed attachment, session replacement,
  stopping and failed input writes produce errors instead of silently losing the reference.
- **Focus and layout:** opens/focuses the target terminal beside Changes. With all four panes showing
  Changes, Send refuses and explains how to make room. It never replaces a Changes pane.

## Changes to the plan

The sending action remains frontend-only, but `workspace_changes` now includes `repoRoot`. The old
response didn't expose the root needed to resolve paths for subfolder workspaces. The existing Rust
subfolder integration test now checks this field. No new commands or dependencies were added.

Whole-file sending is also available in Git output, providing a single-line alternative when a
terminal refuses a deleted hunk's multiline excerpt. D52 records these choices.

## Verification

| Check | Result |
|---|---|
| `npm run check` | Pass, no errors or warnings |
| `npm run lint` | Pass |
| `npm run test` | 109 tests pass, including 17 new reference/delivery tests |
| `npm run build` | Pass; CodeMirror remains a separate lazy chunk |
| `cargo fmt --check` | Pass |
| `cargo clippy --all-targets -- -D warnings` | Pass |
| `cargo test` | 203 tests pass across unit and integration suites |
| `git diff --check` | Pass |

The first sandboxed Rust run failed three IPC tests because Unix sockets were blocked
(`Operation not permitted`). The complete suite passed when rerun with local socket access.

The new tests cover formatting, current-side hunk ranges, omitted/zero counts, selection boundaries,
POSIX and Windows path conversion, control-character paths, the literal `ESC[201~` fixture, Unicode
truncation, multiline refusal, delayed/early/empty replay, reset-before-attach, session replacement,
closure, missing terminals and failed input delivery. Delivery tests use a fake terminal writer;
they do not establish actual CLI behavior.

| Production chunk | Minified | Gzipped |
|---|---|---|
| Main app | 629.11 KB | 174.78 KB |
| CodeMirror and diff view | 302.20 KB | 98.83 KB |

## Not verified and remaining limits

- No browser-driven or real WebView2 UI run, production CSP run, or real-provider paste test in this
  phase. Claude Code, Codex, PowerShell and `cmd` need the manual checks in rows 8.33–8.39.
- Paths use the recorded startup folder. A custom shell that has since changed directory may need
  the reference adjusted by the user.
- A refresh that changes the highlighted text rebuilds its view and clears the selection. Unchanged
  text keeps it. Opening the target menu captures the reference so later refreshes don't change it.
- Remote control permissions remain Phase 7 work. No remote sending path was added.

The existing uncommitted 8a–8c work was retained. This phase is also uncommitted.
