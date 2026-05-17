//! Build a fresh fixture SQLite database from `tests/fixtures/sample.sql`.
//! Returned tempfile is auto-deleted when dropped.

use rusqlite::Connection;
use std::path::PathBuf;
use tempfile::NamedTempFile;

const SAMPLE_SQL: &str = include_str!("fixtures/sample.sql");

pub fn build_fixture_db() -> (NamedTempFile, PathBuf) {
    let file = NamedTempFile::new().expect("create temp file");
    let path = file.path().to_path_buf();
    let conn = Connection::open(&path).expect("open fixture db");
    conn.execute_batch(SAMPLE_SQL).expect("run sample.sql");
    drop(conn);
    (file, path)
}
