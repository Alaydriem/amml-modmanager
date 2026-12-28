/// The room left for the pictures in the control groups of one instance: the group PNGs as base64 and the SVGs of the
/// controls take at most `MAX_BYTES` together. A picture that does not fit is left out and is not copied; its control
/// stays. The caller takes the SVGs first and the PNGs after them.
#[derive(Debug)]
pub struct HubCatalogImages {
    room: usize,
}

impl HubCatalogImages {
    pub const MAX_BYTES: usize = 1024 * 1024;

    pub fn new() -> Self {
        Self { room: Self::MAX_BYTES }
    }

    /// A copy of `picture` when it fits the room that is left.
    pub fn take(&mut self, picture: Option<&str>) -> Option<String> {
        let picture = picture?;
        self.room = self.room.checked_sub(picture.len())?;
        Some(picture.to_owned())
    }
}

impl Default for HubCatalogImages {
    fn default() -> Self {
        Self::new()
    }
}
