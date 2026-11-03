# Phase 8b report — 2026-11-02

Phase 8b (highlighted diffs) is implemented. The gates pass on Linux, apart from the intermittent bell
test already in the 8a report, and the frontend gates and Git tests pass on Windows. **The release build
ran in real WebView2 under the production CSP:** 30 checks, no violations, no console errors. Most of
the manual checklist is still open, and no real agent turn has been run against it.

## Built

- **`file_sides`.** Both sides of a file and Git's hunks, or the reason there's no highlighted view. It
  only reads what Git reports as changed, doesn't follow symlinks, and never runs a filter.
- **Unified and Split.** CodeMirror draws them, read-only, with no accept/reject controls. Unchanged
  regions collapse, and clicking one expands it.
- **Changes come from Git.** `hunks.ts` gives Git's hunks to CodeMirror, so the view agrees with Git's
  counts. CodeMirror's diff only marks the changed words inside small hunks.
- **View switch.** Git output, Unified and Split in the pane header, shared by all panes and remembered
  in `localStorage`. Under 600 px the default is Git output; otherwise it's Unified.
- **Lazy loading.** CodeMirror is a separate chunk, requested only when a pane first shows the
  highlighted view. Each language is a further chunk.
- **Languages.** JavaScript/TypeScript, Rust, Python, Go, C/C++, C#, HTML, CSS, JSON, Markdown, YAML,
  TOML and XML, including `.config` and `.csproj`. `.svelte` uses HTML mode, which also highlights its
  TypeScript block. `.aspx`, `.ascx`, `.master`, `.cshtml` and `.razor` use it too. Other files show as
  a plain diff.
- **Theme.** Diff colours match Git output and syntax colours come from the terminal palette. Changing
  theme restyles an open view without rebuilding it.
- **Fallbacks.** Anything that can't be shown, including CodeMirror failing to load, becomes Git output
  plus one line saying why.
- **Refresh.** The same text keeps the same view. Different text rebuilds it at the same line.
- **Docs.** D48 with the dependency and measured bundle, an architecture section, checklist rows
  8.11–8.20, and plan updates.

## The finding that changed the design

The plan had CodeMirror work out the changes itself, and it does that on the UI thread. Its cost grows
with the square of what changed, so the plan's 1 MiB limit doesn't bound it. In Node, a 915 KB file with
2,143 edited lines took **76 seconds**. I didn't run that case in the app, but this work would block the
UI thread, terminals included.

The first fix refused anything over 16 KB of changes. That still allowed a 1.5 s stall and sent large
agent edits to Git output. Asking "why not use Git's diff?" led to a better one: Git has already worked
out the changes, and the library has an `override` option that accepts them. **So CodeMirror now draws
and Git decides what changed.** I had wrongly said the library couldn't do this. The limit is gone.

| Case, in the browser | Longest UI task, Unified | Longest UI task, Split |
|---|---|---|
| 75 scattered edits, 900 KB file | 55 ms | under 50 ms |
| 2,143 scattered edits, 900 KB file | 116 ms | 71 ms |
| 19,000 scattered edits | 131 ms | 79 ms |
| 1 MiB of identical lines, 100 edits | 131 ms | 117 ms |
| Whole 900 KB file rewritten | 283 ms | under 50 ms |

Those are headless Chromium under WSL, and scrolling through each one stayed responsive (longest task
157 ms). In real WebView2 on Windows, 2,143 edits had a longest task of 129 ms, and 4,000 changed lines
in one hunk 76 ms. Library timings are in D48.

## Verification (what was actually run)

| Check | Linux (Git 2.43.0) | Windows (Git 2.51.0, via `scripts/win.sh`) |
|---|---|---|
| `npm run check`, `lint`, `test` (86) | Pass | Pass |
| `npm run build` | Pass | Pass, as part of the release build |
| `cargo fmt --check`, `clippy --all-targets -D warnings` | Pass | Not run |
| Unit tests | 102 pass | Only `git::`: 12 pass |
| `tests/git_changes.rs` (19 new) | 40 pass | 36 pass (4 are Unix-only) |
| `tests/git_worktrees.rs` | 8 pass | 8 pass |
| `tests/agents.rs`, `tests/sessions.rs` | 9 and 10 pass | Not run |
| `tests/attention.rs` | 8; the bell test failed in 1 of 3 full runs | Not run |

The bell test is the failure described in the 8a report. It's in code this phase doesn't touch, and I
didn't re-measure it on unmodified code.

**Real WebView2: 30 checks, all passing.** The Windows release build, in Edge WebView2 156, driven over
its debugging port with real Git, through Tauri's real command layer. It used a throwaway data folder
and WebView2 profile, and the driver stops before changing anything if it finds saved browser state. It
checked no CSP violations or console errors; a narrow pane (an emulated window size) showing Git output
with no CodeMirror request; Unified, Split and both themes; a rename's old side, which also shows the
`originalPath` mapping that 8a couldn't verify; Unicode paths; markup staying as text; six fallbacks;
and heavy changes.

