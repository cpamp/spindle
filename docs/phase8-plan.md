# Phase 8 plan: review changes and basic Git (2026-11-01)

Design for reviewing a workspace's changes and for everyday Git actions inside the app. 8a–8e
are implemented (`docs/phase8a-report.md`, D47; `docs/phase8b-report.md`, D48; `docs/phase8c-report.md`,
D49; `docs/phase8d-report.md`, D52; `docs/phase8e-report.md`, D53). D50 later removed the branch scope, and this plan is updated to match.
Implementation follows in the sub-phases at the end, each with its own report.

**Order:** Phase 8 ships before Phase 7 (remote access), so remote access can include review from
the start. `docs/phase7-plan.md` already lists these commands and adds the phone layout.

## Goals

1. See what changed in a workspace: its uncommitted work (D50 removed the branch scope).
2. Read it as standard `git diff` output on any screen, or as a highlighted diff on a wide one.
3. Stage, unstage, commit, check out, create a branch, fetch, pull and push.
4. Point a running agent at a change without retyping its path and line numbers.

Everything comes from what Git already knows. The app stores nothing new about changes.

## Non-goals

- **Per-agent diffs.** Git can't say who changed a line, so agents sharing a workspace share one
  diff. Worktrees are how agents' work stays separate.
- **In-app editing, discard, and "Open in editor".**
- **IntelliSense or language servers.**
- **Merge, rebase, conflict resolution, stash, force push, amend, PRs and staging single hunks.**
  A CLI agent or a terminal handles these. Spec §1: don't rebuild what the CLIs already do.
- **Checking out a remote-only branch.** Only local branches are offered (as in D32).
- **File watching and polling.** Refresh rules are under "Refresh".

## Decisions

- **Git output is the base view; highlighting is an enhancement.** The patch view has no new
  dependencies, works at any width, and is what every failure falls back to.
- **The default view follows the pane's width, not the device.** A pane in a 2×2 desktop grid can
  be as narrow as a phone, so both get Git output. Below about 600px of pane width the default is
  Git output; otherwise it's Unified. An explicit choice is remembered in `localStorage`, like the
  pane layout. Split is only offered in panes of at least 900px (D48).
- **CodeMirror 6 with `@codemirror/merge`, not Monaco.** It's far smaller (figures under
  "Findings"), and Monaco's README says mobile browsers aren't supported. It's used read-only.
  Recorded in `decisions.md` as a dependency when 8b lands.
- **Changes opens in a pane, beside the terminal.** The existing Git panel is capped at 34vh, too
  small to review in. It stays as the summary and gains a **Review changes** button.
- **Git actions never force.** No `--force`, no auto-stash and no merge from the UI. When Git
  refuses, its reason is shown as is.
- **Git write commands are desktop-only at first** (see the Phase 7 allowlist). Remote browsers can
  read diffs and Send to an agent.

## Existing pieces to reuse

- **`git/mod.rs`:** the one Git process boundary, its argument arrays, `validate_branch` and
  `status()` (branch, upstream, ahead/behind, staged state, untracked files).
- **`agents/worktrees.rs`:** `workspace_git`, and the "is a session live in this folder" check
  behind worktree removal (D33), which pull and checkout reuse.
- **`commands/git.rs`:** the `git_command!` macro, which already uses the blocking pool.
- **`features/layout/layout.ts`:** pure, unit-tested pane rules.
- **`src/app.css` and `terminal/theme.ts`:** diff colours use `--ok` and `--danger`, and syntax
  colours come from the terminal palette, so both themes match the terminals.
- **`platform/process_tree.rs`:** process tree termination for cancelling Git. It adopts
  `portable_pty` children today and needs a variant for `std::process::Child`.

## Backend

### Reading changes (8a, 8b)

The base is `HEAD`, or with no commits yet, the empty tree from `git hash-object -t tree --stdin`. It's
compared against the working tree.

New commands:

| Command | Runs | Returns |
|---|---|---|
| `workspace_changes(id)` | `diff --name-status -z` and `diff --numstat -z` (both `--no-ext-diff -M`) against the base, plus `status()` for untracked files and staged state | Files with status, path, original path, line counts and staged state |
| `file_patch(id, path, originalPath)` | `diff --no-ext-diff --no-color -M <base> -- <paths>` | Patch text and a `truncated` flag |
| `file_sides(id, path, originalPath)` | `diff --raw -z` to see what Git reports, `cat-file --filters <base>:<path>`, reads the file on disk, and `diff -U0` | Both sides and Git's hunks, or the reason there's no preview |

