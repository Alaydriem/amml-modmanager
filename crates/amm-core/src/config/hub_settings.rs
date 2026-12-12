use serde::{Deserialize, Deserializer};

/// The hub block of the manager config. `port` is the loopback port every game instance of the machine tries to hold.
/// A value that is not a port from 1024 to 65535 gives the default and one warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct HubSettings {
    #[serde(deserialize_with = "HubSettings::read_port")]
    pub port: u16,
}

impl HubSettings {
    pub const DEFAULT_PORT: u16 = 28250;
    pub const MIN_PORT: u16 = 1024;

    fn read_port<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u16, D::Error> {
        let value = hcl::Value::deserialize(deserializer)?;
        let port = match &value {
            hcl::Value::Number(number) => number.as_u64().and_then(|port| u16::try_from(port).ok()),
            _ => None,
        };
        Ok(port.filter(|port| *port >= Self::MIN_PORT).unwrap_or_else(|| {
            curia::warn!("hub port not usable, default used", { port: value.to_string(), default: Self::DEFAULT_PORT });
            Self::DEFAULT_PORT
        }))
    }
}

impl Default for HubSettings {
    fn default() -> Self {
        Self { port: Self::DEFAULT_PORT }
    }
}
