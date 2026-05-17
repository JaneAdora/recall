//! Tag aggregates: tag -> session_count, scoped to a session_id set.

use crate::model::TagAgg;
use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashMap;

const CHUNK: usize = 999;

pub fn load_tag_aggregates(conn: &Connection, session_ids: &[String]) -> Result<Vec<TagAgg>> {
    if session_ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut merged: HashMap<String, u32> = HashMap::new();
    for chunk in session_ids.chunks(CHUNK) {
        let placeholders: Vec<&str> = chunk.iter().map(|_| "?").collect();
        let sql = format!(
            "SELECT tag, COUNT(DISTINCT session_id) AS n
             FROM tags
             WHERE session_id IN ({})
             GROUP BY tag",
            placeholders.join(",")
        );
        let mut stmt = conn.prepare(&sql)?;
        let params: Vec<&dyn rusqlite::ToSql> =
            chunk.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
        let rows = stmt.query_map(params.as_slice(), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u32))
        })?;
        for row in rows {
            let (tag, n) = row?;
            *merged.entry(tag).or_insert(0) += n;
        }
    }
    let mut out: Vec<TagAgg> = merged
        .into_iter()
        .map(|(tag, session_count)| TagAgg { tag, session_count })
        .collect();
    out.sort_by(|a, b| {
        b.session_count
            .cmp(&a.session_count)
            .then_with(|| a.tag.cmp(&b.tag))
    });
    Ok(out)
}

/// Distinct tag names (for `t` picker candidates).
pub fn distinct_tags(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT DISTINCT tag FROM tags ORDER BY tag")?;
    let v: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

/// Session ids that carry a given tag (used by filter::apply_filters).
pub fn session_ids_with_tag(conn: &Connection, tag: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT DISTINCT session_id FROM tags WHERE tag = ?")?;
    let v: Vec<String> = stmt
        .query_map([tag], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

/// Distinct project paths (for `p` picker candidates).
pub fn distinct_projects(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT project_path FROM sessions
         WHERE project_path <> '' ORDER BY project_path",
    )?;
    let v: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}
