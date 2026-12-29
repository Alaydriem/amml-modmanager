/// One `set_control_state` call the fake controls table got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlUpdate {
    pub id: u16,
    pub on: bool,
    pub available: bool,
    pub text: String,
}
