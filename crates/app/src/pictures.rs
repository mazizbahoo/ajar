//! Pictures in the forms the clipboard and the history want them in.

use ajar_core::clipboard::capture::ImageData;
use ajar_core::clipboard::store::{copy_path, COPY_SIZES};
use image::codecs::bmp::BmpDecoder;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::io::Cursor;
use std::path::Path;

/// A `BITMAPV5HEADER`'s length.
const V5: usize = 124;
/// Half a gigabyte once it is unpacked. A header can claim anything, and running out of memory would end the app.
const MOST_PIXELS: u64 = 1 << 27;

pub fn to_png(data: ImageData) -> Option<Vec<u8>> {
    match data {
        ImageData::Png(png) => Some(png),
        ImageData::Dib(dib) => encode(&from_dib(dib)?),
    }
}
fn encode(image: &DynamicImage) -> Option<Vec<u8>> {
    let mut out = Cursor::new(vec![]);
    image.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn from_dib(mut dib: Vec<u8>) -> Option<DynamicImage> {
    let field = |at: usize| Some(u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?));
    let (header, bits, method) = (field(0)? as usize, field(12)? >> 16, field(16)?);
    let (w, h) = (field(4)? as i32, field(8)? as i32);
    let stride = (w.unsigned_abs() as usize).checked_mul(bits as usize)?.div_ceil(32) * 4;
    let pixels = stride.checked_mul(h.unsigned_abs() as usize)?;
    if w.unsigned_abs() as u64 * h.unsigned_abs() as u64 > MOST_PIXELS {
        return None;
    }
    // Old headers keep their colour masks behind them, and Windows repeats those of a V5 header there too.
    let masks = match (header, method) {
        (40, 3) => 12,
        (40, 6) => 16,
        (V5, 3) if dib.len() >= V5 + 12 + pixels => 12,
        _ => 0,
    };
    let colours = match field(32)? as usize {
        0 if bits <= 8 => 1 << bits,
        n => n.min(256),
    };
    let is_packed = matches!(method, 1 | 2);
    if !is_packed && dib.len() < header.checked_add(masks + colours * 4)?.checked_add(pixels)? {
        return None;
    }
    // The file header a clipboard copy lacks, which says where the pixels start.
    let start = 14 + header + masks + colours * 4;
    let mut file = b"BM".to_vec();
    [(start + pixels) as u32, 0, start as u32].iter().for_each(|v| file.extend(v.to_le_bytes()));
    file.append(&mut dib);
    let decoder = BmpDecoder::new(Cursor::new(file)).ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?.into_rgba8();
    // Many apps leave the alpha empty, meaning a solid picture and not an invisible one.
    if image.pixels().all(|p| p[3] == 0) {
        image.pixels_mut().for_each(|p| p[3] = 255);
    }
    Some(image.into())
}

/// The same picture as a `CF_DIBV5`, for apps that don't read PNG.
pub fn to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let image: RgbaImage = image::load_from_memory_with_format(png, ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = image.dimensions();
    let mut out = Vec::with_capacity(V5 + (w * h * 4) as usize);
    let mut put = |v: u32| out.extend(v.to_le_bytes());
    [V5 as u32, w, h, 1 | 32 << 16, 3, w * h * 4, 0, 0, 0, 0].into_iter().for_each(&mut put);
    [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000u32].into_iter().for_each(&mut put);
    put(u32::from_be_bytes(*b"sRGB"));
    // Endpoints and gamma, which sRGB leaves unused; then the intent for pictures; then no profile.
    [0; 12].into_iter().for_each(&mut put);
    [4, 0, 0, 0].into_iter().for_each(&mut put);
    // Bottom row first.
    for row in image.rows().rev() {
        row.for_each(|p| out.extend([p[2], p[1], p[0], p[3]]));
    }
    Some(out)
}

/// A captured picture's smaller copy, made the first time it is asked for.
pub fn small(blob: &Path, pixels: u32) -> Option<Vec<u8>> {
    let size = COPY_SIZES.into_iter().find(|s| pixels <= *s).unwrap_or(COPY_SIZES[1]);
    let copy = copy_path(blob, size);
    if let Ok(png) = std::fs::read(&copy) {
        return Some(png);
    }
    let whole = std::fs::read(blob).ok()?;
    let image = image::load_from_memory(&whole).ok()?;
    if image.width().max(image.height()) <= size {
        return Some(whole);
    }
    let png = encode(&image.thumbnail(size, size))?;
    std::fs::create_dir_all(copy.parent()?).ok()?;
    // Under another name first, so a reader never sees half of it.
    let part = copy.with_extension(format!("{:?}.part", std::thread::current().id()));
    std::fs::write(&part, &png).and_then(|()| std::fs::rename(&part, &copy)).ok();
    Some(png)
}

