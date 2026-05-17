//! Per-session lazy detail: files_touched + tags.

use crate::model::{DetailExtras, FileAction, FileTouched};
use anyhow::Result;
use rusqlite::Connection;

pub fn load_detail_extras(conn: &Connection, session_id: &str) -> Result<DetailExtras> {
    let mut files_stmt = conn.prepare(
        "SELECT file_path, action, occurrence_count
         FROM files_touched WHERE session_id = ? ORDER BY occurrence_count DESC, file_path",
    )?;
    let files: Vec<FileTouched> = files_stmt
        .query_map([session_id], |r| {
            Ok(FileTouched {
                file_path: r.get::<_, String>(0)?,
                action: FileAction::from_str(&r.get::<_, String>(1)?),
                count: r.get::<_, i64>(2)? as u32,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut tags_stmt = conn.prepare("SELECT tag FROM tags WHERE session_id = ? ORDER BY tag")?;
    let tags: Vec<String> = tags_stmt
        .query_map([session_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(DetailExtras { files, tags })
}
