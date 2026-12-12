use schemars::JsonSchema;
use serde_json::Value;

use super::HubSdkError;

/// The JSON schema of a type, as the value a spec carries.
pub struct HubSchema;

impl HubSchema {
    pub fn of<T: JsonSchema>() -> Result<Value, HubSdkError> {
        serde_json::to_value(schemars::schema_for!(T)).map_err(|error| HubSdkError::Schema(error.to_string()))
    }
}