**Headless Chromium: 103 checks, all passing, no console errors or CSP violations.** The production
build, served with the CSP from `tauri.conf.json` (only the IPC origin changed), against the real
`SessionManager` through a stand-in for Tauri's IPC. It also covered a 2×2 grid, saved choices and
reloads, the file-type list, each fallback, the chunk failing to load, a language failing to load,
read-only behaviour, the branch scope, a synthetic `workspace-changed`, keeping the scroll position
across refreshes and mode switches, and the stress cases above. Neither harness is in the repo.

### Problems this testing found, all fixed

| Problem | Found by |
|---|---|
| `file_sides` as planned could read any file, including ignored ones and `.git/config` | Reading the plan against D47 |
| CodeMirror's diff blocks the UI thread for over a minute on heavily changed files (measured in Node) | Measuring, after a screenshot looked wrong |
| The library's default and my first `scanLimit` marked a whole file as changed | Screenshot |
| A CRLF-only, mode-only or rename-only change would look empty | Reasoning from CodeMirror's line handling, then tests |
| Pure additions and deletions got a backwards range from Git's hunks | Unit test |
| `textconv`, `diff.interHunkContext` and a stale old name could give wrong hunks | Design review, then tests |
| Split left about 175 px per side in a 600 px pane | Browser run |
| Refresh and Close were pushed out of a narrow pane's header | Screenshot |
| The view landed about 5 lines off after a rebuild | Browser run |
| The "unchanged lines" marks drew as empty boxes | Screenshot |

## Bundle

| Chunk | Minified | Gzipped | Loaded |
|---|---|---|---|
| Main app (was 611.6 KB, 168.6 KB) | 616.3 KB | 170.4 KB | At startup |
| CodeMirror and the diff view | 301.8 KB | 98.7 KB | When a pane first needs it |
| Language chunks, 15 in all | 533.2 KB | 203.6 KB | Per file type |

`npm audit --omit=dev` reports no vulnerabilities. The 14 in the full
audit are in dev tooling such as ESLint, and I didn't change them.

## Not verified

- **Checklist rows 8.1–8.20 by hand.** The WebView2 run covers parts of 8.11–8.16, 8.19 and 8.20, not
  the rows as written.
- **A real agent's turn updating an open view.** The event was synthetic, and this ran in Chromium only.
- **Terminals during a heavy diff.** The UI task times imply they keep up; I didn't run one alongside.
- **Stress cases and scrolling on Windows.** WebView2 ran two heavy files and didn't scroll them.
- **Windows symlinks and mode changes.** Those two `file_sides` tests are Unix-only.
- **LFS itself.** The filter tests use a fake filter whose smudge step leaves a marker if it runs, so
  they show no filter runs. Real `git-lfs` is row 8.16.
- **Very long lines in the view.** Not drawn or scrolled in any test.
- **The added languages in WebView2.** Go, C/C++, C#, YAML, TOML, XML, `.config`, `.aspx` and `.cshtml`
  were checked in headless Chromium under the production CSP, but the WebView2 run came before them.
  `.razor`, `.ascx`, `.master` and `.csproj` reuse those modes, and only have unit tests.

## Known issues and limitations

1. A rebuild collapses regions you expanded. So when an agent edits the file you're reading, the view
   stays at the same line but the expanded regions close.
2. Collapsed-region bars can't be reached from the keyboard. They come from the library.
3. Deleted blocks over 3,000 characters have no syntax colours (the library's default), so a full
   rewrite shows its old side in plain text.
4. Word marking stops after 100 ms per view, or for a hunk over 2 KB a side, and marks whole lines from
   there. In a very heavy edit, the end of a file can have less detail than the start.
5. Over 20,000 hunks falls back to Git output. Drawing was fine at 19,000, so this could rise, but
   nothing past that was measured.
6. A rename that changes the file type highlights both sides using the new name's language.
7. `.aspx`, `.ascx`, `.master`, `.cshtml` and `.razor` colour their markup only. Embedded C# (`@{ }`,
   `<%= %>`) stays plain, though diff marking still works, because no language pack exists for them. C#
   in a `<script>` block would be parsed as JavaScript.

## Deviations from the plan

- Changes come from Git rather than from CodeMirror's own diff. This is the main one (D48).
- Split needs 900 px rather than "wide" at 600 px.
- `diff --raw` also decides what can be read, and a few more cases fall back. All are in D48.
- `languages.ts` loads each language separately rather than as one bundle, and covers more languages
  than the seven the plan measured.

## Open questions

1. Still open from 8a: what the branch scope should compare against, and whether to fix the bell race.

Nothing is committed: this phase and 8a are both still in the working tree.

Stop here.
