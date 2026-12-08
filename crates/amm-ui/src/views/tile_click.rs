/// What the person clicked on an image tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileClick {
    Nothing,
    /// Replace, or Choose image on an empty tile: pick a file.
    Pick,
    /// The delete button: the tile goes back to no image.
    Clear,
}
