//! Bottom-pane detail of the focused session. Used by all four modes.

use crate::app::AppState;
use crate::model::{FileAction, Pane, SessionRow};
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

pub(crate) fn render_lines(row: &SessionRow, state: &AppState) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let now = Timestamp::now();
    let age = row
        .started_at
        .map(|t| humanize_secs((now.as_second() - t.as_second()).max(0)))
        .unwrap_or_else(|| "?".to_string());

    // Title + source chip.
    out.push(Line::from(vec![
        Span::styled(row.title.clone(), theme::active_row()),
        Span::raw("  "),
        Span::styled(format!(" {} ", row.source.as_str()), theme::chip()),
    ]));

    // Dim metadata line.
    let mut meta = format!("{age} ago · {} msgs · {} tools", row.message_count, row.tool_use_count);
    if row.duration_seconds > 0 {
        meta.push_str(&format!(" · {}", humanize_secs(row.duration_seconds as i64)));
    }
    if !row.model.is_empty() {
        meta.push_str(&format!(" · {}", row.model));
    }
    if let Some(b) = row.git_branch.as_deref().filter(|b| !b.is_empty()) {
        meta.push_str(&format!(" · ⎇ {b}"));
    }
    out.push(Line::styled(meta, theme::dim()));

    if !row.summary.is_empty() {
        push_label(&mut out, "Summary");
        out.push(Line::from(row.summary.clone()));
    }

    if !row.technologies.is_empty() {
        push_label(&mut out, "Tech");
        out.push(chips(&row.technologies, theme::chip()));
    }

    let extras = state.detail_cache.get(&row.session_id);
    let tags: Vec<String> = extras.map(|d| d.tags.clone()).unwrap_or_default();
    if !tags.is_empty() {
        push_label(&mut out, "Tags");
        out.push(chips(&tags, theme::tag_chip()));
    }

    if !row.accomplishments.is_empty() {
        push_label(&mut out, "Done");
        for a in &row.accomplishments {
            out.push(Line::from(vec![
                Span::styled("  • ", theme::dim()),
                Span::raw(a.clone()),
            ]));
        }
    }

    if !row.key_decisions.is_empty() {
        push_label(&mut out, "Decisions");
        for d in &row.key_decisions {
            out.push(Line::from(vec![
                Span::styled("  • ", theme::dim()),
                Span::styled(d.decision.clone(), theme::active_row()),
            ]));
            if !d.rationale.is_empty() {
                out.push(Line::from(vec![
                    Span::raw("    "),
                    Span::styled(d.rationale.clone(), theme::dim()),
                ]));
            }
        }
    }

    let files = extras.map(|d| d.files.clone()).unwrap_or_default();
    if !files.is_empty() {
        push_label(&mut out, "Files");
        for f in &files {
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::raw(f.file_path.clone()),
                Span::raw("  "),
                Span::styled(f.action.to_string(), action_style(&f.action)),
            ]));
        }
    }

    if !row.unresolved_threads.is_empty() {
        push_label(&mut out, &format!("Unresolved ({})", row.unresolved_threads.len()));
        for t in &row.unresolved_threads {
            out.push(Line::from(vec![
                Span::styled(format!("  {} ", theme::UNRESOLVED_BADGE), theme::unresolved_badge()),
                Span::raw(t.clone()),
            ]));
        }
    }
    out
}

/// Blank line + a styled section label.
fn push_label(out: &mut Vec<Line<'static>>, label: &str) {
    out.push(Line::from(""));
    out.push(Line::styled(label.to_string(), theme::pane_header()));
}

/// One line of pill-style chips.
fn chips(items: &[String], style: Style) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(format!(" {it} "), style));
    }
    Line::from(spans)
}

/// Color a file action: writes/edits accented, reads/searches dim.
fn action_style(a: &FileAction) -> Style {
    match a {
        FileAction::Write | FileAction::Edit => theme::status_line(),
        _ => theme::dim(),
    }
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
