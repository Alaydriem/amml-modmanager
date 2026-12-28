use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use super::IconDecoder;
use crate::errors::IconError;

/// The icon a mod is packaged with: `icon.png` in the mod's folder, beside its `config` folder.
pub struct PackagedIcon;

impl PackagedIcon {
    const FILE: &str = "icon.png";
    const CONFIG_FOLDER: &str = "config";

    /// Where the icon of the mod with `config_dir` is. `None` when `config_dir` is not the `config` folder of a
    /// folder below `mods_root`: the folder above it is then not the mod's own.
    pub fn path(config_dir: &Path, mods_root: &Path) -> Option<PathBuf> {
        let named = config_dir.file_name()?.eq_ignore_ascii_case(Self::CONFIG_FOLDER);
        let folder = config_dir.parent()?;
        let below = folder.components().count() > mods_root.components().count();
        (named && below).then(|| folder.join(Self::FILE))
    }

    /// The bytes of the PNG file at `path`, or `None` when there is no file. The size is checked before the read,
    /// against the cap of `IconDecoder`. The picture is not decoded: only its signature is checked.
    pub fn read(path: &Path) -> Result<Option<Vec<u8>>, IconError> {
        let limit = IconDecoder::MAX_BYTES as u64;
        let len = match std::fs::metadata(path) {
            Ok(metadata) => metadata.len(),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(IconError::Unreadable),
        };
        if len > limit {
            return Err(IconError::TooLarge { len: usize::try_from(len).unwrap_or(usize::MAX) });
        }
        let mut bytes = Vec::new();
        // bounded again: the file can grow between the two calls
        let read = File::open(path).and_then(|file| file.take(limit + 1).read_to_end(&mut bytes));
        if read.is_err() {
            return Err(IconError::Unreadable);
        }
        if bytes.len() > IconDecoder::MAX_BYTES {
            return Err(IconError::TooLarge { len: bytes.len() });
        }
        if !IconDecoder::is_png(&bytes) {
            return Err(IconError::NotPng);
        }
        Ok(Some(bytes))
    }
}
