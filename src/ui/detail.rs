//! Bottom-pane detail of the focused session. Used by all four modes.

use crate::app::AppState;
use crate::model::{Pane, SessionRow};
use crate::ui::theme;
use jiff::Timestamp;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Widget, Wrap};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let Some(row) = state.selected_session() else {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(Line::styled(" DETAIL ", theme::pane_header()));
        let msg = match state.mode {
            crate::model::Mode::Files | crate::model::Mode::Tags => {
                "(Files/Tags drill-in coming in v1.1 — switch to Sessions [S] for full detail)"
            }
            _ => "(no selection)",
        };
        Paragraph::new(msg).block(block).render(area, buf);
        return;
    };

    let lines = render_lines(row, state);
    let title = format!(" SESSION · {} ", row.project_display());
    let border_style = if state.focus == Pane::Bottom {
        theme::pane_border_focused()
    } else {
        Style::default()
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(Line::styled(title, theme::pane_header()));
    Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .render(area, buf);
}

fn render_lines(row: &SessionRow, state: &AppState) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let now = Timestamp::now();
    let age = row
        .started_at
        .map(|t| {
            let s = (now.as_second() - t.as_second()).max(0);
            humanize_secs(s)
        })
        .unwrap_or_else(|| "?".to_string());
    out.push(Line::from(format!(
        "{} · {} · {} ago · {} msgs · {} tools",
        row.title,
        row.source.as_str(),
        age,
        row.message_count,
        row.tool_use_count
    )));
    if !row.summary.is_empty() {
        out.push(Line::from(""));
        out.push(Line::from(format!("Summary: {}", row.summary)));
    }
    let extras = state.detail_cache.get(&row.session_id);
    let tags: Vec<String> = extras.map(|d| d.tags.clone()).unwrap_or_default();
    if !tags.is_empty() {
        out.push(Line::from(""));
        let mut spans = vec![Span::raw("Tags: ")];
        for (i, t) in tags.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw(", "));
            }
            spans.push(Span::styled(t.clone(), theme::tag_chip()));
        }
        out.push(Line::from(spans));
    }
    let files: Vec<String> = extras
        .map(|d| {
            d.files
                .iter()
                .map(|f| format!("{} ({})", f.file_path, f.action))
                .collect()
        })
        .unwrap_or_default();
    if !files.is_empty() {
        out.push(Line::from(""));
        out.push(Line::from(format!("Files: {}", files.join(", "))));
    }
    if !row.unresolved_threads.is_empty() {
        out.push(Line::from(""));
        out.push(Line::styled(
            format!("Unresolved ({}):", row.unresolved_threads.len()),
            theme::unresolved_badge(),
        ));
        for t in &row.unresolved_threads {
            out.push(Line::from(format!("  {} {}", theme::UNRESOLVED_BADGE, t)));
        }
    }
    out
}

fn humanize_secs(secs: i64) -> String {
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    if days >= 1 {
        format!("{days}d")
    } else if hours >= 1 {
        format!("{hours}h")
    } else if mins >= 1 {
        format!("{mins}m")
    } else {
        format!("{secs}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SessionRow, Source};

    #[test]
    fn detail_renders_known_session() {
        let mut state = AppState::empty();
        state.all_sessions = vec![SessionRow {
            session_id: "x".into(),
            source: Source::Cc,
            project_path: "/p".into(),
            cwd: "".into(),
            git_branch: None,
            model: "".into(),
            started_at: Timestamp::now()
                .checked_sub(jiff::SignedDuration::from_secs(5 * 60))
                .ok(),
            ended_at: None,
            duration_seconds: 0,
            message_count: 10,
            tool_use_count: 2,
            title: "demo".into(),
            summary: "doing stuff".into(),
            accomplishments: vec![],
            unresolved_threads: vec!["x".into()],
            key_decisions: vec![],
            technologies: vec![],
            jsonl_path: "".into(),
        }];
        state.visible = vec![0];
        let area = Rect::new(0, 0, 80, 20);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = (0..buf.area().height)
            .flat_map(|y| (0..buf.area().width).map(move |x| (x, y)))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect::<String>();
        assert!(s.contains("demo"));
        assert!(s.contains("Summary"));
        assert!(s.contains("Unresolved"));
    }
}
