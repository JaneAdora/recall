//! Generic substring-match picker. Backs the p/t/f filter overlays.
//! Capped at 500 candidates (top-N by caller); FTS5 covers the long tail.

#[derive(Debug, Clone)]
pub struct Picker {
    pub all: Vec<String>,
    pub query: String,
    pub selected: usize,
}

impl Picker {
    pub fn new(candidates: Vec<String>) -> Self {
        Self {
            all: candidates,
            query: String::new(),
            selected: 0,
        }
    }

    pub fn visible(&self) -> Vec<&str> {
        if self.query.is_empty() {
            return self.all.iter().map(|s| s.as_str()).collect();
        }
        let q = self.query.to_lowercase();
        self.all
            .iter()
            .filter(|s| s.to_lowercase().contains(&q))
            .map(|s| s.as_str())
            .collect()
    }

    pub fn move_down(&mut self) {
        let max = self.visible().len().saturating_sub(1);
        if self.selected < max {
            self.selected += 1;
        }
    }

    pub fn move_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    pub fn type_char(&mut self, c: char) {
        self.query.push(c);
        self.selected = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    pub fn confirm(&self) -> Option<String> {
        self.visible().get(self.selected).map(|s| s.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(items: &[&str]) -> Picker {
        Picker::new(items.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn empty_query_returns_all() {
        let p = pick(&["alpha", "beta", "gamma"]);
        assert_eq!(p.visible(), vec!["alpha", "beta", "gamma"]);
    }

    #[test]
    fn substring_filters_case_insensitive() {
        let mut p = pick(&["Alpha", "beta", "ALPACA"]);
        p.type_char('a');
        p.type_char('l');
        assert_eq!(p.visible(), vec!["Alpha", "ALPACA"]);
    }

    #[test]
    fn selection_clamps_to_visible_len() {
        let mut p = pick(&["a", "b", "c"]);
        for _ in 0..10 {
            p.move_down();
        }
        assert_eq!(p.selected, 2);
    }

    #[test]
    fn confirm_returns_visible_selection() {
        let mut p = pick(&["one", "two", "three"]);
        p.move_down();
        assert_eq!(p.confirm().as_deref(), Some("two"));
    }

    #[test]
    fn confirm_none_when_no_matches() {
        let mut p = pick(&["alpha"]);
        p.type_char('x');
        assert!(p.confirm().is_none());
    }

    #[test]
    fn type_resets_selection() {
        let mut p = pick(&["alpha", "beta"]);
        p.move_down();
        assert_eq!(p.selected, 1);
        p.type_char('a');
        assert_eq!(p.selected, 0);
    }
}
