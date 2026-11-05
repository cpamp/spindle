//! Row-level reads and writes. Callers validate input; these functions only store it.

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::{StorageError, Store};
use crate::domain::{
    Agent, AppSettings, AppearanceSettings, Feature, NotificationSettings, Project, ProviderId,
    ProviderSettings, TerminalSettings, Tree, Workspace, WorkspaceKind,
};

type Result<T> = std::result::Result<T, StorageError>;

const PROJECT_COLUMNS: &str = "id, name, root_path, default_branch";
const FEATURE_COLUMNS: &str = "id, project_id, name";
const WORKSPACE_COLUMNS: &str = "id, project_id, feature_id, name, path, kind, branch";
const AGENT_COLUMNS: &str = "id, name, provider, workspace_id, executable, extra_args, \
                             env_overrides, last_provider_session_id, notifications_enabled";

const PROVIDER_PATHS_KEY: &str = "provider_paths";
const TERMINAL_KEY: &str = "terminal";
const NOTIFICATIONS_KEY: &str = "notifications";
const APPEARANCE_KEY: &str = "appearance";

fn project_row(row: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        root_path: row.get(2)?,
        default_branch: row.get(3)?,
    })
}

fn feature_row(row: &Row) -> rusqlite::Result<Feature> {
    Ok(Feature {
        id: row.get(0)?,
        project_id: row.get(1)?,
        name: row.get(2)?,
    })
}

fn workspace_row(row: &Row) -> rusqlite::Result<Workspace> {
    let kind: String = row.get(5)?;
    Ok(Workspace {
        id: row.get(0)?,
        project_id: row.get(1)?,
        feature_id: row.get(2)?,
        name: row.get(3)?,
        path: row.get(4)?,
        kind: WorkspaceKind::parse(&kind).ok_or_else(|| invalid_column(5, "workspace kind"))?,
        branch: row.get(6)?,
        missing: false,
    })
}

fn agent_row(row: &Row) -> rusqlite::Result<Agent> {
    let provider: String = row.get(2)?;
    let extra_args: String = row.get(5)?;
    let env_overrides: String = row.get(6)?;
    Ok(Agent {
        id: row.get(0)?,
        name: row.get(1)?,
        provider: ProviderId::parse(&provider).ok_or_else(|| invalid_column(2, "provider"))?,
        workspace_id: row.get(3)?,
        executable: row.get(4)?,
        extra_args: serde_json::from_str(&extra_args)
            .map_err(|_| invalid_column(5, "extra arguments"))?,
        env_overrides: serde_json::from_str(&env_overrides)
            .map_err(|_| invalid_column(6, "environment overrides"))?,
        last_provider_session_id: row.get(7)?,
        notifications_enabled: row.get(8)?,
    })
}

fn invalid_column(index: usize, what: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        index,
        rusqlite::types::Type::Text,
        format!("unknown {what}").into(),
    )
}

fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("plain data always serializes")
}

