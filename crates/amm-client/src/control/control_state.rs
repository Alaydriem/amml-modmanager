use amm_abi::types::AmmControlState;
use amm_core::traits::AbiSized;

use super::ControlText;

/// The state a control shows now. A control that is not `available` shows as such and refuses a press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlState {
    pub on: bool,
    pub text: ControlText,
    pub available: bool,
}

impl ControlState {
    /// Off, available, with no text.
    pub const fn new() -> Self {
        Self { on: false, text: ControlText::EMPTY, available: true }
    }

    // The text pointer borrows `self`: use the value only while `self` lives and does not change
    pub(crate) fn as_abi(&self) -> AmmControlState {
        let mut state = AmmControlState::blank();
        state.on = u8::from(self.on);
        state.available = u8::from(self.available);
        let text = self.text.as_str();
        if !text.is_empty() {
            (state.text, state.text_len) = (text.as_ptr(), text.len());
        }
        state
    }
}

impl Default for ControlState {
    fn default() -> Self {
        Self::new()
    }
}
