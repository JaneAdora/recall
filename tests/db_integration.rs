#![allow(clippy::field_reassign_with_default)] // tests prefer `Default::default()` then mutate
mod fixture;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
use recall::app::AppState;
use recall::db;
use recall::model::Source;
use rusqlite::Connection;

#[test]
fn fixture_db_has_ten_sessions() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = Connection::open(&path).unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 10);
}

#[test]
fn schema_check_passes_on_fixture() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let v = db::check_schema_strict(&conn).unwrap();
    assert_eq!(v, 2);
}

#[test]
fn load_sessions_returns_ten_rows() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, stats) = db::sessions::load_sessions(&conn).unwrap();
    assert_eq!(rows.len(), 10);
    assert_eq!(stats.rows, 10);
}

#[test]
fn load_sessions_sorted_newest_first() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, _) = db::sessions::load_sessions(&conn).unwrap();
    let ts: Vec<_> = rows.iter().filter_map(|r| r.started_at).collect();
    let mut sorted = ts.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(ts, sorted);
}

#[test]
fn load_sessions_parses_sources() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, _) = db::sessions::load_sessions(&conn).unwrap();
    assert!(rows.iter().any(|r| r.source == Source::Cc));
    assert!(rows.iter().any(|r| r.source == Source::OpenCode));
    assert!(rows.iter().any(|r| r.source == Source::Hermes));
}

#[test]
fn load_sessions_handles_malformed_json() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, stats) = db::sessions::load_sessions(&conn).unwrap();
    let bad = rows.iter().find(|r| r.session_id == "s-cc-007").unwrap();
    assert!(bad.accomplishments.is_empty());
    assert!(stats.skipped_json_fields >= 1);
}

#[test]
fn detail_extras_for_known_session() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let d = db::detail::load_detail_extras(&conn, "s-cc-001").unwrap();
    assert_eq!(d.files.len(), 2);
    assert!(d.tags.contains(&"scaffold".to_string()));
}

#[test]
fn detail_extras_for_unknown_session_is_empty() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let d = db::detail::load_detail_extras(&conn, "nope").unwrap();
    assert!(d.files.is_empty());
    assert!(d.tags.is_empty());
}

#[test]
fn file_aggregates_for_all_sessions() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, _) = db::sessions::load_sessions(&conn).unwrap();
    let ids: Vec<String> = rows.iter().map(|r| r.session_id.clone()).collect();
    let aggs = db::files::load_file_aggregates(&conn, &ids, 500).unwrap();
    let filter_agg = aggs
        .iter()
        .find(|a| a.file_path == "src/filter.rs")
        .unwrap();
    assert_eq!(filter_agg.session_count, 1);
}

#[test]
fn file_aggregates_empty_set_returns_empty() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let aggs = db::files::load_file_aggregates(&conn, &[], 500).unwrap();
    assert!(aggs.is_empty());
}

#[test]
fn file_aggregates_limit_truncates() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, _) = db::sessions::load_sessions(&conn).unwrap();
    let ids: Vec<String> = rows.iter().map(|r| r.session_id.clone()).collect();
    let aggs = db::files::load_file_aggregates(&conn, &ids, 3).unwrap();
    assert!(aggs.len() <= 3);
}

#[test]
fn tag_aggregates_and_distinct() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, _) = db::sessions::load_sessions(&conn).unwrap();
    let ids: Vec<String> = rows.iter().map(|r| r.session_id.clone()).collect();
    let aggs = db::tags::load_tag_aggregates(&conn, &ids).unwrap();
    let feature = aggs.iter().find(|t| t.tag == "feature").unwrap();
    assert_eq!(feature.session_count, 2);
    let names = db::tags::distinct_tags(&conn).unwrap();
    assert!(names.contains(&"scaffold".to_string()));
}

#[test]
fn session_ids_with_tag_works() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let with_tag = db::tags::session_ids_with_tag(&conn, "feature").unwrap();
    assert_eq!(with_tag.len(), 2);
}

#[test]
fn session_ids_with_file_works() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let with_file = db::files::session_ids_with_file(&conn, "src/filter.rs").unwrap();
    assert_eq!(with_file, vec!["s-cc-006".to_string()]);
}

