# recall

A terminal browser for the indexed Claude Code / OpenCode / Hermes session
corpus stored at `~/.skai/cc-sessions.db`. Pairs with
[`wt`](https://github.com/JaneAdora/wt).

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
- `X` — clear all filter chips
- `q` — quit

Environment overrides: `RECALL_DB` (path to the index), `TZ` (timezone).

## Design

See [`docs/specs/2026-05-16-recall-design.md`](docs/specs/2026-05-16-recall-design.md)
and [`docs/plans/2026-05-16-recall-implementation.md`](docs/plans/2026-05-16-recall-implementation.md).

## License

MIT.
