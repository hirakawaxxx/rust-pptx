use anyhow::Result;
use rusqlite::Connection;

/// Opens an in-memory SQLite connection using the bundled SQLite library.
pub fn open_in_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    Ok(conn)
}

/// Returns the version string of the bundled SQLite library.
pub fn sqlite_version() -> &'static str {
    rusqlite::version()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_sqlite_works() {
        let conn = open_in_memory().expect("open in-memory sqlite");
        let value: i64 = conn
            .query_row("SELECT 1", [], |row| row.get(0))
            .expect("select 1");
        assert_eq!(value, 1);
        assert!(!sqlite_version().is_empty());
    }
}
