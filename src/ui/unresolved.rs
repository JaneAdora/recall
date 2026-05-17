//! Unresolved mode: sessions with non-empty unresolved_threads.

use crate::app::AppState;
use crate::model::Pane;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, StatefulWidget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let items: Vec<ListItem> = state
        .visible
        .iter()
        .enumerate()
        .map(|(rank, &idx)| {
            let row = &state.all_sessions[idx];
            let focused = rank == state.selected && state.focus == Pane::Top;
            let prefix = if focused {
                theme::FOCUS_MARKER
            } else {
                theme::UNFOCUSED_PREFIX
            };
            let style = if focused {
                theme::active_row()
            } else {
                Style::default()
            };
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
    let mut list_state = ListState::default();
    if !state.visible.is_empty() {
        list_state.select(Some(state.selected.min(state.visible.len() - 1)));
    }
    StatefulWidget::render(list, area, buf, &mut list_state);
}
