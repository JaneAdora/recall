# recall Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build `recall`, a read-only Rust+ratatui TUI for browsing the indexed Claude Code / OpenCode / Hermes session corpus at `~/.skai/cc-sessions.db`, mirroring the design language of `wt`.

**Architecture:** Single static binary. Layered modules: `model` (types) → `db/*` (pure I/O, returns owned data) → `filter` (pure logic) → `ui/*` (read-only on `&AppState`) → `app` (sole mutator of `AppState`) → `main` (CLI + event loop). Sync, single-threaded, no tokio. Eager-load ~1100 sessions on startup; lazy-load per-selection detail; rebuild Files/Tags aggregates on filter change.

**Tech Stack:** Rust 2021, `ratatui` 0.29, `crossterm` 0.28, `rusqlite` 0.31 (`bundled`), `anyhow`, `serde`, `serde_json`, `dirs`, `base64`, `jiff`. Tests use `tempfile` and a checked-in `tests/fixtures/sample.sql` that the test harness compiles into a throwaway SQLite per test run.

**Spec:** `docs/specs/2026-05-16-recall-design.md`. Read it once before starting; every task is grounded in it.

---

## Revisions from Independent Review

Edits applied after a fresh-eyes pass found issues that would have blocked
the build or caused wrong behavior. Notable changes from the as-drafted plan:

- **jiff `Span::days` panic.** `Window::cutoff` and the filter tests use
  `SignedDuration::from_secs(days * 86_400)` instead of `Span::new().days(N)`,
  which panics on bare `Timestamp` (no calendar) in jiff 0.2.
- **`handle_key` borrow conflict.** Rewritten to `mem::replace(&mut self.input, …)`
  so inner arms can call `&mut self` methods (`cancel_input`, `confirm_search`).
- **`AppState` struct evolution.** `InputMode`, `PickerKind`, `input` and
  `detail_order` are now declared in Task 16's full struct, not bolted on later.
- **Shift-Backspace doesn't fire on most terminals.** Replaced with `X` for
  "clear all chips"; help overlay and footer keymap updated.
- **Panic hook restores terminal.** Added in `main.rs` so a panic in the
  alt-screen doesn't leave the shell unusable.
- **`KeyEventKind::Press` filter.** Drops Release/Repeat events that some
  terminals (Windows console, kitty-protocol) emit by default.
- **FTS5 syntax error preserves prior `visible`.** Spec is explicit: prior
  filter state is preserved on malformed query.
- **Real LRU eviction.** `detail_cache` now tracks insertion order via
  `detail_order: VecDeque<String>` instead of arbitrary HashMap key eviction.
- **Unresolved-mode `retain` runs before selection clamp.** Order matters.
- **`set_mode` clears `selected_session_id`.** Selection semantics differ
  per mode; carrying a stale id across modes mis-targets the detail pane.
- **`distinct_files` / `session_ids_with_file` live in `db/files.rs`,
  not `db/tags.rs`.** Spec-mandated module discipline.
- **`check_schema` is soft-failing.** Returns `SchemaStatus` enum; main
  surfaces mismatch in status line and keeps the TUI open. A strict variant
  remains for tests.
- **`FileAction` has a `Display` impl.** Used in detail renderer so files
  read as `~/.bashrc (edit)`, not `~/.bashrc (Edit)`.
- **`Mode::label()` helper.** Used in header instead of `{:?}` debug print.
- **`do_copy_resume` preview slices by chars.** Byte slice would panic on
  multibyte paths.
- **Focus keys `1`/`2` bind to Top/Bottom explicitly.** Tab remains the toggle.
- **Footer renders search prompt** (`/ <buf>_  (Esc · Enter)`) when in
  `InputMode::Search` — search now has visible feedback.
- **Saved chips that empty the visible list are silently dropped on startup**
  with a transient status toast.
- **`Window::All` set in integration tests that don't exercise window
  filtering** — fixture timestamps are hardcoded; this prevents tests
  from rotting as wall-clock moves past 2026-05.
- **`LoadStats` has a `skipped_rows` counter** symmetric to `skipped_json_fields`.
- **Files/Tags modes detail pane** shows an informational v1.1-deferred
  message rather than a blank "(no selection)" — full secondary-list
  rendering for these modes is out of scope for v1.

Rejected (premature optimization or insufficient benefit):
- Caching tag/file resolved-id sets between renders (re-query is sub-ms).
- Caching `Picker::visible()` length (cheap at 500-cap candidates).
- Adding stdout-lock comment on `copy_to_clipboard`.

---

## File Structure

```
recall/
  Cargo.toml
  Cargo.lock                        # checked in (binary crate)
  LICENSE                           # MIT
  README.md
  .gitignore                        # already exists
  docs/
    specs/2026-05-16-recall-design.md  # already exists
    plans/2026-05-16-recall-implementation.md  # this file
  src/
    main.rs                         # CLI flags, terminal setup, event loop wiring
    app.rs                          # AppState, event handlers, mode/filter transitions
    config.rs                       # ~/.config/recall/state.json load/save
    model.rs                        # SessionRow, Filters, Mode, Source, Window, etc.
    filter.rs                       # Filters::matches + apply_filters
    picker.rs                       # generic substring picker over Vec<String>
    actions.rs                      # OSC 52 clipboard, print-and-exit, resume command builder
    db/
      mod.rs                        # open_readonly(), busy_timeout, schema check
      sessions.rs                   # load_sessions(), parse_session_row()
      detail.rs                     # load_detail_extras() per session_id
      files.rs                      # load_file_aggregates() (chunked IN)
      tags.rs                       # load_tag_aggregates()
      fts.rs                        # fts_match() helper
    ui/
      mod.rs                        # layout dispatch by mode + width
      theme.rs                      # Rep Cap palette + Style helpers
      header.rs                     # chip bar renderer
      footer.rs                     # one-line wrapped keymap
      sessions.rs                   # Sessions mode list renderer
      files.rs                      # Files mode list renderer
      tags.rs                       # Tags mode list renderer
      unresolved.rs                 # Unresolved mode list renderer
      detail.rs                     # bottom-pane detail renderer
      modal.rs                      # Enter detail modal + help overlay + picker overlay
      layout.rs                     # choose_columns(width) breakpoint logic
  tests/
    fixtures/
      sample.sql                    # SQL script to build a tiny test DB
    fixture.rs                      # test helper: build_fixture_db() -> tempfile::NamedTempFile
    db_integration.rs               # end-to-end DB tests
```

**Module discipline (enforced by review):** `db/*` is pure I/O. `model`, `filter`, `picker` are pure logic. `ui/*` reads `&AppState` only. `app` is the sole mutator. `actions` is stateless side-effecting I/O. `main` does CLI + setup only.

---

## Test Infrastructure Note

The fixture DB (`tests/fixtures/sample.sql`) is built fresh per test invocation via a `tests/fixture.rs` helper that opens a `tempfile::NamedTempFile`, runs `sample.sql` against it, and returns the path. This avoids checking in a binary `.db` file and ensures every test starts from a known state. The schema in `sample.sql` is a copy of the schema-v2 DDL from `~/Projects/skai-work/tools/cc_session_indexer/db/schema.py` plus a small fixture corpus (10 sessions across `cc`/`opencode`/`hermes`, varied filters/tags/files).

---

## Phase 1: Scaffold

### Task 1: Cargo project scaffold

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs`

- [ ] **Step 1: Create Cargo.toml**

```toml
[package]
name = "recall"
version = "0.1.0"
edition = "2021"
authors = ["Jane Brent"]
description = "Terminal browser for the indexed Claude Code session corpus"
license = "MIT"

[dependencies]
ratatui = "0.29"
crossterm = "0.28"
rusqlite = { version = "0.31", features = ["bundled"] }
anyhow = "1"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
dirs = "5"
base64 = "0.22"
jiff = "0.2"

[dev-dependencies]
tempfile = "3"

[profile.release]
lto = true
codegen-units = 1
strip = true

[[bin]]
name = "recall"
path = "src/main.rs"
```

- [ ] **Step 2: Create a minimal main.rs that compiles**

```rust
fn main() {
    println!("recall {}", env!("CARGO_PKG_VERSION"));
}
```

- [ ] **Step 3: Verify it builds and runs**

Run: `cargo build`
Expected: compiles successfully, no warnings except "unused" if any.

Run: `cargo run`
Expected: prints `recall 0.1.0` and exits cleanly.

- [ ] **Step 4: Commit**

```bash
git add Cargo.toml Cargo.lock src/main.rs
git commit -m "chore: cargo scaffold for recall"
```

---

### Task 2: Test fixture DB schema

**Files:**
- Create: `tests/fixtures/sample.sql`
- Create: `tests/fixture.rs`

- [ ] **Step 1: Write tests/fixtures/sample.sql with v2 schema + 10-row corpus**

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE schema_version (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
INSERT INTO schema_version VALUES (2, '2026-05-16T00:00:00Z');

CREATE TABLE sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT UNIQUE NOT NULL,
    source TEXT NOT NULL DEFAULT 'cc',
    project_hash TEXT NOT NULL DEFAULT '',
    project_path TEXT NOT NULL DEFAULT '',
    cwd TEXT NOT NULL DEFAULT '',
    git_branch TEXT DEFAULT '',
    cc_version TEXT DEFAULT '',
    model TEXT DEFAULT '',
    permission_mode TEXT DEFAULT '',
    slug TEXT DEFAULT '',
    started_at TEXT,
    ended_at TEXT,
    duration_seconds INTEGER DEFAULT 0,
    message_count INTEGER DEFAULT 0,
    user_message_count INTEGER DEFAULT 0,
    tool_use_count INTEGER DEFAULT 0,
    file_size_bytes INTEGER DEFAULT 0,
    line_count INTEGER DEFAULT 0,
    jsonl_path TEXT NOT NULL DEFAULT '',
    content_signature TEXT DEFAULT '',
    tokens_input INTEGER DEFAULT 0,
    tokens_output INTEGER DEFAULT 0,
    tokens_reasoning INTEGER DEFAULT 0,
    tokens_cache_read INTEGER DEFAULT 0,
    tokens_cache_write INTEGER DEFAULT 0,
    title TEXT DEFAULT '',
    summary TEXT DEFAULT '',
    accomplishments TEXT DEFAULT '[]',
    unresolved_threads TEXT DEFAULT '[]',
    key_decisions TEXT DEFAULT '[]',
    technologies TEXT DEFAULT '[]',
    raw_summary_json TEXT DEFAULT '',
    indexed_at TEXT,
    summary_model TEXT DEFAULT '',
    summary_version INTEGER DEFAULT 0,
    file_exists INTEGER DEFAULT 1,
    created_at TEXT DEFAULT (datetime('now')),
    updated_at TEXT DEFAULT (datetime('now'))
);

CREATE TABLE files_touched (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    file_path TEXT NOT NULL,
    action TEXT NOT NULL,
    occurrence_count INTEGER DEFAULT 1,
    UNIQUE(session_id, file_path, action)
);

CREATE TABLE tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    tag TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'llm',
    UNIQUE(session_id, tag)
);

CREATE TABLE user_commands (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    command_text TEXT NOT NULL,
    timestamp TEXT NOT NULL
);

CREATE TABLE subagents (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_session_id TEXT NOT NULL,
    agent_id TEXT NOT NULL,
    agent_type TEXT DEFAULT '',
    description TEXT DEFAULT '',
    jsonl_path TEXT NOT NULL DEFAULT '',
    UNIQUE(parent_session_id, agent_id)
);

CREATE VIRTUAL TABLE sessions_fts USING fts5(
    session_id UNINDEXED,
    title, summary, accomplishments, unresolved_threads,
    user_messages, assistant_excerpts, file_paths, tags,
    tokenize='porter unicode61'
);

-- 10-session fixture corpus
INSERT INTO sessions (session_id, source, project_path, cwd, model, started_at, message_count, tool_use_count, title, summary, accomplishments, unresolved_threads, technologies, jsonl_path, file_exists) VALUES
  ('s-cc-001', 'cc',       '/home/jane/projects/recall',   '/home/jane/projects/recall',   'claude-opus-4-7', '2026-05-15T10:00:00Z', 50,  10, 'Scaffold recall',          'Set up Cargo project',           '["scaffold"]', '[]',                  '["Rust","Cargo"]',  '/tmp/s-cc-001.jsonl', 1),
  ('s-cc-002', 'cc',       '/home/jane/projects/wt',       '/home/jane/projects/wt',       'claude-opus-4-7', '2026-05-14T10:00:00Z', 80,  20, 'wt OSC52 clipboard fix',   'Implemented OSC 52 fallback',    '["fix"]',      '["test on Termius pending"]', '["Rust"]',  '/tmp/s-cc-002.jsonl', 1),
  ('s-cc-003', 'cc',       '/home/jane/projects/recall',   '/home/jane/projects/recall',   'claude-opus-4-7', '2026-05-10T10:00:00Z', 30,  5,  'Schema exploration',       'Looked at indexer schema',       '[]',           '["files-touched normalization unclear"]', '["SQL"]', '/tmp/s-cc-003.jsonl', 1),
  ('s-cc-004', 'cc',       '',                              '',                              '',                '2026-05-01T10:00:00Z', 3,   0,  'Synthetic test session',   '',                               '[]',           '[]',                  '[]',                '/tmp/s-cc-004.jsonl', 1),
  ('s-cc-005', 'cc',       '/home/jane/projects/recall',   '/home/jane/projects/recall',   'claude-opus-4-7', '2026-04-01T10:00:00Z', 100, 30, 'Old session outside 30d',  'For window-filter test',         '[]',           '[]',                  '[]',                '/tmp/s-cc-005.jsonl', 1),
  ('s-oc-001', 'opencode', '/home/jane',                    '/home/jane',                    'gpt-4o',          '2026-05-13T10:00:00Z', 40,  8,  'OpenCode tamagotchi',      'Built a tamagotchi app',         '["build"]',    '[]',                  '["TypeScript"]',    '',                    1),
  ('s-hm-001', 'hermes',   'cron',                          '',                              'hermes-default',  '2026-05-12T10:00:00Z', 20,  4,  'Hermes cron sweep',        'Cron Monday board sweep',        '[]',           '["Monday API quirk"]', '["Python"]',       '/tmp/s-hm-001.json',  1),
  ('s-hm-002', 'hermes',   'cli',                           '',                              'hermes-default',  '2026-05-11T10:00:00Z', 15,  3,  'Hermes cli chat',          'Asked about Twitter feed',       '[]',           '[]',                  '[]',                '/tmp/s-hm-002.json',  1),
  ('s-cc-006', 'cc',       '/home/jane/projects/recall',   '/home/jane/projects/recall',   'claude-opus-4-7', '2026-05-15T09:00:00Z', 60,  12, 'Recall filter logic',      'Implemented filter::matches',    '["filter"]',   '["edge case at empty window"]', '["Rust"]', '/tmp/s-cc-006.jsonl', 1),
  ('s-cc-007', 'cc',       '/home/jane/projects/recall',   '/home/jane/projects/recall',   'claude-opus-4-7', '2026-05-15T11:00:00Z', 25,  3,  'Bad JSON row',              'Has malformed JSON',             'not-json',     '[]',                  '[]',                '/tmp/s-cc-007.jsonl', 1);

INSERT INTO files_touched (session_id, file_path, action, occurrence_count) VALUES
  ('s-cc-001', 'Cargo.toml',              'write', 1),
  ('s-cc-001', 'src/main.rs',             'write', 1),
  ('s-cc-002', 'src/actions.rs',          'edit',  2),
  ('s-cc-002', 'tests/actions_test.rs',   'write', 1),
  ('s-cc-003', 'docs/specs/recall.md',    'read',  3),
  ('s-cc-006', 'src/filter.rs',           'write', 1),
  ('s-cc-006', 'src/filter.rs',           'edit',  4),
  ('s-cc-006', 'src/model.rs',            'read',  1),
  ('s-oc-001', '/home/jane/tama/app.ts',  'write', 1),
  ('s-hm-001', '/home/jane/.hermes/config.yaml', 'read', 1);

INSERT INTO tags (session_id, tag) VALUES
  ('s-cc-001', 'scaffold'), ('s-cc-001', 'cargo'),
  ('s-cc-002', 'bug-fix'),  ('s-cc-002', 'clipboard'),
  ('s-cc-003', 'planning'),
  ('s-cc-006', 'feature'),  ('s-cc-006', 'tdd'),
  ('s-oc-001', 'feature'),
  ('s-hm-001', 'cron');

INSERT INTO sessions_fts (session_id, title, summary, accomplishments, unresolved_threads, user_messages, assistant_excerpts, file_paths, tags) VALUES
  ('s-cc-001', 'Scaffold recall',         'Set up Cargo project',         'scaffold',           '',                       'help me start',       'created Cargo.toml',          'Cargo.toml src/main.rs',    'scaffold cargo'),
  ('s-cc-002', 'wt OSC52 clipboard fix',  'Implemented OSC 52 fallback',  'fix',                'test on Termius pending', 'clipboard is broken', 'wrote osc52_encode fn',       'src/actions.rs',            'bug-fix clipboard'),
  ('s-cc-006', 'Recall filter logic',     'Implemented filter::matches',  'filter',             'edge case at empty window', 'write me filter',   'matches struct done',        'src/filter.rs src/model.rs', 'feature tdd');

CREATE INDEX idx_sessions_source       ON sessions(source);
CREATE INDEX idx_sessions_project_path ON sessions(project_path);
CREATE INDEX idx_sessions_started_at   ON sessions(started_at);
CREATE INDEX idx_sessions_file_exists  ON sessions(file_exists);
CREATE INDEX idx_files_session         ON files_touched(session_id);
CREATE INDEX idx_files_path            ON files_touched(file_path);
CREATE INDEX idx_tags_session          ON tags(session_id);
CREATE INDEX idx_tags_tag              ON tags(tag);
```

