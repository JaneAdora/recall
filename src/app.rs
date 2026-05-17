//! Single source of mutable application state. The only mutator in the crate.

use crate::actions;
use crate::config::SavedState;
use crate::db;
use crate::db::sessions::LoadStats;
use crate::filter::apply_filters;
use crate::model::{
    DetailExtras, FileAgg, Filters, Mode, Pane, SessionRow, Source, TagAgg, Window,
};
use crate::picker::Picker;
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use jiff::Timestamp;
use ratatui::text::Line;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet, VecDeque};

pub struct AppState {
    pub mode: Mode,
    pub filters: Filters,
    pub all_sessions: Vec<SessionRow>,
    pub visible: Vec<usize>,
    pub files_agg: Vec<FileAgg>,
    pub tags_agg: Vec<TagAgg>,
    pub selected: usize,
    pub selected_session_id: Option<String>,
    pub focus: Pane,
    pub detail_cache: HashMap<String, DetailExtras>,
    pub detail_order: VecDeque<String>,
    pub status: StatusLine,
    pub width: u16,
    pub height: u16,
    pub last_refresh: Timestamp,
    pub load_stats: LoadStats,
    pub saved_state: SavedState,
    pub input: InputMode,
}

#[derive(Debug, Default, Clone)]
pub struct StatusLine {
    pub text: String,
    pub transient: bool,
}

#[derive(Debug, Clone, Default)]
pub enum InputMode {
    #[default]
    Normal,
    Search(String),
    Help,
    DetailModal(Vec<Line<'static>>),
    PickerOverlay {
        kind: PickerKind,
        picker: Picker,
    },
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum PickerKind {
    Project,
    Tag,
    File,
}

#[derive(Debug)]
pub enum RunOutcome {
    Continue,
    Quit,
    PrintAndExit(String),
}

impl AppState {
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
            detail_order: VecDeque::new(),
            status: StatusLine::default(),
            width: 80,
            height: 24,
            last_refresh: Timestamp::from_second(0).unwrap(),
            load_stats: LoadStats::default(),
            saved_state: SavedState::default(),
            input: InputMode::Normal,
        }
    }

    pub fn selected_session(&self) -> Option<&SessionRow> {
        match self.mode {
            Mode::Sessions | Mode::Unresolved => self
                .visible
                .get(self.selected)
                .and_then(|&i| self.all_sessions.get(i)),
            Mode::Files | Mode::Tags => None,
        }
    }