Rules, most of them from tests under "Findings":

- **Every pathspec command runs as `git --literal-pathspecs`.** Otherwise a file named `a*b.txt`
  also matches `aXb.txt`, and a stage or diff touches the wrong file. This belongs in one helper.
- **Renames pass both paths.** With only the new path, Git reports a plain addition.
- **Numstat rename records** have an empty path field followed by the old and new paths as
  separate NUL records. The parser joins them with name-status by path and takes captured fixtures,
  like the existing parsers. Binary files report `-` for their counts.
- **Untracked files** use `diff --no-index --no-color -- /dev/null <path>`. Exit code 1 means "found
  differences" here, so this path can't go through `Git::checked`. Untracked files are listed
  without line counts, to avoid one process per file.
- **A workspace can be a subfolder of a repo.** Change commands run at `rev-parse --show-toplevel`
  and paths are repo-root-relative, like the current status list. The list shows the whole repo.
- **Limits.** Patches stop at 1 MiB on a line boundary, with `truncated` set and a notice in the UI.
  This needs a runner that stops reading and kills the process at the limit, because
  `Command::output` buffers everything first. While reading stdout it must also drain stderr, or
  the child can block. The file list stops at 2,000 entries, with a notice.
- **`file_sides` falls back to Git output** when a side is over 1 MiB, contains a NUL byte or isn't
  UTF-8, or when `check-attr filter` reports a filter such as LFS, whose smudge step could go to
  the network. Added in 8b (D48): when Git reports no change for the path, for symlinks and
  submodules, when no text changed, when Git won't show the file as text, for a lone CR, and over
  20,000 hunks.
- **Paths from the frontend are validated.** They must be relative, have no `..`, and stay under
  the toplevel once canonicalized. Symlinks aren't followed.
- **Patch text is lossy-decoded for display only** (`from_utf8_lossy`). It's never written back or
  used as a path, so D31's reason for refusing lossy paths doesn't apply. Paths still error on
  non-UTF-8, as they do now.

Reads take the lifecycle lock, like `workspace_git` (D31), so they can't hold a working directory
open during a removal on Windows.

### Local actions (8c)

| Command | Runs | Guard |
|---|---|---|
| `stage_paths(id, paths)` | `add -- <paths>`, leaving out a name that's in neither the index nor the folder | Long-running (below) |
| `unstage_paths(id, paths)` | `reset -q -- <paths>` (D49 replaced `restore --staged` and `rm --cached`) | Long-running |
| `commit(id, message)` | `commit -F -`, with the message on stdin | Long-running |
| `switch_branch(id, branch, confirmRunning)` | `switch --no-guess <branch>` | `validate_branch`; running-agent check; long-running |
| `create_branch(id, branch)` | `switch -c <branch>` | `validate_branch`; long-running |

- **`--no-guess` is required.** Without it, `git switch rem` creates a tracking branch from a
  remote-only name, which contradicts the local-only rule.
- **Error text.** `Git::checked` only reports stderr, but `git commit` with nothing staged exits 1
  with its reason on stdout and an empty stderr. Fall back to stdout when stderr is empty, or the
  user sees a blank "Git:" error. Failing hook output arrives on stderr, so it's shown too. Cap the
  message length.
- **Branch already checked out elsewhere.** The menu disables it and says which workspace has it.
  Git refuses anyway; the UI just explains it sooner.
- **Saved branch.** After a successful switch or create, update the saved `Workspace.branch` through
  the existing workspace update in `storage/repository.rs`.
- **Update `git/mod.rs`'s header comment,** which says "No shell, hooks or terminal output parsing".
  `commit` and `push` now run the user's Git hooks, deliberately.
- **`index.lock` contention** with an agent's own Git commands shows Git's error. The app never
  retries or deletes a lock.

### Network actions (8e)

| Command | Runs | Guard |
|---|---|---|
| `fetch(id)` | `fetch` | Long-running |
| `pull(id, confirmRunning)` | `pull --ff-only --no-rebase`, with merge/rebase auto-stash disabled | Running-agent check; long-running; needs an upstream |
| `push(id)` | `push`; with no upstream, `push -u <remote> HEAD` | Long-running; not on detached HEAD |
| `cancel_git_operation(id)` | Terminates the operation's process tree; `id` is its unique operation ID | |
| `git_operations()` | Lists running actions, workspace names and work-tree paths | |

With no upstream, `<remote>` is `origin` if it exists, otherwise the only remote. Anything else is
an error telling the user to set the upstream in a terminal.

