use crate::structs::descriptor::{Chord, FallbackLevel};

/// The fallback chords of a pressed chord, one level at a time: the chords that keep all but one of the held Ctrl,
/// Shift and Alt first, the bare key last. The key and F3 never change. A chord with no Ctrl, Shift or Alt has no
/// levels.
#[derive(Debug, Clone, Copy)]
pub struct FallbackLevels {
    base: Chord,
    held: u8,
    // how many modifiers the next level keeps, plus one; zero when done
    next: u32,
}

impl FallbackLevels {
    const CTRL: u8 = 1;
    const SHIFT: u8 = 2;
    const ALT: u8 = 4;

    pub(crate) fn new(base: Chord) -> Self {
        let held = Self::bits(base);
        Self { base, held, next: held.count_ones() }
    }

    fn bits(chord: Chord) -> u8 {
        (u8::from(chord.ctrl) * Self::CTRL) | (u8::from(chord.shift) * Self::SHIFT) | (u8::from(chord.alt) * Self::ALT)
    }

    fn with_bits(&self, bits: u8) -> Chord {
        Chord { ctrl: bits & Self::CTRL != 0, shift: bits & Self::SHIFT != 0, alt: bits & Self::ALT != 0, ..self.base }
    }
}

impl Iterator for FallbackLevels {
    type Item = FallbackLevel;

    fn next(&mut self) -> Option<FallbackLevel> {
        if self.next == 0 {
            return None;
        }
        self.next -= 1;
        let keep = self.next;
        let mut level = FallbackLevel::new(self.base);
        // every subset of the held bits, largest first; the held set itself is skipped
        let mut subset = self.held;
        loop {
            subset = subset.wrapping_sub(1) & self.held;
            if subset.count_ones() == keep {
                level.push(self.with_bits(subset));
            }
            if subset == 0 {
                break;
            }
        }
        Some(level)
    }
}
