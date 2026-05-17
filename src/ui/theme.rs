//! Rep Cap palette + ratatui Style helpers. Mirror of wt's theme.rs.

use ratatui::style::{Color, Modifier, Style};

pub const PINK: Color = Color::Rgb(0xe8, 0x8b, 0x9f);
pub const LAVENDER: Color = Color::Rgb(0xc5, 0xa3, 0xff);
pub const MAGENTA: Color = Color::Rgb(0xff, 0x6e, 0xc7);

pub fn pane_header() -> Style {
    Style::default().fg(LAVENDER).add_modifier(Modifier::BOLD)
}

pub fn pane_border_focused() -> Style {
    Style::default().fg(MAGENTA)
}

pub fn active_row() -> Style {
    Style::default().fg(PINK).add_modifier(Modifier::BOLD)
}

pub fn unresolved_badge() -> Style {
    Style::default().fg(MAGENTA)
}

pub fn chip() -> Style {
    Style::default().fg(LAVENDER)
}

pub fn tag_chip() -> Style {
    Style::default().fg(PINK)
}

pub fn status_line() -> Style {
    Style::default().fg(MAGENTA)
}

#[allow(dead_code)]
pub fn dim() -> Style {
    Style::default().add_modifier(Modifier::DIM)
}

pub const FOCUS_MARKER: &str = "▸ ";
pub const UNFOCUSED_PREFIX: &str = "  ";
pub const UNRESOLVED_BADGE: &str = "⚠";
pub const BRAND_MARK: &str = "📚 recall";
