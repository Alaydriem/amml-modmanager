use serde::Deserialize;

/// A field shows only while the top-level field at `field` holds `equals`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ShowWhen {
    pub field: String,
    pub equals: hcl::Value,
}
