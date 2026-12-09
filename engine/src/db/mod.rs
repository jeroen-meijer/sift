pub mod models;
pub mod schema;
pub mod settings;
pub mod taxonomy;

use std::sync::Mutex;

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};

use crate::error::{AppError, AppResult};
use crate::paths::AppPaths;

pub const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");

/// UTC timestamp matching SQLite `strftime('%Y-%m-%dT%H:%M:%fZ','now')` style.
pub fn utc_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Escape `LIKE` wildcards so `%` and `_` in user text match literally (with `ESCAPE '\'`).
#[allow(
    clippy::redundant_pub_crate,
    reason = "crate-private by design; samples and tags share it"
)]
pub(crate) fn escape_like(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    for c in token.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub struct Db {
    conn: Mutex<SqliteConnection>,
}

pub fn wait_for_sqlite_writer(conn: &mut SqliteConnection) -> QueryResult<()> {
    conn.batch_execute("PRAGMA busy_timeout = 1500;")
}

impl Db {
    /// Open and migrate the database without moving data aside on failure.
    pub fn open(paths: &AppPaths) -> AppResult<Self> {
        let conn = connect_and_migrate(paths)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        {
            let mut conn = db
                .conn
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            settings::ensure_defaults(&mut conn, paths)?;
            taxonomy::seed_if_empty(&mut conn)?;
        }
        Ok(db)
    }

    pub fn with_conn<T>(
        &self,
        f: impl FnOnce(&mut SqliteConnection) -> AppResult<T>,
    ) -> AppResult<T> {
        let mut conn = self
            .conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut conn)
    }
}

fn connect_and_migrate(paths: &AppPaths) -> AppResult<SqliteConnection> {
    // Diesel SQLite expects a filesystem path (not a URL).
    let mut conn = SqliteConnection::establish(paths.db_path.to_str().unwrap_or_default())
        .map_err(|e| AppError::msg(format!("open db: {e}")))?;

    wait_for_sqlite_writer(&mut conn)?;
    conn.batch_execute(
        "
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        ",
    )
    .map_err(|e| AppError::msg(format!("pragma: {e}")))?;

    conn.run_pending_migrations(MIGRATIONS)
        .map_err(|e| AppError::msg(format!("migrate: {e}")))?;
    Ok(conn)
}

/// Brings an existing library up to this version's schema. Does nothing when there is no
/// library yet, so reading never creates one.
pub fn migrate_existing(paths: &AppPaths) -> AppResult<()> {
    if paths.db_path.try_exists()? {
        connect_and_migrate(paths)?;
    }
    Ok(())
}

/// In-memory database with all migrations, for unit tests.
#[cfg(test)]
pub fn test_conn() -> SqliteConnection {
    let mut conn = SqliteConnection::establish(":memory:").expect("in-memory db");
    conn.run_pending_migrations(MIGRATIONS).expect("migrations");
    conn
}

#[cfg(test)]
mod tests {
    use super::*;
    use diesel::connection::SimpleConnection;
    use std::fs;

    #[test]
    fn migrate_failure_preserves_the_existing_library() {
        let dir = tempfile::tempdir().expect("temp");
        let paths = AppPaths::for_test(dir.path());
        drop(Db::open(&paths).expect("first open"));
        let mut conn =
            SqliteConnection::establish(paths.db_path.to_str().unwrap()).expect("reopen");
        conn.batch_execute("DELETE FROM __diesel_schema_migrations;")
            .expect("clear migrations");
        drop(conn);

        let Err(error) = Db::open(&paths) else {
            panic!("expected migration error");
        };
        assert!(error.to_string().contains("migrate:"));
        assert!(paths.db_path.is_file());
    }

    #[test]
    fn lock_busy_does_not_backup_or_wipe() {
        let dir = tempfile::tempdir().expect("temp");
        let paths = AppPaths::for_test(dir.path());
        let db = Db::open(&paths).expect("seed");
        db.with_conn(|conn| {
            use crate::db::schema::roots::dsl as roots_dsl;
            diesel::insert_into(roots_dsl::roots)
                .values((roots_dsl::path.eq("/busy"), roots_dsl::label.eq("busy")))
                .execute(conn)?;
            Ok(())
        })
        .expect("insert");
        drop(db);

        // Hold an exclusive lock so a second open fails as locked/busy.
        let mut locker =
            SqliteConnection::establish(paths.db_path.to_str().unwrap()).expect("locker");
        locker
            .batch_execute("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE;")
            .expect("exclusive lock");

        let Err(err) = Db::open(&paths) else {
            panic!("second open should fail while locked");
        };
        let msg = err.to_string();
        assert!(
            msg.to_ascii_lowercase().contains("locked"),
            "expected already-open error, got: {msg}"
        );

        // No backup rename; original DB still present with data.
        assert!(paths.db_path.is_file());
        let bak_count = fs::read_dir(paths.data_dir.as_path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".bak-"))
            .count();
        assert_eq!(bak_count, 0, "lock/busy must not create a backup");

        drop(locker);
    }
}
