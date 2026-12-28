//! Re-encodes images from uploads and downloads.
//!
//! The result is always a JPEG without metadata such as the place where a photo was taken.

use std::io::Cursor;

use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};
use tokio::sync::Semaphore;

/// Enough for photos of current phones with 48 megapixels.
const MAX_PIXELS: u64 = 60_000_000;
const MAX_EDGE: u32 = 16_384;
const MAX_ALLOCATION: u64 = 300 * 1024 * 1024;
const JPEG_QUALITY: u8 = 85;

/// Decoding needs a lot of memory, so only a few images are processed at once.
static SLOTS: Semaphore = Semaphore::const_new(2);

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    #[error("not a JPEG, PNG, WebP or HEIC image")]
    UnknownFormat,
    #[error("the image is damaged or too large")]
    Unreadable,
}

/// A grey picture without content.
pub fn blank() -> Result<Vec<u8>, ImageError> {
    let picture = RgbImage::from_pixel(256, 256, Rgb([128, 128, 128]));
    encode(&picture)
}

/// Turns the image upright and scales it down to `max_edge` pixels.
pub async fn to_jpeg(bytes: Vec<u8>, max_edge: u32) -> Result<Vec<u8>, ImageError> {
    let _slot = SLOTS.acquire().await.map_err(|_| ImageError::Unreadable)?;
    tokio::task::spawn_blocking(move || convert(&bytes, max_edge))
        .await
        // The decoder panicked.
        .map_err(|_| ImageError::Unreadable)?
}

fn convert(bytes: &[u8], max_edge: u32) -> Result<Vec<u8>, ImageError> {
    let image = decode(bytes)?;
    let image = if image.width().max(image.height()) > max_edge {
        image.resize(max_edge, max_edge, FilterType::CatmullRom)
    } else {
        image
    };
    encode(&on_white(image))
}

fn encode(image: &RgbImage) -> Result<Vec<u8>, ImageError> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY)
        .encode_image(image)
        .map_err(|_| ImageError::Unreadable)?;
    Ok(jpeg)
}

/// Goes by the content, not by the file name or the type that the client claims.
fn decode(bytes: &[u8]) -> Result<DynamicImage, ImageError> {
    if is_heic(bytes) {
        return decode_heic(bytes);
    }
    let format = image::guess_format(bytes)
        .ok()
        .filter(|f| matches!(f, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP))
        .ok_or(ImageError::UnknownFormat)?;

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_ALLOCATION);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let unreadable = |_| ImageError::Unreadable;
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let (width, height) = decoder.dimensions();
    // The limits above do not cover the buffer for the result.
    if u64::from(width) * u64::from(height) > MAX_PIXELS || decoder.total_bytes() > MAX_ALLOCATION {
        return Err(ImageError::Unreadable);
    }
    let orientation = decoder.orientation().map_err(unreadable)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// The brands of HEIC files with one still image.
fn is_heic(bytes: &[u8]) -> bool {
    let brand = bytes.get(8..12);
    bytes.get(4..8) == Some(b"ftyp")
        && [
            b"heic", b"heix", b"heim", b"heis", b"mif1", b"msf1", b"hevc",
        ]
        .iter()
        .any(|known| brand == Some(known.as_slice()))
}

fn decode_heic(bytes: &[u8]) -> Result<DynamicImage, ImageError> {
    let options = heic_rs::DecodeOptions {
        layout: heic_rs::PixelLayout::Rgb8,
        max_pixels: Some(MAX_PIXELS),
        ..heic_rs::DecodeOptions::default()
    };
    let image = heic_rs::decode(bytes, &options).map_err(|_| ImageError::Unreadable)?;
    RgbImage::from_raw(image.width, image.height, image.data)
        .map(DynamicImage::ImageRgb8)
        .ok_or(ImageError::Unreadable)
}

