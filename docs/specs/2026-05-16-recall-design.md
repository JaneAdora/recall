# recall: Claude Session Index Browser

**Status:** Draft for review
**Date:** 2026-05-16
**Author:** Jane Brent (designed with Claude)

## Purpose

A lightweight terminal dashboard for browsing the indexed Claude Code / OpenCode / Hermes session corpus stored at `~/.skai/cc-sessions.db`. Primary use cases: "what was I working on when I had to stop?", "find the session that touched this file", "pick up the unresolved thread from two weeks ago". Mirrors `wt`'s shape: one terminal tab, runs in foreground, stays up, mobile-first via Termius over SSH; desktop is a co-equal target.

## Non-Goals (v1)

- Not a writer: never mutates the DB. The indexer (`cc-indexer`) remains the only writer.
- Not a transcript viewer: surfaces summary, accomplishments, unresolved threads, key decisions, files-touched, and tags. Does not render the raw jsonl content; surfaces a copy-to-clipboard resume command instead.
- Not a launcher: does not spawn `claude` / `opencode` / `hermes` itself. Surfaces resume commands for the user to run, mirroring `wt`'s restraint.
- Not configurable in v1: sane defaults; no config file. (Persistent UI state at `~/.config/recall/state.json` is separate.)
- Not portable across hosts: reads the local SQLite at `~/.skai/cc-sessions.db` only.

## Stack

- **Language:** Rust (single static binary, ~2 MB stripped target).
- **TUI:** `ratatui` 0.29 on `crossterm` 0.28.
- **DB:** `rusqlite` 0.31 with `features = ["bundled"]` (compiles SQLite into the binary; no system dep).
- **Concurrency:** single-threaded, synchronous. No background tick (the index changes on a cron, not in-session; user presses `r` if they care). No tokio.
- **Direct dependencies (target: under 10):** `ratatui`, `crossterm`, `rusqlite`, `anyhow`, `serde`, `serde_json`, `dirs`, `base64`, `jiff`.
- **Release profile:** `lto = true`, `codegen-units = 1`, `strip = true` (mirrors wt).

## Performance Targets

These are hard targets, not aspirations:

- **First render: under 100 ms** for ~1,100 sessions. Initial query loads core session metadata into memory; per-row joins (files_touched, tags) are lazy-loaded into a detail-pane cache.
- **Filter/search latency: under 16 ms** (one frame at 60 Hz) on the in-memory list at ~1,100 rows. FTS5 queries: under 30 ms.
- Stripped release binary: under 3 MB.
- Resident memory: under 30 MB.
- No background CPU when idle (no tick thread).

These targets revisit at ~10k sessions; the in-memory filtering strategy may need to switch to per-query SQL.

## Layout

Vertical stack, same shape as wt. Top pane = the active mode's primary list, bottom pane = detail of the selected row, one-row wrapped footer with keymap. A header bar across the top of the upper pane shows active filter chips and the brand mark.

```
┌─ recall ─ src:all  win:30d  proj:skai-work ──── 📚 ─┐
│ SESSIONS (724)                                       │
│ ▸ 5m   skai-work    T3 alias setup                   │
│   2h   gd2md2html   Brand site refresh           ⚠   │
│   1d   X-Team       Footer fix                       │
│   1d   skai-work    SMS hook flakiness            ⚠  │
│   2d   skai-work    Truncated changelog           ⚠  │
│   3d   gd2md2html   FTS5 search wiring               │
│   1w   (hermes:cli) Background curator scan          │
├──────────────────────────────────────────────────────┤
│ SESSION · skai-work · 5m ago · cc · opus-4-7        │
│ T3 alias setup                                       │
│ 31 msgs · 12 tools · 69s                             │
│ Summary: Installed T3 code globally via npm and ...  │
│ Tags: installation, alias, config                    │
│ Files: ~/.bashrc (edit, read)                        │
│ Unresolved: (none)                                   │
└ ↑↓ ↵ / S F T U  p s t f w c o y r ? q ──────────────┘
```

**Vertical split:** primary list gets 60% of available rows, detail gets the rest. Header + footer are always one row each.

**Responsive collapse by terminal width** (sampled on every redraw):

