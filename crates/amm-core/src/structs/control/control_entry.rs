use amml_hub_protocol::ControlSpec;

/// A control a mod published, and the state the mod last gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlEntry {
    pub spec: ControlSpec,
    pub on: bool,
    pub text: Option<String>,
    pub available: bool,
}

impl ControlEntry {
    /// Off, with no text, and available.
    pub fn new(spec: ControlSpec) -> Self {
        Self { spec, on: false, text: None, available: true }
    }
}
