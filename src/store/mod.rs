pub mod crud;
pub mod design_assets;
pub mod migrations;
pub mod models;

pub use design_assets::extract_layout_slots;
pub use models::{
    Brand, BrandColors, BrandSpacing, BrandTokens, BrandTypography, CreateProjectInput,
    ExportRecord, Kit, KitSourceKind, Layout, LayoutPageType, LayoutSlot, PageRhythm, Project,
    ProjectSummary, RecordExportInput, SaveBrandInput, SaveKitInput, SaveLayoutInput, Slide,
    SlideRevision, SlideWithRevision, UpsertSlideInput, ValidationStatus,
};

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use rusqlite::Connection;

const DEFAULT_DB_DIR: &str = ".rust-pptx";
const DEFAULT_DB_FILE: &str = "store.db";
const DEFAULT_BUSY_TIMEOUT_MS: u64 = 5_000;

/// SQLite-backed store for projects, slides, revisions, and export history.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (or creates) a SQLite database at `path`, configures pragmas, and runs migrations.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("failed to create database directory: {}", parent.display())
            })?;
        }

        let mut conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite database: {}", path.display()))?;
        configure_connection(&mut conn, true)?;
        migrations::run(&mut conn)?;
        Ok(Self { conn })
    }

    /// Opens the default SQLite database (`~/.rust-pptx/store.db`) or the override path if provided.
    pub fn open_or_default(override_path: Option<&Path>) -> Result<Self> {
        match override_path {
            Some(path) => Self::open(path),
            None => {
                let path = default_db_path()?;
                Self::open(&path)
            }
        }
    }

    /// Opens an in-memory SQLite database with pragmas configured and migrations applied.
    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        configure_connection(&mut conn, false)?;
        migrations::run(&mut conn)?;
        Ok(Self { conn })
    }

    /// Returns a shared reference to the underlying SQLite connection.
    pub(crate) fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Returns a mutable reference to the underlying SQLite connection.
    pub(crate) fn connection_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

/// Returns the default SQLite database path: `~/.rust-pptx/store.db`.
pub fn default_db_path() -> Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or_else(|| anyhow!("HOME/USERPROFILE environment variable is not set"))?;
    Ok(PathBuf::from(home)
        .join(DEFAULT_DB_DIR)
        .join(DEFAULT_DB_FILE))
}

/// A column holding text that does not parse as the expected type.
pub(crate) fn text_conversion_error(col: usize, err: impl std::fmt::Display) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        col,
        rusqlite::types::Type::Text,
        Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            err.to_string(),
        )),
    )
}

fn configure_connection(conn: &mut Connection, enable_wal: bool) -> Result<()> {
    conn.busy_timeout(Duration::from_millis(DEFAULT_BUSY_TIMEOUT_MS))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    if enable_wal {
        let mode: String = conn.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn list_tables(conn: &Connection) -> BTreeSet<String> {
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .expect("prepare sqlite_master query");
        stmt.query_map([], |row| row.get::<_, String>(0))
            .expect("query tables")
            .map(|r| r.expect("table name"))
            .collect()
    }

    #[test]
    fn in_memory_store_applies_initial_migration() {
        let store = Store::open_in_memory().expect("open in-memory store");
        let tables = list_tables(store.connection());

        let expected: BTreeSet<String> = [
            "projects",
            "slides",
            "slide_revisions",
            "exports",
            "kits",
            "brands",
            "layouts",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(tables, expected);

        assert_eq!(
            migrations::current_version(store.connection()).expect("user_version"),
            migrations::latest_version()
        );
    }

    #[test]
    fn file_store_enables_wal_foreign_keys_and_is_idempotent() {
        let unique = format!(
            "rust-pptx-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("epoch")
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        let db_path = dir.join("nested").join("store.db");

        {
            let store = Store::open(&db_path).expect("open file store first time");
            let conn = store.connection();

            let journal_mode: String = conn
                .pragma_query_value(None, "journal_mode", |row| row.get(0))
                .expect("journal_mode");
            assert_eq!(journal_mode.to_lowercase(), "wal");

            let foreign_keys: i64 = conn
                .pragma_query_value(None, "foreign_keys", |row| row.get(0))
                .expect("foreign_keys");
            assert_eq!(foreign_keys, 1);

            let busy_timeout: i64 = conn
                .pragma_query_value(None, "busy_timeout", |row| row.get(0))
                .expect("busy_timeout");
            assert_eq!(busy_timeout, DEFAULT_BUSY_TIMEOUT_MS as i64);
        }

        // Re-opening must be idempotent and preserve schema version.
        {
            let store = Store::open(&db_path).expect("reopen file store");
            assert_eq!(
                migrations::current_version(store.connection()).expect("user_version"),
                migrations::latest_version()
            );
            assert_eq!(list_tables(store.connection()).len(), 7);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enforces_foreign_keys_and_unique_constraints() {
        let store = Store::open_in_memory().expect("open store");
        let conn = store.connection();

        // Inserting a slide referencing a non-existent project must fail.
        let err = conn
            .execute(
                "INSERT INTO slides (id, project_id, page_index, updated_at) VALUES ('s1', 'missing', 1, '2026-12-10T00:00:00Z')",
                [],
            )
            .expect_err("foreign key violation expected");
        assert!(err.to_string().contains("FOREIGN KEY"));

        // Insert a valid project and slide, then verify UNIQUE(project_id, page_index).
        conn.execute(
            "INSERT INTO projects (id, name, canvas_format, created_at, updated_at) VALUES ('p1', 'Demo', '16:9', '2026-12-10T00:00:00Z', '2026-12-10T00:00:00Z')",
            [],
        )
        .expect("insert project");
        conn.execute(
            "INSERT INTO slides (id, project_id, page_index, updated_at) VALUES ('s1', 'p1', 1, '2026-12-10T00:00:00Z')",
            [],
        )
        .expect("insert slide 1");
        let dup_err = conn
            .execute(
                "INSERT INTO slides (id, project_id, page_index, updated_at) VALUES ('s2', 'p1', 1, '2026-12-10T00:00:00Z')",
                [],
            )
            .expect_err("unique violation expected");
        assert!(dup_err.to_string().contains("UNIQUE"));
    }
}