| Width        | Behavior                                                                |
|--------------|-------------------------------------------------------------------------|
| 80 col +     | Full: age, project, title, unresolved badge.                            |
| 60–79 col    | Truncate project to 12 chars; title to remaining.                       |
| 40–59 col    | Drop project column; show age + title + badge.                          |
| 30–39 col    | Truncate title to ~20 chars with ellipsis; age compact (`5m` → `m`).    |
| under 30 col | Render but warn in footer ("narrow"); no further degradation.           |

Width is sampled on every redraw, so rotating a phone reflows correctly.

## Modes

Four modes, each swapped via an uppercase letter. Modes share filter state: switching from Sessions → Files with `project:skai-work` active keeps the chip.

| Mode             | Key | Top pane                                           | Bottom pane                                     |
|------------------|-----|----------------------------------------------------|-------------------------------------------------|
| **Sessions**     | `S` | flat reverse-chrono session list                   | full session detail                             |
| **Files**        | `F` | files ranked by session count (within filters)     | sessions that touched the focused file          |
| **Tags**         | `T` | tags ranked by session count (within filters)      | sessions that carry the focused tag             |
| **Unresolved**   | `U` | sessions with non-empty `unresolved_threads`       | session detail with threads highlighted on top  |

The default mode on first launch is **Sessions**. Last mode is persisted to `state.json` and restored on next launch.

## Filters

Filter chips (lowercase keys). All applied as additive AND constraints; each visible in the header chip bar:

| Key                 | Filter           | Picker                                                  |
|---------------------|------------------|---------------------------------------------------------|
| `/`                 | full-text search | inline input over FTS5; Esc cancels, Enter confirms     |
| `p`                 | project          | fuzzy picker over distinct `project_path`               |
| `s`                 | source           | cycle `all → cc → opencode → hermes → all`              |
| `t`                 | tag              | fuzzy picker over distinct `tag`                        |
| `f`                 | file path        | fuzzy picker over distinct `file_path`                  |
| `w`                 | window           | cycle `7d → 30d → 90d → all → 7d`                       |
| `Backspace`         | clear last chip  | —                                                       |
| `Shift-Backspace`   | clear all chips  | —                                                       |

**FTS5 passthrough:** the `/` input passes raw FTS5 syntax (`AND`, `OR`, `NOT`, `"exact phrase"`) directly to SQLite. Documented in the `?` overlay so it discovers itself. Malformed queries surface the SQLite error in the status bar; the prior filter state is preserved.

**Source-prefixed project display:** the project column shows a source badge for non-CC rows so list items stay self-identifying when sources mix. Rules:

- `cc` rows: project_path as-is. Empty → `(no project)`.
- `opencode` rows: `(oc) <project_path>` or `(oc) (no project)` if empty.
- `hermes` rows: `(hm:<project_path>)`, e.g. `(hm:cli)`, `(hm:cron)`, `(hm:curator)`. Hermes `project_path` is always one of those labels (verified against the live DB); never empty in practice.

This replaces the longer `(hermes:cli)` shown in the mockup above with the more compact `(hm:cli)`. CC rows are unmarked because they're the dominant case (~88% of corpus).

## Navigation & Actions

| Key                 | Action                                                                          |
|---------------------|---------------------------------------------------------------------------------|
| `↑/↓` or `j/k`      | Move selection in the focused pane.                                             |
| `PgUp/PgDn`         | Page up/down.                                                                   |
| `g` / `G`           | Jump to first / last row.                                                       |
| `Enter`             | Open detail modal (full summary + threads + key decisions + all files).         |
| `c`                 | Copy resume command to clipboard via OSC 52.                                    |
| `o`                 | Print resume command to stdout and exit (shell-wrapper escape hatch).           |
| `y`                 | Copy session id to clipboard.                                                   |
| `Tab` / `1` / `2`   | Swap focus between top and bottom panes.                                        |
| `r`                 | Refresh (re-query SQLite, rebuild aggregates).                                  |
| `?`                 | Help overlay.                                                                   |
| `q`                 | Quit.                                                                           |

