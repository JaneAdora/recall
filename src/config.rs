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
    let Some(path) = config_path() else {
        return SavedState::default();
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(_) => return SavedState::default(),
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save(state: &SavedState) -> std::io::Result<()> {
    let Some(path) = config_path() else {
        return Ok(());
    };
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
