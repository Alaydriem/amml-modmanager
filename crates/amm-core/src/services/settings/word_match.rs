/// Compares one typed word with one word of a setting. A greater number is a better match.
pub(crate) struct WordMatch;

impl WordMatch {
    const WHOLE: u32 = 5;
    const START: u32 = 4;
    const INSIDE: u32 = 3;
    // all below the step between two places, so the place of a word counts first
    const WHOLE_TYPO: u32 = 2;
    const START_TYPO: u32 = 1;

    // shortest word whose plural counts as the same word
    const PLURAL_LETTERS: usize = 3;
    // shortest typed word that is looked for inside a word
    const INSIDE_LETTERS: usize = 3;
    // shortest typed word that may hold a typing error
    const TYPO_LETTERS: usize = 4;

    /// `typo` also takes one wrong, missing, extra or swapped letter.
    pub fn quality(typed: &[char], word: &[char], typo: bool) -> Option<u32> {
        if typed == word || Self::plural(typed, word) {
            Some(Self::WHOLE)
        } else if word.starts_with(typed) {
            Some(Self::START)
        } else if typed.len() >= Self::INSIDE_LETTERS && word.windows(typed.len()).any(|part| part == typed) {
            Some(Self::INSIDE)
        } else if !typo || typed.len() < Self::TYPO_LETTERS {
            None
        } else if Self::one_error(typed, word) || Self::one_error_but_plural(typed, word) {
            Some(Self::WHOLE_TYPO)
        } else {
            // the start of a longer word: as many letters as typed, one more for a missing letter, or one fewer
            // for an extra letter
            [typed.len() - 1, typed.len(), typed.len() + 1]
                .into_iter()
                .filter_map(|length| word.get(..length))
                .any(|start| Self::one_error(typed, start))
                .then_some(Self::START_TYPO)
        }
    }

    /// True when the two words differ only by an "s" at the end of one.
    pub fn plural(first: &[char], second: &[char]) -> bool {
        let (short, long) = if first.len() < second.len() { (first, second) } else { (second, first) };
        short.len() >= Self::PLURAL_LETTERS && long.strip_suffix(&['s']) == Some(short)
    }

    // one edit, with the "s" at the end of one word left out
    fn one_error_but_plural(typed: &[char], word: &[char]) -> bool {
        let without = |letters: &[char], other: &[char]| {
            let single = letters.strip_suffix(&['s']).filter(|single| single.len() >= Self::PLURAL_LETTERS);
            single.is_some_and(|single| Self::one_error(single, other))
        };
        without(word, typed) || without(typed, word)
    }

    // true when one edit turns `typed` into `word`
    fn one_error(typed: &[char], word: &[char]) -> bool {
        let same = typed.iter().zip(word).take_while(|(left, right)| left == right).count();
        let (typed, word) = (&typed[same..], &word[same..]);
        match (typed, word) {
            ([], [_]) | ([_], []) => true,
            ([], _) | (_, []) => false,
            _ if typed.len() == word.len() => {
                typed[1..] == word[1..]
                    || matches!((typed, word), ([a, b, rest @ ..], [c, d, other @ ..]) if a == d && b == c && rest == other)
            }
            _ if typed.len() == word.len() + 1 => typed[1..] == *word,
            _ if typed.len() + 1 == word.len() => *typed == word[1..],
            _ => false,
        }
    }
}
