# Phase 8c report — 2026-11-02

Phase 8c (local Git) is implemented. The gates pass on Linux, and the Rust and frontend gates pass on
Windows, apart from the intermittent IPC test already in the 8a report. **The release build ran in real
WebView2 under the production CSP:** 60 checks, no violations, no console errors. Checklist rows
8.21–8.32 haven't been run by hand, and no real agent or real project's hooks were involved.

## Built

- **Stage and unstage.** A checkbox per file, indeterminate when partly staged. Clicking that stages the
  rest. Renames move both names. A conflicted file's box is disabled.
- **Commit.** A message box with a staged count, Ctrl+Enter, and Git's one-line summary afterwards. The
  message goes on stdin, so one starting with `-` stays literal.
- **Branch menu.** Local branches in the pane header, and a new-branch field. A branch held by another
  worktree is disabled and names the workspace, or the folder if it isn't saved as one.
- **Switch and new branch.** `switch --no-guess` and `switch -c`. The saved `Workspace.branch` follows.
- **Running-agent check.** Names the agents, with **Switch anyway** and **Cancel**. Asked on each request.
- **Long-running runner.** Kills the whole process tree at 10 minutes, and keeps the end of long output.
- **Busy guard.** One write per work tree. Removal refuses while it's held. Reads and agent starts continue.
- **Failure text.** Falls back to stdout, capped at 16 KiB, and shows Git's and hooks' reasons as they are.
- **Docs.** D49, an architecture section, checklist rows 8.21–8.32, and plan updates.

## Where the plan was wrong

| Plan | Found | Now |
|---|---|---|
| `rm --cached` to unstage with no commits | Refuses a staged file edited since | `reset -q`, in every case |
| `add -- <both names>` for a rename | Fails after `git mv`, with nothing staged | A name in neither the index nor the folder is left out |
| `create_branch` isn't long-running | `switch -c` runs `post-checkout`, which would hold the lifecycle lock | All writes take the long-running path |
| Guard per workspace | A subfolder or alias workspace shares the work tree | Keyed by canonical work tree |

## Verification (what was actually run)

| Check | Linux (Git 2.43.0) | Windows (Git 2.51.0, via `scripts/win.sh`) |
|---|---|---|
| `npm run check`, `lint`, `test` (92) | Pass | Pass |
| `npm run build` | Pass | Pass, as part of the release build |
| `cargo fmt --check`, `clippy --all-targets -D warnings` | Pass | Not run |
| Unit tests | 107 pass | 105 pass; 1 of 2 full runs failed (see below) |
| `tests/git_actions.rs` (new) | 23 pass | 22 pass (1 is Unix-only) |
| `tests/git_changes.rs` | 40 pass | 36 pass (4 are Unix-only) |
| `tests/git_worktrees.rs` | 8 pass | 8 pass |
| `tests/agents.rs`, `tests/sessions.rs` | 9 and 10 pass | 9 and 14 pass (2 ignored) |
| `tests/attention.rs` | 8 pass | 8 pass |

Linux ran the whole Rust suite three times with no failures, including the bell test that failed
intermittently in 8a and 8b. That's too few runs to say anything has changed.

**The one failure:** `platform::ipc::tests::delivers_messages_from_concurrent_clients` timed out at
`ipc.rs:271` in one full Windows run, then passed in the next full run and three runs by itself. This is
the test from the 8a report, in `platform/ipc.rs`, which this phase doesn't touch. I still didn't measure
it on unmodified code, so its cause is still open.

**Real WebView2: 60 checks, all passing.** The Windows release build in Edge WebView2 156, through Tauri's
real command layer with real Git. It used a throwaway data folder and WebView2 profile and stops before
changing anything if it finds saved browser state. Git's state was checked with `git` itself after each
click. It covered every checkbox state, a rename after `git mv`, Unicode paths, quick clicks, the commit
failures, a message containing markup, a 5 s hook, the branch menu, the running-agent prompt with a real
`cmd.exe` agent, a refused switch, new branches, a conflict, and both themes and a narrow window. In one
run, during the hook, an agent started in 24 ms and a read took 372 ms. Across the runs, a click reached
the index in 246–564 ms. The
driver isn't in the repo.

### Problems this testing found, all fixed

| Problem | Found by |
|---|---|
| The checkbox took the whole row and hid the file names, though all 57 checks at the time passed | Screenshot |
| The new-branch field and its button stacked | Screenshot |
| A refresh already running could undo a box just clicked, so a quick second click went the wrong way | WebView2 run |
| A success note stayed up indefinitely and went stale | Screenshot |
| Plan problems in the table above | Probes in throwaway repos, then tests |

The first row is a warning about these checks: they only prove what they ask. The driver now measures
row layout too, but nobody has looked at this UI on a real monitor.

One WebView2 run also hit the plan's `index.lock` case for real: the driver's own `git status` held the
lock during a stage. The app showed Git's error, left the lock alone, and the next action worked.

## Bundle

| Chunk | Minified | Gzipped |
|---|---|---|
| Main app (was 616.3 KB, 170.4 KB) | 623.8 KB | 172.8 KB |
| CodeMirror and the diff view | 301.9 KB | 98.7 KB |

No new dependencies. `npm audit --omit=dev` reports no vulnerabilities.

## Not verified

