Captured from Git 2.43.0 on 2026-10-31 using `status --porcelain=v2 --branch -z
--untracked-files=all` and `worktree list --porcelain -z` in a temporary real repository.
Each NUL is represented as the literal `\0` followed by a newline for reviewable text fixtures;
tests restore the NUL delimiters. Only the temporary base path in worktrees.txt is normalized.
Additional parser cases (conflicts, ignored files, detached/unborn HEAD, rename paths containing
newlines/tabs) use inline fixtures. Real-repository integration tests run on both Windows and WSL.
