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
            Constraint::Length(1), // header chip bar
            Constraint::Min(8),    // top pane
            Constraint::Min(4),    // bottom pane
            Constraint::Length(1), // footer
        ])
        .split(area);

    header::render(state, chunks[0], buf);

    match state.mode {
        Mode::Sessions => sessions::render(state, chunks[1], buf),
        Mode::Files => files::render(state, chunks[1], buf),
        Mode::Tags => tags::render(state, chunks[1], buf),
        Mode::Unresolved => unresolved::render(state, chunks[1], buf),
    }

    detail::render(state, chunks[2], buf);
    footer::render(state, chunks[3], buf);

    // Search is rendered inline by `footer::render`.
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
