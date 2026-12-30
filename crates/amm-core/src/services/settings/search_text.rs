use icu_normalizer::DecomposingNormalizerBorrowed;

/// Cuts text into the words the settings search compares, without case and accents.
pub(crate) struct SearchText;

impl SearchText {
    /// The words of a typed text, cut at spaces only.
    pub fn typed(text: &str) -> Vec<Vec<char>> {
        Self::fold(text).split_whitespace().map(|word| word.chars().collect()).collect()
    }

    /// Adds the words of a text of the mod to `words`: each word between spaces, and its runs of letters and digits
    /// when punctuation joins them.
    pub fn add_words(text: &str, words: &mut Vec<Vec<char>>) {
        for word in Self::fold(text).split_whitespace() {
            words.push(word.chars().collect());
            let parts = word.split(|letter: char| !letter.is_alphanumeric());
            words.extend(parts.filter(|part| !part.is_empty() && *part != word).map(|part| part.chars().collect()));
        }
    }

    // lower case, decomposed, without the combining marks of accented letters
    fn fold(text: &str) -> String {
        let lower = text.to_lowercase();
        let decomposed = DecomposingNormalizerBorrowed::new_nfd().normalize(&lower);
        decomposed.chars().filter(|letter| !('\u{300}'..='\u{36f}').contains(letter)).collect()
    }
}
