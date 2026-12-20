use crate::structs::descriptor::Chord;

/// The chords of one fallback level: each keeps the same number of the held Ctrl, Shift and Alt. At most three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallbackLevel {
    chords: [Chord; 3],
    len: usize,
}

impl FallbackLevel {
    pub(crate) fn new(fill: Chord) -> Self {
        Self { chords: [fill; 3], len: 0 }
    }

    pub(crate) fn push(&mut self, chord: Chord) {
        if let Some(slot) = self.chords.get_mut(self.len) {
            *slot = chord;
            self.len += 1;
        }
    }

    pub fn chords(&self) -> &[Chord] {
        &self.chords[..self.len]
    }
}
