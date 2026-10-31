-- Saved configuration only (Spec §4). Running sessions, PIDs and statuses are never stored.
-- Deleting rows here never touches the file system.

CREATE TABLE projects (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    root_path   TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);

CREATE TABLE features (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
CREATE INDEX features_by_project ON features (project_id);

-- Deleting a feature ungroups its workspaces instead of deleting them.
CREATE TABLE workspaces (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    feature_id  TEXT REFERENCES features (id) ON DELETE SET NULL,
    name        TEXT NOT NULL,
    path        TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('main', 'worktree', 'plain')),
    branch      TEXT,
    created_at  INTEGER NOT NULL,
    UNIQUE (project_id, path)
);
CREATE UNIQUE INDEX one_main_workspace_per_project ON workspaces (project_id) WHERE kind = 'main';
CREATE INDEX workspaces_by_feature ON workspaces (feature_id);

CREATE TABLE agents (
    id                        TEXT PRIMARY KEY NOT NULL,
    workspace_id              TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name                      TEXT NOT NULL,
    provider                  TEXT NOT NULL,
    executable                TEXT,
    extra_args                TEXT NOT NULL DEFAULT '[]',  -- JSON array of strings
    env_overrides             TEXT NOT NULL DEFAULT '{}',  -- JSON object of strings
    last_provider_session_id  TEXT,
    notifications_enabled     INTEGER NOT NULL DEFAULT 1,
    created_at                INTEGER NOT NULL
);
CREATE INDEX agents_by_workspace ON agents (workspace_id);

-- One JSON value per settings section, so sections can gain fields without a migration.
CREATE TABLE settings (
    key    TEXT PRIMARY KEY NOT NULL,
    value  TEXT NOT NULL
);