- **Checklist rows 8.21–8.32 by hand.** The driver covers much of 8.21–8.24 and 8.27–8.30, but not as written.
- **Real-world hooks.** All hooks were small `sh` scripts. An app started from the Start menu can have a
  different PATH from a terminal, so tools like `npx` may not be found (row 8.26).
- **Commit signing with a passphrase prompt** (row 8.25). A GPG prompt that never appears would wait for the
  timeout, with no Cancel until 8e.
- **The 10-minute timeout at full length.** The tree-kill test uses a 1 s timeout through the same code, on
  Linux and Windows. Row 8.32 is the real one.
- **A failure after closing the pane.** That path sends the reason to the app's error bar, and it never ran.
- **The running-agent prompt with Claude Code or Codex.** Only `cmd.exe` and `sh`.
- **Remote browsers.** The write commands should be left out of Phase 7's allowlist, as planned.

## Known issues and limitations

1. **No Cancel yet (8e, as planned).** A hung hook holds its work tree for up to 10 minutes. Reads and agent
   starts still work, and other Git actions there are refused.
2. Quitting the app during an action kills it on Windows, through the job. On Linux, Git and its hook carry
   on. There's no quit warning for a running action.
3. A hook's colour codes show as raw text, if it forces colour into a pipe.
4. Staging a nested repository (`name/`) adds it as an embedded repo, and Git's warning isn't shown because
   the command succeeded.
5. The saved branch updates only for the workspace that acted, not aliases or subfolder workspaces, and a
   switch made in a terminal doesn't update it. Nothing displays this value yet.
6. A click can wait behind reads holding the lifecycle lock, which is part of the 246–564 ms above. The box
   ticks immediately regardless. Large repos on NTFS may be slower (row 8.2).
7. An `index.lock` from an agent's own Git command shows as an error, by design. The app doesn't retry.

## Deviations from the plan

- All five writes take the long-running path, and so refuse during another action. The plan's table had
  three outside it.
- `reset -q` replaces both unstage commands.
- `workspace_branches` is an added command, and `workspace_changes` gains `stagedFiles` and `conflicts`.
- The running-agent check is a typed result rather than an error.
- The wording says "work tree" rather than "workspace", because the check covers all of it.
- Hooks get the user's `LC_ALL`, not `C`.
- The Commit button isn't disabled when nothing is staged (D49).

## Follow-up, after your answers (2026-11-02)

**The branch scope is gone (D50).** Changes only compares against `HEAD`. The scope argument, its switch
and its tests were removed, along with the question of what a branch should compare against. Known issue 5
above and the earlier test counts predate this.

**The bell race is fixed (D51).** A signal that arrives while its session is being registered now waits and
is replayed, rather than being dropped. A new test starts 12 agents that ring at once.

| `tests/attention.rs`, full suite on Linux | Failed runs |
|---|---|
| Before the fix | 12 of 20 |
| After the fix | 0 of 20 |

On Windows it then passed 5 of 5 runs, but I didn't measure Windows before the fix.

**The IPC test's failure is a real bug, older than Phase 8. It isn't fixed.** You asked me to measure it.

| Full unit tests on Windows | Failed runs |
|---|---|
| Last commit, `c881abb` | 10 of 30 |
| Current code | 15 of 30 |

The current code has more tests, and these samples can't show that its rate is different. A probe on the
last commit showed the cause: when a client connects, writes and closes before the listener's
`ConnectNamedPipe` runs, that call fails with `ERROR_NO_DATA` (232). The message is still readable, but
`accept_loop` treats this as "not connected" and drops the pipe with the message in it. The sender has
already succeeded, so nobody knows it was lost. On Windows, this is the path for hook events, so it can lose
an attention signal or a `workspace-changed` refresh. The test uses 8 clients at once. I'd expect it to be
rarer with real hooks, most likely when agents finish together, but I didn't measure that.

The fix should be small: treat 232 as connected. One failed run had a different symptom, a sender's own
`send` failing at `ipc.rs:264`, and I don't know if it's the same bug.

**Quit warning.** Added to the plan for 8e, alongside Cancel. Not built.

### Verification of this follow-up

| Check | Linux (Git 2.43.0) | Windows (Git 2.51.0) |
|---|---|---|
| `npm run check`, `lint`, `test` (92) | Pass | Pass |
| `cargo fmt --check`, `clippy --all-targets -D warnings` | Pass | Not run |
| Unit tests | 107 pass | 105 pass, in the one run after these changes |
| `tests/git_actions.rs` | 23 pass | 22 pass |
| `tests/git_changes.rs` | 37 pass | 33 pass |
| `tests/attention.rs` | 9 pass | 9 pass, 5 of 5 runs |
| `tests/git_worktrees.rs`, `agents.rs`, `sessions.rs` | 8, 9 and 10 pass | 8, 9 and 14 pass |
| Real WebView2, release build | Not applicable | 61 checks pass, no violations or console errors |

Linux ran the whole Rust suite three times with no failures. Clippy then asked for a type alias on the new
field, which changes no behaviour; `tests/attention.rs` and clippy were rerun on Linux after it, and Windows
wasn't. Bundle: main app 622.8 KB, 172.4 KB gzipped.

## Open questions

1. Should I fix the IPC message loss? I'd do it now, with the probe as a regression test, since it can lose
   hook events.

Nothing is committed: 8a, 8b and 8c are all still in the working tree.

Stop here.
