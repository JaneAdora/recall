//! File aggregates: file_path -> session_count, scoped to a session_id set.

use crate::model::FileAgg;
use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashMap;

const CHUNK: usize = 999;

/// COUNT(DISTINCT session_id) per file_path, scoped to `session_ids`.
/// Chunks the IN clause at 999 to stay under SQLite's default param limit.
/// Returns top `limit` entries, sorted by count desc, then path asc.
pub fn load_file_aggregates(
    conn: &Connection,
    session_ids: &[String],
    limit: usize,
) -> Result<Vec<FileAgg>> {
    if session_ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut merged: HashMap<String, u32> = HashMap::new();
    for chunk in session_ids.chunks(CHUNK) {
        let placeholders: Vec<&str> = chunk.iter().map(|_| "?").collect();
        let sql = format!(
            "SELECT file_path, COUNT(DISTINCT session_id) AS n
             FROM files_touched
             WHERE session_id IN ({})
             GROUP BY file_path",
            placeholders.join(",")
        );
        let mut stmt = conn.prepare(&sql)?;
        let params: Vec<&dyn rusqlite::ToSql> =
            chunk.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt.query_map(params.as_slice(), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u32))
        })?;
        for row in rows {
            let (path, n) = row?;
            *merged.entry(path).or_insert(0) += n;
        }
    }
    let mut out: Vec<FileAgg> = merged
        .into_iter()
        .map(|(file_path, session_count)| FileAgg {
            file_path,
            session_count,
        })
        .collect();
    out.sort_by(|a, b| {
        b.session_count
            .cmp(&a.session_count)
            .then_with(|| a.file_path.cmp(&b.file_path))
    });
    out.truncate(limit);
    Ok(out)
}

/// Session ids that touched a given file path (used by filter::apply_filters).
pub fn session_ids_with_file(conn: &Connection, file_path: &str) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT DISTINCT session_id FROM files_touched WHERE file_path = ?")?;
    let v: Vec<String> = stmt
        .query_map([file_path], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

/// Distinct file paths (top N by occurrence count, for `f` picker candidates).
pub fn distinct_files(conn: &Connection, limit: usize) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT file_path, COUNT(DISTINCT session_id) n
         FROM files_touched GROUP BY file_path ORDER BY n DESC, file_path LIMIT ?",
    )?;
    let v: Vec<String> = stmt
        .query_map([limit as i64], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}
