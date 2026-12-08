/// What the person did to a list field in one frame. `Set` is a list with one record's key changed; the others name
/// the record, so the open record can follow.
#[derive(Debug, Clone, PartialEq)]
pub enum ListChange {
    /// The person clicked a row: it opens, or closes when it is the open one. The list itself does not change.
    Toggle(usize),
    Set(hcl::Value),
    Add,
    Remove(usize),
    Move {
        from: usize,
        to: usize,
    },
}
