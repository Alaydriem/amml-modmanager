use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::{ColorImage, Context, Id, TextureHandle, TextureId, TextureOptions, Vec2};

use crate::AmmId;

// the loaded files, least recently used first; a file that did not load has no texture
type Entries = Arc<Mutex<VecDeque<(PathBuf, Option<TextureHandle>)>>>;

/// Thumbnails of the images in the mods' `images` folders, one texture per file, loaded on the first frame that
/// shows the file and kept in the egui context. At most `CAPACITY` files are kept: loading one more drops the
/// least recently used file. A file that cannot be read or decoded is kept as a miss, so it is not tried again each frame.
#[derive(Clone)]
pub struct ImageTextures {
    entries: Entries,
}

impl ImageTextures {
    pub const CAPACITY: usize = 128;
    // the longest side of a thumbnail texture, in pixels
    const SIDE: u32 = 128;
    const FOLDER: &'static str = "images";

    /// The cache of `ctx`, made on first use. A new context starts with none.
    pub fn of(ctx: &Context) -> Self {
        let id = Id::unique(AmmId::ImageTextures);
        if let Some(held) = ctx.data(|data| data.get_temp::<Self>(id)) {
            return held;
        }
        let made = Self { entries: Arc::new(Mutex::new(VecDeque::new())) };
        ctx.data_mut(|data| data.insert_temp(id, made.clone()));
        made
    }

    /// The texture and pixel size of the image `name` in `config_dir/images`, or `None` for a name that is not a
    /// bare file name, a missing file and a file that is not a PNG or JPEG.
    pub fn thumbnail(&self, ctx: &Context, config_dir: &Path, name: &str) -> Option<(TextureId, Vec2)> {
        if name.is_empty() || Path::new(name).file_name() != Some(name.as_ref()) {
            return None;
        }
        let path = config_dir.join(Self::FOLDER).join(name);
        let mut entries = self.entries.lock().ok()?;
        if let Some(position) = entries.iter().position(|(known, _)| *known == path) {
            // a used file moves to the back, so the front is always the least recently used
            let used = entries.remove(position)?;
            let result = used.1.as_ref().map(Self::view);
            entries.push_back(used);
            return result;
        }
        let loaded = Self::load(ctx, &path);
        let result = loaded.as_ref().map(Self::view);
        if entries.len() >= Self::CAPACITY {
            entries.pop_front();
        }
        entries.push_back((path, loaded));
        result
    }

    /// How many files the cache holds, misses included.
    pub fn cached(&self) -> usize {
        self.entries.lock().map_or(0, |entries| entries.len())
    }

    fn view(handle: &TextureHandle) -> (TextureId, Vec2) {
        (handle.id(), handle.size_vec2())
    }

    fn load(ctx: &Context, path: &Path) -> Option<TextureHandle> {
        let decoded = image::open(path).ok()?.thumbnail(Self::SIDE, Self::SIDE).to_rgba8();
        let size = [usize::try_from(decoded.width()).ok()?, usize::try_from(decoded.height()).ok()?];
        let picture = ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
        Some(ctx.load_texture(format!("amm-image-{}", path.display()), picture, TextureOptions::LINEAR))
    }
}
