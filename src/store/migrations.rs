use anyhow::{Context, Result};
use rusqlite::Connection;

struct Migration {
    version: u32,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "001_initial",
        sql: include_str!("migrations/001_initial.sql"),
    },
    Migration {
        version: 2,
        name: "002_add_page_rhythm",
        sql: include_str!("migrations/002_add_page_rhythm.sql"),
    },
    Migration {
        version: 3,
        name: "003_add_design_kits",
        sql: include_str!("migrations/003_add_design_kits.sql"),
    },
];

/// Returns the latest schema version defined in this binary.
pub fn latest_version() -> u32 {
    MIGRATIONS.last().map(|m| m.version).unwrap_or(0)
}

/// Returns the current SQLite `PRAGMA user_version` value.
pub fn current_version(conn: &Connection) -> Result<u32> {
    let version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(version)
}

/// Applies all pending schema migrations transactionally.
pub fn run(conn: &mut Connection) -> Result<()> {
    let current = current_version(conn)?;

    for migration in MIGRATIONS {
        if migration.version <= current {
            continue;
        }

        let tx = conn.transaction().with_context(|| {
            format!(
                "failed to start transaction for migration {}",
                migration.name
            )
        })?;
        tx.execute_batch(migration.sql)
            .with_context(|| format!("failed to execute migration {}", migration.name))?;
        tx.pragma_update(None, "user_version", migration.version)
            .with_context(|| format!("failed to update user_version to {}", migration.version))?;
        tx.commit()
            .with_context(|| format!("failed to commit migration {}", migration.name))?;

        tracing::info!(
            version = migration.version,
            migration = migration.name,
            "applied SQLite schema migration"
        );
    }

    Ok(())
}
