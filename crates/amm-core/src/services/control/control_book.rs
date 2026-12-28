use amml_hub_protocol::{ControlKind, ControlSpec};

use super::IconCheck;
use crate::errors::ManagerError;
use crate::services::hub::HubCatalogImages;
use crate::structs::control::{ControlEntry, ControlValue};
use crate::structs::descriptor::{Descriptor, KeyScope, KeybindDecl};
use crate::structs::registry::ModIndex;

/// The controls of each mod slot: the ones a mod published, and the buttons its `Global` key binds stand for. A
/// published control with the id of a button replaces it. The number of a published control is its place in the order
/// of first publication, and publishing its id again keeps the number. Bound: `limit` published controls per slot,
/// refused past it with `ControlLimit`; the buttons are bounded by the key bind limit of a descriptor.
pub struct ControlBook {
    slots: Vec<Vec<ControlEntry>>,
    limit: usize,
}

impl ControlBook {
    pub const ID_MAX: usize = 32;
    /// The longest label, in characters. The label of a button is cut to it.
    pub const LABEL_MAX: usize = 40;
    /// The longest name of a control group, in characters. A longer mod name is cut to it.
    pub const NAME_MAX: usize = 64;
    /// The longest state text, in characters.
    pub const TEXT_MAX: usize = 16;

    pub fn new(slots: usize, limit: usize) -> Self {
        Self { slots: (0..slots).map(|_| Vec::new()).collect(), limit }
    }

    pub fn publish(&mut self, index: ModIndex, spec: ControlSpec) -> Result<u16, ManagerError> {
        Self::check(&spec)?;
        let limit = self.limit.min(usize::from(u16::MAX));
        let entries = self.slots.get_mut(usize::from(index.0)).ok_or(ManagerError::UnknownMod)?;
        let number = match entries.iter().position(|entry| entry.spec.id == spec.id) {
            Some(number) => {
                entries[number].spec = spec;
                number
            }
            None if entries.len() >= limit => return Err(ManagerError::ControlLimit),
            None => {
                entries.push(ControlEntry::new(spec));
                entries.len() - 1
            }
        };
        u16::try_from(number).map_err(|_| ManagerError::ControlLimit)
    }

    /// Sets the state of control `number` of the mod. True when the state changed.
    pub fn set_state(&mut self, index: ModIndex, number: u16, value: ControlValue) -> Result<bool, ManagerError> {
        let text = value.text.filter(|text| !text.is_empty());
        if text.is_some_and(|text| text.chars().count() > Self::TEXT_MAX) {
            return Err(ManagerError::ControlState);
        }
        let entry = self
            .slots
            .get_mut(usize::from(index.0))
            .and_then(|entries| entries.get_mut(usize::from(number)))
            .ok_or(ManagerError::ControlUnknown)?;
        if entry.on == value.on && entry.available == value.available && entry.text.as_deref() == text {
            return Ok(false);
        }
        entry.on = value.on;
        entry.available = value.available;
        entry.text = text.map(str::to_owned);
        Ok(true)
    }

    /// The published control of the mod with this id, and its number.
    pub fn published(&self, index: ModIndex, id: &str) -> Option<(u16, &ControlEntry)> {
        let entries = self.slots.get(usize::from(index.0))?;
        let number = entries.iter().position(|entry| entry.spec.id == id)?;
        Some((u16::try_from(number).ok()?, &entries[number]))
    }