D31 said "No fetch or network operation is added". This reverses it (D46).

### Long-running operations

Every Git write uses a separate path (D49 widened it from `commit`, `switch_branch`, `fetch`, `pull`
and `push`, because `switch -c` runs `post-checkout` and `add` can run a slow filter):

- **They don't hold the lifecycle lock.** It's shared with agent starts, so holding it during a pull
  would block every agent start until the network finished.
- **A per-workspace busy guard** allows one such operation at a time per workspace. A second gets
  "Another Git action is running here". Worktree removal also refuses while the guard is held, which
  keeps D33's protection against a held working directory. Reads may run alongside it.
- **Cancellable, with a timeout.** `Command::output` can do neither, so this needs a spawn-and-wait
  runner that terminates the whole process tree (hooks, `ssh`). Start with a 10-minute timeout, and
  a Cancel button in the UI (8e; 8c has only the timeout). Quitting warns while one runs (8e). A cancelled command can leave `index.lock` behind; Git's next error
  explains that.
- **No credential prompts in the app.** `GIT_TERMINAL_PROMPT=0` stays. `core.sshCommand` is not
  overridden. If Git needs something the app can't provide, the error suggests running the command
  once in a terminal. Git Credential Manager's own window should work, and that's a manual test.

### Running-agent check

`pull` and `switch_branch` change files underneath a running agent. If a live session uses the
folder and `confirmRunning` is false, the backend returns a specific error, and the UI shows "claude-1
is running in this workspace. Pull changes files underneath it." with **Pull anyway** and **Cancel**.
The backend rechecks when the request runs, as removal does (D33). `commit`, `create_branch`, `fetch`
and `push` don't change working files, so they skip it.

### Hardening

`Git::output` strips `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE` and `GIT_COMMON_DIR`. Add
`GIT_OBJECT_DIRECTORY` and `GIT_ALTERNATE_OBJECT_DIRECTORIES` for the same reason: an app launched
from a Git-aware shell must still operate on the selected repo.

### Refresh

Selection, window focus, the Refresh button and each completed Git action, as in D34; still no
timer. One addition: a `workspace-changed` event when a hook reports a finished turn. Without it, the
pane beside a focused agent's terminal goes stale until the window is refocused.

Emit it before D37's focus filter, which discards events for the focused agent. It goes on
`SessionEvents` so Phase 7's fan-out carries it, and refreshes are coalesced per workspace. Custom
commands have no hooks, so those workspaces use the other triggers.

## Frontend

### Panes (8a)

`layout.ts` models a pane as `agentId` only. It becomes:

```ts
interface Pane { id: string; agentId: string | null; changesWorkspaceId: string | null }
```

- At most one of the two is set. `serializeLayout` writes a Changes pane as `{ changes: id }`, and
  `parseLayout` still accepts the older format of strings and nulls.
- `openChanges` picks a pane in order: the one already showing this workspace, an empty one, a new
  one if under `MAX_PANES`, then the focused one.
- `showAgent` must not replace a Changes pane: it targets the most recent agent or empty pane, and
  adds a pane if there's none.
- A focused Changes pane drives the selected workspace, and `focusedAgent` returns null for it.
- `forgetMissingAgents` gains a workspace equivalent. All of this gets tests in `layout.test.ts`.

### New components (`features/git/`)

- **`ChangesPane.svelte`:** branch menu, ahead/behind, view switch, file list, commit
  box, action status line, Refresh.
- **`PatchView.svelte` and `patch.ts`:** Git output, drawn as text nodes (never HTML) so file contents
  can't inject markup.
  - The pure parser treats lines as headers until the first `@@`, then uses the first character, and
    returns to headers on `diff --git`. So a deleted line reading `-- x` isn't taken for a header.
    It strips a trailing `\r`.
  - Lines wrap in narrow panes and scroll sideways in wide ones.
- **`DiffView.svelte`, `hunks.ts` and `languages.ts`:** the CodeMirror view, loaded with `await import()` so it's
  a separate chunk that narrow panes never download. If loading fails, Git output plus one line
  explaining why. Unchanged regions collapse. No accept/reject controls. Svelte has no first-party
  language pack, so `.svelte` uses HTML mode.
- **`BranchMenu.svelte`:** local branches and a new-branch field, from `workspace_branches` (D49).

Staged state shows as a checkbox per file: indeterminate when a file has both staged and unstaged
changes, and absent for files with nothing uncommitted. Clicking an indeterminate box stages the
rest. Commit is disabled while `status()` reports conflicts, with a line saying to resolve them in
an agent or terminal.