/// JPEG has no transparency.
fn on_white(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let image = image.into_rgba8();
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, alpha] = image.get_pixel(x, y).0;
        let blend = |channel: u8| {
            let mixed =
                (u16::from(channel) * u16::from(alpha) + 255 * (255 - u16::from(alpha))) / 255;
            u8::try_from(mixed).unwrap_or(u8::MAX)
        };
        Rgb([blend(r), blend(g), blend(b)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [i32; 3] = [220, 40, 40];
    const GREEN: [i32; 3] = [40, 180, 60];
    const BLUE: [i32; 3] = [40, 70, 210];
    const YELLOW: [i32; 3] = [240, 210, 40];

    /// Colours in the middle of the four quarters: top left, top right, bottom left, bottom right.
    #[track_caller]
    fn assert_quarters(jpeg: &[u8], expected: [[i32; 3]; 4]) {
        let image = image::load_from_memory(jpeg).unwrap().into_rgb8();
        let (w, h) = image.dimensions();
        for (index, (x, y)) in [(1, 1), (3, 1), (1, 3), (3, 3)].into_iter().enumerate() {
            let pixel = image.get_pixel(w * x / 4, h * y / 4).0.map(i32::from);
            let distance: i32 = pixel
                .iter()
                .zip(expected[index])
                .map(|(a, b)| (a - b).abs())
                .sum();
            assert!(
                distance < 30,
                "quarter {index}: {pixel:?} instead of {:?}",
                expected[index]
            );
        }
    }

    fn size(jpeg: &[u8]) -> (u32, u32) {
        assert_eq!(image::guess_format(jpeg).unwrap(), ImageFormat::Jpeg);
        image::load_from_memory(jpeg)
            .map(|i| (i.width(), i.height()))
            .unwrap()
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    #[tokio::test]
    async fn turns_photos_upright_and_removes_metadata() {
        let photo = include_bytes!("../tests/fixtures/images/rotated.jpg");
        assert!(contains(photo, b"Secret Camera"));
        let jpeg = to_jpeg(photo.to_vec(), 1000).await.unwrap();
        assert_eq!(size(&jpeg), (300, 400));
        assert_quarters(&jpeg, [BLUE, RED, YELLOW, GREEN]);
        assert!(!contains(&jpeg, b"Secret Camera"));
        assert!(!contains(&jpeg, b"Exif"));
    }

    #[tokio::test]
    async fn reads_heic() {
        let photo = include_bytes!("../tests/fixtures/images/photo.heic");
        assert!(contains(photo, b"Secret Camera"));
        let jpeg = to_jpeg(photo.to_vec(), 200).await.unwrap();
        assert_eq!(size(&jpeg), (200, 150));
        assert_quarters(&jpeg, [RED, GREEN, BLUE, YELLOW]);
        assert!(!contains(&jpeg, b"Secret Camera"));
    }

    #[tokio::test]
    async fn reads_webp() {
        let photo = include_bytes!("../tests/fixtures/images/photo.webp");
        assert_eq!(
            size(&to_jpeg(photo.to_vec(), 1000).await.unwrap()),
            (300, 400)
        );
    }

    #[tokio::test]
    async fn puts_transparent_images_on_white() {
        let photo = include_bytes!("../tests/fixtures/images/transparent.png");
        let jpeg = to_jpeg(photo.to_vec(), 1000).await.unwrap();
        assert_quarters(&jpeg, [[255, 255, 255]; 4]);
    }

    #[tokio::test]
    async fn rejects_other_files() {
        for bytes in [
            &b""[..],
            b"GIF89a\x01\x00\x01\x00",
            b"<svg xmlns='x'/>",
            b"%PDF-1.7",
            b"MZ",
        ] {
            assert_eq!(
                to_jpeg(bytes.to_vec(), 100).await,
                Err(ImageError::UnknownFormat)
            );
        }
    }

    #[tokio::test]
    async fn rejects_damaged_images() {
        let jpeg = include_bytes!("../tests/fixtures/images/rotated.jpg");
        let heic = include_bytes!("../tests/fixtures/images/photo.heic");
        for bytes in [&jpeg[..100], &heic[..200], b"\0\0\0\x18ftypheic garbage"] {
            assert_eq!(
                to_jpeg(bytes.to_vec(), 100).await,
                Err(ImageError::Unreadable)
            );
        }
    }

    #[tokio::test]
    async fn rejects_decompression_bombs() {
        // A PNG header that announces 16'000 x 16'000 pixels.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend_from_slice(&16_000_u32.to_be_bytes());
        png.extend_from_slice(&16_000_u32.to_be_bytes());
        png.extend_from_slice(&[8, 2, 0, 0, 0]);
        let crc = crc32(&png[12..]);
        png.extend_from_slice(&crc.to_be_bytes());
        assert_eq!(to_jpeg(png, 100).await, Err(ImageError::Unreadable));
    }

    fn crc32(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg())
            })
        })
    }
}
