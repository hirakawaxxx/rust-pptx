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
    Migration {
        version: 4,
        name: "004_page_rhythm_levels",
        sql: include_str!("migrations/004_page_rhythm_levels.sql"),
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
    run_to(conn, latest_version())
}

/// Applies pending migrations up to and including `target` version.
fn run_to(conn: &mut Connection, target: u32) -> Result<()> {
    let current = current_version(conn)?;

    for migration in MIGRATIONS {
        if migration.version <= current || migration.version > target {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_named_page_rhythm_to_levels() {
        let mut conn = Connection::open_in_memory().expect("open");
        run_to(&mut conn, 3).expect("migrate to v3");
        conn.execute_batch(
            "INSERT INTO projects (id, name, canvas_format, created_at, updated_at)
                 VALUES ('p', 'P', '16:9', 't', 't');
             INSERT INTO slides (id, project_id, page_index, title, page_rhythm, updated_at) VALUES
                 ('s1', 'p', 1, NULL, 'anchor', 't'),
                 ('s2', 'p', 2, NULL, 'breathing', 't'),
                 ('s3', 'p', 3, NULL, 'dense', 't'),
                 ('s4', 'p', 4, NULL, NULL, 't');
             INSERT INTO layouts (id, name, page_type, page_rhythm, svg_content, created_at)
                 VALUES ('l1', 'L', 'content', 'dense', '<svg/>', 't');",
        )
        .expect("seed legacy rows");

        run(&mut conn).expect("migrate to latest");

        let levels: Vec<Option<i64>> = conn
            .prepare("SELECT page_rhythm FROM slides ORDER BY page_index")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(levels, vec![Some(1), Some(2), Some(4), None]);
        let layout_level: Option<i64> = conn
            .query_row("SELECT page_rhythm FROM layouts WHERE id = 'l1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(layout_level, Some(4));
        assert!(
            conn.execute("UPDATE slides SET page_rhythm = 6 WHERE id = 's1'", [])
                .is_err(),
            "levels outside 1-5 must be rejected"
        );
    }
}
