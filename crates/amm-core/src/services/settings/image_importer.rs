use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use crate::errors::ImageImportError;

/// Copies a PNG or JPEG chosen by the operator into a mod's `images` folder under a fresh name.
pub struct ImageImporter;

impl ImageImporter {
    pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
    const FOLDER: &'static str = "images";
    const PNG_MAGIC: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    const JPEG_MAGIC: [u8; 3] = [0xFF, 0xD8, 0xFF];

    /// The bare file name (`<uuid>.png` or `<uuid>.jpg`) of the copy in `config_dir/images`. The kind comes from
    /// the first bytes, never from the source's name.
    pub fn import(source: &Path, config_dir: &Path) -> Result<String, ImageImportError> {
        let file = File::open(source).map_err(ImageImportError::Unreadable)?;
        let mut bytes = Vec::new();
        // one byte past the limit tells a file over it from one at it
        file.take(Self::MAX_BYTES + 1).read_to_end(&mut bytes).map_err(ImageImportError::Unreadable)?;
        if bytes.len() as u64 > Self::MAX_BYTES {
            return Err(ImageImportError::TooLarge);
        }
        let extension = Self::extension(&bytes).ok_or(ImageImportError::NotAnImage)?;
        let folder = config_dir.join(Self::FOLDER);
        fs::create_dir_all(&folder).map_err(ImageImportError::Write)?;
        let name = format!("{}.{extension}", uuid::Uuid::new_v4());
        fs::write(folder.join(&name), &bytes).map_err(ImageImportError::Write)?;
        Ok(name)
    }

    fn extension(bytes: &[u8]) -> Option<&'static str> {
        if bytes.starts_with(&Self::PNG_MAGIC) {
            Some("png")
        } else if bytes.starts_with(&Self::JPEG_MAGIC) {
            Some("jpg")
        } else {
            None
        }
    }
}
