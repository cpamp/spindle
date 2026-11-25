//! SQLite persistence for saved configuration: projects, repos, features, workspaces, agents and app
//! settings (Spec §4). Running sessions live in memory only and are never written here.

mod repository;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rusqlite::{Connection, OptionalExtension};

/// Applied in order; `PRAGMA user_version` records how many have run. Never edit a shipped
/// migration: append a new one.
const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_initial.sql"),
    include_str!("migrations/0002_project_default_branch.sql"),
    include_str!("migrations/0003_projects_repos.sql"),
    include_str!("migrations/0004_organizer_mcp.sql"),
];

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("The settings database failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(
        "The settings database was created by a newer version of Agent Organizer \
         (schema {found}; this version understands up to {supported})."
    )]
    TooNew { found: i64, supported: i64 },
    #[error("Couldn't create the data folder '{}': {source}", .path.display())]
    DataDir {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("Saved data is invalid: {0}")]
    Corrupt(String),
}

/// One connection, serialized by a mutex. The app makes few, small writes.
pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    /// Opens (creating if needed) the database at `path` and brings its schema up to date.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|source| StorageError::DataDir {
                path: dir.to_path_buf(),
                source,
            })?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    /// A private, empty database; for tests.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self, StorageError> {
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut conn, MIGRATIONS)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn schema_version(conn: &Connection) -> Result<i64, StorageError> {
    Ok(conn.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

/// Runs each pending migration in its own transaction, together with its version bump, so a
/// failed migration leaves the database exactly as it was before it.
///
/// Foreign keys are off meanwhile (SQLite ignores the pragma inside a transaction), so a migration
/// can rebuild a table without its `DROP` cascading; each one must still leave every key valid.
fn migrate(conn: &mut Connection, migrations: &[&str]) -> Result<(), StorageError> {
    let supported = migrations.len() as i64;
    let found = schema_version(conn)?;
    if found > supported {
        return Err(StorageError::TooNew { found, supported });
    }
    if found == supported {
        return Ok(());
    }
    let enforced: bool = conn.pragma_query_value(None, "foreign_keys", |r| r.get(0))?;
    conn.pragma_update(None, "foreign_keys", false)?;
    let result = (|| {
        for (index, sql) in migrations.iter().enumerate().skip(found as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            let broken: Option<String> = tx
                .query_row("PRAGMA foreign_key_check", [], |r| r.get(0))
                .optional()?;
            if let Some(table) = broken {
                return Err(StorageError::Corrupt(format!(
                    "migration {} left an invalid reference in {table}",
                    index + 1
                )));
            }
            tx.pragma_update(None, "user_version", index as i64 + 1)?;
            tx.commit()?;
            tracing::info!(version = index + 1, "applied database migration");
        }
        Ok(())
    })();
    conn.pragma_update(None, "foreign_keys", enforced)?;
    result
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh directory under the system temp folder, removed on drop.
    pub(crate) struct TempDir(pub PathBuf);

    impl TempDir {
        pub(crate) fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("ao-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tables(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn fresh_database_gets_the_full_schema() {
        let store = Store::open_in_memory().unwrap();
        let conn = store.conn();
        assert_eq!(schema_version(&conn).unwrap(), MIGRATIONS.len() as i64);
        assert_eq!(
            tables(&conn),
            [
                "agents",
                "features",
                "projects",
                "repos",
                "settings",
                "workspaces"
            ]
        );
        let foreign_keys: bool = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert!(foreign_keys);
    }

    #[test]
    fn reopening_keeps_data_and_does_not_reapply_migrations() {
        let dir = TempDir::new();
        let path = dir.0.join("nested").join("db.sqlite3");
        {
            let store = Store::open(&path).unwrap();
            store
                .conn()
                .execute(
                    "INSERT INTO settings (key, value) VALUES ('probe', '1')",
                    [],
                )
                .unwrap();
        }
        let store = Store::open(&path).unwrap();
        let conn = store.conn();
        assert_eq!(schema_version(&conn).unwrap(), MIGRATIONS.len() as i64);
        let value: String = conn
            .query_row("SELECT value FROM settings WHERE key = 'probe'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(value, "1");
    }

    #[test]
    fn upgrades_an_older_schema_step_by_step() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn, &MIGRATIONS[..1]).unwrap();
        conn.execute("INSERT INTO settings (key, value) VALUES ('k', 'v')", [])
            .unwrap();
        let next = "ALTER TABLE settings ADD COLUMN note TEXT NOT NULL DEFAULT 'added';";
        migrate(&mut conn, &[MIGRATIONS[0], next]).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 2);
        let note: String = conn
            .query_row("SELECT note FROM settings WHERE key = 'k'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(note, "added");
    }

    #[test]
    fn a_failing_migration_rolls_back_completely() {
        let mut conn = Connection::open_in_memory().unwrap();
        let broken = "CREATE TABLE half_done (x INTEGER); THIS IS NOT SQL;";
        assert!(migrate(&mut conn, &[MIGRATIONS[0], broken]).is_err());
        assert_eq!(schema_version(&conn).unwrap(), 1);
        assert!(!tables(&conn).contains(&"half_done".to_string()));
    }

    #[test]
    fn refuses_a_database_from_a_newer_version() {
        let dir = TempDir::new();
        let path = dir.0.join("db.sqlite3");
        drop(Store::open(&path).unwrap());
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        drop(conn);
        let err = Store::open(&path).err().unwrap();
        assert!(matches!(
            err,
            StorageError::TooNew {
                found: 99,
                supported: 4
            }
        ));
        assert!(err.to_string().contains("newer version"));
    }
}
