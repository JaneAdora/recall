//! Tags mode: tag ranked by session_count.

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
        .tags_agg
        .iter()
        .enumerate()
        .map(|(rank, agg)| {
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
            let body = format!(
                "{prefix}{count:>4}  {tag}",
                count = agg.session_count,
                tag = agg.tag
            );
            Line::from(Span::styled(body, style))
        })
        .map(ListItem::new)
        .collect();

    let title = format!(" TAGS ({}) ", state.tags_agg.len());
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
    if !state.tags_agg.is_empty() {
        list_state.select(Some(state.selected.min(state.tags_agg.len() - 1)));
    }
    StatefulWidget::render(list, area, buf, &mut list_state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TagAgg;

    #[test]
    fn render_smoke() {
        let mut state = AppState::empty();
        state.tags_agg = vec![
            TagAgg {
                tag: "feature".into(),
                session_count: 4,
            },
            TagAgg {
                tag: "bug-fix".into(),
                session_count: 2,
            },
        ];
        let area = Rect::new(0, 0, 80, 10);
        let mut buf = Buffer::empty(area);
        render(&state, area, &mut buf);
        let s = (0..buf.area().height)
            .flat_map(|y| (0..buf.area().width).map(move |x| (x, y)))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect::<String>();
        assert!(s.contains("feature"));
        assert!(s.contains("bug-fix"));
    }
}
