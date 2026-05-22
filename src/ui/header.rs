//! Header bar: filter chips + brand mark, right-aligned.

use crate::app::AppState;
use crate::model::Window;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

pub fn render(state: &AppState, area: Rect, buf: &mut Buffer) {
    let mut chips: Vec<Span> = Vec::new();
    chips.push(Span::styled(
        state.mode.label().to_string(),
        theme::pane_header(),
    ));
    chips.push(Span::raw("  "));

    if let Some(src) = state.filters.source {
        chips.push(Span::styled(
            format!("src:{}  ", src.as_str()),
            theme::chip(),
        ));
    }
    if let Some(p) = &state.filters.project {
        chips.push(Span::styled(
            format!("proj:{}  ", trim_tail(p, 29)),
            theme::chip(),
        ));
    }
    if let Some(t) = &state.filters.tag {
        chips.push(Span::styled(format!("tag:{t}  "), theme::chip()));
    }
    if let Some(f) = &state.filters.file {
        chips.push(Span::styled(
            format!("file:{}  ", trim_tail(f, 29)),
            theme::chip(),
        ));
    }
    if let Some(q) = &state.filters.fts_query {
        chips.push(Span::styled(format!("/{q}  "), theme::chip()));
    }
    let window_label = match state.filters.window {
        Window::Days7 => "win:7d",
        Window::Days30 => "win:30d",
        Window::Days90 => "win:90d",
        Window::All => "win:all",
    };
    chips.push(Span::styled(format!("{window_label}  "), theme::chip()));

    let chip_width: usize = chips.iter().map(|s| s.content.chars().count()).sum();
    let brand = theme::BRAND_MARK;
    let brand_w = brand.chars().count();
    let total = area.width as usize;
    if chip_width + brand_w < total {
        let pad = total - chip_width - brand_w;
        chips.push(Span::raw(" ".repeat(pad)));
        chips.push(Span::styled(brand, Style::default().fg(theme::pink())));
    }
    let line = Line::from(chips);
    Paragraph::new(line).render(area, buf);
}

/// Keep the last `max` chars of `s`, prefixed with `…` if truncated.
/// Char-safe so multi-byte paths don't panic on byte boundaries.
fn trim_tail(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let tail: String = s.chars().skip(count - max).collect();
    format!("…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Source, Window};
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
    fn renders_default_state_without_panic() {
        let mut state = AppState::empty();
        state.filters.window = Window::Days30;
        let area = Rect::new(0, 0, 80, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let content = buffer_text(&buf);
        assert!(content.contains("win:30d"));
    }

    #[test]
    fn renders_all_chips() {
        let mut state = AppState::empty();
        state.filters.source = Some(Source::Hermes);
        state.filters.project = Some("/p".into());
        state.filters.tag = Some("feature".into());
        state.filters.fts_query = Some("err".into());
        let area = Rect::new(0, 0, 120, 1);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let c = buffer_text(&buf);
        for needle in ["src:hermes", "proj:/p", "tag:feature", "/err"] {
            assert!(c.contains(needle), "missing chip: {needle}\nfull: {c}");
        }
    }
}
