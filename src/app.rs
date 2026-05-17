//! Single source of mutable application state. The only mutator in the crate.
//! For now: holds enough fields that the ui/* modules can render against
//! &AppState. Handler functions are added in later tasks.

use crate::config::SavedState;
use crate::db::sessions::LoadStats;
use crate::model::{DetailExtras, FileAgg, Filters, Mode, Pane, SessionRow, TagAgg};
use jiff::Timestamp;
use std::collections::{HashMap, VecDeque};

pub struct AppState {
    pub mode: Mode,
    pub filters: Filters,
    pub all_sessions: Vec<SessionRow>,
    pub visible: Vec<usize>,
    pub files_agg: Vec<FileAgg>,
    pub tags_agg: Vec<TagAgg>,
    pub selected: usize,
    /// Session highlighted in the bottom detail pane. In Sessions/Unresolved
    /// modes this equals the top-pane selection. In Files/Tags modes this
    /// stays None for v1 (drill-in deferred to v1.1).
    pub selected_session_id: Option<String>,
    pub focus: Pane,
    /// Bounded LRU of per-session detail extras.
    pub detail_cache: HashMap<String, DetailExtras>,
    /// Insertion order tracking for LRU eviction. Front = oldest.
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

#[derive(Debug, Clone)]
pub enum InputMode {
    Normal,
    Search(String),
    Help,
    DetailModal(Vec<ratatui::text::Line<'static>>),
    PickerOverlay {
        kind: PickerKind,
        picker: crate::picker::Picker,
    },
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum PickerKind {
    Project,
    Tag,
    File,
}

impl Default for InputMode {
    fn default() -> Self {
        InputMode::Normal
    }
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

    /// Currently focused session for the detail pane.
    /// - Sessions/Unresolved: top-pane selection.
    /// - Files/Tags (v1): None (drill-in deferred to v1.1).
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
