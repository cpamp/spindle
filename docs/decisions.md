# Decisions

Short entries: decision, alternatives, reason. Newest at the bottom of each phase.

## Phase 1

### D1. Plain Svelte 5 + Vite, no SvelteKit
- **Alternatives:** SvelteKit with the static adapter; React.
- **Reason:** A single-window desktop app needs no routing or SSR. SvelteKit adds config and
  build modes that do nothing here.

### D2. npm as the package manager
- **Alternatives:** pnpm (installed on Windows only), yarn.
- **Reason:** Ships with Node on both WSL and Windows, so no extra setup in either environment.

### D3. One xterm.js instance; switching replays from the Rust ring buffer
- **Alternatives:** One live xterm.js instance per session, hidden when inactive.
- **Reason:** The Rust ring is the single source of truth (Spec §5) and is needed for webview
  reload anyway. Hidden sessions then cost the UI nothing, which matters for floods: a chatty
  background session never touches the webview. Cost: a switch re-parses up to 2 MiB in xterm.js
  (sub-second).

### D4. Ack-based flow control per attached view
- **Alternatives:** Fire-and-forget batching; blocking the PTY reader when the view lags.
- **Reason:** Without acks, xterm.js's write queue grows without bound during a flood. Blocking
  the reader would stall the process and risk the `ClosePseudoConsole` drain deadlock. Instead,
  each view has a cursor into the ring and at most 1 MiB in flight. A view that falls behind the
  ring gets a reset plus replay.

### D5. Binary frames over `Channel<InvokeResponseBody::Raw>`
- **Alternatives:** JSON `Vec<u8>` (number arrays), base64 strings, Tauri events.
- **Reason:** Raw bytes avoid JSON encoding of every byte. Tauri delivers large raw payloads via
  fetch, which is faster on WebView2. Frame header: kind (u8) + absolute offset (u64 LE).

### D6. Backend answers ConPTY's startup cursor query
- **Alternatives:** Let xterm.js answer it.
- **Reason:** portable-pty 0.9 creates the pseudoconsole with `PSEUDOCONSOLE_INHERIT_CURSOR`,
  which blocks until `ESC[6n` is answered. Sessions must start without a view attached (and
  during suppressed replay), so the backend replies `ESC[1;1R` to the first query and strips it.

### D7. Batch files (`.cmd`/`.bat`) launched via `cmd.exe /d /v:off /c %AO_LAUNCH%`
- **Alternatives:** Pass the `.cmd` straight to `CreateProcessW` (portable-pty's default);
  `cmd /s /c "<line>"`; parse npm shims and run `node` directly.
- **Reason:** portable-pty quotes arguments MSVC-style, and cmd.exe parses them with its own rules,
  so quoted paths and arguments break. `%AO_LAUNCH%` contains no spaces or quotes, so it passes
  through unchanged. cmd expands it once and parses the quoted line we built. Arguments containing
  `"`, CR, LF or NUL can't be passed safely to a batch file and are rejected with a clear error.
  `AO_LAUNCH` is visible in the child's environment; it holds only the command line.

### D8. Job Object assigned immediately after spawn; leftover descendants killed when the main process exits
- **Alternatives:** Spawn suspended (not possible through portable-pty); put the whole app in
  a job.
- **Reason:** Spec §5 asks for one job per session. The gap is a descendant created before
  assignment (microseconds, while the child is still loading). When the main process exits,
  remaining descendants are terminated, because the session owns everything it started.

### D9. Dedicated std threads for PTY I/O; Tauri's Tokio runtime for commands
- **Alternatives:** Tokio tasks with `spawn_blocking` for reads.
- **Reason:** portable-pty is blocking I/O. Four threads per session (reader, writer, waiter,
  flusher) are simple and isolate sessions from each other. Commands are `async` so they never
  run on the main (UI) thread.

### D10. Scrollback: 2 MiB per session, trimmed at line boundaries
- **Alternatives:** 1 MiB or 5 MiB; trimming at raw byte positions.
- **Reason:** 2 MiB is mid-range in the spec's 1–5 MB and replays quickly. Trimming advances to the
  next `\n` (within 4 KiB), so replay rarely starts inside an escape sequence or a UTF-8 character.

### D11. Quit confirmation: in-app modal driven by the frontend's `onCloseRequested`
- **Alternatives:** `tauri-plugin-dialog`; intercepting `CloseRequested` in Rust.
- **Reason:** Listing the sessions needs app state anyway, and a modal avoids a dependency. With
  the hook in the page, a broken or unloaded page can never trap the window open. Whatever path
  ends the app, `RunEvent::Exit` still stops every session.

### D12. Development: source in WSL, mirrored to Windows for build and test
- **Alternatives:** Run Windows cargo/npm directly on a `\\wsl$` path.
- **Reason:** Windows tools on UNC paths are slow and break file watching and some build scripts.
  `scripts/win.sh` rsyncs the source to `C:\Users\<user>\dev\agent-organizer` and runs a command
  there.

### D13. Clear the inherited "ignore Ctrl+C" flag before spawning sessions
- **Alternatives:** Send Ctrl+C as a win32-input-mode key sequence; document it as a limitation.
- **Reason:** Found during testing. Windows keeps a per-process "ignore Ctrl+C" flag that child
  processes inherit. The app inherited it when launched through WSL interop, so every session
  ignored Ctrl+C regardless of encoding (`\x03` and win32-input-mode sequences both failed).
  `SetConsoleCtrlHandler(NULL, FALSE)` once before the first spawn fixed it. The app has no
  console in release builds, so nothing else changes. `ctrl_c_interrupts_the_foreground_process`
  is the regression test. It only catches the bug when the test runner itself inherited the flag,
  as it does when run from WSL.

### D14. A fresh xterm.js instance per attachment (refines D3)
- **Alternatives:** Reuse one instance and call `reset()` on switch.
- **Reason:** xterm.js can't discard writes already queued, so after a `reset()` the previous
  session's pending bytes would land in the new one. The view component is keyed by session ID.
  Resets *within* a session are written in-band as RIS (`ESC c`) so they stay ordered with data.

### D15. Terminal key handling: Ctrl+C copies when text is selected; Ctrl+V pastes
- **Alternatives:** Send every Ctrl+key to the process.
- **Reason:** Matches Windows Terminal. Ctrl+Shift+C/V also work. Without a selection, Ctrl+C is
  sent to the process as an interrupt.

### D16. `COLORTERM=truecolor` for every session (and `TERM=xterm-256color` on Unix)
- **Alternatives:** Leave the environment untouched.
- **Reason:** These describe the terminal (xterm.js), not the provider. Many CLIs check them to
  decide on color output.

### D17. Dependencies added in Phase 1
- Rust: `portable-pty`, `tauri`, `serde` (stack); `which` (PATH + PATHEXT resolution);
  `windows-sys` (Job Objects, console flag); `libc` (Unix process groups); `thiserror`;
  `tracing` + `tracing-subscriber`; `sysinfo` (dev only, process liveness in tests).
- Frontend: `@xterm/xterm`, `@xterm/addon-fit` (stack); `@xterm/addon-webgl` (renderer for heavy
  output, with DOM fallback); `@xterm/addon-unicode11` (wide-character widths closer to ConPTY's).
- `tauri` is pinned to `2.12` so the crate matches `@tauri-apps/api` 2.12 (Tauri warns on
  mismatched minors).
