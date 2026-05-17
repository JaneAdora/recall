//! One-line wrapped footer with the active keymap, modulated by current state.
//! When InputMode::Search is active, replaces the keymap with a "/ <buf>"
//! prompt so the user has visual feedback while typing.

use crate::app::{AppState, InputMode};
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let line = if let InputMode::Search(buf_text) = &state.input {
        Line::from(vec![
            Span::styled("/", theme::status_line()),
            Span::raw(buf_text.clone()),
            Span::styled("_", theme::status_line()),
            Span::raw("  (Esc to cancel · Enter to search)"),
        ])
    } else if !state.status.text.is_empty() {
        if state.status.transient {
            Line::styled(state.status.text.clone(), theme::status_line())
        } else {
            Line::from(state.status.text.clone())
        }
    } else {
        Line::from("↑↓ ↵ / S F T U  p s t f w  c o y r X ? q")
    };
    Paragraph::new(line)
        .style(Style::default())
        .render(area, buf);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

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
    fn keymap_renders_when_status_empty() {
        let state = AppState::empty();
        let area = Rect::new(0, 0, 80, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = buffer_text(&buf);
        assert!(s.contains("q"));
    }

    #[test]
    fn status_overrides_keymap() {
        let mut state = AppState::empty();
        state.status.text = "copied: …".into();
        let area = Rect::new(0, 0, 80, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = buffer_text(&buf);
        assert!(s.contains("copied"));
    }

    #[test]
    fn search_prompt_renders() {
        let mut state = AppState::empty();
        state.input = InputMode::Search("hello".into());
        let area = Rect::new(0, 0, 80, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = buffer_text(&buf);
        assert!(s.contains("hello"));
        assert!(s.contains("Esc"));
    }
}
