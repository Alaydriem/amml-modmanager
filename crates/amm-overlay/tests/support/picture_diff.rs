use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

/// How two pictures of one size differ.
#[derive(Debug)]
pub struct PictureDiff {
    /// Pixels with a channel that differs by more than the tolerance.
    pub count: usize,
    /// The largest difference of any channel of any pixel.
    pub largest: u8,
    /// The first pixel counted in `count`, as x and y.
    pub first: Option<(u32, u32)>,
}

impl PictureDiff {
    pub fn of(a: &[[u8; 4]], b: &[[u8; 4]], width: u32, tolerance: u8) -> Self {
        assert_eq!(a.len(), b.len());
        let mut diff = Self { count: 0, largest: 0, first: None };
        for (index, (a, b)) in a.iter().zip(b).enumerate() {
            let largest = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            diff.largest = diff.largest.max(largest);
            if largest > tolerance {
                diff.count += 1;
                diff.first.get_or_insert((index as u32 % width, index as u32 / width));
            }
        }
        diff
    }

    /// The difference as a picture: black where the two are equal, each channel 64 times as bright where they are not.
    pub fn picture(a: &[[u8; 4]], b: &[[u8; 4]]) -> Vec<[u8; 4]> {
        a.iter()
            .zip(b)
            .map(|(a, b)| {
                let channel = |i: usize| a[i].abs_diff(b[i]).saturating_mul(64);
                [channel(0).max(channel(3)), channel(1), channel(2), 255]
            })
            .collect()
    }

    pub fn write(path: &Path, pixels: &[[u8; 4]], width: u32) {
        let mut encoder =
            png::Encoder::new(BufWriter::new(File::create(path).unwrap()), width, pixels.len() as u32 / width);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(pixels.as_flattened()).unwrap();
    }
}
