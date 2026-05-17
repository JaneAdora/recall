//! recall — terminal browser for the indexed Claude session corpus.

use anyhow::Result;
use crossterm::event::{self, Event};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::stdout;
use std::path::PathBuf;

use recall::app::{self, AppState, RunOutcome};
use recall::config;
use recall::db;
use recall::ui;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const CLI_HELP: &str = "\
recall :: Claude session index browser

USAGE:
  recall            Launch the dashboard (interactive TTY required).
  recall --help     Print this message and exit.
  recall --version  Print the version and exit.

ENVIRONMENT:
  RECALL_DB         Override the path to cc-sessions.db
                    (default: ~/.skai/cc-sessions.db)
  TZ                Standard timezone override.

INSIDE recall:
  Press ? for the full keymap.
";

fn db_path() -> PathBuf {
    if let Ok(p) = std::env::var("RECALL_DB") {
        return PathBuf::from(p);
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".skai/cc-sessions.db")
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(arg) = args.first() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("recall {VERSION}");
                return Ok(());
            }
            "--help" | "-h" => {
                print!("{CLI_HELP}");
                return Ok(());
            }
            other => {
                eprintln!("recall: unknown argument: {other}\n\nTry: recall --help");
                std::process::exit(2);
            }
        }
    }

    let path = db_path();
    if !path.exists() {
        eprintln!(
            "recall: no index found at {}\n  Run cc-indexer first, or set RECALL_DB.",
            path.display()
        );
        std::process::exit(1);
    }

    let conn = db::open_readonly(&path)?;
    let schema_status = db::check_schema(&conn);

    let saved = config::load_or_default();
    let mut state = AppState::empty();
    state.mode = saved.mode;
    state.filters.source = saved.source;
    state.filters.project = saved.project.clone();
    state.filters.tag = saved.tag.clone();
    state.filters.file = saved.file.clone();
    state.filters.window = saved.window;
    state.filters.fts_query = saved.fts_query.clone();
    state.selected_session_id = saved.selected_session_id.clone();
    state.saved_state = saved;

    match schema_status {
        db::SchemaStatus::Ok(_) => {
            state.initial_load(&conn)?;
            if state.visible.is_empty()
                && (state.filters.project.is_some()
                    || state.filters.tag.is_some()
                    || state.filters.file.is_some()
                    || state.filters.fts_query.is_some())
            {
                state.filters.project = None;
                state.filters.tag = None;
                state.filters.file = None;
                state.filters.fts_query = None;
                state.initial_load(&conn)?;
                state.status = app::StatusLine {
                    text: "saved filters dropped (matched 0 rows)".into(),
                    transient: true,
                };
            }
            state.warm_detail(&conn)?;
        }
        db::SchemaStatus::Mismatch { found, expected } => {
            state.status = app::StatusLine {
                text: format!("unsupported schema v{found} (recall expects v{expected})"),
                transient: true,
            };
        }
        db::SchemaStatus::Missing(s) => {
            state.status = app::StatusLine {
                text: s,
                transient: true,
            };
        }
    }

    // Panic hook: restore terminal before delegating to default handler.
    let default_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen,);
        let _ = crossterm::terminal::disable_raw_mode();
        default_panic(info);
    }));

    crossterm::terminal::enable_raw_mode()?;
    let mut out = stdout();
    crossterm::execute!(
        out,
        crossterm::terminal::EnterAlternateScreen,
        crossterm::terminal::SetTitle("recall"),
    )?;
    let mut terminal = Terminal::new(CrosstermBackend::new(out))?;

    let outcome = run(&mut terminal, &mut state, &conn);

    let snapshot = config::SavedState {
        mode: state.mode,
        source: state.filters.source,
        project: state.filters.project.clone(),
        tag: state.filters.tag.clone(),
        file: state.filters.file.clone(),
        window: state.filters.window,
        fts_query: state.filters.fts_query.clone(),
        selected_session_id: state.selected_session_id.clone(),
    };
    let _ = config::save(&snapshot);

    crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen)?;
    crossterm::terminal::disable_raw_mode()?;

    match outcome? {
        RunOutcome::Continue => Ok(()),
        RunOutcome::Quit => Ok(()),
        RunOutcome::PrintAndExit(cmd) => {
            println!("{cmd}");
            Ok(())
        }
    }
}

fn run(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    state: &mut AppState,
    conn: &rusqlite::Connection,
) -> Result<RunOutcome> {
    loop {
        terminal.draw(|f| {
            let area = f.area();
            state.width = area.width;
            state.height = area.height;
            ui::render(state, area, f.buffer_mut());
        })?;
        match event::read()? {
            Event::Key(k) => {
                let out = state.handle_key(k, conn)?;
                if !matches!(out, RunOutcome::Continue) {
                    return Ok(out);
                }
            }
            Event::Resize(w, h) => {
                state.width = w;
                state.height = h;
            }
            _ => {}
        }
    }
}
