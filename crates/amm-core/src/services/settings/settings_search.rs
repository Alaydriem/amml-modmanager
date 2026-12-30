use std::cmp::Reverse;

use crate::services::settings::{ChordText, SearchText, WordMatch};
use crate::structs::descriptor::{Chord, Descriptor, FieldKind, KeybindDecl, SettingField, SettingsSection};
use crate::structs::settings::{SearchGroup, SearchResults};

// whole name typed, points, typed words in the title
type SearchRank = (bool, u32, u32);

/// Finds the settings and key binds of a mod that match a typed text.
pub struct SettingsSearch;

impl SettingsSearch {
    // the points of the places a word can be found in; the match quality orders words of one place
    const NAME: u32 = 50;
    const SECTION: u32 = 40;
    // a choice, a field of a list entry, or the keys of a key bind
    const CHOICE: u32 = 30;
    const CONFIG_NAME: u32 = 20;
    const HELP: u32 = 10;

    /// The matches of `text`, or `None` when it holds no word. `chord` gives the keys a key bind has now, and
    /// `visible` is false for a setting the page hides: the setting that turns it on takes its place.
    /// `keybinds_title` is the title of the group of key binds, searched as the title of a section is.
    /// A typing error is taken only when nothing matches without one. A name whose every word was typed comes first.
    pub fn find(
        descriptor: &Descriptor,
        chord: impl Fn(&KeybindDecl) -> Chord,
        visible: impl Fn(&SettingField) -> bool,
        keybinds_title: &str,
        text: &str,
    ) -> Option<SearchResults> {
        let typed = SearchText::typed(text);
        if typed.is_empty() {
            return None;
        }
        let groups = Self::pass(descriptor, &chord, &visible, keybinds_title, &typed, false)
            .or_else(|| Self::pass(descriptor, &chord, &visible, keybinds_title, &typed, true))
            .unwrap_or_default();
        Some(SearchResults { groups })
    }

    // `None` when no setting or key bind matches, shown or hidden
    fn pass(
        descriptor: &Descriptor,
        chord: &impl Fn(&KeybindDecl) -> Chord,
        visible: &impl Fn(&SettingField) -> bool,
        keybinds_title: &str,
        typed: &[Vec<char>],
        typo: bool,
    ) -> Option<Vec<SearchGroup>> {
        let mut matched = false;
        let mut scores: Vec<Vec<Option<SearchRank>>> =
            descriptor.settings.iter().map(|section| vec![None; section.fields.len()]).collect();
        for (section_at, section) in descriptor.settings.iter().enumerate() {
            for (field_at, field) in section.fields.iter().enumerate() {
                if matches!(field.kind, FieldKind::Chord) {
                    continue;
                }
                let mut words = Self::field_words(section, field);
                let Some(points) = Self::points(&words, typed, typo) else {
                    continue;
                };
                matched = true;
                let shown = if visible(field) {
                    let title_words = Self::title_words(&section.title, typed, typo);
                    let rank = (Self::covers(typed, &field.label), points, title_words);
                    Some((section_at, field_at, rank))
                } else {
                    // the setting that stands in did not have the typed words, so they count as help text
                    words.iter_mut().for_each(|(place, _)| *place = Self::HELP);
                    Self::controller(descriptor, visible, field)
                        .zip(Self::points(&words, typed, typo))
                        .map(|((section, field), points)| (section, field, (false, points, 0)))
                };
                if let Some((section_at, field_at, rank)) = shown {
                    let score = &mut scores[section_at][field_at];
                    *score = (*score).max(Some(rank));
                }
            }
        }
        let title_words = Self::title_words(keybinds_title, typed, typo);
        let binds: Vec<(usize, SearchRank)> = descriptor
            .keybinds
            .iter()
            .enumerate()
            .filter_map(|(at, bind)| {
                let points = Self::points(&Self::bind_words(bind, chord(bind), keybinds_title), typed, typo)?;
                Some((at, (Self::covers(typed, &bind.label), points, title_words)))
            })
            .collect();
        if !matched && binds.is_empty() {
            return None;
        }

        let mut groups = Vec::new();
        for (section, fields) in scores.into_iter().enumerate() {
            let hits = fields.into_iter().enumerate().filter_map(|(at, rank)| Some((at, rank?))).collect();
            if let Some((best, fields)) = Self::best_first(hits) {
                groups.push((best, SearchGroup::Settings { section, fields }));
            }
        }
        if let Some((best, actions)) = Self::best_first(binds) {
            groups.push((best, SearchGroup::Keybinds { actions }));
        }
        // a stable sort: equal ranks keep the order of the page
        groups.sort_by_key(|(best, _)| Reverse(*best));
        Some(groups.into_iter().map(|(_, group)| group).collect())
    }

