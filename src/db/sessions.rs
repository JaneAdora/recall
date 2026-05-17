//! Load all session rows from the index.

use crate::model::{KeyDecision, SessionRow, Source};
use anyhow::Result;
use jiff::Timestamp;
use rusqlite::{Connection, Row};

/// Counters for malformed data, surfaced in the help overlay footer.
#[derive(Debug, Default, Clone)]
pub struct LoadStats {
    pub rows: usize,
    pub skipped_json_fields: usize,
    pub skipped_rows: usize,
}

const COLS: &str = "session_id, source, project_path, cwd, git_branch, model,
                    started_at, ended_at, duration_seconds,
                    message_count, tool_use_count,
                    title, summary,
                    accomplishments, unresolved_threads, key_decisions, technologies,
                    jsonl_path";

/// Load every session with `file_exists = 1`, newest first.
pub fn load_sessions(conn: &Connection) -> Result<(Vec<SessionRow>, LoadStats)> {
    let sql = format!(
        "SELECT {COLS} FROM sessions WHERE file_exists = 1 ORDER BY started_at DESC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut stats = LoadStats::default();
    let rows: Vec<SessionRow> = stmt
        .query_map([], |r| Ok(parse_session_row(r, &mut stats)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    stats.rows = rows.len();
    Ok((rows, stats))
}

fn parse_session_row(r: &Row<'_>, stats: &mut LoadStats) -> SessionRow {
    let source_str: String = r.get::<_, String>(1).unwrap_or_default();
    let source = Source::from_str(&source_str).unwrap_or(Source::Cc);

    let parse_str_array = |idx: usize, stats: &mut LoadStats| -> Vec<String> {
        let s: String = r.get::<_, String>(idx).unwrap_or_default();
        if s.is_empty() || s == "[]" {
            return Vec::new();
        }
        match serde_json::from_str::<Vec<String>>(&s) {
            Ok(v) => v,
            Err(_) => {
                stats.skipped_json_fields += 1;
                Vec::new()
            }
        }
    };

    let parse_decisions = |idx: usize, stats: &mut LoadStats| -> Vec<KeyDecision> {
        let s: String = r.get::<_, String>(idx).unwrap_or_default();
        if s.is_empty() || s == "[]" {
            return Vec::new();
        }
        #[derive(serde::Deserialize)]
        struct Raw {
            decision: String,
            rationale: String,
        }
        match serde_json::from_str::<Vec<Raw>>(&s) {
            Ok(v) => v
                .into_iter()
                .map(|x| KeyDecision {
                    decision: x.decision,
                    rationale: x.rationale,
                })
                .collect(),
            Err(_) => {
                stats.skipped_json_fields += 1;
                Vec::new()
            }
        }
    };

    let parse_ts = |idx: usize| -> Option<Timestamp> {
        let s: String = r.get::<_, String>(idx).unwrap_or_default();
        if s.is_empty() {
            return None;
        }
        s.parse::<Timestamp>().ok()
    };

    let opt_str = |idx: usize| -> Option<String> {
        let s: String = r.get::<_, String>(idx).unwrap_or_default();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    };

    SessionRow {
        session_id: r.get::<_, String>(0).unwrap_or_default(),
        source,
        project_path: r.get::<_, String>(2).unwrap_or_default(),
        cwd: r.get::<_, String>(3).unwrap_or_default(),
        git_branch: opt_str(4),
        model: r.get::<_, String>(5).unwrap_or_default(),
        started_at: parse_ts(6),
        ended_at: parse_ts(7),
        duration_seconds: r.get::<_, i64>(8).unwrap_or(0) as u32,
        message_count: r.get::<_, i64>(9).unwrap_or(0) as u32,
        tool_use_count: r.get::<_, i64>(10).unwrap_or(0) as u32,
        title: r.get::<_, String>(11).unwrap_or_default(),
        summary: r.get::<_, String>(12).unwrap_or_default(),
        accomplishments: parse_str_array(13, stats),
        unresolved_threads: parse_str_array(14, stats),
        key_decisions: parse_decisions(15, stats),
        technologies: parse_str_array(16, stats),
        jsonl_path: r.get::<_, String>(17).unwrap_or_default(),
    }
}
