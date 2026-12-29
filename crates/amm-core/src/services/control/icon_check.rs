/// Checks the SVG text of a control icon: its size, its opening tag, and that it has no `<script` element and no
/// `href`. This does not stop event attributes, prefixed script elements or a `url(` in a style, so a client that
/// draws the icon must not trust it.
pub struct IconCheck;

impl IconCheck {
    pub const MAX_BYTES: usize = 8 * 1024;

    pub fn allows(svg: &str) -> bool {
        if svg.len() > Self::MAX_BYTES || !svg.starts_with("<svg") {
            return false;
        }
        let lower = svg.to_ascii_lowercase();
        !lower.contains("<script") && !lower.contains("href")
    }
}
