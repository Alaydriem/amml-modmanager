/// One `publish_control` call the fake controls table got. A field the call did not have is an empty text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedControl {
    pub id: String,
    pub label: String,
    pub kind: u32,
    pub icon: String,
    pub icon_on: String,
    pub accent: String,
}
