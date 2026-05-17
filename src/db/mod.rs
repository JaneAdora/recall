//! SQLite open + schema-version check + per-module helpers.

pub mod detail;
pub mod files;
pub mod fts;
pub mod sessions;
pub mod tags;

use anyhow::{anyhow, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::time::Duration;

pub const EXPECTED_SCHEMA_VERSION: i64 = 2;

/// Open the index DB read-only with a 2-second busy timeout.
pub fn open_readonly(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_secs(2))?;
    Ok(conn)
}

/// Result of a soft schema check; lets main keep the TUI open with a status
/// message instead of crashing pre-render. `Ok(v)` means good-to-go.
#[derive(Debug)]
pub enum SchemaStatus {
    Ok(i64),
    Mismatch { found: i64, expected: i64 },
    Missing(String),
}

/// Confirm the schema_version table reports a version we support.
pub fn check_schema(conn: &Connection) -> SchemaStatus {
    let v: rusqlite::Result<i64> =
        conn.query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0));
    match v {
        Ok(v) if v == EXPECTED_SCHEMA_VERSION => SchemaStatus::Ok(v),
        Ok(v) => SchemaStatus::Mismatch {
            found: v,
            expected: EXPECTED_SCHEMA_VERSION,
        },
        Err(e) => SchemaStatus::Missing(format!("schema_version unreadable: {e}")),
    }
}

/// Strict variant for callers that want a hard error (tests).
pub fn check_schema_strict(conn: &Connection) -> Result<i64> {
    match check_schema(conn) {
        SchemaStatus::Ok(v) => Ok(v),
        SchemaStatus::Mismatch { found, expected } => Err(anyhow!(
            "unsupported schema v{found} (recall expects v{expected})"
        )),
        SchemaStatus::Missing(s) => Err(anyhow!(s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_missing_file_errors() {
        let r = open_readonly(Path::new("/nonexistent/recall-test.db"));
        assert!(r.is_err());
    }
}
