use std::hash::{DefaultHasher, Hash, Hasher};

use amm_core::services::settings::{SearchReveal, SettingsSearch};
use amm_core::structs::registry::{ModIndex, RegisteredMod};
use amm_core::structs::settings::SearchResults;

use crate::model::PanelModel;

/// The search on a mod's page: the typed text and what it found. The results are worked out when the text or
/// the mod changes, and when a `show_when` rule gets another answer.
#[derive(Debug, Default)]
pub struct SearchState {
    text: String,
    // the mod whose page the text is on: its slot and its name
    of: Option<(ModIndex, String)>,
    results: Option<SearchResults>,
    // the text changed since the results were worked out
    stale: bool,
    // a hash of the `show_when` answers the results were worked out with
    answers: u64,
    // the draft revision the answers were read at
    revision: u64,
    // the last update worked the results out for a new text
    fresh: bool,
}

impl SearchState {
    /// The most characters the text holds.
    pub const LIMIT: usize = 64;

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn results(&self) -> Option<&SearchResults> {
        self.results.as_ref()
    }

    pub fn fresh(&self) -> bool {
        self.fresh
    }

    pub fn of(&self) -> Option<ModIndex> {
        self.of.as_ref().map(|(index, _)| *index)
    }

    pub fn set_text(&mut self, mut text: String) {
        if let Some((end, _)) = text.char_indices().nth(Self::LIMIT) {
            text.truncate(end);
        }
        if text != self.text {
            self.text = text;
            self.stale = true;
        }
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.of = None;
        self.results = None;
        self.stale = false;
        self.fresh = false;
    }

    /// Brings the results up to date for the page of `shown`; true when they were worked out. `title` is the
    /// title of the key bind group in the panel's language.
    pub fn update(
        &mut self,
        model: &PanelModel,
        shown: Option<&RegisteredMod>,
        title: impl FnOnce() -> String,
    ) -> bool {
        self.fresh = false;
        if self.text.is_empty() {
            self.of = None;
            self.results = None;
            self.stale = false;
            return false;
        }
        let Some(registered) = shown else {
            self.clear();
            return false;
        };
        let name = &registered.descriptor.name;
        match &self.of {
            Some((index, of)) if *index != registered.index || of != name => {
                self.clear();
                return false;
            }
            Some(_) => {}
            None => self.of = Some((registered.index, name.clone())),
        }
        let revision = model.draft_revision();
        // only a changed draft value can change an answer
        if !self.stale && revision == self.revision {
            return false;
        }
        self.revision = revision;
        let answers = Self::answers(model, registered);
        if self.stale {
            self.results = Self::find(model, registered, &self.text, title);
            self.stale = false;
            self.fresh = true;
        } else if answers != self.answers && self.results.is_some() {
            let found = Self::find(model, registered, &self.text, title);
            if let (Some(kept), Some(found)) = (self.results.as_mut(), found) {
                SearchReveal::add(&registered.descriptor, kept, found);
            }
        } else {
            return false;
        }
        self.answers = answers;
        true
    }

    fn find(
        model: &PanelModel,
        registered: &RegisteredMod,
        text: &str,
        title: impl FnOnce() -> String,
    ) -> Option<SearchResults> {
        let index = registered.index;
        SettingsSearch::find(
            &registered.descriptor,
            |bind| model.chord(index, bind),
            |field| model.field_shown(index, field),
            &title(),
            text,
        )
    }

    fn answers(model: &PanelModel, registered: &RegisteredMod) -> u64 {
        let mut hasher = DefaultHasher::new();
        let fields = registered.descriptor.settings.iter().flat_map(|section| &section.fields);
        for field in fields.filter(|field| field.show_when.is_some()) {
            model.field_shown(registered.index, field).hash(&mut hasher);
        }
        hasher.finish()
    }
}
