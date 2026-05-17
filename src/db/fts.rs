//! FTS5 search over sessions_fts. Returns the set of matching session_ids.

use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashSet;

pub fn fts_match(conn: &Connection, query: &str) -> Result<HashSet<String>> {
    let mut stmt =
        conn.prepare("SELECT session_id FROM sessions_fts WHERE sessions_fts MATCH ?")?;
    let v: HashSet<String> = stmt
        .query_map([query], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    Ok(v)
}
