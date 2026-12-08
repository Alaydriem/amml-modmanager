use std::fs;
use std::path::PathBuf;

use amm_ui::runtime::ImageTextures;
use egui::Context;
use image::{Rgba, RgbaImage};

fn folder(id: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("amm-ui-image-textures").join(id);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("images")).unwrap_or_else(|error| panic!("the folder is made: {error}"));
    dir
}

fn write_png(dir: &std::path::Path, name: &str, size: (u32, u32)) {
    RgbaImage::from_pixel(size.0, size.1, Rgba([10, 20, 30, 255]))
        .save(dir.join("images").join(name))
        .unwrap_or_else(|error| panic!("{name} is written: {error}"));
}

#[test]
fn a_large_image_comes_back_shrunk_to_fit_a_thumbnail() {
    let dir = folder("large");
    write_png(&dir, "wide.png", (400, 200));
    let ctx = Context::default();

    let thumbnail = ImageTextures::of(&ctx).thumbnail(&ctx, &dir, "wide.png");

    let (_, size) = thumbnail.unwrap_or_else(|| panic!("the image loads"));
    assert_eq!((size.x, size.y), (128.0, 64.0));
}

#[test]
fn a_name_that_leaves_the_images_folder_loads_nothing() {
    let dir = folder("escape");
    write_png(&dir, "inside.png", (8, 8));
    let ctx = Context::default();
    let textures = ImageTextures::of(&ctx);

    assert!(textures.thumbnail(&ctx, &dir, "inside.png").is_some());
    assert!(textures.thumbnail(&ctx, &dir, r"..\inside.png").is_none());
    assert!(textures.thumbnail(&ctx, &dir, "../images/inside.png").is_none());
    assert!(textures.thumbnail(&ctx, &dir, "").is_none());
}

#[test]
fn a_missing_file_is_tried_once() {
    let dir = folder("missing");
    let ctx = Context::default();
    let textures = ImageTextures::of(&ctx);

    assert!(textures.thumbnail(&ctx, &dir, "none.png").is_none());
    assert!(textures.thumbnail(&ctx, &dir, "none.png").is_none());

    assert_eq!(textures.cached(), 1);
}

#[test]
fn the_cache_holds_at_most_its_capacity_and_drops_the_oldest_file() {
    let dir = folder("capacity");
    let count = ImageTextures::CAPACITY + 3;
    for number in 0..count {
        write_png(&dir, &format!("{number}.png"), (4, 4));
    }
    let ctx = Context::default();
    let textures = ImageTextures::of(&ctx);

    for number in 0..count {
        assert!(textures.thumbnail(&ctx, &dir, &format!("{number}.png")).is_some());
    }

    assert_eq!(textures.cached(), ImageTextures::CAPACITY);
    // the first file was dropped, so asking again loads it and drops the next oldest
    fs::remove_file(dir.join("images").join("0.png")).unwrap_or_else(|error| panic!("the file goes: {error}"));
    assert!(textures.thumbnail(&ctx, &dir, "0.png").is_none());
    assert!(textures.thumbnail(&ctx, &dir, &format!("{}.png", count - 1)).is_some());
}

#[test]
fn files_used_again_are_loaded_once_and_the_least_recently_used_one_goes_first() {
    let dir = folder("lru");
    let count = ImageTextures::CAPACITY;
    for number in 0..=count {
        write_png(&dir, &format!("{number}.png"), (4, 4));
    }
    let ctx = Context::default();
    let textures = ImageTextures::of(&ctx);
    let name = |number: usize| format!("{number}.png");

    for number in 0..count {
        assert!(textures.thumbnail(&ctx, &dir, &name(number)).is_some());
    }
    // the files are gone, so only a cached texture can answer
    for number in 0..count {
        fs::remove_file(dir.join("images").join(name(number))).unwrap_or_else(|error| panic!("the file goes: {error}"));
    }
    for number in 0..count {
        assert!(textures.thumbnail(&ctx, &dir, &name(number)).is_some(), "{number} was loaded again");
    }

    // file 0 was used first in the second pass; one more file drops it, and file 1 stays
    assert!(textures.thumbnail(&ctx, &dir, &name(count)).is_some());
    assert!(textures.thumbnail(&ctx, &dir, &name(1)).is_some());
    assert!(textures.thumbnail(&ctx, &dir, &name(0)).is_none());
}