fn query<T>(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    map: fn(&Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map(params, map)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn query_one<T>(
    conn: &Connection,
    sql: &str,
    id: &str,
    map: fn(&Row) -> rusqlite::Result<T>,
) -> Result<Option<T>> {
    Ok(conn.prepare_cached(sql)?.query_row([id], map).optional()?)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn insert_workspace_row(conn: &Connection, w: &Workspace) -> Result<()> {
    conn.execute(
        "INSERT INTO workspaces (id, project_id, feature_id, name, path, kind, branch, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            w.id,
            w.project_id,
            w.feature_id,
            w.name,
            w.path,
            w.kind.as_str(),
            w.branch,
            now_ms()
        ],
    )?;
    Ok(())
}

impl Store {
    /// Every saved record, in display order. `Workspace::missing` is left false;
    /// reconciliation derives it.
    pub fn load(&self) -> Result<Tree> {
        let conn = self.conn();
        Ok(Tree {
            projects: query(
                &conn,
                &format!(
                    "SELECT {PROJECT_COLUMNS} FROM projects ORDER BY name COLLATE NOCASE, created_at"
                ),
                [],
                project_row,
            )?,
            features: query(
                &conn,
                &format!(
                    "SELECT {FEATURE_COLUMNS} FROM features ORDER BY name COLLATE NOCASE, created_at"
                ),
                [],
                feature_row,
            )?,
            workspaces: query(
                &conn,
                &format!(
                    "SELECT {WORKSPACE_COLUMNS} FROM workspaces
                     ORDER BY kind <> 'main', name COLLATE NOCASE, created_at"
                ),
                [],
                workspace_row,
            )?,
            agents: query(
                &conn,
                &format!("SELECT {AGENT_COLUMNS} FROM agents ORDER BY created_at, rowid"),
                [],
                agent_row,
            )?,
        })
    }

    pub fn project(&self, id: &str) -> Result<Option<Project>> {
        query_one(
            &self.conn(),
            &format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE id = ?1"),
            id,
            project_row,
        )
    }

    pub fn feature(&self, id: &str) -> Result<Option<Feature>> {
        query_one(
            &self.conn(),
            &format!("SELECT {FEATURE_COLUMNS} FROM features WHERE id = ?1"),
            id,
            feature_row,
        )
    }

    pub fn workspace(&self, id: &str) -> Result<Option<Workspace>> {
        query_one(
            &self.conn(),
            &format!("SELECT {WORKSPACE_COLUMNS} FROM workspaces WHERE id = ?1"),
            id,
            workspace_row,
        )
    }

    pub fn agent(&self, id: &str) -> Result<Option<Agent>> {
        query_one(
            &self.conn(),
            &format!("SELECT {AGENT_COLUMNS} FROM agents WHERE id = ?1"),
            id,
            agent_row,
        )
    }

    pub fn workspaces_in_project(&self, project_id: &str) -> Result<Vec<Workspace>> {
        query(
            &self.conn(),
            &format!(
                "SELECT {WORKSPACE_COLUMNS} FROM workspaces WHERE project_id = ?1 ORDER BY created_at"
            ),
            [project_id],
            workspace_row,
        )
    }

    pub fn agents_in_workspace(&self, workspace_id: &str) -> Result<Vec<Agent>> {
        query(
            &self.conn(),
            &format!(
                "SELECT {AGENT_COLUMNS} FROM agents WHERE workspace_id = ?1 ORDER BY created_at, rowid"
            ),
            [workspace_id],
            agent_row,
        )
    }

    pub fn agents_in_project(&self, project_id: &str) -> Result<Vec<Agent>> {
        query(
            &self.conn(),
            "SELECT a.id, a.name, a.provider, a.workspace_id, a.executable, a.extra_args,
                    a.env_overrides, a.last_provider_session_id, a.notifications_enabled
             FROM agents a JOIN workspaces w ON w.id = a.workspace_id
             WHERE w.project_id = ?1 ORDER BY a.created_at, a.rowid",
            [project_id],
            agent_row,
        )
    }

    /// Inserts a project and, optionally, its root workspace in one transaction.
    pub fn insert_project(&self, project: &Project, root: Option<&Workspace>) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO projects (id, name, root_path, default_branch, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                project.id,
                project.name,
                project.root_path,
                project.default_branch,
                now_ms()
            ],
        )?;
        if let Some(root) = root {
            insert_workspace_row(&tx, root)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Updates name and root; the project's `main` workspace follows the root path.
    pub fn update_project(&self, project: &Project) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let changed = tx.execute(
            "UPDATE projects SET name = ?2, root_path = ?3, default_branch = ?4 WHERE id = ?1",
            params![
                project.id,
                project.name,
                project.root_path,
                project.default_branch
            ],
        )?;
        tx.execute(
            "UPDATE workspaces SET path = ?2 WHERE project_id = ?1 AND kind = 'main'",
            params![project.id, project.root_path],
        )?;
        tx.commit()?;
        Ok(changed > 0)
    }

    /// Deletes the project's records (features, workspaces, agents cascade). Files are untouched.
    pub fn delete_project(&self, id: &str) -> Result<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM projects WHERE id = ?1", [id])?
            > 0)
    }

    pub fn insert_feature(&self, feature: &Feature) -> Result<()> {
        self.conn().execute(
            "INSERT INTO features (id, project_id, name, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![feature.id, feature.project_id, feature.name, now_ms()],
        )?;
        Ok(())
    }

    pub fn rename_feature(&self, id: &str, name: &str) -> Result<bool> {
        Ok(self.conn().execute(
            "UPDATE features SET name = ?2 WHERE id = ?1",
            params![id, name],
        )? > 0)
    }

    /// Deletes the feature; its workspaces move directly under the project.
    pub fn delete_feature(&self, id: &str) -> Result<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM features WHERE id = ?1", [id])?
            > 0)
    }

    pub fn insert_workspace(&self, workspace: &Workspace) -> Result<()> {
        insert_workspace_row(&self.conn(), workspace)
    }

    /// Updates name, feature, path and branch. Project and kind never change.
    pub fn update_workspace(&self, w: &Workspace) -> Result<bool> {
        Ok(self.conn().execute(
            "UPDATE workspaces SET feature_id = ?2, name = ?3, path = ?4, branch = ?5 WHERE id = ?1",
            params![w.id, w.feature_id, w.name, w.path, w.branch],
        )? > 0)
    }

    /// Deletes the workspace record and its agents. The directory is untouched.
    pub fn delete_workspace(&self, id: &str) -> Result<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM workspaces WHERE id = ?1", [id])?
            > 0)
    }

    pub fn insert_agent(&self, a: &Agent) -> Result<()> {
        self.conn().execute(
            "INSERT INTO agents (id, name, provider, workspace_id, executable, extra_args,
                                 env_overrides, last_provider_session_id, notifications_enabled,
                                 created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                a.id,
                a.name,
                a.provider.as_str(),
                a.workspace_id,
                a.executable,
                json(&a.extra_args),
                json(&a.env_overrides),
                a.last_provider_session_id,
                a.notifications_enabled,
                now_ms()
            ],
        )?;
        Ok(())
    }

    pub fn update_agent(&self, a: &Agent) -> Result<bool> {
        Ok(self.conn().execute(
            "UPDATE agents SET name = ?2, provider = ?3, workspace_id = ?4, executable = ?5,
                               extra_args = ?6, env_overrides = ?7, last_provider_session_id = ?8,
                               notifications_enabled = ?9
             WHERE id = ?1",
            params![
                a.id,
                a.name,
                a.provider.as_str(),
                a.workspace_id,
                a.executable,
                json(&a.extra_args),
                json(&a.env_overrides),
                a.last_provider_session_id,
                a.notifications_enabled
            ],
        )? > 0)
    }

    pub fn set_agent_session_id(&self, id: &str, session_id: Option<&str>) -> Result<bool> {
        Ok(self.conn().execute(
            "UPDATE agents SET last_provider_session_id = ?2 WHERE id = ?1",
            params![id, session_id],
        )? > 0)
    }

    pub fn delete_agent(&self, id: &str) -> Result<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM agents WHERE id = ?1", [id])?
            > 0)
    }

    /// Missing sections fall back to defaults; unreadable ones too, with a warning, so a bad
    /// value can never keep the app from starting.
    pub fn settings(&self) -> Result<AppSettings> {
        let conn = self.conn();
        Ok(AppSettings {
            worktree_location: read_setting::<Option<String>>(&conn, "worktree_location")?,
            provider_paths: read_setting::<ProviderSettings>(&conn, PROVIDER_PATHS_KEY)?,
            terminal: read_setting::<TerminalSettings>(&conn, TERMINAL_KEY)?,
            notifications: read_setting::<NotificationSettings>(&conn, NOTIFICATIONS_KEY)?,
            appearance: read_setting::<AppearanceSettings>(&conn, APPEARANCE_KEY)?,
        })
    }

    pub fn set_settings(&self, settings: &AppSettings) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for (key, value) in [
            ("worktree_location", json(&settings.worktree_location)),
            (PROVIDER_PATHS_KEY, json(&settings.provider_paths)),
            (TERMINAL_KEY, json(&settings.terminal)),
            (NOTIFICATIONS_KEY, json(&settings.notifications)),
            (APPEARANCE_KEY, json(&settings.appearance)),
        ] {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn read_setting<T: serde::de::DeserializeOwned + Default>(
    conn: &Connection,
    key: &str,
) -> Result<T> {
    let value: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(match value {
        None => T::default(),
        Some(value) => serde_json::from_str(&value).unwrap_or_else(|e| {
            tracing::warn!(key, error = %e, "ignoring unreadable setting");
            T::default()
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn project(id: &str, name: &str) -> Project {
        Project {
            id: id.into(),
            name: name.into(),
            root_path: format!("C:/src/{id}"),
            default_branch: None,
        }
    }

    fn workspace(id: &str, project_id: &str, kind: WorkspaceKind, path: &str) -> Workspace {
        Workspace {
            id: id.into(),
            project_id: project_id.into(),
            feature_id: None,
            name: format!("ws {id}"),
            path: path.into(),
            kind,
            branch: None,
            missing: false,
        }
    }

    fn agent(id: &str, workspace_id: &str) -> Agent {
        Agent {
            id: id.into(),
            name: format!("agent {id}"),
            provider: ProviderId::ClaudeCode,
            workspace_id: workspace_id.into(),
            executable: None,
            extra_args: vec!["--model".into(), "two words".into(), "".into()],
            env_overrides: BTreeMap::from([("K".into(), "v=1 ü".into())]),
            last_provider_session_id: Some("0b0f4bb2-8a5e-4f3e-9d4b-1c2d3e4f5a6b".into()),
            notifications_enabled: false,
        }
    }

    /// p1 with a root workspace, a feature, a plain workspace in that feature, and two agents.
    fn seeded() -> Store {
        let store = Store::open_in_memory().unwrap();
        let root = workspace("w-root", "p1", WorkspaceKind::Main, "C:/src/p1");
        store
            .insert_project(&project("p1", "Project"), Some(&root))
            .unwrap();
        store
            .insert_feature(&Feature {
                id: "f1".into(),
                project_id: "p1".into(),
                name: "Login".into(),
            })
            .unwrap();
        let mut plain = workspace("w-plain", "p1", WorkspaceKind::Plain, "C:/src/other");
        plain.feature_id = Some("f1".into());
        store.insert_workspace(&plain).unwrap();
        store.insert_agent(&agent("a1", "w-root")).unwrap();
        store.insert_agent(&agent("a2", "w-plain")).unwrap();
        store
    }

    #[test]
    fn records_round_trip_exactly() {
        let store = seeded();
        let tree = store.load().unwrap();
        assert_eq!(tree.projects, vec![project("p1", "Project")]);
        assert_eq!(tree.features.len(), 1);
        assert_eq!(tree.workspaces.len(), 2);
        assert_eq!(tree.workspaces[0].kind, WorkspaceKind::Main);
        assert_eq!(tree.workspaces[1].feature_id.as_deref(), Some("f1"));
        assert_eq!(
            tree.agents,
            vec![agent("a1", "w-root"), agent("a2", "w-plain")]
        );
        assert_eq!(store.agent("a1").unwrap(), Some(agent("a1", "w-root")));
        assert_eq!(store.agent("nope").unwrap(), None);
    }

    #[test]
    fn load_orders_for_display() {
        let store = Store::open_in_memory().unwrap();
        for (id, name) in [("b", "beta"), ("a", "Alpha"), ("c", "gamma")] {
            store.insert_project(&project(id, name), None).unwrap();
        }
        let names: Vec<_> = store
            .load()
            .unwrap()
            .projects
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(names, ["Alpha", "beta", "gamma"]);

        // Agents keep creation order even when created within the same millisecond.
        let ws = workspace("w", "a", WorkspaceKind::Plain, "C:/w");
        store.insert_workspace(&ws).unwrap();
        for id in ["z", "y", "x"] {
            store.insert_agent(&agent(id, "w")).unwrap();
        }
        let ids: Vec<_> = store
            .agents_in_workspace("w")
            .unwrap()
            .into_iter()
            .map(|a| a.id)
            .collect();
        assert_eq!(ids, ["z", "y", "x"]);
    }

    #[test]
    fn updates_persist() {
        let store = seeded();
        let mut p = project("p1", "Renamed");
        p.root_path = "D:/moved".into();
        p.default_branch = Some("develop".into());
        assert!(store.update_project(&p).unwrap());
        assert_eq!(store.project("p1").unwrap().unwrap(), p);
        assert_eq!(store.workspace("w-root").unwrap().unwrap().path, "D:/moved");
        assert_eq!(
            store.workspace("w-plain").unwrap().unwrap().path,
            "C:/src/other"
        );

        assert!(store.rename_feature("f1", "Signup").unwrap());
        assert_eq!(store.feature("f1").unwrap().unwrap().name, "Signup");

        let mut w = store.workspace("w-plain").unwrap().unwrap();
        w.name = "elsewhere".into();
        w.feature_id = None;
        w.path = "E:/x".into();
        assert!(store.update_workspace(&w).unwrap());
        assert_eq!(store.workspace("w-plain").unwrap().unwrap(), w);

        let mut a = agent("a1", "w-root");
        a.name = "edited".into();
        a.extra_args = vec![];
        a.env_overrides.clear();
        a.notifications_enabled = true;
        assert!(store.update_agent(&a).unwrap());
        assert_eq!(store.agent("a1").unwrap().unwrap(), a);

        assert!(store.set_agent_session_id("a1", None).unwrap());
        assert_eq!(
            store.agent("a1").unwrap().unwrap().last_provider_session_id,
            None
        );
        assert!(!store.set_agent_session_id("nope", None).unwrap());
        assert!(!store.rename_feature("nope", "x").unwrap());
    }

    #[test]
    fn deleting_a_feature_ungroups_its_workspaces() {
        let store = seeded();
        assert!(store.delete_feature("f1").unwrap());
        let tree = store.load().unwrap();
        assert!(tree.features.is_empty());
        assert_eq!(tree.workspaces.len(), 2);
        assert!(tree.workspaces.iter().all(|w| w.feature_id.is_none()));
        assert_eq!(tree.agents.len(), 2);
    }

    #[test]
    fn deleting_a_workspace_removes_only_its_agents() {
        let store = seeded();
        assert!(store.delete_workspace("w-plain").unwrap());
        let tree = store.load().unwrap();
        assert_eq!(tree.workspaces.len(), 1);
        assert_eq!(tree.agents, vec![agent("a1", "w-root")]);
        assert!(!store.delete_workspace("w-plain").unwrap());
    }

    #[test]
    fn deleting_a_project_cascades_to_its_records_only() {
        let store = seeded();
        let other = workspace("w-other", "p2", WorkspaceKind::Main, "C:/src/p2");
        store
            .insert_project(&project("p2", "Other"), Some(&other))
            .unwrap();
        store.insert_agent(&agent("a3", "w-other")).unwrap();
        assert_eq!(store.agents_in_project("p1").unwrap().len(), 2);

        assert!(store.delete_project("p1").unwrap());
        let tree = store.load().unwrap();
        assert_eq!(tree.projects, vec![project("p2", "Other")]);
        assert!(tree.features.is_empty());
        assert_eq!(tree.workspaces, vec![other]);
        assert_eq!(tree.agents, vec![agent("a3", "w-other")]);
    }

    #[test]
    fn constraints_reject_inconsistent_rows() {
        let store = seeded();
        // Unknown parent.
        assert!(store.insert_agent(&agent("a9", "no-such-ws")).is_err());
        // A second main workspace for the same project.
        let main2 = workspace("w2", "p1", WorkspaceKind::Main, "C:/elsewhere");
        assert!(store.insert_workspace(&main2).is_err());
        // The same folder twice in one project.
        let dup = workspace("w3", "p1", WorkspaceKind::Plain, "C:/src/other");
        assert!(store.insert_workspace(&dup).is_err());
        // If the root workspace can't be inserted, the project isn't either.
        let bad_root = workspace("w-root", "p-new", WorkspaceKind::Main, "C:/x");
        assert!(
            store
                .insert_project(&project("p-new", "New"), Some(&bad_root))
                .is_err()
        );
        assert!(store.project("p-new").unwrap().is_none());
    }

    #[test]
    fn settings_default_then_persist() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.settings().unwrap(), AppSettings::default());
        let settings = AppSettings {
            worktree_location: None,
            provider_paths: ProviderSettings {
                claude_code: Some(r"C:\Program Files\claude\claude.exe".into()),
                codex: None,
                cursor: Some(r"C:\Tools\cursor-agent.cmd".into()),
            },
            terminal: TerminalSettings {
                font_family: "Consolas".into(),
                font_size: 15,
            },
            notifications: NotificationSettings {
                enabled: false,
                bell: false,
                quiet_seconds: 0,
            },
            appearance: AppearanceSettings {
                theme: crate::domain::Theme::Light,
            },
        };
        store.set_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap(), settings);
        store.set_settings(&AppSettings::default()).unwrap();
        assert_eq!(store.settings().unwrap(), AppSettings::default());
    }

    #[test]
    fn unknown_theme_falls_back_to_dark() {
        let store = Store::open_in_memory().unwrap();
        store
            .conn()
            .execute_batch(
                "INSERT INTO settings VALUES ('appearance', '{\"theme\": \"solarized\"}');",
            )
            .unwrap();
        assert_eq!(
            store.settings().unwrap().appearance,
            AppearanceSettings::default()
        );
        assert_eq!(
            AppearanceSettings::default().theme,
            crate::domain::Theme::Dark
        );
    }

    #[test]
    fn unreadable_or_partial_settings_fall_back_to_defaults() {
        let store = Store::open_in_memory().unwrap();
        store
            .conn()
            .execute_batch(
                "INSERT INTO settings VALUES ('terminal', '{\"fontSize\": 18}');
                 INSERT INTO settings VALUES ('provider_paths', 'not json');",
            )
            .unwrap();
        let settings = store.settings().unwrap();
        assert_eq!(settings.terminal.font_size, 18);
        assert_eq!(
            settings.terminal.font_family,
            TerminalSettings::default().font_family
        );
        assert_eq!(settings.provider_paths, ProviderSettings::default());
    }

    #[test]
    fn unknown_provider_is_reported_not_guessed() {
        let store = seeded();
        store
            .conn()
            .execute("UPDATE agents SET provider = 'unknown' WHERE id = 'a1'", [])
            .unwrap();
        assert!(store.load().is_err());
    }
}
