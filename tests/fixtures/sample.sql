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
