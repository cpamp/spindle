Captured from Git 2.43.0 on 2026-10-31 using `status --porcelain=v2 --branch -z
--untracked-files=all` and `worktree list --porcelain -z` in a temporary real repository.
Each NUL is represented as the literal `\0` followed by a newline for reviewable text fixtures;
tests restore the NUL delimiters. Only the temporary base path in worktrees.txt is normalized.
name-status.txt and numstat.txt (2026-11-01, Git 2.43.0) use `diff --name-status -z` and
`diff --numstat -z` with `--no-ext-diff -M HEAD`, on a repository with a rename, a binary file, a
deletion, and paths with spaces, a tab, a newline, Unicode, a literal `*` and a literal `:(top)`.
raw.txt (2026-11-01, Git 2.43.0) uses `diff --raw -z --no-abbrev --no-ext-diff -M HEAD`, on a
repository that adds a mode change, a symlink and a submodule to those cases.
hunks.txt (2026-11-02, Git 2.43.0) is the text of `diff --no-ext-diff --no-color -M --no-textconv
-U0 --inter-hunk-context=0 HEAD` on one file, with additions at both ends, a replacement, a deletion
and an added line that looks like a hunk header.
Additional parser cases (conflicts, ignored files, detached/unborn HEAD, rename paths containing
newlines/tabs) use inline fixtures. Real-repository integration tests run on both Windows and WSL.
