//! Width-responsive column selection for the Sessions list.

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Columns {
    Full,
    Compact,
    DropProject,
    Tight,
    TooNarrow,
}

pub fn choose_columns(width: u16) -> Columns {
    match width {
        w if w >= 80 => Columns::Full,
        w if w >= 60 => Columns::Compact,
        w if w >= 40 => Columns::DropProject,
        w if w >= 30 => Columns::Tight,
        _ => Columns::TooNarrow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundaries() {
        assert_eq!(choose_columns(0), Columns::TooNarrow);
        assert_eq!(choose_columns(29), Columns::TooNarrow);
        assert_eq!(choose_columns(30), Columns::Tight);
        assert_eq!(choose_columns(39), Columns::Tight);
        assert_eq!(choose_columns(40), Columns::DropProject);
        assert_eq!(choose_columns(59), Columns::DropProject);
        assert_eq!(choose_columns(60), Columns::Compact);
        assert_eq!(choose_columns(79), Columns::Compact);
        assert_eq!(choose_columns(80), Columns::Full);
        assert_eq!(choose_columns(200), Columns::Full);
    }
}