#[test]
fn distinct_projects_skips_empty() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let projects = db::tags::distinct_projects(&conn).unwrap();
    assert!(projects.iter().all(|p| !p.is_empty()));
    assert!(projects.contains(&"/home/jane/projects/recall".to_string()));
}

#[test]
fn fts_matches_known_term() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let hits = db::fts::fts_match(&conn, "clipboard").unwrap();
    assert!(hits.contains("s-cc-002"));
}

#[test]
fn fts_empty_query_returns_empty() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let hits = db::fts::fts_match(&conn, "xyzzynope").unwrap();
    assert!(hits.is_empty());
}

#[test]
fn fts_malformed_query_errors() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let r = db::fts::fts_match(&conn, "\"unmatched");
    assert!(r.is_err());
}

#[test]
fn fts_error_recomputes_without_filter() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::All;
    s.initial_load(&conn).unwrap();
    let baseline = s.visible.len();
    // A malformed FTS query must be dropped and the list recomputed without it,
    // not left stale behind a cleared chip.
    s.filters.fts_query = Some("\"unmatched".to_string());
    s.re_apply_filters(&conn).unwrap();
    assert!(s.filters.fts_query.is_none(), "bad fts query cleared");
    assert_eq!(s.visible.len(), baseline, "visible recomputed without the fts filter");
}

#[test]
fn initial_load_populates_state() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::All;
    s.initial_load(&conn).unwrap();
    assert_eq!(s.all_sessions.len(), 10);
    assert!(!s.visible.is_empty());
}

#[test]
fn filter_window_excludes_old_rows() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::Days30;
    s.initial_load(&conn).unwrap();
    let visible_ids: Vec<&str> = s
        .visible
        .iter()
        .map(|&i| s.all_sessions[i].session_id.as_str())
        .collect();
    assert!(!visible_ids.contains(&"s-cc-005"));
}

#[test]
fn warm_detail_caches_extras() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::All;
    s.initial_load(&conn).unwrap();
    s.selected = 0;
    s.warm_detail(&conn).unwrap();
    let sid = s.selected_session().unwrap().session_id.clone();
    assert!(s.detail_cache.contains_key(&sid));
}

#[test]
fn cycle_source_round_trips() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::All;
    s.initial_load(&conn).unwrap();
    assert_eq!(s.filters.source, None);
    for expected in [
        Some(recall::model::Source::Cc),
        Some(recall::model::Source::OpenCode),
        Some(recall::model::Source::Hermes),
        None,
    ] {
        s.cycle_source(&conn).unwrap();
        assert_eq!(s.filters.source, expected);
    }
}

#[test]
fn apply_project_chip_filters_visible() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::All;
    s.initial_load(&conn).unwrap();
    s.apply_project(Some("/home/jane/projects/recall".into()), &conn)
        .unwrap();
    for &i in &s.visible {
        assert_eq!(s.all_sessions[i].project_path, "/home/jane/projects/recall");
    }
}

fn key_press(c: char) -> KeyEvent {
    KeyEvent {
        code: KeyCode::Char(c),
        modifiers: KeyModifiers::empty(),
        kind: KeyEventKind::Press,
        state: KeyEventState::empty(),
    }
}

#[test]
fn key_sequence_filters_and_moves() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::All;
    s.initial_load(&conn).unwrap();
    s.handle_key(key_press('s'), &conn).unwrap();
    assert_eq!(s.filters.source, Some(recall::model::Source::Cc));
    s.handle_key(key_press('j'), &conn).unwrap();
    assert_eq!(s.selected, 1);
    s.handle_key(key_press('k'), &conn).unwrap();
    assert_eq!(s.selected, 0);
    s.handle_key(key_press('?'), &conn).unwrap();
    assert!(matches!(s.input, recall::app::InputMode::Help));
    s.handle_key(
        KeyEvent {
            code: KeyCode::Esc,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        },
        &conn,
    )
    .unwrap();
    assert!(matches!(s.input, recall::app::InputMode::Normal));
}
