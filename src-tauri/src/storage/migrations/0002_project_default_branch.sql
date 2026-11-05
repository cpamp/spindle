-- The branch preselected as the base of new worktrees. NULL means whichever is checked out.
ALTER TABLE projects ADD COLUMN default_branch TEXT;
