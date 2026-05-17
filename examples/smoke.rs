//! Smoke test that exercises the full DB-load + filter pipeline against
//! the live ~/.skai/cc-sessions.db (or RECALL_DB) without touching the terminal.
//! Run with: `cargo run --example smoke --release`

use recall::app::AppState;
use recall::db;
use recall::model::Window;
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let path = std::env::var("RECALL_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".skai/cc-sessions.db")
        });

    if !path.exists() {
        eprintln!("smoke: no index at {}", path.display());
        std::process::exit(1);
    }

    let conn = db::open_readonly(&path)?;
    match db::check_schema(&conn) {
        db::SchemaStatus::Ok(v) => println!("schema: v{v}"),
        db::SchemaStatus::Mismatch { found, expected } => {
            println!("schema MISMATCH: found v{found} expected v{expected}");
        }
        db::SchemaStatus::Missing(s) => println!("schema MISSING: {s}"),
    }

    let mut state = AppState::empty();
    state.filters.window = Window::All;
    state.initial_load(&conn)?;
    println!("loaded {} sessions", state.all_sessions.len());
    println!(
        "  cc: {}",
        state
            .all_sessions
            .iter()
            .filter(|r| r.source == recall::model::Source::Cc)
            .count()
    );
    println!(
        "  opencode: {}",
        state
            .all_sessions
            .iter()
            .filter(|r| r.source == recall::model::Source::OpenCode)
            .count()
    );
    println!(
        "  hermes: {}",
        state
            .all_sessions
            .iter()
            .filter(|r| r.source == recall::model::Source::Hermes)
            .count()
    );
    println!(
        "skipped_json_fields: {}",
        state.load_stats.skipped_json_fields
    );
    println!("visible after Window::All: {}", state.visible.len());

    let unresolved_count = state
        .all_sessions
        .iter()
        .filter(|r| !r.unresolved_threads.is_empty())
        .count();
    println!("with unresolved threads: {unresolved_count}");

    // Sample resume commands.
    if let Some(row) = state.all_sessions.iter().find(|r| {
        r.source == recall::model::Source::Cc && !r.cwd.is_empty()
    }) {
        let (cmd, _) = recall::actions::resume_command(row);
        println!("sample cc resume: {cmd}");
    }
    if let Some(row) = state
        .all_sessions
        .iter()
        .find(|r| r.source == recall::model::Source::Hermes)
    {
        let (cmd, _) = recall::actions::resume_command(row);
        println!("sample hermes resume: {cmd}");
    }

    // Filter sweep.
    state.filters.window = Window::Days30;
    state.re_apply_filters(&conn)?;
    println!("visible after Window::Days30: {}", state.visible.len());

    // Files aggregate.
    state.mode = recall::model::Mode::Files;
    state.re_apply_filters(&conn)?;
    println!("files_agg len: {}", state.files_agg.len());
    if let Some(top) = state.files_agg.first() {
        println!(
            "  top file: {} ({} sessions)",
            top.file_path, top.session_count
        );
    }

    // Tags aggregate.
    state.mode = recall::model::Mode::Tags;
    state.re_apply_filters(&conn)?;
    println!("tags_agg len: {}", state.tags_agg.len());
    if let Some(top) = state.tags_agg.first() {
        println!("  top tag: {} ({} sessions)", top.tag, top.session_count);
    }

    println!("OK");
    Ok(())
}