- [ ] **Step 2: Write tests/fixture.rs helper**

```rust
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
```

- [ ] **Step 3: Add rusqlite to dev-dependencies (it's already a runtime dep but needed in tests/)**

No change needed: `rusqlite` is in `[dependencies]` and is available in integration tests automatically.

- [ ] **Step 4: Write a smoke test that the fixture loads**

Create `tests/db_integration.rs`:

```rust
mod fixture;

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
```

- [ ] **Step 5: Run the smoke test and commit**

Run: `cargo test --test db_integration -- --nocapture`
Expected: 1 test passes.

```bash
git add tests/fixtures/sample.sql tests/fixture.rs tests/db_integration.rs
git commit -m "test: add SQL fixture + helper for db tests"
```

---

## Phase 2: Pure Logic (model, filter, actions, picker)

### Task 3: model.rs — core types

**Files:**
- Create: `src/model.rs`
- Modify: `src/main.rs` (register module)

- [ ] **Step 1: Write src/model.rs**

```rust
//! Shared types: session rows, filter state, mode enum, etc.
//! Pure data — no I/O, no UI.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Cc,
    OpenCode,
    Hermes,
}

impl Source {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "cc" => Some(Source::Cc),
            "opencode" => Some(Source::OpenCode),
            "hermes" => Some(Source::Hermes),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Source::Cc => "cc",
            Source::OpenCode => "opencode",
            Source::Hermes => "hermes",
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Sessions,
    Files,
    Tags,
    Unresolved,
}

impl Default for Mode {
    fn default() -> Self { Mode::Sessions }
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Sessions   => "Sessions",
            Mode::Files      => "Files",
            Mode::Tags       => "Tags",
            Mode::Unresolved => "Unresolved",
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Window {
    Days7,
    Days30,
    Days90,
    All,
}

impl Default for Window {
    fn default() -> Self { Window::Days30 }
}

impl Window {
    pub fn cycle(self) -> Self {
        match self {
            Window::Days7 => Window::Days30,
            Window::Days30 => Window::Days90,
            Window::Days90 => Window::All,
            Window::All => Window::Days7,
        }
    }

    /// Cutoff timestamp; None = no cutoff.
    ///
    /// NOTE: jiff 0.2 forbids `Span` units of days/weeks against a bare
    /// `Timestamp` (no calendar). Compute the cutoff as `SignedDuration`
    /// seconds instead. Returns None on arithmetic overflow.
    pub fn cutoff(self, now: Timestamp) -> Option<Timestamp> {
        let days: i64 = match self {
            Window::Days7 => 7,
            Window::Days30 => 30,
            Window::Days90 => 90,
            Window::All => return None,
        };
        let secs = days.checked_mul(86_400)?;
        now.checked_sub(jiff::SignedDuration::from_secs(secs)).ok()
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Filters {
    pub fts_query: Option<String>,
    pub project: Option<String>,
    pub source: Option<Source>,
    pub tag: Option<String>,
    pub file: Option<String>,
    pub window: Window,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyDecision {
    pub decision: String,
    pub rationale: String,
}

#[derive(Debug, Clone)]
pub struct SessionRow {
    pub session_id: String,
    pub source: Source,
    pub project_path: String,
    pub cwd: String,
    pub git_branch: Option<String>,
    pub model: String,
    pub started_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
    pub duration_seconds: u32,
    pub message_count: u32,
    pub tool_use_count: u32,
    pub title: String,
    pub summary: String,
    pub accomplishments: Vec<String>,
    pub unresolved_threads: Vec<String>,
    pub key_decisions: Vec<KeyDecision>,
    pub technologies: Vec<String>,
    pub jsonl_path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileAgg {
    pub file_path: String,
    pub session_count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TagAgg {
    pub tag: String,
    pub session_count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FileAction {
    Read,
    Write,
    Edit,
    Grep,
    Glob,
    Other(String),
}

impl FileAction {
    pub fn from_str(s: &str) -> Self {
        match s {
            "read" => FileAction::Read,
            "write" => FileAction::Write,
            "edit" => FileAction::Edit,
            "grep" => FileAction::Grep,
            "glob" => FileAction::Glob,
            other => FileAction::Other(other.to_string()),
        }
    }
}

impl std::fmt::Display for FileAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileAction::Read  => f.write_str("read"),
            FileAction::Write => f.write_str("write"),
            FileAction::Edit  => f.write_str("edit"),
            FileAction::Grep  => f.write_str("grep"),
            FileAction::Glob  => f.write_str("glob"),
            FileAction::Other(s) => f.write_str(s),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileTouched {
    pub file_path: String,
    pub action: FileAction,
    pub count: u32,
}

#[derive(Debug, Default, Clone)]
pub struct DetailExtras {
    pub files: Vec<FileTouched>,
    pub tags: Vec<String>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Pane {
    Top,
    Bottom,
}

impl SessionRow {
    /// Display-friendly project label, source-prefixed for non-CC sources.
    /// Empty CC project_path → "(no project)".
    pub fn project_display(&self) -> String {
        match self.source {
            Source::Cc => {
                if self.project_path.is_empty() {
                    "(no project)".to_string()
                } else {
                    self.project_path.clone()
                }
            }
            Source::OpenCode => {
                if self.project_path.is_empty() {
                    "(oc) (no project)".to_string()
                } else {
                    format!("(oc) {}", self.project_path)
                }
            }
            Source::Hermes => {
                if self.project_path.is_empty() {
                    "(hm)".to_string()
                } else {
                    format!("(hm:{})", self.project_path)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_round_trip() {
        for s in ["cc", "opencode", "hermes"] {
            assert_eq!(Source::from_str(s).unwrap().as_str(), s);
        }
        assert!(Source::from_str("nope").is_none());
    }

    #[test]
    fn window_cycle_loops() {
        let mut w = Window::Days7;
        let mut seen = vec![w];
        for _ in 0..3 {
            w = w.cycle();
            seen.push(w);
        }
        assert_eq!(
            seen,
            vec![Window::Days7, Window::Days30, Window::Days90, Window::All]
        );
        assert_eq!(w.cycle(), Window::Days7);
    }

    #[test]
    fn window_cutoff_all_is_none() {
        let now = Timestamp::from_second(1_700_000_000).unwrap();
        assert_eq!(Window::All.cutoff(now), None);
    }

    #[test]
    fn project_display_cc_empty() {
        let r = sample_row(Source::Cc, "");
        assert_eq!(r.project_display(), "(no project)");
    }

    #[test]
    fn project_display_cc_path() {
        let r = sample_row(Source::Cc, "/home/jane/projects/recall");
        assert_eq!(r.project_display(), "/home/jane/projects/recall");
    }

    #[test]
    fn project_display_opencode() {
        let r = sample_row(Source::OpenCode, "/home/jane");
        assert_eq!(r.project_display(), "(oc) /home/jane");
    }

    #[test]
    fn project_display_hermes() {
        let r = sample_row(Source::Hermes, "cli");
        assert_eq!(r.project_display(), "(hm:cli)");
    }

    fn sample_row(source: Source, project_path: &str) -> SessionRow {
        SessionRow {
            session_id: "x".into(),
            source,
            project_path: project_path.into(),
            cwd: "".into(),
            git_branch: None,
            model: "".into(),
            started_at: None,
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
}
```

- [ ] **Step 2: Register the module in main.rs**

Replace `src/main.rs` body with:

```rust
mod model;

fn main() {
    println!("recall {}", env!("CARGO_PKG_VERSION"));
}
```

- [ ] **Step 3: Run unit tests**

Run: `cargo test --lib model`
Expected: all 6 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/model.rs src/main.rs
git commit -m "feat(model): core types and project_display"
```

---

### Task 4: filter.rs — Filters::matches + apply_filters

**Files:**
- Create: `src/filter.rs`
- Modify: `src/main.rs`

- [ ] **Step 1: Write src/filter.rs**

```rust
//! Pure filter logic: given filters, decide which rows are visible.

use crate::model::{Filters, SessionRow, Source};
use jiff::Timestamp;
use std::collections::HashSet;

impl Filters {
    /// Does `row` match all set filter chips? `now` is used for the window
    /// cutoff. `fts_hits`, when Some, restricts to session_ids that
    /// already matched the FTS5 query.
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
        // tag and file filters are validated by the caller (which has
        // access to the tags/files_touched joins for this row's id).
        // For the in-memory hot path we trust pre-joined sets.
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
    use crate::model::{Mode, Window};

    fn row(id: &str, src: Source, project: &str, age_days: i64) -> SessionRow {
        let now = Timestamp::from_second(1_700_000_000).unwrap();
        // jiff 0.2 forbids day-spans on bare Timestamp; use seconds.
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
        let f = Filters::default();
        let visible = apply_filters(&rows, &f, now(), None, None, None);
        assert_eq!(visible, vec![0, 1]);
    }

    #[test]
    fn window_excludes_old_rows() {
        let rows = vec![
            row("recent", Source::Cc, "p", 5),
            row("old",    Source::Cc, "p", 100),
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
        f.project = Some("/p1".into());
        let visible = apply_filters(&rows, &f, now(), None, None, None);
        assert_eq!(visible, vec![0]);
    }

    #[test]
    fn fts_intersection() {
        let rows = vec![
            row("a", Source::Cc, "p", 1),
            row("b", Source::Cc, "p", 1),
        ];
        let mut f = Filters::default();
        f.fts_query = Some("x".into());
        let hits: HashSet<String> = ["b".to_string()].into_iter().collect();
        let visible = apply_filters(&rows, &f, now(), Some(&hits), None, None);
        assert_eq!(visible, vec![1]);
    }

    #[test]
    fn tag_filter_requires_join_set() {
        let rows = vec![row("a", Source::Cc, "p", 1)];
        let mut f = Filters::default();
        f.tag = Some("feature".into());
        // No set supplied → row drops.
        assert!(apply_filters(&rows, &f, now(), None, None, None).is_empty());
        let set: HashSet<String> = ["a".to_string()].into_iter().collect();
        assert_eq!(
            apply_filters(&rows, &f, now(), None, Some(&set), None),
            vec![0]
        );
    }

    #[test]
    fn multiple_filters_AND() {
        let rows = vec![
            row("a", Source::Cc, "/p", 1),
            row("b", Source::OpenCode, "/p", 1),
            row("c", Source::Cc, "/q", 1),
        ];
        let mut f = Filters::default();
        f.source = Some(Source::Cc);
        f.project = Some("/p".into());
        let visible = apply_filters(&rows, &f, now(), None, None, None);
        assert_eq!(visible, vec![0]);
    }
}
```

- [ ] **Step 2: Register filter in main.rs**

```rust
mod filter;
mod model;

fn main() {
    println!("recall {}", env!("CARGO_PKG_VERSION"));
}
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib filter`
Expected: all 7 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/filter.rs src/main.rs
git commit -m "feat(filter): in-memory AND-combine filter logic"
```

---

### Task 5: actions.rs — resume command + OSC 52

**Files:**
- Create: `src/actions.rs`
- Modify: `src/main.rs`

- [ ] **Step 1: Write src/actions.rs**

```rust
//! Side-effecting actions: build resume commands, encode for OSC 52
//! clipboard, write to stdout.

use crate::model::{SessionRow, Source};
use anyhow::Result;
use base64::Engine;

/// Encode a string as an OSC 52 escape sequence: `\x1b]52;c;<base64>\x07`
pub fn osc52_encode(s: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(s);
    format!("\x1b]52;c;{b64}\x07")
}

/// Build the resume command for a session row. See spec §"Resume Command Format".
/// Returns (command, warning) — warning is Some when cwd is unexpectedly empty
/// for a cc/opencode row.
pub fn resume_command(row: &SessionRow) -> (String, Option<String>) {
    match row.source {
        Source::Cc => {
            if row.cwd.is_empty() {
                (
                    format!("claude --resume {}", row.session_id),
                    Some("cwd is empty; omitted cd prefix".into()),
                )
            } else {
                (
                    format!("cd {} && claude --resume {}", row.cwd, row.session_id),
                    None,
                )
            }
        }
        Source::OpenCode => {
            if row.cwd.is_empty() {
                (
                    format!("opencode -s {}", row.session_id),
                    Some("cwd is empty; omitted cd prefix".into()),
                )
            } else {
                (
                    format!("cd {} && opencode -s {}", row.cwd, row.session_id),
                    None,
                )
            }
        }
        Source::Hermes => (format!("hermes --resume {}", row.session_id), None),
    }
}

/// Write the OSC 52 sequence to stdout. The terminal honors or drops it.
pub fn copy_to_clipboard(s: &str) -> Result<()> {
    use std::io::Write;
    let seq = osc52_encode(s);
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(seq.as_bytes())?;
    stdout.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn row(source: Source, cwd: &str, session_id: &str) -> SessionRow {
        SessionRow {
            session_id: session_id.into(),
            source,
            project_path: "".into(),
            cwd: cwd.into(),
            git_branch: None,
            model: "".into(),
            started_at: None,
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

    #[test]
    fn osc52_envelope_round_trips() {
        let out = osc52_encode("hello");
        assert!(out.starts_with("\x1b]52;c;"));
        assert!(out.ends_with('\x07'));
        let body = &out[7..out.len() - 1];
        let decoded = base64::engine::general_purpose::STANDARD.decode(body).unwrap();
        assert_eq!(decoded, b"hello");
    }

    #[test]
    fn resume_cc_with_cwd() {
        let r = row(Source::Cc, "/home/jane/projects/recall", "abc-123");
        let (cmd, warn) = resume_command(&r);
        assert_eq!(cmd, "cd /home/jane/projects/recall && claude --resume abc-123");
        assert!(warn.is_none());
    }

    #[test]
    fn resume_cc_empty_cwd_warns() {
        let r = row(Source::Cc, "", "abc-123");
        let (cmd, warn) = resume_command(&r);
        assert_eq!(cmd, "claude --resume abc-123");
        assert!(warn.is_some());
    }

    #[test]
    fn resume_opencode_uses_dash_s() {
        let r = row(Source::OpenCode, "/home/jane", "ses_xyz");
        let (cmd, _) = resume_command(&r);
        assert_eq!(cmd, "cd /home/jane && opencode -s ses_xyz");
    }

    #[test]
    fn resume_hermes_no_cd_prefix() {
        let r = row(Source::Hermes, "", "cron_aaa_20260513");
        let (cmd, warn) = resume_command(&r);
        assert_eq!(cmd, "hermes --resume cron_aaa_20260513");
        assert!(warn.is_none());
    }
}
```

- [ ] **Step 2: Register actions in main.rs**

```rust
mod actions;
mod filter;
mod model;

fn main() {
    println!("recall {}", env!("CARGO_PKG_VERSION"));
}
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib actions`
Expected: all 5 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/actions.rs src/main.rs
git commit -m "feat(actions): resume command builder + OSC 52 encoder"
```

---

### Task 6: picker.rs — substring picker

**Files:**
- Create: `src/picker.rs`
- Modify: `src/main.rs`

- [ ] **Step 1: Write src/picker.rs**

```rust
//! Generic substring-match picker. Backs the p/t/f filter overlays.
//! Capped at 500 candidates (top-N by caller); FTS5 covers the long tail.

#[derive(Debug, Clone)]
pub struct Picker {
    pub all: Vec<String>,
    pub query: String,
    pub selected: usize,
}

impl Picker {
    pub fn new(candidates: Vec<String>) -> Self {
        Self { all: candidates, query: String::new(), selected: 0 }
    }

    pub fn visible(&self) -> Vec<&str> {
        if self.query.is_empty() {
            return self.all.iter().map(|s| s.as_str()).collect();
        }
        let q = self.query.to_lowercase();
        self.all
            .iter()
            .filter(|s| s.to_lowercase().contains(&q))
            .map(|s| s.as_str())
            .collect()
    }

    pub fn move_down(&mut self) {
        let max = self.visible().len().saturating_sub(1);
        if self.selected < max {
            self.selected += 1;
        }
    }

    pub fn move_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    pub fn type_char(&mut self, c: char) {
        self.query.push(c);
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    pub fn confirm(&self) -> Option<String> {
        self.visible().get(self.selected).map(|s| s.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(items: &[&str]) -> Picker {
        Picker::new(items.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn empty_query_returns_all() {
        let p = pick(&["alpha", "beta", "gamma"]);
        assert_eq!(p.visible(), vec!["alpha", "beta", "gamma"]);
    }

    #[test]
    fn substring_filters_case_insensitive() {
        let mut p = pick(&["Alpha", "beta", "ALPACA"]);
        p.type_char('a');
        p.type_char('l');
        assert_eq!(p.visible(), vec!["Alpha", "ALPACA"]);
    }

    #[test]
    fn selection_clamps_to_visible_len() {
        let mut p = pick(&["a", "b", "c"]);
        for _ in 0..10 { p.move_down(); }
        assert_eq!(p.selected, 2);
    }

    #[test]
    fn confirm_returns_visible_selection() {
        let mut p = pick(&["one", "two", "three"]);
        p.move_down();
        assert_eq!(p.confirm().as_deref(), Some("two"));
    }

    #[test]
    fn confirm_none_when_no_matches() {
        let mut p = pick(&["alpha"]);
        p.type_char('x');
        assert!(p.confirm().is_none());
    }

    #[test]
    fn type_resets_selection() {
        let mut p = pick(&["alpha", "beta"]);
        p.move_down();
        assert_eq!(p.selected, 1);
        p.type_char('a');
        assert_eq!(p.selected, 0);
    }
}
```

- [ ] **Step 2: Register picker in main.rs**

```rust
mod actions;
mod filter;
mod model;
mod picker;

fn main() {
    println!("recall {}", env!("CARGO_PKG_VERSION"));
}
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib picker`
Expected: all 6 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/picker.rs src/main.rs
git commit -m "feat(picker): substring picker overlay state"
```

---

## Phase 3: DB Layer

### Task 7: db/mod.rs — open + schema check

**Files:**
- Create: `src/db/mod.rs`
- Modify: `src/main.rs`

- [ ] **Step 1: Write src/db/mod.rs**

```rust
//! SQLite open + schema-version sanity check.

pub mod sessions;
pub mod detail;
pub mod files;
pub mod tags;
pub mod fts;

use anyhow::{anyhow, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::time::Duration;

pub const EXPECTED_SCHEMA_VERSION: i64 = 2;

/// Open the index DB read-only with a 2-second busy timeout.
pub fn open_readonly(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_secs(2))?;
    Ok(conn)
}

/// Result of a soft schema check; lets main keep the TUI open with a status
/// message instead of crashing pre-render. `Ok(v)` means good-to-go.
#[derive(Debug)]
pub enum SchemaStatus {
    Ok(i64),
    Mismatch { found: i64, expected: i64 },
    Missing(String),
}

/// Confirm the schema_version table reports a version we support.
pub fn check_schema(conn: &Connection) -> SchemaStatus {
    let v: rusqlite::Result<i64> =
        conn.query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0));
    match v {
        Ok(v) if v == EXPECTED_SCHEMA_VERSION => SchemaStatus::Ok(v),
        Ok(v) => SchemaStatus::Mismatch { found: v, expected: EXPECTED_SCHEMA_VERSION },
        Err(e) => SchemaStatus::Missing(format!("schema_version unreadable: {e}")),
    }
}

/// Strict variant for callers that want a hard error (used in tests).
pub fn check_schema_strict(conn: &Connection) -> Result<i64> {
    match check_schema(conn) {
        SchemaStatus::Ok(v) => Ok(v),
        SchemaStatus::Mismatch { found, expected } => {
            Err(anyhow!("unsupported schema v{found} (recall expects v{expected})"))
        }
        SchemaStatus::Missing(s) => Err(anyhow!(s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_missing_file_errors() {
        let r = open_readonly(Path::new("/nonexistent/recall-test.db"));
        assert!(r.is_err());
    }
}
```

- [ ] **Step 2: Register db in main.rs**

```rust
mod actions;
mod db;
mod filter;
mod model;
mod picker;

fn main() {
    println!("recall {}", env!("CARGO_PKG_VERSION"));
}
```

- [ ] **Step 3: Add an integration test for schema check**

Append to `tests/db_integration.rs`:

```rust
use recall::db;

#[test]
fn schema_check_passes_on_fixture() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let v = db::check_schema_strict(&conn).unwrap();
    assert_eq!(v, 2);
}
```

This requires exposing `db` from `src/main.rs`. Convert the crate from binary-only to library + binary: create `src/lib.rs`:

```rust
pub mod actions;
pub mod db;
pub mod filter;
pub mod model;
pub mod picker;
```

And reduce `src/main.rs` to:

```rust
use recall as _;

fn main() {
    println!("recall {}", env!("CARGO_PKG_VERSION"));
}
```

Update `Cargo.toml` to add a `[lib]` entry alongside the `[[bin]]`:

```toml
[lib]
name = "recall"
path = "src/lib.rs"
```

- [ ] **Step 4: Run tests**

Run: `cargo test`
Expected: all lib tests + integration tests pass.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml src/lib.rs src/main.rs src/db/mod.rs tests/db_integration.rs
git commit -m "feat(db): open_readonly + schema_version check, split lib/bin"
```

---

### Task 8: db/sessions.rs — load_sessions

**Files:**
- Create: `src/db/sessions.rs`
- Modify: `tests/db_integration.rs`

- [ ] **Step 1: Write src/db/sessions.rs**

```rust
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
    let rows = stmt
        .query_map([], |r| Ok(parse_session_row(r, &mut stats)))?
        .collect::<rusqlite::Result<Vec<SessionRow>>>()?;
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
        struct Raw { decision: String, rationale: String }
        match serde_json::from_str::<Vec<Raw>>(&s) {
            Ok(v) => v.into_iter().map(|x| KeyDecision { decision: x.decision, rationale: x.rationale }).collect(),
            Err(_) => {
                stats.skipped_json_fields += 1;
                Vec::new()
            }
        }
    };

    let parse_ts = |idx: usize| -> Option<Timestamp> {
        let s: String = r.get::<_, String>(idx).unwrap_or_default();
        if s.is_empty() { return None; }
        s.parse::<Timestamp>().ok()
    };

    let opt_str = |idx: usize| -> Option<String> {
        let s: String = r.get::<_, String>(idx).unwrap_or_default();
        if s.is_empty() { None } else { Some(s) }
    };

    SessionRow {
        session_id: r.get::<_, String>(0).unwrap_or_default(),
        source,
        project_path: r.get::<_, String>(2).unwrap_or_default(),
        cwd:          r.get::<_, String>(3).unwrap_or_default(),
        git_branch:   opt_str(4),
        model:        r.get::<_, String>(5).unwrap_or_default(),
        started_at:   parse_ts(6),
        ended_at:     parse_ts(7),
        duration_seconds: r.get::<_, i64>(8).unwrap_or(0) as u32,
        message_count:    r.get::<_, i64>(9).unwrap_or(0) as u32,
        tool_use_count:   r.get::<_, i64>(10).unwrap_or(0) as u32,
        title:        r.get::<_, String>(11).unwrap_or_default(),
        summary:      r.get::<_, String>(12).unwrap_or_default(),
        accomplishments:    parse_str_array(13, stats),
        unresolved_threads: parse_str_array(14, stats),
        key_decisions:      parse_decisions(15, stats),
        technologies:       parse_str_array(16, stats),
        jsonl_path:   r.get::<_, String>(17).unwrap_or_default(),
    }
}
```

- [ ] **Step 2: Add integration tests in tests/db_integration.rs**

```rust
use recall::model::Source;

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
```

- [ ] **Step 3: Run tests**

Run: `cargo test --test db_integration`
Expected: all 6 tests pass (1 prior + 4 new + schema_check).

- [ ] **Step 4: Commit**

```bash
git add src/db/sessions.rs tests/db_integration.rs
git commit -m "feat(db): load_sessions with malformed-JSON tolerance"
```

---

### Task 9: db/detail.rs — load_detail_extras

**Files:**
- Create: `src/db/detail.rs`
- Modify: `tests/db_integration.rs`

- [ ] **Step 1: Write src/db/detail.rs**

```rust
//! Per-session lazy detail: files_touched + tags.

use crate::model::{DetailExtras, FileAction, FileTouched};
use anyhow::Result;
use rusqlite::Connection;

pub fn load_detail_extras(conn: &Connection, session_id: &str) -> Result<DetailExtras> {
    let mut files_stmt = conn.prepare(
        "SELECT file_path, action, occurrence_count
         FROM files_touched WHERE session_id = ? ORDER BY occurrence_count DESC, file_path"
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

    let mut tags_stmt = conn.prepare(
        "SELECT tag FROM tags WHERE session_id = ? ORDER BY tag"
    )?;
    let tags: Vec<String> = tags_stmt
        .query_map([session_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(DetailExtras { files, tags })
}
```

- [ ] **Step 2: Add integration tests**

```rust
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
```

- [ ] **Step 3: Run tests**

Run: `cargo test --test db_integration`
Expected: all tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/db/detail.rs tests/db_integration.rs
git commit -m "feat(db): load_detail_extras for files + tags per session"
```

---

### Task 10: db/files.rs — file aggregates with chunked IN

**Files:**
- Create: `src/db/files.rs`
- Modify: `tests/db_integration.rs`

- [ ] **Step 1: Write src/db/files.rs**

```rust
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
        let params: Vec<&dyn rusqlite::ToSql> = chunk.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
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
        .map(|(file_path, session_count)| FileAgg { file_path, session_count })
        .collect();
    out.sort_by(|a, b| {
        b.session_count
            .cmp(&a.session_count)
            .then_with(|| a.file_path.cmp(&b.file_path))
    });
    out.truncate(limit);
    Ok(out)
}
```

- [ ] **Step 2: Add integration tests**

```rust
#[test]
fn file_aggregates_for_all_sessions() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, _) = db::sessions::load_sessions(&conn).unwrap();
    let ids: Vec<String> = rows.iter().map(|r| r.session_id.clone()).collect();
    let aggs = db::files::load_file_aggregates(&conn, &ids, 500).unwrap();
    // src/filter.rs appears in s-cc-006 twice (write+edit) but COUNT(DISTINCT session_id) = 1.
    let filter_agg = aggs.iter().find(|a| a.file_path == "src/filter.rs").unwrap();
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
```

- [ ] **Step 3: Run tests**

Run: `cargo test --test db_integration`
Expected: all tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/db/files.rs tests/db_integration.rs
git commit -m "feat(db): load_file_aggregates with chunked IN clause"
```

---

### Task 11: db/tags.rs — tag aggregates

**Files:**
- Create: `src/db/tags.rs`
- Modify: `tests/db_integration.rs`

- [ ] **Step 1: Write src/db/tags.rs**

```rust
//! Tag aggregates: tag -> session_count, scoped to a session_id set.

use crate::model::TagAgg;
use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashMap;

const CHUNK: usize = 999;

pub fn load_tag_aggregates(
    conn: &Connection,
    session_ids: &[String],
) -> Result<Vec<TagAgg>> {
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
        let params: Vec<&dyn rusqlite::ToSql> = chunk.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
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
         WHERE project_path <> '' ORDER BY project_path"
    )?;
    let v: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}
```

- [ ] **Step 1b: Add file-side helpers to src/db/files.rs (append)**

```rust
/// Session ids that touched a given file path (used by filter::apply_filters).
pub fn session_ids_with_file(conn: &Connection, file_path: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT session_id FROM files_touched WHERE file_path = ?"
    )?;
    let v: Vec<String> = stmt
        .query_map([file_path], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

/// Distinct file paths (top N by occurrence count, for `f` picker candidates).
pub fn distinct_files(conn: &Connection, limit: usize) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT file_path, COUNT(DISTINCT session_id) n
         FROM files_touched GROUP BY file_path ORDER BY n DESC, file_path LIMIT ?"
    )?;
    let v: Vec<String> = stmt
        .query_map([limit as i64], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}
```

NOTE FOR EXECUTOR: in Task 25, 27, 28 below, call `db::files::session_ids_with_file` and `db::files::distinct_files` (not `db::tags::*`). The plan was originally drafted with these in `db/tags.rs`; review fix moved them.

- [ ] **Step 2: Add integration tests**

```rust
#[test]
fn tag_aggregates_and_distinct() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let (rows, _) = db::sessions::load_sessions(&conn).unwrap();
    let ids: Vec<String> = rows.iter().map(|r| r.session_id.clone()).collect();
    let aggs = db::tags::load_tag_aggregates(&conn, &ids).unwrap();
    let feature = aggs.iter().find(|t| t.tag == "feature").unwrap();
    assert_eq!(feature.session_count, 2); // s-cc-006 and s-oc-001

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
```

- [ ] **Step 3: Run tests**

Run: `cargo test --test db_integration`
Expected: all tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/db/tags.rs tests/db_integration.rs
git commit -m "feat(db): tag aggregates + distinct helpers for pickers"
```

---

### Task 12: db/fts.rs — FTS5 search

**Files:**
- Create: `src/db/fts.rs`
- Modify: `tests/db_integration.rs`

- [ ] **Step 1: Write src/db/fts.rs**

```rust
//! FTS5 search over sessions_fts. Returns the set of matching session_ids.

use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashSet;

pub fn fts_match(conn: &Connection, query: &str) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare(
        "SELECT session_id FROM sessions_fts WHERE sessions_fts MATCH ?"
    )?;
    let v: HashSet<String> = stmt
        .query_map([query], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    Ok(v)
}
```

- [ ] **Step 2: Add integration tests**

```rust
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
    let hits = db::fts::fts_match(&conn, "xyzzy-nope").unwrap();
    assert!(hits.is_empty());
}

#[test]
fn fts_malformed_query_errors() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    // Unmatched quote is invalid FTS5 syntax.
    let r = db::fts::fts_match(&conn, "\"unmatched");
    assert!(r.is_err());
}
```

- [ ] **Step 3: Run tests**

Run: `cargo test --test db_integration`
Expected: all tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/db/fts.rs tests/db_integration.rs
git commit -m "feat(db): FTS5 match returning session_id set"
```

---

## Phase 4: Config Persistence

### Task 13: config.rs — SavedState

**Files:**
- Create: `src/config.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Write src/config.rs**

```rust
//! Persistent UI state across launches.
//! Stored at ~/.config/recall/state.json (or $XDG_CONFIG_HOME/recall/state.json).
//! Loaded once at startup; saved on clean quit. Missing/malformed = defaults.

use crate::model::{Mode, Source, Window};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedState {
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub source: Option<Source>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub window: Window,
    #[serde(default)]
    pub fts_query: Option<String>,
    #[serde(default)]
    pub selected_session_id: Option<String>,
}

impl Default for SavedState {
    fn default() -> Self {
        Self {
            mode: Mode::Sessions,
            source: None,
            project: None,
            tag: None,
            file: None,
            window: Window::Days30,
            fts_query: None,
            selected_session_id: None,
        }
    }
}

pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("recall").join("state.json"))
}

pub fn load_or_default() -> SavedState {
    let Some(path) = config_path() else { return SavedState::default(); };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(_) => return SavedState::default(),
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save(state: &SavedState) -> std::io::Result<()> {
    let Some(path) = config_path() else { return Ok(()); };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(state).unwrap_or_else(|_| b"{}".to_vec());
    std::fs::write(path, json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_json() {
        let s = SavedState {
            mode: Mode::Unresolved,
            source: Some(Source::Hermes),
            project: Some("/p".into()),
            tag: Some("feature".into()),
            file: Some("src/x.rs".into()),
            window: Window::Days7,
            fts_query: Some("error".into()),
            selected_session_id: Some("abc".into()),
        };
        let json = serde_json::to_string(&s).unwrap();
        let parsed: SavedState = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.mode, Mode::Unresolved);
        assert_eq!(parsed.source, Some(Source::Hermes));
        assert_eq!(parsed.window, Window::Days7);
        assert_eq!(parsed.fts_query.as_deref(), Some("error"));
    }

    #[test]
    fn empty_or_malformed_yields_defaults() {
        let p: SavedState = serde_json::from_str("{}").unwrap_or_default();
        assert_eq!(p.mode, Mode::Sessions);
        assert_eq!(p.window, Window::Days30);
        let p: SavedState = serde_json::from_str("not json").unwrap_or_default();
        assert_eq!(p.mode, Mode::Sessions);
    }
}
```

- [ ] **Step 2: Register in lib.rs**

```rust
pub mod actions;
pub mod config;
pub mod db;
pub mod filter;
pub mod model;
pub mod picker;
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib config`
Expected: 2 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/config.rs src/lib.rs
git commit -m "feat(config): persistent SavedState load/save"
```

---

## Phase 5: UI Primitives (theme, layout)

### Task 14: ui/theme.rs — palette + Style helpers

**Files:**
- Create: `src/ui/mod.rs`
- Create: `src/ui/theme.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Write src/ui/mod.rs (stub for now)**

```rust
//! TUI rendering. All modules in here read &AppState and never mutate.

pub mod theme;
pub mod layout;
pub mod header;
pub mod footer;
pub mod sessions;
pub mod files;
pub mod tags;
pub mod unresolved;
pub mod detail;
pub mod modal;
```

(Subsequent tasks create each of these. The mod declarations here cause `cargo build` to fail until each file exists; that's intentional TDD friction.)

For this task, simplify to:

```rust
pub mod theme;
```

The other lines will be uncommented as their tasks create the files.

- [ ] **Step 2: Write src/ui/theme.rs**

```rust
//! Rep Cap palette + ratatui Style helpers. Mirror of wt's theme.rs.

use ratatui::style::{Color, Modifier, Style};

pub const PINK:     Color = Color::Rgb(0xe8, 0x8b, 0x9f);
pub const LAVENDER: Color = Color::Rgb(0xc5, 0xa3, 0xff);
pub const MAGENTA:  Color = Color::Rgb(0xff, 0x6e, 0xc7);

pub fn pane_header() -> Style {
    Style::default().fg(LAVENDER).add_modifier(Modifier::BOLD)
}

pub fn pane_border_focused() -> Style {
    Style::default().fg(MAGENTA)
}

pub fn active_row() -> Style {
    Style::default().fg(PINK).add_modifier(Modifier::BOLD)
}

pub fn unresolved_badge() -> Style {
    Style::default().fg(MAGENTA)
}

pub fn chip() -> Style {
    Style::default().fg(LAVENDER)
}

pub fn tag_chip() -> Style {
    Style::default().fg(PINK)
}

pub fn status_line() -> Style {
    Style::default().fg(MAGENTA)
}

pub fn dim() -> Style {
    Style::default().add_modifier(Modifier::DIM)
}

pub const FOCUS_MARKER:     &str = "▸ ";
pub const UNFOCUSED_PREFIX: &str = "  ";
pub const UNRESOLVED_BADGE: &str = "⚠";
pub const BRAND_MARK:       &str = "📚 recall";
```

- [ ] **Step 3: Register ui in lib.rs**

```rust
pub mod actions;
pub mod config;
pub mod db;
pub mod filter;
pub mod model;
pub mod picker;
pub mod ui;
```

- [ ] **Step 4: Verify it builds**

Run: `cargo build`
Expected: compiles cleanly. `ui::theme` is reachable; nothing else inside `ui` is referenced yet.

- [ ] **Step 5: Commit**

```bash
git add src/ui/mod.rs src/ui/theme.rs src/lib.rs
git commit -m "feat(ui): theme palette + style helpers (mirror of wt)"
```

---

### Task 15: ui/layout.rs — width breakpoints + column choice

**Files:**
- Create: `src/ui/layout.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/layout.rs**

```rust
//! Width-responsive column selection for the Sessions list.

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Columns {
    Full,        // age + project + title + badge (80+)
    Compact,     // truncate project to 12, title to remaining (60-79)
    DropProject, // age + title + badge (40-59)
    Tight,       // truncate title to ~20, age compact (30-39)
    TooNarrow,   // < 30
}

pub fn choose_columns(width: u16) -> Columns {
    match width {
        w if w >= 80 => Columns::Full,
        w if w >= 60 => Columns::Compact,
        w if w >= 40 => Columns::DropProject,
        w if w >= 30 => Columns::Tight,
        _ => Columns::TooNarrow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundaries() {
        assert_eq!(choose_columns(0),  Columns::TooNarrow);
        assert_eq!(choose_columns(29), Columns::TooNarrow);
        assert_eq!(choose_columns(30), Columns::Tight);
        assert_eq!(choose_columns(39), Columns::Tight);
        assert_eq!(choose_columns(40), Columns::DropProject);
        assert_eq!(choose_columns(59), Columns::DropProject);
        assert_eq!(choose_columns(60), Columns::Compact);
        assert_eq!(choose_columns(79), Columns::Compact);
        assert_eq!(choose_columns(80), Columns::Full);
        assert_eq!(choose_columns(200), Columns::Full);
    }
}
```

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod layout;
pub mod theme;
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib ui::layout`
Expected: 1 test passes.

- [ ] **Step 4: Commit**

```bash
git add src/ui/layout.rs src/ui/mod.rs
git commit -m "feat(ui): width-responsive column breakpoints"
```

---

### Task 16: AppState skeleton (needed for renderers)

**Files:**
- Create: `src/app.rs`
- Modify: `src/lib.rs`

- [ ] **Step 1: Write a minimal app.rs that just defines AppState (handlers come in later tasks)**

```rust
//! Single source of mutable application state. The only mutator in the crate.
//! For now: holds enough fields that the ui/* modules can render against
//! &AppState. Handler functions are added in later tasks.

use crate::config::SavedState;
use crate::db::sessions::LoadStats;
use crate::model::{DetailExtras, FileAgg, Filters, Mode, Pane, SessionRow, TagAgg};
use jiff::Timestamp;
use std::collections::HashMap;

pub struct AppState {
    pub mode: Mode,
    pub filters: Filters,
    pub all_sessions: Vec<SessionRow>,
    pub visible: Vec<usize>,           // indices into all_sessions
    pub files_agg: Vec<FileAgg>,
    pub tags_agg: Vec<TagAgg>,
    pub selected: usize,               // index into the active mode's list
    /// Session highlighted in the bottom detail pane. In Sessions/Unresolved
    /// modes this equals the top-pane selection. In Files/Tags modes the
    /// handlers (Task 27) populate this when a secondary-list pick happens.
    pub selected_session_id: Option<String>,
    pub focus: Pane,
    /// LRU-ish bounded cache of per-session detail extras.
    pub detail_cache: HashMap<String, DetailExtras>,
    /// Insertion order for LRU eviction in `warm_detail`. Front = oldest.
    pub detail_order: std::collections::VecDeque<String>,
    pub status: StatusLine,
    pub width: u16,
    pub height: u16,
    pub last_refresh: Timestamp,
    pub load_stats: LoadStats,
    pub saved_state: SavedState,
    /// Input overlay state (Normal, Search, PickerOverlay, Help, DetailModal).
    /// Default is Normal; mutated by handlers in Task 28+.
    pub input: InputMode,
}

/// Input modes. Defined here so the struct is complete; the variants and
/// their accompanying handlers are filled in by Task 28.
#[derive(Debug, Clone)]
pub enum InputMode {
    Normal,
    Search(String),
    Help,
    DetailModal(Vec<ratatui::text::Line<'static>>),
    PickerOverlay { kind: PickerKind, picker: crate::picker::Picker },
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum PickerKind { Project, Tag, File }

impl Default for InputMode {
    fn default() -> Self { InputMode::Normal }
}

#[derive(Debug, Default, Clone)]
pub struct StatusLine {
    pub text: String,
    /// Set when text should be shown in magenta (errors, toasts).
    pub transient: bool,
}

impl AppState {
    /// Empty state, used by tests and as a placeholder before initial_load.
    pub fn empty() -> Self {
        Self {
            mode: Mode::Sessions,
            filters: Filters::default(),
            all_sessions: Vec::new(),
            visible: Vec::new(),
            files_agg: Vec::new(),
            tags_agg: Vec::new(),
            selected: 0,
            selected_session_id: None,
            focus: Pane::Top,
            detail_cache: HashMap::new(),
            detail_order: std::collections::VecDeque::new(),
            status: StatusLine::default(),
            width: 80,
            height: 24,
            last_refresh: Timestamp::from_second(0).unwrap(),
            load_stats: LoadStats::default(),
            saved_state: SavedState::default(),
            input: InputMode::Normal,
        }
    }

    /// Currently focused session for the detail pane.
    /// - Sessions/Unresolved: the top-pane selection.
    /// - Files/Tags (v1): None — the focused row is a file/tag, not a
    ///   session. The bottom pane renders an informational message
    ///   ("focus a file/tag; press Enter to drill in" — v1.1 will add
    ///   secondary-list rendering).
    ///
    /// `selected_session_id` is still populated by movement handlers in
    /// Sessions/Unresolved modes so it survives mode swaps and refreshes.
    pub fn selected_session(&self) -> Option<&SessionRow> {
        match self.mode {
            Mode::Sessions | Mode::Unresolved => self
                .visible
                .get(self.selected)
                .and_then(|&i| self.all_sessions.get(i)),
            Mode::Files | Mode::Tags => None,
        }
    }
}
```

- [ ] **Step 2: Register in lib.rs**

```rust
pub mod actions;
pub mod app;
pub mod config;
pub mod db;
pub mod filter;
pub mod model;
pub mod picker;
pub mod ui;
```

- [ ] **Step 3: Verify build**

Run: `cargo build`
Expected: compiles cleanly.

- [ ] **Step 4: Commit**

```bash
git add src/app.rs src/lib.rs
git commit -m "feat(app): AppState skeleton + StatusLine"
```

---

## Phase 6: UI Renderers

These tasks use smoke tests only (does it produce non-empty Lines, doesn't panic) — visual quality is eye-tested in Phase 10.

### Task 17: ui/header.rs — chip bar

**Files:**
- Create: `src/ui/header.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/header.rs**

```rust
//! Header bar: filter chips + brand mark, right-aligned.

use crate::app::AppState;
use crate::model::{Mode, Window};
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let mut chips: Vec<Span> = Vec::new();
    chips.push(Span::styled(state.mode.label().to_string(), theme::pane_header()));
    chips.push(Span::raw("  "));

    if let Some(src) = state.filters.source {
        chips.push(Span::styled(format!("src:{}  ", src.as_str()), theme::chip()));
    }
    if let Some(p) = &state.filters.project {
        let trimmed = if p.len() > 30 { format!("…{}", &p[p.len()-29..]) } else { p.clone() };
        chips.push(Span::styled(format!("proj:{trimmed}  "), theme::chip()));
    }
    if let Some(t) = &state.filters.tag {
        chips.push(Span::styled(format!("tag:{t}  "), theme::chip()));
    }
    if let Some(f) = &state.filters.file {
        let trimmed = if f.len() > 30 { format!("…{}", &f[f.len()-29..]) } else { f.clone() };
        chips.push(Span::styled(format!("file:{trimmed}  "), theme::chip()));
    }
    if let Some(q) = &state.filters.fts_query {
        chips.push(Span::styled(format!("/{q}  "), theme::chip()));
    }
    let window_label = match state.filters.window {
        Window::Days7 => "win:7d",
        Window::Days30 => "win:30d",
        Window::Days90 => "win:90d",
        Window::All => "win:all",
    };
    chips.push(Span::styled(format!("{window_label}  "), theme::chip()));

    // Right-align brand mark by inserting padding.
    let chip_width: usize = chips.iter().map(|s| s.content.chars().count()).sum();
    let brand = theme::BRAND_MARK;
    let brand_w = brand.chars().count();
    let total = area.width as usize;
    if chip_width + brand_w < total {
        let pad = total - chip_width - brand_w;
        chips.push(Span::raw(" ".repeat(pad)));
        chips.push(Span::styled(brand, Style::default().fg(theme::PINK)));
    }
    let line = Line::from(chips);
    Paragraph::new(line).render(area, buf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mode, Source, Window};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    #[test]
    fn renders_default_state_without_panic() {
        let mut state = AppState::empty();
        state.mode = Mode::Sessions;
        state.filters.window = Window::Days30;
        let area = Rect::new(0, 0, 80, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let content = buffer_text(&buf);
        assert!(content.contains("win:30d"));
    }

    #[test]
    fn renders_all_chips() {
        let mut state = AppState::empty();
        state.filters.source = Some(Source::Hermes);
        state.filters.project = Some("/p".into());
        state.filters.tag = Some("feature".into());
        state.filters.fts_query = Some("err".into());
        let area = Rect::new(0, 0, 120, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let c = buffer_text(&buf);
        for needle in ["src:hermes", "proj:/p", "tag:feature", "/err"] {
            assert!(c.contains(needle), "missing chip: {needle}\nfull: {c}");
        }
    }

    fn buffer_text(buf: &Buffer) -> String {
        let mut s = String::new();
        for y in 0..buf.area().height {
            for x in 0..buf.area().width {
                s.push_str(buf[(x, y)].symbol());
            }
        }
        s
    }
}
```

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod header;
pub mod layout;
pub mod theme;
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib ui::header`
Expected: 2 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/ui/header.rs src/ui/mod.rs
git commit -m "feat(ui): header chip bar + brand mark right-align"
```

---

### Task 18: ui/footer.rs — keymap line

**Files:**
- Create: `src/ui/footer.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/footer.rs**

```rust
//! One-line wrapped footer with the active keymap, modulated by current state.
//! When InputMode::Search is active, replaces the keymap with a "/ <buf>"
//! prompt so the user has visual feedback while typing.

use crate::app::{AppState, InputMode};
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    // Search input wins; otherwise transient status; otherwise keymap.
    let line = if let InputMode::Search(buf_text) = &state.input {
        Line::from(vec![
            Span::styled("/", theme::status_line()),
            Span::raw(buf_text.clone()),
            Span::styled("_", theme::status_line()), // crude cursor
            Span::raw("  (Esc to cancel · Enter to search)"),
        ])
    } else if !state.status.text.is_empty() {
        if state.status.transient {
            Line::styled(state.status.text.clone(), theme::status_line())
        } else {
            Line::from(state.status.text.clone())
        }
    } else {
        Line::from("↑↓ ↵ / S F T U  p s t f w  c o y r X ? q")
    };
    Paragraph::new(line).style(Style::default()).render(area, buf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    #[test]
    fn keymap_renders_when_status_empty() {
        let state = AppState::empty();
        let area = Rect::new(0, 0, 80, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = buffer_text(&buf);
        assert!(s.contains("q"));
    }

    #[test]
    fn status_overrides_keymap() {
        let mut state = AppState::empty();
        state.status.text = "copied: …".into();
        let area = Rect::new(0, 0, 80, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = buffer_text(&buf);
        assert!(s.contains("copied"));
    }

    fn buffer_text(buf: &Buffer) -> String {
        let mut s = String::new();
        for y in 0..buf.area().height {
            for x in 0..buf.area().width {
                s.push_str(buf[(x, y)].symbol());
            }
        }
        s
    }
}
```

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod footer;
pub mod header;
pub mod layout;
pub mod theme;
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib ui::footer`
Expected: 2 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/ui/footer.rs src/ui/mod.rs
git commit -m "feat(ui): footer line with keymap + status override"
```

---

### Task 19: ui/sessions.rs — Sessions mode list renderer

**Files:**
- Create: `src/ui/sessions.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/sessions.rs**

```rust
//! Sessions mode: reverse-chronological session list with width-responsive columns.

use crate::app::AppState;
use crate::model::Pane;
use crate::ui::layout::{choose_columns, Columns};
use crate::ui::theme;
use jiff::Timestamp;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Widget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let cols = choose_columns(area.width);
    let now = Timestamp::now();

    let items: Vec<ListItem> = state
        .visible
        .iter()
        .enumerate()
        .map(|(rank, &idx)| {
            let row = &state.all_sessions[idx];
            let focused = rank == state.selected && state.focus == Pane::Top;
            build_line(row, &now, cols, focused)
        })
        .map(ListItem::new)
        .collect();

    let title = format!(" SESSIONS ({}) ", state.visible.len());
    let border_style = if state.focus == Pane::Top {
        theme::pane_border_focused()
    } else {
        Style::default()
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(Line::styled(title, theme::pane_header()));
    let list = List::new(items).block(block);
    list.render(area, buf);
}

fn build_line(
    row: &crate::model::SessionRow,
    now: &Timestamp,
    cols: Columns,
    focused: bool,
) -> Line<'static> {
    let prefix = if focused { theme::FOCUS_MARKER } else { theme::UNFOCUSED_PREFIX };
    let age = age_label(row.started_at, *now, cols == Columns::Tight);
    let badge = if !row.unresolved_threads.is_empty() {
        theme::UNRESOLVED_BADGE
    } else {
        " "
    };
    let project = row.project_display();
    let title = row.title.clone();

    let body = match cols {
        Columns::TooNarrow | Columns::Tight => {
            let t = truncate(&title, 20);
            format!("{prefix}{age:>3} {t} {badge}")
        }
        Columns::DropProject => format!("{prefix}{age:>3} {title} {badge}"),
        Columns::Compact => {
            let p = truncate(&project, 12);
            format!("{prefix}{age:>3}  {p:<12}  {title} {badge}")
        }
        Columns::Full => format!("{prefix}{age:>4}  {project:<28}  {title} {badge}"),
    };

    let style = if focused { theme::active_row() } else { Style::default() };
    let mut spans: Vec<Span> = vec![Span::styled(body, style)];
    if badge != " " {
        spans.push(Span::styled("", theme::unresolved_badge()));
    }
    Line::from(spans)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn age_label(t: Option<Timestamp>, now: Timestamp, compact: bool) -> String {
    let Some(t) = t else { return "?".into(); };
    let secs = (now.as_second() - t.as_second()).max(0);
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    let weeks = days / 7;
    if compact {
        if weeks >= 1 { return format!("{weeks}w"); }
        if days >= 1  { return format!("{days}d"); }
        if hours >= 1 { return format!("{hours}h"); }
        return format!("{mins}m");
    }
    if weeks >= 1  { format!("{weeks}w") }
    else if days >= 1  { format!("{days}d") }
    else if hours >= 1 { format!("{hours}h") }
    else { format!("{mins}m") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SessionRow, Source};

    fn sample() -> SessionRow {
        SessionRow {
            session_id: "x".into(),
            source: Source::Cc,
            project_path: "/home/jane/projects/recall".into(),
            cwd: "".into(),
            git_branch: None,
            model: "".into(),
            started_at: Timestamp::now().checked_sub(jiff::Span::new().minutes(5)).ok(),
            ended_at: None,
            duration_seconds: 0,
            message_count: 0,
            tool_use_count: 0,
            title: "T3 alias setup".into(),
            summary: "".into(),
            accomplishments: vec![],
            unresolved_threads: vec![],
            key_decisions: vec![],
            technologies: vec![],
            jsonl_path: "".into(),
        }
    }

    #[test]
    fn build_line_full() {
        let row = sample();
        let line = build_line(&row, &Timestamp::now(), Columns::Full, false);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.contains("T3 alias setup"));
        assert!(text.contains("/home/jane/projects/recall"));
    }

    #[test]
    fn build_line_drops_project_at_drop_breakpoint() {
        let row = sample();
        let line = build_line(&row, &Timestamp::now(), Columns::DropProject, false);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(!text.contains("/home/jane/projects/recall"));
        assert!(text.contains("T3 alias setup"));
    }

    #[test]
    fn focused_row_has_marker() {
        let row = sample();
        let line = build_line(&row, &Timestamp::now(), Columns::Full, true);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.starts_with("▸"));
    }
}
```

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod footer;
pub mod header;
pub mod layout;
pub mod sessions;
pub mod theme;
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib ui::sessions`
Expected: 3 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/ui/sessions.rs src/ui/mod.rs
git commit -m "feat(ui): Sessions mode list with responsive columns"
```

---

### Task 20: ui/files.rs — Files mode list renderer

**Files:**
- Create: `src/ui/files.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/files.rs**

```rust
//! Files mode: file_path ranked by session_count, with focus marker.

use crate::app::AppState;
use crate::model::Pane;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Widget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let items: Vec<ListItem> = state
        .files_agg
        .iter()
        .enumerate()
        .map(|(rank, agg)| {
            let focused = rank == state.selected && state.focus == Pane::Top;
            let prefix = if focused { theme::FOCUS_MARKER } else { theme::UNFOCUSED_PREFIX };
            let style = if focused { theme::active_row() } else { Style::default() };
            let body = format!("{prefix}{count:>4}  {path}",
                count = agg.session_count, path = agg.file_path);
            Line::from(Span::styled(body, style))
        })
        .map(ListItem::new)
        .collect();

    let title = format!(" FILES ({}) ", state.files_agg.len());
    let border_style = if state.focus == Pane::Top { theme::pane_border_focused() } else { Style::default() };
    let block = Block::default().borders(Borders::ALL).border_style(border_style)
        .title(Line::styled(title, theme::pane_header()));
    List::new(items).block(block).render(area, buf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FileAgg;

    #[test]
    fn render_smoke() {
        let mut state = AppState::empty();
        state.files_agg = vec![
            FileAgg { file_path: "src/main.rs".into(), session_count: 5 },
            FileAgg { file_path: "Cargo.toml".into(), session_count: 3 },
        ];
        let area = Rect::new(0, 0, 80, 10);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = (0..buf.area().width)
            .flat_map(|x| (0..buf.area().height).map(move |y| (x, y)))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect::<String>();
        assert!(s.contains("src/main.rs"));
        assert!(s.contains("Cargo.toml"));
    }
}
```

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod files;
pub mod footer;
pub mod header;
pub mod layout;
pub mod sessions;
pub mod theme;
```

- [ ] **Step 3: Run tests**

Run: `cargo test --lib ui::files`
Expected: 1 test passes.

- [ ] **Step 4: Commit**

```bash
git add src/ui/files.rs src/ui/mod.rs
git commit -m "feat(ui): Files mode list renderer"
```

---

### Task 21: ui/tags.rs — Tags mode list renderer

**Files:**
- Create: `src/ui/tags.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/tags.rs**

```rust
//! Tags mode: tag ranked by session_count.

use crate::app::AppState;
use crate::model::Pane;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Widget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let items: Vec<ListItem> = state
        .tags_agg
        .iter()
        .enumerate()
        .map(|(rank, agg)| {
            let focused = rank == state.selected && state.focus == Pane::Top;
            let prefix = if focused { theme::FOCUS_MARKER } else { theme::UNFOCUSED_PREFIX };
            let style = if focused { theme::active_row() } else { Style::default() };
            let body = format!("{prefix}{count:>4}  {tag}",
                count = agg.session_count, tag = agg.tag);
            Line::from(Span::styled(body, style))
        })
        .map(ListItem::new)
        .collect();

    let title = format!(" TAGS ({}) ", state.tags_agg.len());
    let border_style = if state.focus == Pane::Top { theme::pane_border_focused() } else { Style::default() };
    let block = Block::default().borders(Borders::ALL).border_style(border_style)
        .title(Line::styled(title, theme::pane_header()));
    List::new(items).block(block).render(area, buf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TagAgg;

    #[test]
    fn render_smoke() {
        let mut state = AppState::empty();
        state.tags_agg = vec![
            TagAgg { tag: "feature".into(), session_count: 4 },
            TagAgg { tag: "bug-fix".into(), session_count: 2 },
        ];
        let area = Rect::new(0, 0, 80, 10);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = (0..buf.area().width)
            .flat_map(|x| (0..buf.area().height).map(move |y| (x, y)))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect::<String>();
        assert!(s.contains("feature"));
        assert!(s.contains("bug-fix"));
    }
}
```

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod files;
pub mod footer;
pub mod header;
pub mod layout;
pub mod sessions;
pub mod tags;
pub mod theme;
```

- [ ] **Step 3: Run tests + commit**

Run: `cargo test --lib ui::tags`
Expected: 1 test passes.

```bash
git add src/ui/tags.rs src/ui/mod.rs
git commit -m "feat(ui): Tags mode list renderer"
```

---

### Task 22: ui/unresolved.rs — Unresolved mode list renderer

**Files:**
- Create: `src/ui/unresolved.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/unresolved.rs**

```rust
//! Unresolved mode: sessions with non-empty unresolved_threads.
//! Renders same as Sessions but with the first thread inlined as a sub-line.

use crate::app::AppState;
use crate::model::Pane;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Widget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let items: Vec<ListItem> = state
        .visible
        .iter()
        .enumerate()
        .map(|(rank, &idx)| {
            let row = &state.all_sessions[idx];
            let focused = rank == state.selected && state.focus == Pane::Top;
            let prefix = if focused { theme::FOCUS_MARKER } else { theme::UNFOCUSED_PREFIX };
            let style = if focused { theme::active_row() } else { Style::default() };
            let head = format!("{prefix}{title}", title = row.title);
            let sub = row
                .unresolved_threads
                .first()
                .map(|t| format!("      {} {}", theme::UNRESOLVED_BADGE, t))
                .unwrap_or_default();
            let mut lines: Vec<Line> = vec![Line::from(Span::styled(head, style))];
            if !sub.is_empty() {
                lines.push(Line::from(Span::styled(sub, theme::unresolved_badge())));
            }
            ListItem::new(lines)
        })
        .collect();

    let title = format!(" UNRESOLVED ({}) ", state.visible.len());
    let border_style = if state.focus == Pane::Top { theme::pane_border_focused() } else { Style::default() };
    let block = Block::default().borders(Borders::ALL).border_style(border_style)
        .title(Line::styled(title, theme::pane_header()));
    List::new(items).block(block).render(area, buf);
}
```

(No unit tests for this one; covered by the integration smoke test in Task 33.)

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod files;
pub mod footer;
pub mod header;
pub mod layout;
pub mod sessions;
pub mod tags;
pub mod theme;
pub mod unresolved;
```

- [ ] **Step 3: Verify build**

Run: `cargo build`
Expected: compiles cleanly.

- [ ] **Step 4: Commit**

```bash
git add src/ui/unresolved.rs src/ui/mod.rs
git commit -m "feat(ui): Unresolved mode list renderer"
```

---

### Task 23: ui/detail.rs — bottom-pane detail

**Files:**
- Create: `src/ui/detail.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/detail.rs**

```rust
//! Bottom-pane detail of the focused session. Used by all four modes.

use crate::app::AppState;
use crate::model::{Pane, SessionRow};
use crate::ui::theme;
use jiff::Timestamp;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Widget, Wrap};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let Some(row) = state.selected_session() else {
        let block = Block::default().borders(Borders::ALL)
            .title(Line::styled(" DETAIL ", theme::pane_header()));
        let msg = match state.mode {
            crate::model::Mode::Files | crate::model::Mode::Tags =>
                "(Files/Tags drill-in coming in v1.1 — switch to Sessions [S] for full detail)",
            _ => "(no selection)",
        };
        Paragraph::new(msg).block(block).render(area, buf);
        return;
    };

    let lines = render_lines(row, state);
    let title = format!(" SESSION · {} ", row.project_display());
    let border_style = if state.focus == Pane::Bottom {
        theme::pane_border_focused()
    } else {
        Style::default()
    };
    let block = Block::default().borders(Borders::ALL).border_style(border_style)
        .title(Line::styled(title, theme::pane_header()));
    Paragraph::new(lines).block(block).wrap(Wrap { trim: false }).render(area, buf);
}

fn render_lines(row: &SessionRow, state: &AppState) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let now = Timestamp::now();
    let age = row.started_at
        .map(|t| {
            let s = (now.as_second() - t.as_second()).max(0);
            humanize_secs(s)
        })
        .unwrap_or_else(|| "?".to_string());
    out.push(Line::from(format!(
        "{} · {} · {} ago · {} msgs · {} tools",
        row.title, row.source.as_str(), age, row.message_count, row.tool_use_count
    )));
    if !row.summary.is_empty() {
        out.push(Line::from(""));
        out.push(Line::from(format!("Summary: {}", row.summary)));
    }
    let extras = state.detail_cache.get(&row.session_id);
    let tags: Vec<String> = extras.map(|d| d.tags.clone()).unwrap_or_default();
    if !tags.is_empty() {
        out.push(Line::from(""));
        let mut spans = vec![Span::raw("Tags: ")];
        for (i, t) in tags.iter().enumerate() {
            if i > 0 { spans.push(Span::raw(", ")); }
            spans.push(Span::styled(t.clone(), theme::tag_chip()));
        }
        out.push(Line::from(spans));
    }
    let files: Vec<String> = extras
        .map(|d| d.files.iter().map(|f| format!("{} ({})", f.file_path, f.action)).collect())
        .unwrap_or_default();
    if !files.is_empty() {
        out.push(Line::from(""));
        out.push(Line::from(format!("Files: {}", files.join(", "))));
    }
    if !row.unresolved_threads.is_empty() {
        out.push(Line::from(""));
        out.push(Line::styled(
            format!("Unresolved ({}):", row.unresolved_threads.len()),
            theme::unresolved_badge(),
        ));
        for t in &row.unresolved_threads {
            out.push(Line::from(format!("  {} {}", theme::UNRESOLVED_BADGE, t)));
        }
    }
    out
}

fn humanize_secs(secs: i64) -> String {
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    if days >= 1 { format!("{days}d") }
    else if hours >= 1 { format!("{hours}h") }
    else if mins >= 1 { format!("{mins}m") }
    else { format!("{secs}s") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SessionRow, Source};

    #[test]
    fn detail_renders_known_session() {
        let mut state = AppState::empty();
        state.all_sessions = vec![SessionRow {
            session_id: "x".into(),
            source: Source::Cc,
            project_path: "/p".into(),
            cwd: "".into(),
            git_branch: None,
            model: "".into(),
            started_at: Timestamp::now().checked_sub(jiff::Span::new().minutes(5)).ok(),
            ended_at: None,
            duration_seconds: 0,
            message_count: 10,
            tool_use_count: 2,
            title: "demo".into(),
            summary: "doing stuff".into(),
            accomplishments: vec![],
            unresolved_threads: vec!["x".into()],
            key_decisions: vec![],
            technologies: vec![],
            jsonl_path: "".into(),
        }];
        state.visible = vec![0];
        let area = Rect::new(0, 0, 80, 20);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = (0..buf.area().width)
            .flat_map(|x| (0..buf.area().height).map(move |y| (x, y)))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect::<String>();
        assert!(s.contains("demo"));
        assert!(s.contains("Summary"));
        assert!(s.contains("Unresolved"));
    }
}
```

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod detail;
pub mod files;
pub mod footer;
pub mod header;
pub mod layout;
pub mod sessions;
pub mod tags;
pub mod theme;
pub mod unresolved;
```

- [ ] **Step 3: Run tests + commit**

Run: `cargo test --lib ui::detail`
Expected: 1 test passes.

```bash
git add src/ui/detail.rs src/ui/mod.rs
git commit -m "feat(ui): bottom-pane detail renderer"
```

---

### Task 24: ui/modal.rs — overlays (help, picker, detail-modal)

**Files:**
- Create: `src/ui/modal.rs`
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Write src/ui/modal.rs**

```rust
//! Centered modal overlays: help (?), picker (p/t/f/w via picker overlay),
//! and full-screen detail (Enter). All modals are simple Paragraphs in a
//! centered Rect.

use crate::picker::Picker;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Widget, Wrap};

pub const HELP_TEXT: &str = "\
recall — Claude session browser

Navigation:
  ↑ ↓ j k   move selection
  PgUp/Dn   page
  g / G     first / last
  Tab 1 2   swap focus (top / bottom)
  Enter     full detail modal

Modes (uppercase = swap):
  S  Sessions     F  Files
  T  Tags         U  Unresolved

Filters (lowercase = chip):
  /         FTS5 search (passes AND/OR/NOT/\"…\" through to SQLite)
  p t f     pick project / tag / file
  s w       cycle source / window
  Backspace clear last chip (uppercase X clears all)

Actions:
  c         copy resume command (OSC 52)
  o         print resume command and exit
  y         copy session id
  r         refresh
  ?         this help
  q         quit

Notes:
  - The four mode keys S/F/T/U do NOT alias to s/f/t/u.
  - The lowercase command keys (c o y r q p w) have uppercase aliases.";

pub fn render_help(area: Rect, buf: &mut Buffer) {
    let modal = centered(area, 70, 22);
    Clear.render(modal, buf);
    let block = Block::default().borders(Borders::ALL)
        .title(Line::styled(" Help ", theme::pane_header()));
    Paragraph::new(HELP_TEXT).block(block).wrap(Wrap { trim: false }).render(modal, buf);
}

pub fn render_picker(picker: &Picker, label: &str, area: Rect, buf: &mut Buffer) {
    let modal = centered(area, 60, 20);
    Clear.render(modal, buf);
    let outer = Block::default().borders(Borders::ALL)
        .title(Line::styled(format!(" {label} "), theme::pane_header()));
    let inner = outer.inner(modal);
    outer.render(modal, buf);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(1)])
        .split(inner);

    // Top: query line.
    let query_line = Line::from(vec![
        Span::styled("> ", theme::status_line()),
        Span::raw(picker.query.clone()),
    ]);
    Paragraph::new(query_line).render(chunks[0], buf);

    // Bottom: list of visible candidates.
    let items: Vec<ListItem> = picker
        .visible()
        .iter()
        .enumerate()
        .map(|(rank, s)| {
            let style = if rank == picker.selected { theme::active_row() } else { Style::default() };
            let marker = if rank == picker.selected { theme::FOCUS_MARKER } else { theme::UNFOCUSED_PREFIX };
            ListItem::new(Line::from(Span::styled(format!("{marker}{s}"), style)))
        })
        .collect();
    List::new(items).render(chunks[1], buf);
}

pub fn render_detail_modal(lines: Vec<Line<'static>>, area: Rect, buf: &mut Buffer) {
    let modal = centered(area, 80, 28);
    Clear.render(modal, buf);
    let block = Block::default().borders(Borders::ALL)
        .title(Line::styled(" Session detail (Esc to close) ", theme::pane_header()));
    Paragraph::new(lines).block(block).wrap(Wrap { trim: false }).render(modal, buf);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2));
    let h = h.min(area.height.saturating_sub(2));
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_renders() {
        let area = Rect::new(0, 0, 80, 30);
        let mut buf = Buffer::empty(area);
        render_help(area, &mut buf);
        let s = (0..buf.area().width)
            .flat_map(|x| (0..buf.area().height).map(move |y| (x, y)))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect::<String>();
        assert!(s.contains("Help"));
        assert!(s.contains("Sessions"));
    }

    #[test]
    fn picker_renders() {
        let p = Picker::new(vec!["alpha".into(), "beta".into()]);
        let area = Rect::new(0, 0, 80, 30);
        let mut buf = Buffer::empty(area);
        render_picker(&p, "Project", area, &mut buf);
        let s = (0..buf.area().width)
            .flat_map(|x| (0..buf.area().height).map(move |y| (x, y)))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect::<String>();
        assert!(s.contains("Project"));
        assert!(s.contains("alpha"));
    }
}
```

- [ ] **Step 2: Enable in ui/mod.rs**

```rust
pub mod detail;
pub mod files;
pub mod footer;
pub mod header;
pub mod layout;
pub mod modal;
pub mod sessions;
pub mod tags;
pub mod theme;
pub mod unresolved;
```

- [ ] **Step 3: Run tests + commit**

Run: `cargo test --lib ui::modal`
Expected: 2 tests pass.

```bash
git add src/ui/modal.rs src/ui/mod.rs
git commit -m "feat(ui): modal overlays (help, picker, full detail)"
```

---

## Phase 7: App Glue (state mutations, mode/filter handlers)

### Task 25: app.rs — initial_load + refresh + re-apply

**Files:**
- Modify: `src/app.rs`
- Modify: `tests/db_integration.rs`

- [ ] **Step 1: Extend src/app.rs with initial_load, refresh_aggregates, re_apply_filters**

Append to `src/app.rs`:

```rust
use crate::db;
use crate::filter::apply_filters;
use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashSet;

impl AppState {
    /// Load all sessions from disk into memory and apply persisted filters.
    /// Called once at startup and on `r`.
    pub fn initial_load(&mut self, conn: &Connection) -> Result<()> {
        let (rows, stats) = db::sessions::load_sessions(conn)?;
        self.all_sessions = rows;
        self.load_stats = stats;
        self.last_refresh = jiff::Timestamp::now();
        self.re_apply_filters(conn)?;
        // Restore selection by session_id if possible.
        if let Some(sid) = self.selected_session_id.clone() {
            if let Some((idx, _)) = self
                .visible
                .iter()
                .enumerate()
                .find(|(_, &i)| self.all_sessions[i].session_id == sid)
            {
                self.selected = idx;
            } else {
                self.selected = 0;
            }
        }
        Ok(())
    }

    /// Recompute `visible` and aggregates from current filters.
    ///
    /// On FTS5 syntax error we surface the error in `self.status` and
    /// preserve the prior `visible` set (the spec is explicit: malformed
    /// query keeps prior filter state).
    pub fn re_apply_filters(&mut self, conn: &Connection) -> Result<()> {
        let now = jiff::Timestamp::now();
        // FTS pre-filter — early return on syntax error
        let fts_hits: Option<HashSet<String>> = match &self.filters.fts_query {
            Some(q) if !q.is_empty() => match db::fts::fts_match(conn, q) {
                Ok(hits) => Some(hits),
                Err(e) => {
                    self.status = StatusLine {
                        text: format!("FTS error: {e}"),
                        transient: true,
                    };
                    // Preserve prior visible / aggregates; do not recompute.
                    return Ok(());
                }
            },
            _ => None,
        };
        // Tag and file join sets
        let tag_hits: Option<HashSet<String>> = match &self.filters.tag {
            Some(t) => Some(
                db::tags::session_ids_with_tag(conn, t)?.into_iter().collect(),
            ),
            None => None,
        };
        let file_hits: Option<HashSet<String>> = match &self.filters.file {
            Some(f) => Some(
                db::files::session_ids_with_file(conn, f)?.into_iter().collect(),
            ),
            None => None,
        };
        self.visible = apply_filters(
            &self.all_sessions,
            &self.filters,
            now,
            fts_hits.as_ref(),
            tag_hits.as_ref(),
            file_hits.as_ref(),
        );
        // Apply mode-specific narrowing BEFORE the selection clamp, so the
        // selection doesn't briefly point past the (shorter) list.
        if self.mode == Mode::Unresolved {
            self.visible
                .retain(|&i| !self.all_sessions[i].unresolved_threads.is_empty());
        }
        // Clamp selection.
        if self.selected >= self.visible.len() {
            self.selected = self.visible.len().saturating_sub(1);
        }
        // Aggregates for Files/Tags modes
        match self.mode {
            Mode::Sessions | Mode::Unresolved => {}
            Mode::Files => {
                let ids: Vec<String> = self
                    .visible
                    .iter()
                    .map(|&i| self.all_sessions[i].session_id.clone())
                    .collect();
                self.files_agg = db::files::load_file_aggregates(conn, &ids, 500)?;
            }
            Mode::Tags => {
                let ids: Vec<String> = self
                    .visible
                    .iter()
                    .map(|&i| self.all_sessions[i].session_id.clone())
                    .collect();
                self.tags_agg = db::tags::load_tag_aggregates(conn, &ids)?;
            }
        }
        Ok(())
    }

    /// Ensure detail_cache has an entry for the currently focused session.
    /// True LRU: insertion order tracked in `self.detail_order`, evict from front.
    pub fn warm_detail(&mut self, conn: &Connection) -> Result<()> {
        let sid = match self.selected_session() {
            Some(s) => s.session_id.clone(),
            None => return Ok(()),
        };
        if self.detail_cache.contains_key(&sid) {
            // Move to back (most-recently-used).
            self.detail_order.retain(|k| k != &sid);
            self.detail_order.push_back(sid);
            return Ok(());
        }
        let extras = db::detail::load_detail_extras(conn, &sid)?;
        // Evict oldest while at/over cap (256).
        while self.detail_cache.len() >= 256 {
            if let Some(k) = self.detail_order.pop_front() {
                self.detail_cache.remove(&k);
            } else {
                break;
            }
        }
        self.detail_cache.insert(sid.clone(), extras);
        self.detail_order.push_back(sid);
        Ok(())
    }
}
```

- [ ] **Step 2: Add integration test for initial_load + filter pipeline**

Append to `tests/db_integration.rs`:

```rust
use recall::app::AppState;

#[test]
fn initial_load_populates_state() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::All; // fixture rows are dated; don't gate on window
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
    // Two fixture rows are explicitly older than 30 days (s-cc-005) or synthetic.
    let visible_ids: Vec<&str> = s.visible.iter().map(|&i| s.all_sessions[i].session_id.as_str()).collect();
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
```

- [ ] **Step 3: Run tests + commit**

Run: `cargo test`
Expected: all unit + integration tests pass.

```bash
git add src/app.rs tests/db_integration.rs
git commit -m "feat(app): initial_load + re_apply_filters + detail cache warmup"
```

---

### Task 26: app.rs — movement + focus + refresh + quit handlers

**Files:**
- Modify: `src/app.rs`

- [ ] **Step 1: Add navigation handlers + RunOutcome enum**

Append to `src/app.rs`:

```rust
#[derive(Debug)]
pub enum RunOutcome {
    Continue,
    Quit,
    PrintAndExit(String),
}

impl AppState {
    pub fn list_len(&self) -> usize {
        match self.mode {
            Mode::Sessions | Mode::Unresolved => self.visible.len(),
            Mode::Files => self.files_agg.len(),
            Mode::Tags  => self.tags_agg.len(),
        }
    }

    pub fn move_selection(&mut self, delta: i32) {
        let len = self.list_len();
        if len == 0 { self.selected = 0; return; }
        let new = (self.selected as i32 + delta).clamp(0, (len - 1) as i32) as usize;
        self.selected = new;
        if let Some(row) = self.selected_session() {
            self.selected_session_id = Some(row.session_id.clone());
        }
    }

    pub fn jump_first(&mut self) { self.selected = 0; }
    pub fn jump_last(&mut self) {
        self.selected = self.list_len().saturating_sub(1);
    }

    pub fn swap_focus(&mut self) {
        self.focus = match self.focus {
            Pane::Top => Pane::Bottom,
            Pane::Bottom => Pane::Top,
        };
    }
}
```

- [ ] **Step 2: Add unit tests**

```rust
#[cfg(test)]
mod tests_nav {
    use super::*;
    use crate::model::Window;

    fn populated(n: usize) -> AppState {
        let mut s = AppState::empty();
        for i in 0..n {
            s.all_sessions.push(crate::model::SessionRow {
                session_id: format!("s{i}"),
                source: crate::model::Source::Cc,
                project_path: "/p".into(),
                cwd: "".into(),
                git_branch: None,
                model: "".into(),
                started_at: None,
                ended_at: None,
                duration_seconds: 0,
                message_count: 0,
                tool_use_count: 0,
                title: format!("t{i}"),
                summary: "".into(),
                accomplishments: vec![],
                unresolved_threads: vec![],
                key_decisions: vec![],
                technologies: vec![],
                jsonl_path: "".into(),
            });
        }
        s.visible = (0..n).collect();
        s
    }

    #[test]
    fn move_clamps_to_zero_and_max() {
        let mut s = populated(3);
        s.move_selection(-5);
        assert_eq!(s.selected, 0);
        s.move_selection(100);
        assert_eq!(s.selected, 2);
    }

    #[test]
    fn jump_first_last() {
        let mut s = populated(5);
        s.move_selection(2);
        assert_eq!(s.selected, 2);
        s.jump_first();
        assert_eq!(s.selected, 0);
        s.jump_last();
        assert_eq!(s.selected, 4);
    }

    #[test]
    fn swap_focus_toggles() {
        let mut s = AppState::empty();
        assert_eq!(s.focus, Pane::Top);
        s.swap_focus();
        assert_eq!(s.focus, Pane::Bottom);
        s.swap_focus();
        assert_eq!(s.focus, Pane::Top);
    }
}
```

- [ ] **Step 3: Run + commit**

Run: `cargo test --lib app`
Expected: 3 tests pass.

```bash
git add src/app.rs
git commit -m "feat(app): movement + focus handlers with clamping"
```

---

### Task 27: app.rs — mode swap + filter chip handlers

**Files:**
- Modify: `src/app.rs`

- [ ] **Step 1: Add mode and filter handlers**

Append to `src/app.rs`:

```rust
use crate::model::{Source, Window};

impl AppState {
    pub fn set_mode(&mut self, mode: Mode, conn: &Connection) -> Result<()> {
        if self.mode == mode { return Ok(()); }
        self.mode = mode;
        self.selected = 0;
        // selection semantics differ per mode; clear the persisted id so
        // detail-pane focus doesn't carry over to a row that may not exist
        // in the new mode's list.
        self.selected_session_id = None;
        self.re_apply_filters(conn)
    }

    pub fn cycle_source(&mut self, conn: &Connection) -> Result<()> {
        self.filters.source = match self.filters.source {
            None              => Some(Source::Cc),
            Some(Source::Cc)  => Some(Source::OpenCode),
            Some(Source::OpenCode) => Some(Source::Hermes),
            Some(Source::Hermes)   => None,
        };
        self.re_apply_filters(conn)
    }

    pub fn cycle_window(&mut self, conn: &Connection) -> Result<()> {
        self.filters.window = self.filters.window.cycle();
        self.re_apply_filters(conn)
    }

    pub fn apply_project(&mut self, project: Option<String>, conn: &Connection) -> Result<()> {
        self.filters.project = project;
        self.re_apply_filters(conn)
    }

    pub fn apply_tag(&mut self, tag: Option<String>, conn: &Connection) -> Result<()> {
        self.filters.tag = tag;
        self.re_apply_filters(conn)
    }

    pub fn apply_file(&mut self, file: Option<String>, conn: &Connection) -> Result<()> {
        self.filters.file = file;
        self.re_apply_filters(conn)
    }

    pub fn apply_fts(&mut self, query: Option<String>, conn: &Connection) -> Result<()> {
        self.filters.fts_query = query;
        self.re_apply_filters(conn)
    }

    /// Clear the most-recently-set chip in a stable preference order.
    pub fn clear_last_chip(&mut self, conn: &Connection) -> Result<()> {
        if self.filters.fts_query.is_some() { self.filters.fts_query = None; }
        else if self.filters.file.is_some() { self.filters.file = None; }
        else if self.filters.tag.is_some()  { self.filters.tag = None; }
        else if self.filters.project.is_some() { self.filters.project = None; }
        else if self.filters.source.is_some()  { self.filters.source = None; }
        else { self.filters.window = Window::All; }
        self.re_apply_filters(conn)
    }

    pub fn clear_all_chips(&mut self, conn: &Connection) -> Result<()> {
        self.filters = Filters::default();
        self.re_apply_filters(conn)
    }
}
```

- [ ] **Step 2: Add integration test that exercises a chip flow**

Append to `tests/db_integration.rs`:

```rust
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
    s.filters.window = recall::model::Window::All; // include older rows
    s.initial_load(&conn).unwrap();
    s.apply_project(Some("/home/jane/projects/recall".into()), &conn).unwrap();
    for &i in &s.visible {
        assert_eq!(s.all_sessions[i].project_path, "/home/jane/projects/recall");
    }
}
```

- [ ] **Step 3: Run + commit**

Run: `cargo test`
Expected: all tests pass.

```bash
git add src/app.rs tests/db_integration.rs
git commit -m "feat(app): mode swap + filter chip apply/clear handlers"
```

---

### Task 28: app.rs — input mode handlers

**Files:**
- Modify: `src/app.rs`

NOTE: `InputMode` and `PickerKind` enums are already declared in Task 16's
`src/app.rs` (alongside `AppState`). This task only adds the handler methods.

- [ ] **Step 1: Append handler methods to src/app.rs**

```rust
use crate::picker::Picker;
use ratatui::text::Line;

// (InputMode, PickerKind already declared in Task 16.)

```rust
impl AppState {
    pub fn open_search(&mut self) {
        let prefill = self.filters.fts_query.clone().unwrap_or_default();
        self.input = InputMode::Search(prefill);
    }

    pub fn confirm_search(&mut self, conn: &Connection) -> Result<()> {
        if let InputMode::Search(s) = std::mem::take(&mut self.input) {
            let q = if s.trim().is_empty() { None } else { Some(s) };
            self.apply_fts(q, conn)?;
        }
        Ok(())
    }

    pub fn cancel_input(&mut self) {
        self.input = InputMode::Normal;
    }

    pub fn open_picker(&mut self, kind: PickerKind, conn: &Connection) -> Result<()> {
        let candidates = match kind {
            PickerKind::Project => db::tags::distinct_projects(conn)?,
            PickerKind::Tag     => db::tags::distinct_tags(conn)?,
            PickerKind::File    => db::files::distinct_files(conn, 500)?,
        };
        self.input = InputMode::PickerOverlay { kind, picker: Picker::new(candidates) };
        Ok(())
    }

    pub fn confirm_picker(&mut self, conn: &Connection) -> Result<()> {
        if let InputMode::PickerOverlay { kind, picker } = std::mem::take(&mut self.input) {
            let pick = picker.confirm();
            match kind {
                PickerKind::Project => self.apply_project(pick, conn)?,
                PickerKind::Tag     => self.apply_tag(pick, conn)?,
                PickerKind::File    => self.apply_file(pick, conn)?,
            }
        }
        Ok(())
    }

    pub fn open_help(&mut self) { self.input = InputMode::Help; }

    pub fn open_detail_modal(&mut self) {
        let Some(row) = self.selected_session().cloned() else { return; };
        let extras = self.detail_cache.get(&row.session_id).cloned().unwrap_or_default();
        let mut lines: Vec<Line<'static>> = Vec::new();
        lines.push(Line::from(row.title.clone()));
        lines.push(Line::from(""));
        if !row.summary.is_empty() {
            lines.push(Line::from(format!("Summary: {}", row.summary)));
            lines.push(Line::from(""));
        }
        if !row.accomplishments.is_empty() {
            lines.push(Line::from("Accomplishments:"));
            for a in &row.accomplishments { lines.push(Line::from(format!("  · {a}"))); }
            lines.push(Line::from(""));
        }
        if !row.unresolved_threads.is_empty() {
            lines.push(Line::from(format!("Unresolved ({}):", row.unresolved_threads.len())));
            for t in &row.unresolved_threads { lines.push(Line::from(format!("  ⚠ {t}"))); }
            lines.push(Line::from(""));
        }
        if !row.key_decisions.is_empty() {
            lines.push(Line::from("Key decisions:"));
            for d in &row.key_decisions {
                lines.push(Line::from(format!("  · {} — {}", d.decision, d.rationale)));
            }
            lines.push(Line::from(""));
        }
        if !extras.tags.is_empty() {
            lines.push(Line::from(format!("Tags: {}", extras.tags.join(", "))));
        }
        if !extras.files.is_empty() {
            lines.push(Line::from(format!(
                "Files ({}): {}",
                extras.files.len(),
                extras.files.iter().map(|f| f.file_path.clone()).collect::<Vec<_>>().join(", ")
            )));
        }
        self.input = InputMode::DetailModal(lines);
    }
}
```

- [ ] **Step 2: Verify build**

Run: `cargo build`
Expected: compiles cleanly. No new test for this task; covered by the
integration smoke test in Task 29 and the manual test in Task 33.

- [ ] **Step 3: Commit**

```bash
git add src/app.rs
git commit -m "feat(app): input-mode handlers (search, picker, help, modal)"
```

---

### Task 29: app.rs — key dispatch (handle_key)

**Files:**
- Modify: `src/app.rs`

- [ ] **Step 1: Add the main key handler**

Append to `src/app.rs`:

```rust
use crate::actions;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

impl AppState {
    pub fn handle_key(&mut self, key: KeyEvent, conn: &Connection) -> Result<RunOutcome> {
        // Filter out Release / Repeat events that some terminals emit
        // (Windows console, kitty-protocol terminals). Only Press counts.
        if key.kind != KeyEventKind::Press {
            return Ok(RunOutcome::Continue);
        }

        // Take ownership of the current input mode so handlers can call
        // back into &mut self without a borrow conflict. We always write
        // an InputMode back at the end of each arm.
        let current = std::mem::replace(&mut self.input, InputMode::Normal);

        match current {
            InputMode::Search(mut buf) => {
                match key.code {
                    KeyCode::Esc => { /* drop buf; input stays Normal */ }
                    KeyCode::Enter => {
                        // Apply FTS with the typed query.
                        let q = if buf.trim().is_empty() { None } else { Some(buf) };
                        self.apply_fts(q, conn)?;
                    }
                    KeyCode::Backspace => {
                        buf.pop();
                        self.input = InputMode::Search(buf);
                    }
                    KeyCode::Char(c) => {
                        buf.push(c);
                        self.input = InputMode::Search(buf);
                    }
                    _ => { self.input = InputMode::Search(buf); }
                }
                return Ok(RunOutcome::Continue);
            }
            InputMode::PickerOverlay { kind, mut picker } => {
                match key.code {
                    KeyCode::Esc => { /* close, leave Normal */ }
                    KeyCode::Enter => {
                        let pick = picker.confirm();
                        match kind {
                            PickerKind::Project => self.apply_project(pick, conn)?,
                            PickerKind::Tag     => self.apply_tag(pick, conn)?,
                            PickerKind::File    => self.apply_file(pick, conn)?,
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        picker.move_down();
                        self.input = InputMode::PickerOverlay { kind, picker };
                    }
                    KeyCode::Up   | KeyCode::Char('k') => {
                        picker.move_up();
                        self.input = InputMode::PickerOverlay { kind, picker };
                    }
                    KeyCode::Backspace => {
                        picker.backspace();
                        self.input = InputMode::PickerOverlay { kind, picker };
                    }
                    KeyCode::Char(c) => {
                        picker.type_char(c);
                        self.input = InputMode::PickerOverlay { kind, picker };
                    }
                    _ => { self.input = InputMode::PickerOverlay { kind, picker }; }
                }
                return Ok(RunOutcome::Continue);
            }
            InputMode::Help => {
                if !matches!(key.code, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter) {
                    self.input = InputMode::Help;
                }
                return Ok(RunOutcome::Continue);
            }
            InputMode::DetailModal(lines) => {
                if !matches!(key.code, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter) {
                    self.input = InputMode::DetailModal(lines);
                }
                return Ok(RunOutcome::Continue);
            }
            InputMode::Normal => {}
        }

        // Normal mode (input already restored to Normal by mem::replace above).
        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => return Ok(RunOutcome::Quit),
            KeyCode::Char('?') => { self.open_help(); }
            KeyCode::Char('r') | KeyCode::Char('R') => { self.initial_load(conn)?; }
            KeyCode::Char('/') => { self.open_search(); }
            KeyCode::Down | KeyCode::Char('j') => { self.move_selection(1); self.warm_detail(conn)?; }
            KeyCode::Up   | KeyCode::Char('k') => { self.move_selection(-1); self.warm_detail(conn)?; }
            KeyCode::PageDown => { self.move_selection(10); self.warm_detail(conn)?; }
            KeyCode::PageUp   => { self.move_selection(-10); self.warm_detail(conn)?; }
            KeyCode::Char('g') => { self.jump_first(); self.warm_detail(conn)?; }
            KeyCode::Char('G') => { self.jump_last(); self.warm_detail(conn)?; }
            KeyCode::Enter => { self.warm_detail(conn)?; self.open_detail_modal(); }
            // Focus: Tab toggles; 1 goes to Top, 2 goes to Bottom (explicit).
            KeyCode::Tab => { self.swap_focus(); }
            KeyCode::Char('1') => { self.focus = Pane::Top; }
            KeyCode::Char('2') => { self.focus = Pane::Bottom; }
            // Mode-swap keys (uppercase only, no lowercase alias)
            KeyCode::Char('S') => { self.set_mode(Mode::Sessions, conn)?; }
            KeyCode::Char('F') => { self.set_mode(Mode::Files, conn)?; }
            KeyCode::Char('T') => { self.set_mode(Mode::Tags, conn)?; }
            KeyCode::Char('U') => { self.set_mode(Mode::Unresolved, conn)?; }
            // Filter chip keys (lowercase only — s/f/t/u are NOT aliases for S/F/T/U)
            KeyCode::Char('s') => { self.cycle_source(conn)?; }
            KeyCode::Char('w') | KeyCode::Char('W') => { self.cycle_window(conn)?; }
            KeyCode::Char('p') | KeyCode::Char('P') => { self.open_picker(PickerKind::Project, conn)?; }
            KeyCode::Char('t') => { self.open_picker(PickerKind::Tag, conn)?; }
            KeyCode::Char('f') => { self.open_picker(PickerKind::File, conn)?; }
            // Actions
            KeyCode::Char('c') | KeyCode::Char('C') => { self.do_copy_resume()?; }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                if let Some(cmd) = self.build_resume_command() {
                    return Ok(RunOutcome::PrintAndExit(cmd));
                }
            }
            KeyCode::Char('y') | KeyCode::Char('Y') => { self.do_copy_session_id()?; }
            // Clear chips: Backspace = last; X = all.
            // (Shift-Backspace doesn't reach apps on most terminals; X is the explicit "clear all".)
            KeyCode::Backspace => { self.clear_last_chip(conn)?; }
            KeyCode::Char('X') => { self.clear_all_chips(conn)?; }
            _ => {}
        }
        Ok(RunOutcome::Continue)
    }

    fn build_resume_command(&self) -> Option<String> {
        let row = self.selected_session()?;
        let (cmd, _warn) = actions::resume_command(row);
        Some(cmd)
    }

    fn do_copy_resume(&mut self) -> Result<()> {
        let Some(row) = self.selected_session() else { return Ok(()); };
        let (cmd, warn) = actions::resume_command(row);
        actions::copy_to_clipboard(&cmd)?;
        // char-based slice so multibyte paths don't panic
        let preview: String = if cmd.chars().count() > 40 {
            let mut p: String = cmd.chars().take(40).collect();
            p.push('…');
            p
        } else {
            cmd.clone()
        };
        self.status = StatusLine {
            text: match warn {
                Some(w) => format!("copied: {preview} ({w})"),
                None => format!("copied: {preview}"),
            },
            transient: warn.is_some(),
        };
        Ok(())
    }

    fn do_copy_session_id(&mut self) -> Result<()> {
        let Some(row) = self.selected_session() else { return Ok(()); };
        actions::copy_to_clipboard(&row.session_id)?;
        self.status = StatusLine {
            text: format!("copied id: {}", row.session_id),
            transient: false,
        };
        Ok(())
    }
}
```

Also update the spec to call out that "clear all chips" is `X`, not Shift-Backspace. (Already noted; the keymap table in `ui/modal.rs` HELP_TEXT in Task 24 reads "Backspace clear last chip (Shift-Backspace clears all)" — change the parenthetical to "uppercase X clears all".)

- [ ] **Step 2: Verify build**

Run: `cargo build`
Expected: compiles cleanly.

- [ ] **Step 3: Add a smoke test that exercises a key sequence**

Append to `tests/db_integration.rs`:

```rust
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[test]
fn key_sequence_filters_and_moves() {
    let (_keep, path) = fixture::build_fixture_db();
    let conn = db::open_readonly(&path).unwrap();
    let mut s = AppState::empty();
    s.filters.window = recall::model::Window::All;
    s.initial_load(&conn).unwrap();
    // Cycle source to cc
    let key = |c: char| KeyEvent::new(KeyCode::Char(c), KeyModifiers::empty());
    s.handle_key(key('s'), &conn).unwrap();
    assert_eq!(s.filters.source, Some(recall::model::Source::Cc));
    // Move down then up
    s.handle_key(key('j'), &conn).unwrap();
    assert_eq!(s.selected, 1);
    s.handle_key(key('k'), &conn).unwrap();
    assert_eq!(s.selected, 0);
    // Help overlay
    s.handle_key(key('?'), &conn).unwrap();
    assert!(matches!(s.input, recall::app::InputMode::Help));
    s.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()), &conn).unwrap();
    assert!(matches!(s.input, recall::app::InputMode::Normal));
}
```

- [ ] **Step 4: Run + commit**

Run: `cargo test`
Expected: all tests pass.

```bash
git add src/app.rs tests/db_integration.rs
git commit -m "feat(app): handle_key dispatch for all key bindings"
```

---

## Phase 8: main.rs + UI dispatch

### Task 30: ui/mod.rs — render() dispatcher

**Files:**
- Modify: `src/ui/mod.rs`

- [ ] **Step 1: Add a top-level render() function that wires everything**

Replace `src/ui/mod.rs` body with:

```rust
//! TUI rendering. All modules in here read &AppState and never mutate.

pub mod detail;
pub mod files;
pub mod footer;
pub mod header;
pub mod layout;
pub mod modal;
pub mod sessions;
pub mod tags;
pub mod theme;
pub mod unresolved;

use crate::app::{AppState, InputMode};
use crate::model::Mode;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),  // header chip bar
            Constraint::Min(8),     // top pane
            Constraint::Min(4),     // bottom pane
            Constraint::Length(1),  // footer
        ])
        .split(area);

    header::render(state, chunks[0], buf);

    // Top pane: dispatched by mode
    match state.mode {
        Mode::Sessions   => sessions::render(state, chunks[1], buf),
        Mode::Files      => files::render(state, chunks[1], buf),
        Mode::Tags       => tags::render(state, chunks[1], buf),
        Mode::Unresolved => unresolved::render(state, chunks[1], buf),
    }

    // Bottom pane: detail for currently focused row
    detail::render(state, chunks[2], buf);

    footer::render(state, chunks[3], buf);

    // Overlay dispatch (Search is rendered inline by `footer::render`).
    match &state.input {
        InputMode::Normal | InputMode::Search(_) => {}
        InputMode::Help => modal::render_help(area, buf),
        InputMode::DetailModal(lines) => modal::render_detail_modal(lines.clone(), area, buf),
        InputMode::PickerOverlay { kind, picker } => {
            let label = match kind {
                crate::app::PickerKind::Project => "Project",
                crate::app::PickerKind::Tag => "Tag",
                crate::app::PickerKind::File => "File",
            };
            modal::render_picker(picker, label, area, buf);
        }
    }
}
```

- [ ] **Step 2: Verify build**

Run: `cargo build`
Expected: compiles cleanly.

- [ ] **Step 3: Commit**

```bash
git add src/ui/mod.rs
git commit -m "feat(ui): top-level render() dispatcher by mode + overlay"
```

---

### Task 31: main.rs — CLI flags, terminal setup, event loop

**Files:**
- Modify: `src/main.rs`

- [ ] **Step 1: Replace src/main.rs with the full binary entry point**

```rust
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
    // Handle CLI flags before touching the terminal.
    let args: Vec<String> = std::env::args().skip(1).collect();
    for arg in &args {
        match arg.as_str() {
            "--version" | "-V" => { println!("recall {VERSION}"); return Ok(()); }
            "--help" | "-h"    => { print!("{CLI_HELP}"); return Ok(()); }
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
    // Soft schema check — surface mismatch in status, don't kill the TUI.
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
            // If saved chips fully empty the list, drop them so the user sees
            // something on launch rather than a blank dashboard.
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
            state.status = app::StatusLine { text: s, transient: true };
        }
    }

    // Install a panic hook that restores the terminal before delegating
    // to the default. Without this, any panic leaves the terminal in
    // alt-screen + raw mode and the shell is unusable until reset.
    let default_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = crossterm::execute!(
            std::io::stdout(),
            crossterm::terminal::LeaveAlternateScreen,
        );
        let _ = crossterm::terminal::disable_raw_mode();
        default_panic(info);
    }));

    // Terminal setup
    crossterm::terminal::enable_raw_mode()?;
    let mut out = stdout();
    crossterm::execute!(
        out,
        crossterm::terminal::EnterAlternateScreen,
        crossterm::terminal::SetTitle("recall"),
    )?;
    let mut terminal = Terminal::new(CrosstermBackend::new(out))?;

    let outcome = run(&mut terminal, &mut state, &conn);

    // Save state best-effort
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
        RunOutcome::PrintAndExit(cmd) => { println!("{cmd}"); Ok(()) }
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
            Event::Resize(w, h) => { state.width = w; state.height = h; }
            _ => {}
        }
    }
}
```

- [ ] **Step 2: Build the release binary to confirm everything links**

Run: `cargo build --release`
Expected: compiles cleanly.

Run: `target/release/recall --help`
Expected: prints the CLI_HELP message.

Run: `target/release/recall --version`
Expected: prints `recall 0.1.0`.

- [ ] **Step 3: Commit**

```bash
git add src/main.rs
git commit -m "feat(main): CLI flags + terminal setup + event loop"
```

---

## Phase 9: Polish

### Task 32: README + LICENSE

**Files:**
- Create: `LICENSE`
- Create: `README.md`

- [ ] **Step 1: Write LICENSE (MIT)**

```text
MIT License

Copyright (c) 2026 Jane Brent

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

- [ ] **Step 2: Write README.md**

```markdown
# recall

A terminal browser for the indexed Claude Code / OpenCode / Hermes session
corpus stored at `~/.skai/cc-sessions.db`. Pairs with [`wt`](https://github.com/JaneAdora/wt).

Read-only by design: surfaces sessions, files, tags, and unresolved threads
from the index, with a copy-to-clipboard "resume" command for each session.

## Install

```bash
cargo install --path .
```

Requires Rust 1.74+. SQLite is bundled; no system dependency.

## Use

```bash
recall
```

Press `?` inside `recall` for the full keymap. Highlights:

- `S F T U` — swap mode (Sessions / Files / Tags / Unresolved)
- `s p t f w` — filter chips (source / project / tag / file / window)
- `/` — full-text search (FTS5 syntax passes through)
- `c o y` — copy resume command / print + exit / copy session id
- `Enter` — full detail modal
- `q` — quit

Environment overrides: `RECALL_DB` (path to the index), `TZ` (timezone).

## Design

See [`docs/specs/2026-05-16-recall-design.md`](docs/specs/2026-05-16-recall-design.md).

## License

MIT.
```

- [ ] **Step 3: Commit**

```bash
git add LICENSE README.md
git commit -m "docs: README and MIT LICENSE"
```

---

## Phase 10: Smoke Test + Open Items

### Task 33: Manual smoke test against the live DB

**Files:** none modified; verification only.

- [ ] **Step 1: Build the release binary**

Run: `cargo build --release`
Expected: succeeds.

- [ ] **Step 2: Launch against the live DB**

Run: `target/release/recall`
Expected: opens the dashboard against `~/.skai/cc-sessions.db`. Confirm visually:

- [ ] Sessions mode is the default; ~1100 rows listed; newest first.
- [ ] Header shows `Sessions  win:30d  📚 recall` right-aligned (no other chips).
- [ ] Focused row has the `▸ ` marker in Rep Cap pink; pane border is magenta.
- [ ] `j`/`k` move selection; detail pane updates.
- [ ] `S F T U` cycle modes; aggregates load.
- [ ] `s` cycles source filter; chip appears in header; list shrinks.
- [ ] `w` cycles window filter; list size changes.
- [ ] `p` opens project picker; typing filters candidates; Enter applies chip.
- [ ] `t` opens tag picker; same pattern.
- [ ] `f` opens file picker (top 500 by session count); same pattern.
- [ ] `/` opens FTS input; `clipboard` returns matches; Esc cancels; bad query (`"unmatched`) surfaces error in footer without losing prior chips.
- [ ] `Enter` opens full detail modal with summary, accomplishments, unresolved threads, key decisions, tags, files.
- [ ] `c` copies resume command via OSC 52; status shows `copied: …`.
- [ ] `o` prints resume command and exits.
- [ ] `?` shows help overlay; `Esc` closes.
- [ ] `q` quits cleanly; tab title restored.
- [ ] Re-launch: persistent state restored (mode, filters, selection).
- [ ] `~/.config/recall/state.json` exists after first quit.

- [ ] **Step 3: Verify the two pre-implementation open items**

Open item 2 — Hermes resume:
1. Select a hermes row (cycle source with `s` to `hermes`).
2. Press `o`; recall prints `hermes --resume <session-id>` and exits.
3. Run the printed command in a separate terminal. Confirm it loads the session.
4. If it fails: open `src/actions.rs` and change `Source::Hermes` arm of `resume_command` to:
   ```rust
   Source::Hermes => ("(hermes resume not supported)".into(), Some("hermes does not resume by session id".into())),
   ```
   Then re-run tests and commit: `fix(actions): hermes does not support --resume`.

Open item 3 — OpenCode cwd fidelity:
1. Select an OpenCode row (source `s` → `opencode`).
2. Press `o`; printed command is `cd <cwd> && opencode -s <id>`.
3. Verify `<cwd>` matches the directory you actually had open in OpenCode for that session (cross-check against `~/.local/share/opencode/...` or your memory of where you ran it).
4. If wrong: this is an indexer bug, not a recall bug. Surface as an issue in `cc-session-indexer`; recall is correct to print what the index says.

- [ ] **Step 4: Document any surprises**

If any of the above didn't work as designed, capture the actual behavior in `docs/specs/2026-05-16-recall-design.md` under a new "Post-implementation notes" section before declaring v1 shippable. Commit.

```bash
git add docs/specs/2026-05-16-recall-design.md
git commit -m "docs(spec): post-implementation notes from smoke test"
```

(If no notes are needed, skip this commit.)

---

## Done Criteria

- [ ] `cargo test` passes (all unit + integration tests green).
- [ ] `cargo build --release` produces `target/release/recall` under 3 MB.
- [ ] `target/release/recall --help` and `--version` work.
- [ ] Manual smoke test (Task 33) green.
- [ ] Open items 2 and 3 verified or documented.
- [ ] Public repo created on github.com/JaneAdora/recall and pushed.

---

## Notes for the Executor

- **Run `cargo fmt` after each commit** to keep style consistent. Add a final cleanup commit if formatting changes accumulate: `chore: cargo fmt`.
- **`cargo clippy` should be clean** (no warnings). Run after Task 31; add a `chore: address clippy lints` commit if any remain.
- **Selection persistence by id, not index.** The spec is explicit about this — never use list index alone as the source of truth between refreshes.
- **OSC 52 is one-way.** Don't try to read the clipboard back; just emit and trust the terminal.
- **WAL mode + busy_timeout.** Don't add retry loops on top of these; they already cover the indexer-concurrent-write case.
- **Empty `project_path` for CC** ≠ "(no project)". An empty CC project_path is rare and surfacing it explicitly via the display rule is intentional. Don't silently merge it with the Hermes bucket.



