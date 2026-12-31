/// One card of search results. The numbers are indexes into the descriptor that was searched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchGroup {
    /// Fields of `settings[section]`, best first.
    Settings { section: usize, fields: Vec<usize> },
    /// Entries of `keybinds`, best first.
    Keybinds { actions: Vec<usize> },
}