Line counts and the highlighted view's changes both come from Git (D48, which reverses this plan's use
of CodeMirror's own diff).

### Send to agent (8d)

The action is frontend-only; 8d adds `repoRoot` to `workspace_changes` so subfolder workspaces can
resolve paths (D52). The action adds a reference to an agent's prompt and **never submits it**. It then
focuses that terminal for the user to finish the sentence and press Enter.

- **What it sends.** One line, ending in a space and no newline: `src/foo.rs:12-20 `. Plain paths and
  line numbers work for any agent that can read files. Provider `@` mentions are left out because
  they're provider-specific (Spec §2: check against the installed CLI before relying on them).
- **Where it comes from.**
  - Git output: a **Send** button on each hunk, using the `+start,count` of its `@@` line.
  - Highlighted view: the lines selected in the working-tree side, or the whole file with no
    selection.
- **Deleted-only hunks** have no lines in the current file, so they send the path and a fenced copy
  of the hunk. The hunk is limited to 16 KiB, well under Phase 7's 64 KiB remote input budget.
- **Paths** are converted to be relative to the agent's working folder, using `../` if needed, since
  the list is repo-root-relative. A path with control characters is refused.
- **Targets.** Live agents in this workspace. With none, the button is disabled and says why. With
  one, it sends directly. With several, it shows a menu.

Three safety rules, from reading `@xterm/xterm`'s `Clipboard.ts` and `TerminalView.svelte`:

1. **Strip control characters from everything sent** (C0 except `\n` and `\t`, DEL and C1).
   `term.paste()` doesn't sanitize, so a file containing `ESC[201~` could end the paste early, and
   the text after it could submit the prompt or send keystrokes.
2. **Multi-line text needs `term.modes.bracketedPasteMode`.** Without it, `paste()` turns newlines
   into Enter, and a shell would run each line. If it's off, refuse with a message. Single-line
   references don't need it.
3. **Queue until replay finishes.** `TerminalView.svelte:99` drops input while `stream.replaying`, so
   text sent to an agent that was just shown would vanish. `TerminalView` registers a small
   `{ paste, ready }` handle per session, in a new `terminal/references.ts`. If the agent isn't in a
   pane, it's shown first, without replacing the Changes pane.

Implemented in 8d: **Send file** is also available above either view, including binary files and
deletions. Stopping sessions aren't targets. If all four panes show Changes, Send refuses with a
message asking for room for the terminal; it doesn't replace a Changes pane.

The formatting, sanitizing and path conversion are pure functions with unit tests, including a
fixture containing `ESC[201~`.

Under Phase 7, a viewer's input is dropped, so on a remote browser Send requires Take control first.

## Sub-phases

Each sub-phase ends with a report, like Phases 1–6. Each is usable on its own. The order puts
read-only work first, and 8b or 8d could slip without blocking the others.

1. **8a: Git output view.** `workspace_changes`, `file_patch`, the capped runner, the parser,
   the pane model, `ChangesPane` (read-only), Review changes button, `workspace-changed`, env
   hardening. Spec and decision updates were made with this plan.
2. **8b: highlighted diffs.** CodeMirror, `file_sides`, lazy loading, Unified and Split, theme mapping.
   Record the dependency and the measured bundle in `decisions.md`.
3. **8c: local Git.** Stage, unstage, commit, checkout, new branch, the long-running runner, the busy
   guard, the running-agent check.
4. **8d: Send to agent.**
5. **8e: network Git.** Fetch, pull, push, cancel. A warning on quit while a Git action runs, listing
   them like the running-agent warning. Windows credential testing.

## Verification

### Rust

- **Parser fixtures** captured from real Git: renames, binary files, spaces, tabs, newlines and
  Unicode in paths, literal `*` and `:(top)` names.
- **Integration tests against temporary real repos** (`tests/git_changes.rs`):
  - edits, deletes, renames, binary and untracked files;
  - no commits yet, detached HEAD;
  - a workspace in a repo subfolder, and a linked worktree;
  - `core.autocrlf=true` (no whole-file diffs), `diff.external` and `color.ui=always` set (ignored);
  - staging `a*b.txt` leaves `aXb.txt` alone;
  - patch truncation with no child left running;
  - path validation rejects absolute paths, `..` and a symlink out of the repo;
  - commit: nothing staged gives a readable error, a failing hook shows its output, a message
    starting with `-` is stored literally;
  - switch: `--no-guess` refuses a remote-only name, dirty changes that would be overwritten are
    refused with nothing changed, a live session requires confirmation;
  - pull with a local bare remote: fast-forward succeeds, divergence is refused with nothing changed;
  - push: sets the upstream the first time, and a rejected non-fast-forward stays rejected;
  - the busy guard: a second operation is refused, removal is refused, and agent starts and reads
    continue while a slow hook runs;
  - cancel: a hanging hook and its children are gone afterwards.