/// The picture as a PNG whose longer edge is no more than this.
pub fn bounded(bytes: &[u8], edge: u32) -> Option<Vec<u8>> {
    let image = image::load_from_memory(bytes).ok()?;
    if image.width().max(image.height()) <= edge {
        return if bytes.starts_with(b"\x89PNG") { Some(bytes.to_vec()) } else { encode(&image) };
    }
    encode(&image.resize(edge, edge, image::imageops::FilterType::Triangle))
}

/// What a browser has to be told these bytes are. Everything of our own is PNG; an extension's picture can be more.
pub fn mime(bytes: &[u8]) -> &'static str {
    let starts = |with: &[u8]| bytes.starts_with(with);
    match bytes {
        _ if starts(b"\xff\xd8\xff") => "image/jpeg",
        _ if starts(b"GIF8") => "image/gif",
        _ if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => "image/webp",
        _ if starts(&[0, 0, 1, 0]) => "image/x-icon",
        _ if starts(b"BM") => "image/bmp",
        _ if bytes.get(4..12).is_some_and(|b| b == b"ftypavif" || b == b"ftypavis") => "image/avif",
        _ if String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).contains("<svg") => "image/svg+xml",
        _ => "image/png",
    }
}
/// A picture's points, for where Windows wants them: red, green, blue and alpha, with the width and the height.
pub fn points(path: &Path, size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let image = image::load_from_memory(&std::fs::read(path).ok()?).ok()?.thumbnail(size, size).into_rgba8();
    let (w, h) = image.dimensions();
    Some((image.into_raw(), w, h))
}

pub fn dimensions(path: &Path) -> Option<(u32, u32)> {
    image::image_dimensions(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(alpha: u8) -> DynamicImage {
        RgbaImage::from_fn(5, 3, |x, y| image::Rgba([x as u8 * 40, y as u8 * 80, 9, alpha])).into()
    }
    #[test]
    fn a_picture_survives_the_way_to_a_dib_and_back() {
        for alpha in [255, 120] {
            let png = encode(&sample(alpha)).unwrap();
            let back = to_png(ImageData::Dib(to_dib(&png).unwrap())).unwrap();
            assert_eq!(image::load_from_memory(&back).unwrap().into_rgba8(), sample(alpha).into_rgba8());
        }
    }
    #[test]
    fn repeated_masks_and_an_empty_alpha_are_seen_through() {
        let mut dib = to_dib(&encode(&sample(0)).unwrap()).unwrap();
        let masks = dib[40..52].to_vec();
        dib.splice(V5..V5, masks);
        assert_eq!(from_dib(dib).unwrap().into_rgba8(), sample(255).into_rgba8());
        assert!(from_dib(vec![1, 2, 3]).is_none());
        assert!(from_dib(vec![40; 60]).is_none());
        // It says that it is huge and brings hardly anything along.
        let mut huge = vec![0; 60];
        [40u32, 65_535, 65_535, 1 | 24 << 16].iter().enumerate().for_each(|(i, v)| huge[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes()));
        assert!(from_dib(huge.clone()).is_none());
        // Packed, where the length can't tell.
        [40u32, 65_535, 65_535, 1 | 8 << 16, 1].iter().enumerate().for_each(|(i, v)| huge[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes()));
        assert!(from_dib(huge).is_none());
    }
    #[test]
    fn a_large_picture_gets_a_copy_and_a_small_one_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let blob = dir.path().join("a.png");
        std::fs::write(&blob, encode(&DynamicImage::new_rgb8(600, 300)).unwrap()).unwrap();
        let tile = image::load_from_memory(&small(&blob, 64).unwrap()).unwrap();
        assert_eq!((tile.width(), tile.height()), (256, 128));
        assert!(copy_path(&blob, 256).exists());
        assert_eq!(small(&blob, 900).unwrap(), std::fs::read(&blob).unwrap());
        assert!(!copy_path(&blob, 1080).exists());
        assert_eq!(dimensions(&blob), Some((600, 300)));
    }
}