**Lowercase / uppercase key rules** (precise; `S/F/T/U` are a deliberate exception to wt's symmetric aliasing):

1. Every lowercase command key (`c`, `o`, `y`, `r`, `q`, `p`, `w`) has an uppercase alias that does the same thing — this exists because speech-to-text often capitalizes. Example: `C` ≡ `c` (copy).
2. The four mode-swap keys `S`, `F`, `T`, `U` are uppercase-primary and DO NOT alias to their lowercase counterparts. `s` is "source filter chip"; `S` is "Sessions mode". `f`/`F`, `t`/`T` are similar disjoint pairs. `u` is unassigned (no conflict).
3. The `?` overlay calls this out so dictation users learn the rule on first hit.

This keeps the four most common filter chips (`s`, `f`, `t`) on single-character mnemonics while still giving each mode a one-key swap.

### Resume Command Format

The `c` and `o` keys generate a resume command from the focused row's `(source, cwd, session_id)`:

| Source     | Resume command                                    | Notes                                                       |
|------------|---------------------------------------------------|-------------------------------------------------------------|
| `cc`       | `cd <cwd> && claude --resume <session-id>`        | Standard CC resume.                                         |
| `opencode` | `cd <cwd> && opencode -s <session-id>`            | Verified: `opencode -s <id>` continues a specific session.  |
| `hermes`   | `hermes --resume <session-id>`                    | Verified: hermes cwd is always empty; no `cd` prefix.       |

If `cwd` is empty for `cc` or `opencode` (unexpected), fall back to omitting the `cd` and surfacing a warning in the status bar.

### Clipboard via OSC 52

Same mechanism as wt: write `\x1b]52;c;<base64>\x07` to stdout. Blink, Termius, and most modern terminal emulators honor it; older ones drop it silently. Detection is best-effort; failure is silent and `o` is the documented fallback. The status bar always shows "copied: <preview>" on `c` regardless of terminal support.

## Two-Step Confirms

No destructive actions in v1, so no two-step confirms. The pattern is reserved for future write features (delete-from-index, mark-resolved).

## Theme

Identical palette to wt. Night-mode-forward, all-foreground accents, no background fills.

| Role                                       | Color                          | Weight                            |
|--------------------------------------------|--------------------------------|-----------------------------------|
| Pane headers ("SESSIONS", etc.)            | Lavender `#c5a3ff`             | Bold                              |
| Active/focused row                         | Rep Cap pink `#e88b9f`         | Bold + `▸ ` prefix marker         |
| Focused pane border                        | Magenta `#ff6ec7`              | —                                 |
| Unresolved badge `⚠`                       | Magenta `#ff6ec7`              | Regular                           |
| Source badges in list (`(oc)`, `(hm:cli)`) | Lavender `#c5a3ff`             | Regular                           |
| Tag chips in detail                        | Rep Cap pink `#e88b9f`         | Regular                           |
| Filter chips in header bar                 | Lavender `#c5a3ff`             | Regular                           |
| Body text, separators                      | Terminal default               | Default                           |
| Status line ("copied", errors)             | Magenta `#ff6ec7` (transient)  | Regular                           |
| Brand mark (right-aligned in top border)   | Rep Cap pink `#e88b9f`         | Regular (`📚 recall`)             |

**Selection vs focus:** the focused pane's border is magenta; the selected row within it gets the pink foreground + `▸ ` marker. Works without any background fill.

**Terminal tab title** is set to `recall` via `crossterm::SetTitle` on launch.

## Data Model

```rust
struct SessionRow {
    session_id: String,
    source: Source,                       // Cc | OpenCode | Hermes
    project_path: String,                 // empty → display "(no project)"
    cwd: String,
    git_branch: Option<String>,
    model: String,
    started_at: jiff::Timestamp,
    ended_at: Option<jiff::Timestamp>,
    duration_seconds: u32,
    message_count: u32,
    tool_use_count: u32,
    title: String,
    summary: String,
    accomplishments: Vec<String>,
    unresolved_threads: Vec<String>,
    key_decisions: Vec<KeyDecision>,
    technologies: Vec<String>,
    jsonl_path: String,
}

struct KeyDecision { decision: String, rationale: String }

struct FileAgg { file_path: String, session_count: u32 }
struct TagAgg  { tag: String,        session_count: u32 }

#[derive(Copy, Clone, PartialEq)]
enum Source { Cc, OpenCode, Hermes }

#[derive(Copy, Clone, PartialEq)]
enum Mode { Sessions, Files, Tags, Unresolved }

#[derive(Copy, Clone, PartialEq)]
enum Window { Days7, Days30, Days90, All }

#[derive(Default)]
struct Filters {
    fts_query: Option<String>,
    project: Option<String>,
    source:  Option<Source>,
    tag:     Option<String>,
    file:    Option<String>,
    window:  Window,                      // default Days30
}

struct DetailExtras {                     // lazy-loaded per session_id, cached
    files: Vec<FileTouched>,
    tags:  Vec<String>,
}

struct FileTouched { file_path: String, action: FileAction, count: u32 }
enum FileAction { Read, Write, Edit, Grep, Glob, Other(String) }

struct AppState {
    mode: Mode,
    filters: Filters,
    all_sessions: Vec<SessionRow>,        // loaded eagerly; ~1100 × ~1 KB ≈ 1 MB
    visible: Vec<usize>,                  // indices into all_sessions after filter+sort
    files_agg: Vec<FileAgg>,              // rebuilt on filter or mode change
    tags_agg:  Vec<TagAgg>,
    selected: usize,                      // index into the active mode's list
    selected_session_id: Option<String>,  // tracks across refreshes
    focus: Pane,                          // Top | Bottom
    detail_cache: HashMap<String, DetailExtras>,
    status: StatusLine,
    width: u16, height: u16,
    last_refresh: jiff::Timestamp,
}
```

`selected_session_id` survives a refresh: after re-querying, we find the new index of the same session_id rather than holding a positional index that might dislocate when new sessions land.

## Query Strategy

Eager-load core session metadata at startup and on `r`; lazy-load per-selection detail. Aggregates for Files/Tags modes are computed by SQL `GROUP BY` and rebuilt only when filters change.

### Startup / refresh query

```sql
SELECT session_id, source, project_path, cwd, git_branch, model,
       started_at, ended_at, duration_seconds,
       message_count, tool_use_count,
       title, summary,
       accomplishments, unresolved_threads, key_decisions, technologies,
       jsonl_path
FROM sessions
WHERE file_exists = 1
ORDER BY started_at DESC;
```

Parsed into `Vec<SessionRow>` (~1 MB at current corpus size). The JSON columns are `serde_json::from_str`'d per row; malformed JSON for a field is treated as empty for that row and counted into a per-launch "skipped N fields" counter visible in the `?` overlay.

### Filter application

After load, filters apply in-memory:

```rust
fn apply(rows: &[SessionRow], f: &Filters) -> Vec<usize> {
    rows.iter().enumerate()
        .filter(|(_, r)| f.matches(r))
        .map(|(i, _)| i)
        .collect()
}
```

`Filters::matches` short-circuits cheaply (`window` → `source` → `project` → `tag` → `file` → `fts_query`).

### FTS query

When `fts_query` is set, issue one SQL hit before in-memory filtering:

```sql
SELECT session_id FROM sessions_fts WHERE sessions_fts MATCH ?;
```

The result is a `HashSet<String>` we intersect with the in-memory list. Malformed FTS5 syntax surfaces `rusqlite::Error` in the status bar without clobbering existing filters.

### Files mode aggregate

```sql
SELECT file_path, COUNT(DISTINCT session_id) AS n
FROM files_touched
WHERE session_id IN (<currently visible session ids, capped 999>)
GROUP BY file_path
ORDER BY n DESC
LIMIT 500;
```

Rebuilt only when filter state changes or `r` is pressed. The `IN` list is passed via repeated bind params, not string interpolation. Cap of 999 matches SQLite's default `SQLITE_MAX_VARIABLE_NUMBER` so we don't have to assume a specific build-time override. If the visible set exceeds 999, the aggregate is computed in chunks of 999 and merged in Rust.

### Tags mode aggregate

Symmetric to Files. Tag corpus is small (~80 distinct), so no LIMIT.

### Detail lazy-load

On selection change in any mode, if `detail_cache` lacks the session_id, issue:

```sql
SELECT file_path, action, occurrence_count
FROM files_touched WHERE session_id = ?;

SELECT tag FROM tags WHERE session_id = ?;
```

Cache LRU-bounded at 256 entries (~1 KB each).

## Architecture

```
src/
  main.rs           # CLI flags, terminal setup, event loop wiring
  app.rs            # AppState, event handlers, mode/filter transitions
  config.rs         # ~/.config/recall/state.json load/save (mirror wt)
  model.rs          # SessionRow, Filters, Mode, Source, Window, etc.
  db/
    mod.rs          # open_readonly(), busy_timeout, schema-version check
    sessions.rs     # load_sessions(), parse_session_row()
    detail.rs       # load_detail_extras() per session_id
    files.rs        # load_file_aggregates() with filtered session_id IN list
    tags.rs         # load_tag_aggregates()
    fts.rs          # fts_match() helper
  filter.rs         # Filters::matches, apply_filters
  picker.rs         # generic fuzzy picker over Vec<String>
  ui/
    mod.rs          # layout dispatch by mode + width
    header.rs       # chip bar renderer (filters + brand mark)
    footer.rs       # one-line wrapped keymap
    sessions.rs     # Sessions mode list renderer
    files.rs        # Files mode list renderer
    tags.rs         # Tags mode list renderer
    unresolved.rs   # Unresolved mode list renderer
    detail.rs       # bottom-pane detail renderer (shared across modes)
    modal.rs        # Enter detail modal, help (?), picker overlays
    theme.rs        # Rep Cap palette + style helpers
  actions.rs        # OSC 52 clipboard, print-and-exit, resume command builder
```

### Module discipline (mirrors wt)

- `db/*` is pure I/O: takes a `&Connection`, returns owned data. No UI, no state.
- `model` is types shared between I/O and UI.
- `filter` is pure logic, no I/O, no UI.
- `ui/*` reads `&AppState` only; never mutates.
- `app` is the only mutator of `AppState`.
- `actions` is side-effecting (writes stdout, exits process) but stateless.
- `picker` is reusable across `p`/`t`/`f` filter pickers.

### Concurrency

Single-threaded, sync. The entire event loop is:

```
loop {
    render(&state);
    match crossterm::event::read()? {
        Event::Key(k)    => handle_key(&mut state, k)?,
        Event::Resize(..) => { state.width = ..; state.height = ..; }
        _ => {}
    }
}
```

No tick thread, no mpsc, no async runtime. Refresh on `r` blocks for under 100 ms — within the budget for a one-shot user-initiated action.

## Persistent UI State

`~/.config/recall/state.json` (or `$XDG_CONFIG_HOME/recall/state.json`). Loaded once at startup; saved on clean quit. Missing or malformed file falls back to defaults silently. Only persists UI preferences, never queried data.

```rust
struct SavedState {
    mode: Mode,                       // default Sessions
    source: Option<Source>,           // default None (= all)
    project: Option<String>,          // default None
    tag: Option<String>,              // default None
    file: Option<String>,             // default None
    window: Window,                   // default Days30
    fts_query: Option<String>,        // default None
    selected_session_id: Option<String>,
}
```

On startup, if `selected_session_id` no longer exists in the filtered set, fall back to row 0.

## Error Handling

Best-effort and graceful. Never panic on bad data; never silently swallow errors that affect UX.

- **DB missing** (`~/.skai/cc-sessions.db`): show `"no index found at ~/.skai/cc-sessions.db; run cc-indexer first"` in status bar. Empty list. Help and `?` still work; `q` exits cleanly.
- **DB locked** (rare; indexer writing): `rusqlite` busy_timeout = 2s + WAL mode means most contention resolves. On final failure, show `"index busy, press r to retry"`.
- **Schema version mismatch** (`schema_version.version > 2` or unknown): show `"unsupported schema vN (recall expects v2); upgrade recall"`. Empty list. Don't attempt partial reads.
- **Malformed JSON in a row's `accomplishments`/`unresolved_threads`/`key_decisions`/`technologies`**: treat that field as empty for that row; increment a per-launch "skipped N fields" counter visible in the `?` overlay's footer.
- **Empty `cwd` on a `cc` or `opencode` row** (expected: very rare): omit `cd` prefix from the resume command and surface a one-line warning in the status bar on `c`.
- **OSC 52 clipboard**: best-effort. Failure is invisible (terminal-dependent). Status bar always shows `"copied: <preview>"`; `o` is the documented fallback.
- **Terminal under 20 cols**: render a minimal `"too narrow"` message rather than panic.
- **FTS5 syntax error in `/` input**: surface `rusqlite` error string in the status bar; preserve prior filter state so the user can fix the query.

## Testing

### Unit tests

- `filter::Filters::matches` — full matrix on synthetic rows (each filter on/off, multi-filter intersections).
- `db::sessions::parse_session_row` — JSON columns: well-formed, empty (`"[]"`), empty string (`""`), malformed.
- `model::Source::from_str` — `"cc"`/`"opencode"`/`"hermes"`/unknown.
- `model::project_path_display` — empty → `"(no project)"`; `"cli"`/`"cron"`/`"curator"` for hermes → `"(hermes:cli)"` etc; absolute path → as-is.
- `actions::resume_command` — per-source command generation, empty-cwd fallback.
- `actions::osc52_encode` — base64 + escape sequence format.
- `ui::layout::choose_columns` — width → column set boundaries (29, 30, 39, 40, 59, 60, 79, 80, 200).
- `picker::fuzzy_rank` — substring + initial-letter ranking on synthetic input.

### Integration tests

A test fixture builds a small SQLite at `tests/fixtures/sample.db` from a SQL script committed to the repo, then exercises:

- `db::load_sessions` — end-to-end row count, ordering, JSON parsing.
- `db::load_file_aggregates` — `IN` clause behavior with 0, 1, and many session ids.
- `db::fts::fts_match` — well-formed query, empty result, malformed syntax.

### Snapshot tests

Deferred to v2 (`insta`). The full flow is short enough to manually validate in v1.

## Build & Install

- `cargo build --release` → `target/release/recall`.
- `cargo install --path .` → `~/.cargo/bin/recall`.
- No system dependencies (SQLite is bundled via `rusqlite`'s `bundled` feature).
- License: MIT.
- Public GitHub repo on ship: `github.com/JaneAdora/recall`.

## Open Items (Pre-Implementation)

These don't change the design but the implementation plan should verify against real data:

1. **Picker ranker for files** — distinct `file_path` rows are several thousand (top 500 are surfaced; full list is ~5k). A naive substring match will be useless interactively. Plan should pick between (a) `nucleo` (well-tested, ~30 KB), (b) hand-rolled fzf-ish substring + initial-letter scorer, or (c) limit picker input to top-N-by-session-count and let `/` FTS cover the long tail. Tags picker is ~80 entries; substring is fine there.
2. **Hermes resume verification** — the spec assumes `hermes --resume <session-id>` works on a hermes-generated session id (e.g. `cron_102e05929b47_20260513_174505`). Plan should resume one hermes session manually to confirm. Fallback if it doesn't: drop hermes from the `c`/`o` action and show `"resume not supported for hermes"`.
3. **OpenCode `cwd` fidelity** — sample OpenCode rows all show `cwd = "/home/jane"`. If that's the actual session cwd, the resume command works; if it's a default placeholder (the indexer doesn't surface OC cwd faithfully), the user lands in the wrong directory. Plan should verify against an OC session whose cwd is known not to be `~`.

## Out of Scope (v1, may revisit)

- Writing to the DB (tag editing, mark-resolved, delete-from-index, force-reindex from inside the tool).
- Rendering the full jsonl transcript inline (separate tool, would need pagination + token-aware truncation).
- Multi-host (e.g., browsing Muthur's sessions from a phone).
- Search across user-only messages vs assistant-only messages (FTS index is already split into `user_messages` and `assistant_excerpts`, so this is a small future addition).
- Saved searches / named filter presets.
- Configuration file (theme overrides, paths, default mode/window).
- Diff view between two sessions on the same project.
