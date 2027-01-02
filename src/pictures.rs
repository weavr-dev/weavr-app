//! Pictures from files that somebody else may have made: how large one is gets known before any of it
//! is unpacked. A file of a few megabytes can hold one that fills the memory of a computer.

use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

use gpui::RenderImage;
use image::{DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader};

/// The largest file, and the most pixels of a picture: about 200 MB once it is unpacked
/// (✅ 2027-01-02, decided by: founder).
const MOST_BYTES: u64 = 50 << 20;
const MOST_PIXELS: u64 = 50_000_000;
/// No graphics card takes a longer side.
const LONGEST_SIDE: u32 = 16_384;

/// What a file turned out to be.
pub enum Seen {
    Picture(Arc<RenderImage>),
    TooLarge,
    /// None of the pictures that are shown, or it could not be read.
    Nothing,
}

/// The picture in `file`, of an animation its first frame.
pub fn look(file: &Path) -> Seen {
    let mut bytes = Vec::new();
    let Ok(opened) = std::fs::File::open(file) else { return Seen::Nothing };
    // It may have grown since somebody asked for its length.
    if opened.take(MOST_BYTES + 1).read_to_end(&mut bytes).is_err() {
        return Seen::Nothing;
    }
    // What it begins with says what it is: no name has to be trusted.
    let Some(kind) = kind_of(&bytes) else { return Seen::Nothing };
    if bytes.len() as u64 > MOST_BYTES {
        return Seen::TooLarge;
    }
    let reader = ImageReader::with_format(Cursor::new(bytes.as_slice()), kind);
    let Ok(mut decoder) = reader.into_decoder() else { return Seen::Nothing };
    let (width, height) = decoder.dimensions();
    if width.max(height) > LONGEST_SIDE || u64::from(width) * u64::from(height) > MOST_PIXELS {
        return Seen::TooLarge;
    }
    let turned = decoder.orientation();
    let Ok(mut picture) = DynamicImage::from_decoder(decoder) else { return Seen::Nothing };
    if let Ok(turned) = turned {
        picture.apply_orientation(turned);
    }
    let mut pixels = picture.into_rgba8();
    // gpui has blue first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Seen::Picture(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

fn kind_of(bytes: &[u8]) -> Option<ImageFormat> {
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [0xFF, 0xD8, 0xFF, ..] => ImageFormat::Jpeg,
        [b'G', b'I', b'F', ..] => ImageFormat::Gif,
        [b'B', b'M', ..] => ImageFormat::Bmp,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ImageFormat::WebP,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use super::*;

    fn looked(name: &str, bytes: &[u8]) -> Seen {
        let file = std::env::temp_dir().join(format!("weavr-resim-ş-{}-{name}", std::process::id()));
        std::fs::write(&file, bytes).unwrap();
        let seen = look(&file);
        std::fs::remove_file(file).unwrap();
        seen
    }

    /// The beginning of a picture that says how large it is, and nothing behind it.
    fn bitmap(width: u32, height: u32) -> Vec<u8> {
        let mut all = b"BM".to_vec();
        for part in [54, 0, 54, 40, width, height, 1 | 24 << 16, 0, 0, 0, 0, 0, 0u32] {
            all.extend(part.to_le_bytes());
        }
        all
    }

    #[test]
    fn one_that_would_fill_the_memory_is_never_unpacked() {
        for (width, height) in [(8_000, 8_000), (60_000, 60_000), (20_000, 1)] {
            assert!(matches!(looked("dev.bmp", &bitmap(width, height)), Seen::TooLarge), "{width} x {height}");
        }
        // Small enough, but there is nothing in it.
        assert!(matches!(looked("bos.bmp", &bitmap(4, 4)), Seen::Nothing));
        assert!(matches!(looked("yazi.png", "şekil".as_bytes()), Seen::Nothing));
    }

    #[test]
    fn of_an_animation_only_the_first_frame_is_unpacked() {
        let mut bytes = Vec::new();
        let mut gif = image::codecs::gif::GifEncoder::new(&mut bytes);
        for red in [255, 0, 7] {
            gif.encode_frame(Frame::new(image::RgbaImage::from_pixel(3, 2, image::Rgba([red, 0, 0, 255])))).unwrap();
        }
        drop(gif);
        let Seen::Picture(picture) = looked("gif", &bytes) else { panic!("no picture") };
        assert_eq!((picture.frame_count(), picture.size(0).width.0, picture.size(0).height.0), (1, 3, 2));
        assert_eq!(&picture.as_bytes(0).unwrap()[..4], &[0, 0, 255, 255], "blue first");
    }
}
