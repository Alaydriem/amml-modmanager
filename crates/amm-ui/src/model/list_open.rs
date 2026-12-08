use egui::Id;

use crate::AmmId;

/// Which record of each list field is open: at most one per list. The book holds at most `CAPACITY` lists; opening a
/// record of one more list forgets the list that was opened longest ago.
#[derive(Debug, Clone, Default)]
pub struct ListOpen {
    // oldest first
    lists: Vec<(Id, usize)>,
}

impl ListOpen {
    pub const CAPACITY: usize = 32;

    pub fn new() -> Self {
        Self::default()
    }

    /// The book of `ctx`, empty until a list opens a record.
    pub fn load(ctx: &egui::Context) -> Self {
        ctx.data(|data| data.get_temp::<Self>(Id::unique(AmmId::ListOpen))).unwrap_or_default()
    }

    /// Keeps this book in `ctx` for the next frame.
    pub fn store(self, ctx: &egui::Context) {
        ctx.data_mut(|data| data.insert_temp(Id::unique(AmmId::ListOpen), self));
    }

    /// How many lists have an open record.
    pub fn len(&self) -> usize {
        self.lists.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }

    /// The open record of `list`.
    pub fn index(&self, list: Id) -> Option<usize> {
        self.lists.iter().find(|(known, _)| *known == list).map(|(_, index)| *index)
    }

    /// Opens record `index` of `list`, or closes it when it is the open one.
    pub fn toggle(&mut self, list: Id, index: usize) {
        if self.index(list) == Some(index) {
            self.close(list);
        } else {
            self.open(list, index);
        }
    }

    /// A record was added at `index`: it is the open one.
    pub fn added(&mut self, list: Id, index: usize) {
        self.open(list, index);
    }

    /// The record at `index` was removed: that record closes, and a later open record keeps its place.
    pub fn removed(&mut self, list: Id, index: usize) {
        match self.index(list) {
            Some(open) if open == index => self.close(list),
            Some(open) if open > index => self.open(list, open - 1),
            _ => {}
        }
    }

    /// The record at `from` was moved to `to`: an open moved record stays open, and one between the two shifts by one.
    pub fn moved(&mut self, list: Id, from: usize, to: usize) {
        let Some(open) = self.index(list) else {
            return;
        };
        let now = if open == from {
            to
        } else if from < open && open <= to {
            open - 1
        } else if to <= open && open < from {
            open + 1
        } else {
            open
        };
        self.open(list, now);
    }

    fn open(&mut self, list: Id, index: usize) {
        self.close(list);
        if self.lists.len() >= Self::CAPACITY {
            self.lists.remove(0);
        }
        self.lists.push((list, index));
    }

    fn close(&mut self, list: Id) {
        self.lists.retain(|(known, _)| *known != list);
    }
}