    // the best rank and the indexes of `(index, rank)` hits, best first
    fn best_first(mut hits: Vec<(usize, SearchRank)>) -> Option<(SearchRank, Vec<usize>)> {
        hits.sort_by_key(|(_, rank)| Reverse(*rank));
        let best = hits.first()?.1;
        Some((best, hits.into_iter().map(|(at, _)| at).collect()))
    }

    // the sum over the typed words of the best place of each, or `None` when one of them is nowhere
    fn points(words: &[(u32, Vec<char>)], typed: &[Vec<char>], typo: bool) -> Option<u32> {
        typed
            .iter()
            .map(|typed| {
                words.iter().filter_map(|(place, word)| Some(place + WordMatch::quality(typed, word, typo)?)).max()
            })
            .sum()
    }

    // how many typed words a title holds; it orders results of equal points
    fn title_words(title: &str, typed: &[Vec<char>], typo: bool) -> u32 {
        let mut words = Vec::new();
        Self::add(&mut words, Self::SECTION, title);
        let held = typed.iter().filter(|typed| Self::points(&words, std::slice::from_ref(*typed), typo).is_some());
        u32::try_from(held.count()).unwrap_or(u32::MAX)
    }

    // true when each word of a name, without the punctuation around it, is a typed word or starts with one
    fn covers(typed: &[Vec<char>], name: &str) -> bool {
        let mut words = SearchText::typed(name);
        for word in &mut words {
            while word.last().is_some_and(|letter| !letter.is_alphanumeric()) {
                word.pop();
            }
            let lead = word.iter().take_while(|letter| !letter.is_alphanumeric()).count();
            word.drain(..lead);
        }
        words.retain(|word| !word.is_empty());
        !words.is_empty()
            && words
                .iter()
                .all(|word| typed.iter().any(|typed| word.starts_with(typed) || WordMatch::plural(typed, word)))
    }

    fn field_words(section: &SettingsSection, field: &SettingField) -> Vec<(u32, Vec<char>)> {
        let mut words = Vec::new();
        Self::add(&mut words, Self::NAME, &field.label);
        Self::add(&mut words, Self::SECTION, &section.title);
        match &field.kind {
            FieldKind::Enum { options, .. } => {
                for option in options {
                    Self::add(&mut words, Self::CHOICE, &option.label);
                }
            }
            FieldKind::List { item, .. } => {
                for entry in item {
                    Self::add(&mut words, Self::CHOICE, &entry.label);
                }
            }
            _ => {}
        }
        Self::add(&mut words, Self::CONFIG_NAME, &field.path);
        Self::add(&mut words, Self::HELP, &field.help);
        words
    }

    fn bind_words(bind: &KeybindDecl, chord: Chord, title: &str) -> Vec<(u32, Vec<char>)> {
        let mut words = Vec::new();
        Self::add(&mut words, Self::NAME, &bind.label);
        Self::add(&mut words, Self::SECTION, title);
        Self::add(&mut words, Self::CHOICE, &ChordText::format(chord));
        words
    }

    fn add(words: &mut Vec<(u32, Vec<char>)>, place: u32, text: &str) {
        let mut cut = Vec::new();
        SearchText::add_words(text, &mut cut);
        words.extend(cut.into_iter().map(|word| (place, word)));
    }

    // the first shown setting up the chain of `show_when` rules of a hidden field
    fn controller(
        descriptor: &Descriptor,
        visible: &impl Fn(&SettingField) -> bool,
        hidden: &SettingField,
    ) -> Option<(usize, usize)> {
        let mut current = hidden;
        // bounded by the number of fields, so rules that name each other end
        for _ in 0..descriptor.settings.iter().map(|section| section.fields.len()).sum() {
            let rule = current.show_when.as_ref()?;
            let (section_at, field_at, target) =
                descriptor.settings.iter().enumerate().find_map(|(section_at, section)| {
                    let field_at = section.fields.iter().position(|field| field.path == rule.field)?;
                    Some((section_at, field_at, &section.fields[field_at]))
                })?;
            if matches!(target.kind, FieldKind::Chord) {
                return None;
            }
            if visible(target) {
                return Some((section_at, field_at));
            }
            current = target;
        }
        None
    }
}
