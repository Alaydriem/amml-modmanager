#[derive(Debug, thiserror::Error)]
pub enum ImageImportError {
    #[error("the image file cannot be read: {0}")]
    Unreadable(std::io::Error),
    #[error("the image is over the size limit")]
    TooLarge,
    #[error("the file is not a PNG or JPEG image")]
    NotAnImage,
    #[error("the image cannot be copied into the mod's folder: {0}")]
    Write(std::io::Error),
}
