/// The state a mod gives one of its controls. The text is borrowed, so a call that changes nothing allocates nothing.
/// An empty text is no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlValue<'a> {
    pub on: bool,
    pub text: Option<&'a str>,
    pub available: bool,
}