### Frontend

- vitest for `patch.ts` (including a deleted `-- x` line and CRLF), the new `layout.ts` rules and old
  saved layouts, and reference formatting, sanitizing and path conversion.
- `npm run build` shows CodeMirror as a separate chunk. Record its size.
- `npm run check`, `npm run lint`, `npm run test`, `cargo fmt`, `cargo clippy -- -D warnings` and
  `cargo test`.

### Manual, on Windows (added to `docs/testing.md`)

1. Time `workspace_changes` on a large repo: NTFS and Defender may be much slower than WSL's Linux
   filesystem.
2. Check the highlighted view loads with no violations under the production CSP. The mockup didn't
   run under it.
3. Review in a 2×2 grid: narrow panes default to Git output, and the app doesn't load CodeMirror
   until a pane needs it.
4. Agent running beside Changes: the pane refreshes when a turn ends, with Claude Code and Codex.
5. Send to Claude Code, Codex, PowerShell and `cmd`. Nothing is ever submitted. Multi-line is refused
   where bracketed paste is off. The `ESC[201~` fixture submits nothing.
6. Commit with a slow `pre-commit` hook while starting another agent. The start isn't delayed.
7. Pull and push over HTTPS with Git Credential Manager and over SSH, with a key that needs a
   passphrase and an unknown host. Each either works or fails with a readable error; none hangs past
   Cancel.
8. Paths with spaces, slash branch names and Unicode filenames throughout.

## Findings

Tested 2026-11-01 in throwaway repos with Git 2.43.0 on WSL. The items marked (W) were also run with
Git 2.51.0 on Windows. Nothing here has run inside the app yet.

| Finding | Result |
|---|---|
| `diff -- 'a*b.txt'` without `--literal-pathspecs` | Also matches `aXb.txt` |
| `--literal-pathspecs` with `a*b.txt` and `:(top)x.txt` | Exact matches only |
| `diff -M HEAD -- new.txt` after a rename | Reports `A` |
| `diff -M HEAD -- old.txt new.txt` (W) | Reports the rename |
| `diff --no-index -- /dev/null <path>` (W) | Correct patch; exits 1 |
| `-c diff.external=false -c color.ui=always diff --no-ext-diff --no-color` | Plain output |
| `cat-file --filters HEAD:<path>` with `autocrlf=true` | CRLF, matching the working tree; plain `blob` gives LF |
| `switch rem` with a remote-only branch | Creates a tracking branch |
| `switch --no-guess rem` | Refused |
| `commit` with nothing staged | Exits 1; reason on stdout, stderr empty |
| Failing `pre-commit` hook | Hook's stdout and stderr both arrive on stderr |
| `restore --staged` with no commits | Fails; `rm --cached` works unless the file was edited since staging (D49) |
| `add -- old new` after `git mv old new` | Fails: `old` matches nothing, and nothing is staged |
| `reset -q -- <paths>` with no commits, an edited file or an unknown name | Works; exits 0 |
| `switch -c <branch>` | Runs `post-checkout` |
| `diff <empty tree>` with no commits | Works; `diff HEAD` fails |
| `pull --ff-only` on diverged branches | Refused: "Not possible to fast-forward" |
| Patch vs both full files, for a sample `mod.rs` change | About 2.7 KB vs 29 KB |

Bundle sizes, measured with esbuild and gzip using `codemirror` 6.0.2, `@codemirror/merge` 6.12.3 and
`monaco-editor` 0.57.0. A real Vite build will differ a little.

| Bundle | Minified | Gzipped |
|---|---|---|
| Current app JS (last local build) | 582 KB | 157 KB |
| CodeMirror with the diff view | 415 KB | 134 KB |
| CodeMirror with the diff view and 7 languages | 772 KB | 266 KB |
| Monaco with its editor and TypeScript workers | about 12 MB | about 2.85 MB |

An interactive mockup with these views ran in Windows Edge, the engine behind WebView2, at desktop
width and at 400px, with no console errors. That was CodeMirror and Git output only, not the app, and
not a real phone.
