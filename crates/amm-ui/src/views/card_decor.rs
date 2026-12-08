use amml_i18n::text::Text;
use amml_ui::widget::Chip;

/// What a row of a `FieldCard` shows besides its label and help: the marker of an edit not saved yet, the chip of
/// when the change applies, and the note of a value the game changed.
#[derive(Default)]
pub struct CardDecor {
    pub changed: bool,
    pub chip: Option<Chip>,
    pub note: Option<Text>,
}
