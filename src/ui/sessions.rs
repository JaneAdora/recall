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
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, StatefulWidget};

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
    let mut list_state = ListState::default();
    if !state.visible.is_empty() {
        list_state.select(Some(state.selected.min(state.visible.len() - 1)));
    }
    StatefulWidget::render(list, area, buf, &mut list_state);
}

fn build_line(
    row: &crate::model::SessionRow,
    now: &Timestamp,
    cols: Columns,
    focused: bool,
) -> Line<'static> {
    let prefix = if focused {
        theme::FOCUS_MARKER
    } else {
        theme::UNFOCUSED_PREFIX
    };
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

    let style = if focused {
        theme::active_row()
    } else {
        Style::default()
    };
    Line::from(Span::styled(body, style))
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
    let Some(t) = t else {
        return "?".into();
    };
    let secs = (now.as_second() - t.as_second()).max(0);
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    let weeks = days / 7;
    if compact {
        if weeks >= 1 {
            return format!("{weeks}w");
        }
        if days >= 1 {
            return format!("{days}d");
        }
        if hours >= 1 {
            return format!("{hours}h");
        }
        return format!("{mins}m");
    }
    if weeks >= 1 {
        format!("{weeks}w")
    } else if days >= 1 {
        format!("{days}d")
    } else if hours >= 1 {
        format!("{hours}h")
    } else {
        format!("{mins}m")
    }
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
            started_at: Timestamp::now()
                .checked_sub(jiff::SignedDuration::from_secs(5 * 60))
                .ok(),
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
