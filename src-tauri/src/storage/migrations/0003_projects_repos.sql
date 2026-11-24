-- Projects group repos (D-next). The old `projects` (one root folder each) become `repos`, a new
-- `projects` table groups them, and features move up to projects so one can span several repos.
-- Runs with foreign keys off (see `migrate`), so rebuilding tables doesn't cascade.
-- Old per-repo features are dropped; their workspaces stay, ungrouped.

ALTER TABLE projects RENAME TO repos;
ALTER TABLE repos ADD COLUMN project_id TEXT REFERENCES projects (id) ON DELETE SET NULL;
CREATE INDEX repos_by_project ON repos (project_id);

CREATE TABLE projects (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);

DROP TABLE features;
-- `branch` is checked out in every repo the feature covers; `folder` holds their worktrees and is
-- where feature-level agents run.
CREATE TABLE features (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    branch      TEXT NOT NULL,
    folder      TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX features_by_project ON features (project_id);

-- A `feature` workspace is a feature's folder: it has no repo. Every other kind has one.
CREATE TABLE workspaces_new (
    id          TEXT PRIMARY KEY NOT NULL,
    repo_id     TEXT REFERENCES repos (id) ON DELETE CASCADE,
    feature_id  TEXT REFERENCES features (id) ON DELETE SET NULL,
    name        TEXT NOT NULL,
    path        TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('main', 'worktree', 'plain', 'feature')),
    branch      TEXT,
    created_at  INTEGER NOT NULL,
    CHECK ((kind = 'feature') = (repo_id IS NULL)),
    UNIQUE (repo_id, path)
);
INSERT INTO workspaces_new (id, repo_id, feature_id, name, path, kind, branch, created_at)
    SELECT id, project_id, NULL, name, path, kind, branch, created_at FROM workspaces;
DROP TABLE workspaces;
ALTER TABLE workspaces_new RENAME TO workspaces;
CREATE UNIQUE INDEX one_main_workspace_per_repo ON workspaces (repo_id) WHERE kind = 'main';
CREATE UNIQUE INDEX one_folder_per_feature ON workspaces (feature_id) WHERE kind = 'feature';
CREATE INDEX workspaces_by_repo ON workspaces (repo_id);
CREATE INDEX workspaces_by_feature ON workspaces (feature_id);
