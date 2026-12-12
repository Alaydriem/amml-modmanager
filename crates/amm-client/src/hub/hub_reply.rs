/// What a tool gives back: a value sent as JSON text, or a PNG picture with optional text beside it.
#[derive(Debug, Clone, PartialEq)]
pub enum HubReply<T> {
    Json(T),
    Image { png: Vec<u8>, text: Option<String> },
}
