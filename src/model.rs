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
    fn default() -> Self {
        Mode::Sessions
    }
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Sessions => "Sessions",
            Mode::Files => "Files",
            Mode::Tags => "Tags",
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
    fn default() -> Self {
        Window::Days30
    }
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
    /// jiff 0.2 forbids day-spans on bare `Timestamp` (no calendar).
    /// Compute as `SignedDuration` seconds. Returns None on overflow.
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
            FileAction::Read => f.write_str("read"),
            FileAction::Write => f.write_str("write"),
            FileAction::Edit => f.write_str("edit"),
            FileAction::Grep => f.write_str("grep"),
            FileAction::Glob => f.write_str("glob"),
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
    fn window_cutoff_days30_is_30_days_before_now() {
        let now = Timestamp::from_second(1_700_000_000).unwrap();
        let cutoff = Window::Days30.cutoff(now).unwrap();
        assert_eq!(now.as_second() - cutoff.as_second(), 30 * 86_400);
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

    #[test]
    fn file_action_display() {
        assert_eq!(format!("{}", FileAction::Read), "read");
        assert_eq!(format!("{}", FileAction::Edit), "edit");
        assert_eq!(format!("{}", FileAction::Other("rename".into())), "rename");
    }

    #[test]
    fn mode_label() {
        assert_eq!(Mode::Sessions.label(), "Sessions");
        assert_eq!(Mode::Unresolved.label(), "Unresolved");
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
