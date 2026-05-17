//! Pure filter logic: given filters, decide which rows are visible.

#![allow(clippy::field_reassign_with_default)] // tests prefer Default::default() then mutate

use crate::model::{Filters, SessionRow};
use jiff::Timestamp;
use std::collections::HashSet;

impl Filters {
    /// Does `row` match all set filter chips? `now` is used for the window
    /// cutoff. `fts_hits`, when Some, restricts to session_ids that already
    /// matched the FTS5 query.
    pub fn matches(
        &self,
        row: &SessionRow,
        now: Timestamp,
        fts_hits: Option<&HashSet<String>>,
    ) -> bool {
        if let Some(cutoff) = self.window.cutoff(now) {
            match row.started_at {
                Some(t) if t >= cutoff => {}
                _ => return false,
            }
        }
        if let Some(src) = self.source {
            if row.source != src {
                return false;
            }
        }
        if let Some(p) = &self.project {
            if row.project_path != *p {
                return false;
            }
        }
        if let Some(hits) = fts_hits {
            if !hits.contains(&row.session_id) {
                return false;
            }
        }
        true
    }
}

/// Apply filters in place, returning indices into `rows` that pass.
pub fn apply_filters(
    rows: &[SessionRow],
    f: &Filters,
    now: Timestamp,
    fts_hits: Option<&HashSet<String>>,
    rows_with_tag: Option<&HashSet<String>>,
    rows_with_file: Option<&HashSet<String>>,
) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, r)| {
            if !f.matches(r, now, fts_hits) {
                return false;
            }
            if f.tag.is_some() {
                let set = match rows_with_tag {
                    Some(s) => s,
                    None => return false,
                };
                if !set.contains(&r.session_id) {
                    return false;
                }
            }
            if f.file.is_some() {
                let set = match rows_with_file {
                    Some(s) => s,
                    None => return false,
                };
                if !set.contains(&r.session_id) {
                    return false;
                }
            }
            true
        })
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Source, Window};

    fn row(id: &str, src: Source, project: &str, age_days: i64) -> SessionRow {
        let now = Timestamp::from_second(1_700_000_000).unwrap();
        let started = now
            .checked_sub(jiff::SignedDuration::from_secs(age_days * 86_400))
            .unwrap();
        SessionRow {
            session_id: id.into(),
            source: src,
            project_path: project.into(),
            cwd: "".into(),
            git_branch: None,
            model: "".into(),
            started_at: Some(started),
            ended_at: None,
            duration_seconds: 0,
            message_count: 0,
            tool_use_count: 0,
            title: "".into(),
            summary: "".into(),
            accomplishments: vec![],
            unresolved_threads: vec![],
            key_decisions: vec![],
            technologies: vec![],
            jsonl_path: "".into(),
        }
    }

    fn now() -> Timestamp {
        Timestamp::from_second(1_700_000_000).unwrap()
    }

    #[test]
    fn no_filters_matches_all() {
        let rows = vec![
            row("a", Source::Cc, "p1", 1),
            row("b", Source::OpenCode, "p2", 5),
        ];
        let mut f = Filters::default();
        f.window = Window::All;
        let visible = apply_filters(&rows, &f, now(), None, None, None);
        assert_eq!(visible, vec![0, 1]);
    }

    #[test]
    fn window_excludes_old_rows() {
        let rows = vec![
            row("recent", Source::Cc, "p", 5),
            row("old", Source::Cc, "p", 100),
        ];
        let mut f = Filters::default();
        f.window = Window::Days30;
        let visible = apply_filters(&rows, &f, now(), None, None, None);
        assert_eq!(visible, vec![0]);
    }

    #[test]
    fn source_filter_restricts() {
        let rows = vec![
            row("a", Source::Cc, "p", 1),
            row("b", Source::OpenCode, "p", 1),
            row("c", Source::Hermes, "p", 1),
        ];
        let mut f = Filters::default();
        f.window = Window::All;
        f.source = Some(Source::OpenCode);
        let visible = apply_filters(&rows, &f, now(), None, None, None);
        assert_eq!(visible, vec![1]);
    }

    #[test]
    fn project_filter_exact_match() {
        let rows = vec![
            row("a", Source::Cc, "/p1", 1),
            row("b", Source::Cc, "/p2", 1),
        ];
        let mut f = Filters::default();
        f.window = Window::All;
        f.project = Some("/p1".into());
        let visible = apply_filters(&rows, &f, now(), None, None, None);
        assert_eq!(visible, vec![0]);
    }

    #[test]
    fn fts_intersection() {
        let rows = vec![row("a", Source::Cc, "p", 1), row("b", Source::Cc, "p", 1)];
        let mut f = Filters::default();
        f.window = Window::All;
        f.fts_query = Some("x".into());
        let hits: HashSet<String> = ["b".to_string()].into_iter().collect();
        let visible = apply_filters(&rows, &f, now(), Some(&hits), None, None);
        assert_eq!(visible, vec![1]);
    }

    #[test]
    fn tag_filter_requires_join_set() {
        let rows = vec![row("a", Source::Cc, "p", 1)];
        let mut f = Filters::default();
        f.window = Window::All;
        f.tag = Some("feature".into());
        assert!(apply_filters(&rows, &f, now(), None, None, None).is_empty());
        let set: HashSet<String> = ["a".to_string()].into_iter().collect();
        assert_eq!(
            apply_filters(&rows, &f, now(), None, Some(&set), None),
            vec![0]
        );
    }

    #[test]
    #[allow(non_snake_case)]
    fn multiple_filters_AND() {
        let rows = vec![
            row("a", Source::Cc, "/p", 1),
            row("b", Source::OpenCode, "/p", 1),
            row("c", Source::Cc, "/q", 1),
        ];
        let mut f = Filters::default();
        f.window = Window::All;
        f.source = Some(Source::Cc);
        f.project = Some("/p".into());
        let visible = apply_filters(&rows, &f, now(), None, None, None);
        assert_eq!(visible, vec![0]);
    }
}
