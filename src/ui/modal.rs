//! Centered modal overlays: help (?), picker (p/t/f via picker overlay),
//! and full-screen detail (Enter).

use crate::picker::Picker;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Clear, List, ListItem, ListState, Paragraph, StatefulWidget, Widget, Wrap,
};

pub const HELP_TEXT: &str = "\
recall — Claude session browser

Navigation:
  ↑ ↓ j k   move selection
  PgUp/Dn   page
  g / G     first / last
  Tab 1 2   swap focus (top / bottom)
  Enter     full detail modal

Modes (uppercase = swap):
  S  Sessions     F  Files
  T  Tags         U  Unresolved

Filters (lowercase = chip):
  /         FTS5 search (passes AND/OR/NOT/\"…\" through to SQLite)
  p t f     pick project / tag / file
  s w       cycle source / window
  Backspace clear last chip (uppercase X clears all)

Actions:
  c         copy resume command (OSC 52)
  o         print resume command and exit
  y         copy session id
  r         refresh
  ?         this help
  q         quit

Notes:
  - The four mode keys S/F/T/U do NOT alias to s/f/t/u.
  - The lowercase command keys (c o y r q p w) have uppercase aliases.";

pub fn render_help(area: Rect, buf: &mut Buffer) {
    let modal = centered(area, 70, 22);
    Clear.render(modal, buf);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(Line::styled(" Help ", theme::pane_header()));
    Paragraph::new(HELP_TEXT)
        .block(block)
        .wrap(Wrap { trim: false })
        .render(modal, buf);
}

pub fn render_picker(picker: &Picker, label: &str, area: Rect, buf: &mut Buffer) {
    let modal = centered(area, 60, 20);
    Clear.render(modal, buf);
    let outer = Block::default()
        .borders(Borders::ALL)
        .title(Line::styled(format!(" {label} "), theme::pane_header()));
    let inner = outer.inner(modal);
    outer.render(modal, buf);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(1)])
        .split(inner);

    let query_line = Line::from(vec![
        Span::styled("> ", theme::status_line()),
        Span::raw(picker.query.clone()),
    ]);
    Paragraph::new(query_line).render(chunks[0], buf);

    let items: Vec<ListItem> = picker
        .visible()
        .iter()
        .enumerate()
        .map(|(rank, s)| {
            let style = if rank == picker.selected {
                theme::active_row()
            } else {
                Style::default()
            };
            let marker = if rank == picker.selected {
                theme::FOCUS_MARKER
            } else {
                theme::UNFOCUSED_PREFIX
            };
            ListItem::new(Line::from(Span::styled(format!("{marker}{s}"), style)))
        })
        .collect();
    let visible_len = items.len();
    let list = List::new(items);
    let mut list_state = ListState::default();
    if visible_len > 0 {
        list_state.select(Some(picker.selected.min(visible_len - 1)));
    }
    StatefulWidget::render(list, chunks[1], buf, &mut list_state);
}

pub fn render_detail_modal(lines: Vec<Line<'static>>, area: Rect, buf: &mut Buffer) {
    let modal = centered(area, 80, 28);
    Clear.render(modal, buf);
    let block = Block::default().borders(Borders::ALL).title(Line::styled(
        " Session detail (Esc to close) ",
        theme::pane_header(),
    ));
    Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .render(modal, buf);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2));
    let h = h.min(area.height.saturating_sub(2));
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer_text(buf: &Buffer) -> String {
        let mut s = String::new();
        for y in 0..buf.area().height {
            for x in 0..buf.area().width {
                s.push_str(buf[(x, y)].symbol());
            }
        }
        s
    }

    #[test]
    fn help_renders() {
        let area = Rect::new(0, 0, 80, 30);
        let mut buf = Buffer::empty(area);
        render_help(area, &mut buf);
        let s = buffer_text(&buf);
        assert!(s.contains("Help"));
        assert!(s.contains("Sessions"));
    }

    #[test]
    fn picker_renders() {
        let p = Picker::new(vec!["alpha".into(), "beta".into()]);
        let area = Rect::new(0, 0, 80, 30);
        let mut buf = Buffer::empty(area);
        render_picker(&p, "Project", area, &mut buf);
        let s = buffer_text(&buf);
        assert!(s.contains("Project"));
        assert!(s.contains("alpha"));
    }
}