    /// The key bind the button `id` of `descriptor` stands for, and its action number.
    pub fn button<'a>(descriptor: &'a Descriptor, id: &str) -> Option<(u16, &'a KeybindDecl)> {
        let (action, keybind) = descriptor
            .keybinds
            .iter()
            .enumerate()
            .find(|(_, keybind)| keybind.action == id && Self::is_button(keybind))?;
        Some((u16::try_from(action).ok()?, keybind))
    }

    /// The `Global` key binds of `descriptor` that stand for no button, because their name is not a control id.
    pub fn unusable(descriptor: &Descriptor) -> impl Iterator<Item = &KeybindDecl> {
        descriptor.keybinds.iter().filter(|keybind| keybind.scope == KeyScope::Global && !Self::is_id(&keybind.action))
    }

    /// The controls of the mod by reference: the published ones in the order of first publication, then the buttons
    /// no published control replaces, in descriptor order. Each gives the id, the key bind when the control stands
    /// for one, and the published control when there is one. It does not allocate.
    pub fn entries<'a>(
        &'a self,
        index: ModIndex,
        descriptor: &'a Descriptor,
    ) -> impl Iterator<Item = (&'a str, Option<&'a KeybindDecl>, Option<&'a ControlEntry>)> {
        let entries = self.slots.get(usize::from(index.0)).map(Vec::as_slice).unwrap_or_default();
        let published = entries.iter().map(move |entry| {
            let keybind = Self::button(descriptor, &entry.spec.id).map(|(_, keybind)| keybind);
            (entry.spec.id.as_str(), keybind, Some(entry))
        });
        let buttons = descriptor
            .keybinds
            .iter()
            .filter(move |keybind| Self::is_button(keybind) && self.published(index, &keybind.action).is_none())
            .map(|keybind| (keybind.action.as_str(), Some(keybind), None));
        published.chain(buttons)
    }

    /// The controls of the mod in the order of `entries`, with the icons `images` still has room for. A published
    /// control comes first, because the hub keeps only the first controls of a long group.
    pub fn specs(&self, index: ModIndex, descriptor: &Descriptor, images: &mut HubCatalogImages) -> Vec<ControlSpec> {
        self.entries(index, descriptor)
            .filter_map(|(_, keybind, entry)| match entry {
                Some(entry) => Some(ControlSpec {
                    id: entry.spec.id.clone(),
                    label: entry.spec.label.clone(),
                    kind: entry.spec.kind,
                    icon: images.take(entry.spec.icon.as_deref()),
                    icon_on: images.take(entry.spec.icon_on.as_deref()),
                    accent: entry.spec.accent.clone(),
                    target: None,
                }),
                None => keybind.map(Self::button_spec),
            })
            .collect()
    }

    pub fn forget(&mut self, index: ModIndex) {
        if let Some(entries) = self.slots.get_mut(usize::from(index.0)) {
            entries.clear();
        }
    }

    // A `WhileHeld` bind needs a key that stays down, which a press from outside cannot give.
    fn is_button(keybind: &KeybindDecl) -> bool {
        keybind.scope == KeyScope::Global && Self::is_id(&keybind.action)
    }

    fn button_spec(keybind: &KeybindDecl) -> ControlSpec {
        ControlSpec {
            id: keybind.action.clone(),
            label: keybind.label.chars().take(Self::LABEL_MAX).collect(),
            kind: ControlKind::Button,
            icon: None,
            icon_on: None,
            accent: None,
            target: None,
        }
    }

    fn is_id(id: &str) -> bool {
        (1..=Self::ID_MAX).contains(&id.len())
            && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    }

    fn check(spec: &ControlSpec) -> Result<(), ManagerError> {
        let accent_ok = |accent: &str| {
            accent.strip_prefix('#').is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        };
        let fault = if !Self::is_id(&spec.id) {
            "id"
        } else if !(1..=Self::LABEL_MAX).contains(&spec.label.chars().count()) {
            "label"
        } else if spec.icon.as_deref().is_some_and(|svg| !IconCheck::allows(svg)) {
            "icon"
        } else if spec.icon_on.as_deref().is_some_and(|svg| !IconCheck::allows(svg)) {
            "icon_on"
        } else if spec.accent.as_deref().is_some_and(|accent| !accent_ok(accent)) {
            "accent"
        } else {
            return Ok(());
        };
        Err(ManagerError::ControlSpec(fault))
    }
}
