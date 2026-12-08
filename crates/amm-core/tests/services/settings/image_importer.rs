use amm_core::errors::ImageImportError;
use amm_core::services::settings::ImageImporter;

const PNG_MAGIC: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

fn file_with(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    assert!(std::fs::write(&path, bytes).is_ok());
    path
}

#[test]
fn import_copies_a_png_and_names_it_by_uuid() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let mut bytes = PNG_MAGIC.to_vec();
    bytes.extend_from_slice(b"rest of the picture");
    let source = file_with(&dir, "My Picture.PNG", &bytes);

    let name = ImageImporter::import(&source, &config).unwrap();

    assert!(name.ends_with(".png"));
    assert!(!name.contains(['/', '\\']));
    let stem = name.strip_suffix(".png").unwrap();
    assert!(uuid::Uuid::parse_str(stem).is_ok());
    assert_eq!(std::fs::read(config.join("images").join(&name)).unwrap(), bytes);
    assert!(source.exists());
}

#[test]
fn import_names_a_jpeg_with_the_jpg_extension() {
    let dir = tempfile::tempdir().unwrap();
    let source = file_with(&dir, "photo.bin", &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]);

    let name = ImageImporter::import(&source, dir.path()).unwrap();

    assert!(name.ends_with(".jpg"));
}

#[test]
fn import_refuses_a_file_that_is_not_an_image() {
    let dir = tempfile::tempdir().unwrap();
    let source = file_with(&dir, "notes.png", b"just some text, named like a picture");

    let result = ImageImporter::import(&source, dir.path());

    assert!(matches!(result, Err(ImageImportError::NotAnImage)));
    assert!(!dir.path().join("images").exists());
}

#[test]
fn import_refuses_a_file_over_eight_mib() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = PNG_MAGIC.to_vec();
    bytes.resize(ImageImporter::MAX_BYTES as usize + 1, 0);
    let source = file_with(&dir, "big.png", &bytes);

    let result = ImageImporter::import(&source, dir.path());

    assert!(matches!(result, Err(ImageImportError::TooLarge)));
    let mut at_limit = PNG_MAGIC.to_vec();
    at_limit.resize(ImageImporter::MAX_BYTES as usize, 0);
    let source = file_with(&dir, "limit.png", &at_limit);
    assert!(ImageImporter::import(&source, dir.path()).is_ok());
}

#[test]
fn import_reports_a_missing_source() {
    let dir = tempfile::tempdir().unwrap();

    let result = ImageImporter::import(&dir.path().join("absent.png"), dir.path());

    assert!(matches!(result, Err(ImageImportError::Unreadable(_))));
}
