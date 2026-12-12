use std::collections::HashMap;

use amm_core::errors::HubError;
use amm_core::structs::hub::CallbackId;

use super::HubCallbackEntry;

/// The handlers of the registered tools and routes, by callback id. It holds at most `capacity` entries; an insert
/// past that is refused with `HubError::Full` and nothing is evicted, since a handler in use must not vanish.
#[derive(Debug)]
pub struct HubCallbacks {
    capacity: usize,
    entries: HashMap<CallbackId, HubCallbackEntry>,
}

impl HubCallbacks {
    pub fn new(capacity: usize) -> HubCallbacks {
        HubCallbacks { capacity, entries: HashMap::with_capacity(capacity) }
    }

    pub fn insert(&mut self, id: CallbackId, entry: HubCallbackEntry) -> Result<(), HubError> {
        if !self.entries.contains_key(&id) && self.entries.len() >= self.capacity {
            return Err(HubError::Full);
        }
        self.entries.insert(id, entry);
        Ok(())
    }

    /// The entry of `id`, which stays stored.
    pub fn get(&self, id: CallbackId) -> Option<HubCallbackEntry> {
        self.entries.get(&id).copied()
    }

    /// Removes the entries of `ids` and returns them in the order of `ids`; an id with no entry is skipped.
    pub fn take_all(&mut self, ids: &[CallbackId]) -> Vec<HubCallbackEntry> {
        ids.iter().filter_map(|id| self.entries.remove(id)).collect()
    }

    /// Removes every entry and calls its `release` once; returns how many it released. The caller holds no host lock.
    pub fn release_all(&mut self) -> usize {
        let entries: Vec<HubCallbackEntry> = self.entries.drain().map(|(_, entry)| entry).collect();
        for entry in &entries {
            // SAFETY: the registration's reference on user_data is still held; `release` gives it back, once
            unsafe { (entry.release)(entry.user_data as *const std::ffi::c_void) };
        }
        entries.len()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
