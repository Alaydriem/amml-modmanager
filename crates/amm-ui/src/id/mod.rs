use std::hash::{Hash, Hasher};

use amm_core::structs::registry::ModIndex;
use amml_ui::id::IdScope;

use crate::model::PanelTab;

/// The egui ids the mod manager panel keeps state under. An id is `Id::unique(AmmId::…)`, never a salt string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmmId {
    /// The sidebar's scroll area of installed mods.
    ModList,
    /// The scroll area of one tab of one mod's page.
    Pane(ModIndex, PanelTab),
    /// The scroll area of the search results on one mod's page.
    Results(ModIndex),
    /// The tab row of a mod's page.
    Tabs,
    /// The Conflicts page's scroll area.
    Conflicts,
    /// The resolution dropdown of the clash card at this position.
    Resolution(usize),
    /// The Keybinds page's scroll area.
    Keybinds,
    /// The Manager settings page's scroll area.
    ManagerSettings,
    /// The language dropdown on the Manager settings page.
    Language,
    /// The layer the toast stack draws on.
    Toasts,
    /// The control of the setting field at this position on a mod's General tab.
    Setting(usize),
    /// The thumbnails of the image settings, kept in the temp data of the context.
    ImageTextures,
    /// The open record of each list setting, kept in the temp data of the context.
    ListOpen,
    /// The text being typed into a number input, kept in the temp data while the input has the focus.
    TypedNumber,
    /// The input of one field of a list record, by position of the list setting and of the record's field.
    Record(usize, usize, usize),
    /// Where the header drew the panel's close button, kept in the temp data for the host.
    CloseButton,
    /// The search field on a mod's page; its rect is kept under the same id for the host.
    Search,
}

impl Hash for AmmId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        IdScope::hash_type::<Self, H>(state);
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Pane(index, tab) => {
                index.hash(state);
                tab.hash(state);
            }
            Self::Results(index) => index.hash(state),
            Self::Resolution(position) | Self::Setting(position) => position.hash(state),
            Self::Record(list, record, field) => {
                list.hash(state);
                record.hash(state);
                field.hash(state);
            }
            _ => {}
        }
    }
}
