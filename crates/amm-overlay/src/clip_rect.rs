/// A clip rectangle in whole target pixels. `right` and `bottom` are one past the last pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipRect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}