    pub fn initial_load(&mut self, conn: &Connection) -> Result<()> {
        let (rows, stats) = db::sessions::load_sessions(conn)?;
        self.all_sessions = rows;
        self.load_stats = stats;
        self.last_refresh = Timestamp::now();
        self.re_apply_filters(conn)?;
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

    pub fn re_apply_filters(&mut self, conn: &Connection) -> Result<()> {
        let now = Timestamp::now();
        let fts_hits: Option<HashSet<String>> = match &self.filters.fts_query {
            Some(q) if !q.is_empty() => match db::fts::fts_match(conn, q) {
                Ok(hits) => Some(hits),
                Err(e) => {
                    // Roll back the bad query so the chip bar doesn't lie
                    // about what's filtering. Preserve prior visible state.
                    self.status = StatusLine {
                        text: format!("FTS error: {e}"),
                        transient: true,
                    };
                    self.filters.fts_query = None;
                    return Ok(());
                }
            },
            _ => None,
        };
        let tag_hits: Option<HashSet<String>> = match &self.filters.tag {
            Some(t) => Some(
                db::tags::session_ids_with_tag(conn, t)?
                    .into_iter()
                    .collect(),
            ),
            None => None,
        };
        let file_hits: Option<HashSet<String>> = match &self.filters.file {
            Some(f) => Some(
                db::files::session_ids_with_file(conn, f)?
                    .into_iter()
                    .collect(),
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
        if self.mode == Mode::Unresolved {
            self.visible
                .retain(|&i| !self.all_sessions[i].unresolved_threads.is_empty());
        }
        if self.selected >= self.visible.len() {
            self.selected = self.visible.len().saturating_sub(1);
        }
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

    pub fn warm_detail(&mut self, conn: &Connection) -> Result<()> {
        let sid = match self.selected_session() {
            Some(s) => s.session_id.clone(),
            None => return Ok(()),
        };
        if self.detail_cache.contains_key(&sid) {
            self.detail_order.retain(|k| k != &sid);
            self.detail_order.push_back(sid);
            return Ok(());
        }
        let extras = db::detail::load_detail_extras(conn, &sid)?;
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

    pub fn list_len(&self) -> usize {
        match self.mode {
            Mode::Sessions | Mode::Unresolved => self.visible.len(),
            Mode::Files => self.files_agg.len(),
            Mode::Tags => self.tags_agg.len(),
        }
    }

    pub fn move_selection(&mut self, delta: i32) {
        let len = self.list_len();
        if len == 0 {
            self.selected = 0;
            return;
        }
        let new = (self.selected as i32 + delta).clamp(0, (len - 1) as i32) as usize;
        self.selected = new;
        if let Some(row) = self.selected_session() {
            self.selected_session_id = Some(row.session_id.clone());
        }
    }

    pub fn jump_first(&mut self) {
        self.selected = 0;
        if let Some(row) = self.selected_session() {
            self.selected_session_id = Some(row.session_id.clone());
        }
    }

    pub fn jump_last(&mut self) {
        self.selected = self.list_len().saturating_sub(1);
        if let Some(row) = self.selected_session() {
            self.selected_session_id = Some(row.session_id.clone());
        }
    }

    pub fn swap_focus(&mut self) {
        self.focus = match self.focus {
            Pane::Top => Pane::Bottom,
            Pane::Bottom => Pane::Top,
        };
    }

    pub fn set_mode(&mut self, mode: Mode, conn: &Connection) -> Result<()> {
        if self.mode == mode {
            return Ok(());
        }
        self.mode = mode;
        self.selected = 0;
        self.selected_session_id = None;
        self.re_apply_filters(conn)
    }

    pub fn cycle_source(&mut self, conn: &Connection) -> Result<()> {
        self.filters.source = match self.filters.source {
            None => Some(Source::Cc),
            Some(Source::Cc) => Some(Source::OpenCode),
            Some(Source::OpenCode) => Some(Source::Hermes),
            Some(Source::Hermes) => None,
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

    pub fn clear_last_chip(&mut self, conn: &Connection) -> Result<()> {
        if self.filters.fts_query.is_some() {
            self.filters.fts_query = None;
        } else if self.filters.file.is_some() {
            self.filters.file = None;
        } else if self.filters.tag.is_some() {
            self.filters.tag = None;
        } else if self.filters.project.is_some() {
            self.filters.project = None;
        } else if self.filters.source.is_some() {
            self.filters.source = None;
        } else {
            self.filters.window = Window::All;
        }
        self.re_apply_filters(conn)
    }

    pub fn clear_all_chips(&mut self, conn: &Connection) -> Result<()> {
        self.filters = Filters::default();
        self.re_apply_filters(conn)
    }

    pub fn open_search(&mut self) {
        let prefill = self.filters.fts_query.clone().unwrap_or_default();
        self.input = InputMode::Search(prefill);
    }

    pub fn cancel_input(&mut self) {
        self.input = InputMode::Normal;
    }

    pub fn open_picker(&mut self, kind: PickerKind, conn: &Connection) -> Result<()> {
        let candidates = match kind {
            PickerKind::Project => db::tags::distinct_projects(conn)?,
            PickerKind::Tag => db::tags::distinct_tags(conn)?,
            PickerKind::File => db::files::distinct_files(conn, 500)?,
        };
        self.input = InputMode::PickerOverlay {
            kind,
            picker: Picker::new(candidates),
        };
        Ok(())
    }

    pub fn open_help(&mut self) {
        self.input = InputMode::Help;
    }

    pub fn open_detail_modal(&mut self) {
        let Some(row) = self.selected_session().cloned() else {
            return;
        };
        let extras = self
            .detail_cache
            .get(&row.session_id)
            .cloned()
            .unwrap_or_default();
        let mut lines: Vec<Line<'static>> = Vec::new();
        lines.push(Line::from(row.title.clone()));
        lines.push(Line::from(""));
        if !row.summary.is_empty() {
            lines.push(Line::from(format!("Summary: {}", row.summary)));
            lines.push(Line::from(""));
        }
        if !row.accomplishments.is_empty() {
            lines.push(Line::from("Accomplishments:"));
            for a in &row.accomplishments {
                lines.push(Line::from(format!("  · {a}")));
            }
            lines.push(Line::from(""));
        }
        if !row.unresolved_threads.is_empty() {
            lines.push(Line::from(format!(
                "Unresolved ({}):",
                row.unresolved_threads.len()
            )));
            for t in &row.unresolved_threads {
                lines.push(Line::from(format!("  ⚠ {t}")));
            }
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
                extras
                    .files
                    .iter()
                    .map(|f| f.file_path.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        self.input = InputMode::DetailModal(lines);
    }

    pub fn handle_key(&mut self, key: KeyEvent, conn: &Connection) -> Result<RunOutcome> {
        if key.kind != KeyEventKind::Press {
            return Ok(RunOutcome::Continue);
        }

        // Take ownership so handlers can call back into &mut self.
        let current = std::mem::replace(&mut self.input, InputMode::Normal);

        match current {
            InputMode::Search(mut buf) => {
                match key.code {
                    KeyCode::Esc => { /* close, leave Normal */ }
                    KeyCode::Enter => {
                        let q = if buf.trim().is_empty() {
                            None
                        } else {
                            Some(buf)
                        };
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
                    _ => {
                        self.input = InputMode::Search(buf);
                    }
                }
                return Ok(RunOutcome::Continue);
            }
            InputMode::PickerOverlay { kind, mut picker } => {
                match key.code {
                    KeyCode::Esc => { /* close */ }
                    KeyCode::Enter => {
                        // No match → close overlay without clearing existing chip.
                        if let Some(pick) = picker.confirm() {
                            match kind {
                                PickerKind::Project => self.apply_project(Some(pick), conn)?,
                                PickerKind::Tag => self.apply_tag(Some(pick), conn)?,
                                PickerKind::File => self.apply_file(Some(pick), conn)?,
                            }
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        picker.move_down();
                        self.input = InputMode::PickerOverlay { kind, picker };
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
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
                    _ => {
                        self.input = InputMode::PickerOverlay { kind, picker };
                    }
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

        // Ctrl-C / Ctrl-D quit — the universal terminal escape hatch.
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('d'))
        {
            return Ok(RunOutcome::Quit);
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Char('Q') => return Ok(RunOutcome::Quit),
            KeyCode::Char('?') => {
                self.open_help();
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                self.initial_load(conn)?;
                self.warm_detail(conn)?;
            }
            KeyCode::Char('/') => {
                self.open_search();
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_selection(1);
                self.warm_detail(conn)?;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.move_selection(-1);
                self.warm_detail(conn)?;
            }
            KeyCode::PageDown => {
                self.move_selection(10);
                self.warm_detail(conn)?;
            }
            KeyCode::PageUp => {
                self.move_selection(-10);
                self.warm_detail(conn)?;
            }
            KeyCode::Char('g') => {
                self.jump_first();
                self.warm_detail(conn)?;
            }
            KeyCode::Char('G') => {
                self.jump_last();
                self.warm_detail(conn)?;
            }
            KeyCode::Enter => {
                self.warm_detail(conn)?;
                self.open_detail_modal();
            }
            KeyCode::Tab => {
                self.swap_focus();
            }
            KeyCode::Char('1') => {
                self.focus = Pane::Top;
            }
            KeyCode::Char('2') => {
                self.focus = Pane::Bottom;
            }
            KeyCode::Char('S') => {
                self.set_mode(Mode::Sessions, conn)?;
            }
            KeyCode::Char('F') => {
                self.set_mode(Mode::Files, conn)?;
            }
            KeyCode::Char('T') => {
                self.set_mode(Mode::Tags, conn)?;
            }
            KeyCode::Char('U') => {
                self.set_mode(Mode::Unresolved, conn)?;
            }
            KeyCode::Char('s') => {
                self.cycle_source(conn)?;
            }
            KeyCode::Char('w') | KeyCode::Char('W') => {
                self.cycle_window(conn)?;
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                self.open_picker(PickerKind::Project, conn)?;
            }
            KeyCode::Char('t') => {
                self.open_picker(PickerKind::Tag, conn)?;
            }
            KeyCode::Char('f') => {
                self.open_picker(PickerKind::File, conn)?;
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                self.do_copy_resume()?;
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                if let Some(cmd) = self.build_resume_command() {
                    return Ok(RunOutcome::PrintAndExit(cmd));
                }
            }
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.do_copy_session_id()?;
            }
            KeyCode::Backspace => {
                self.clear_last_chip(conn)?;
            }
            KeyCode::Char('X') => {
                self.clear_all_chips(conn)?;
            }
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
        let Some(row) = self.selected_session() else {
            return Ok(());
        };
        let (cmd, warn) = actions::resume_command(row);
        actions::copy_to_clipboard(&cmd)?;
        let preview: String = if cmd.chars().count() > 40 {
            let mut p: String = cmd.chars().take(40).collect();
            p.push('…');
            p
        } else {
            cmd.clone()
        };
        let transient = warn.is_some();
        self.status = StatusLine {
            text: match warn {
                Some(w) => format!("copied: {preview} ({w})"),
                None => format!("copied: {preview}"),
            },
            transient,
        };
        Ok(())
    }

    fn do_copy_session_id(&mut self) -> Result<()> {
        let Some(row) = self.selected_session() else {
            return Ok(());
        };
        actions::copy_to_clipboard(&row.session_id)?;
        self.status = StatusLine {
            text: format!("copied id: {}", row.session_id),
            transient: false,
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests_nav {
    use super::*;

    fn populated(n: usize) -> AppState {
        let mut s = AppState::empty();
        for i in 0..n {
            s.all_sessions.push(SessionRow {
                session_id: format!("s{i}"),
                source: Source::Cc,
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
