use crate::windows::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;

/// Any shell item's icon as a PNG: an app, a file or a folder.
pub fn png(key: &str, pixels: u32) -> Option<Vec<u8>> {
    picture(key, pixels.clamp(16, 256), SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK)
}
/// What is in the file, where its app can draw that; a generic icon does not count.
pub fn thumbnail(path: &str, pixels: u32) -> Option<Vec<u8>> {
    picture(path, pixels.clamp(16, 2048), SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)
}
fn picture(key: &str, pixels: u32, flags: SIIGBF) -> Option<Vec<u8>> {
    let side = pixels as i32;
    let name = wide(key);
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None).ok()?;
        let bitmap = item.GetImage(SIZE { cx: side, cy: side }, flags).ok()?;
        let png = encode(bitmap);
        let _ = DeleteObject(bitmap.into());
        png
    }
}

unsafe fn encode(bitmap: HBITMAP) -> Option<Vec<u8>> {
    let mut info = BITMAP::default();
    if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _)) == 0 {
        return None;
    }
    let (w, h) = (info.bmWidth, info.bmHeight.abs());
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negative asks for the top row first, whichever way the bitmap is stored.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut data = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(None);
    let lines = GetDIBits(dc, bitmap, 0, h as u32, Some(data.as_mut_ptr() as *mut _), &mut header, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    if lines == 0 {
        return None;
    }
    // An old icon carries no alpha at all, which would read as fully transparent.
    let opaque = data.chunks_exact(4).all(|p| p[3] == 0);
    for p in data.chunks_exact_mut(4) {
        let a = if opaque { 255 } else { p[3] };
        // The shell premultiplies; PNG does not.
        let plain = |c: u8| {
            if a == 0 {
                0
            } else {
                (c as u32 * 255 / a as u32).min(255) as u8
            }
        };
        let (b, g, r) = (plain(p[0]), plain(p[1]), plain(p[2]));
        p.copy_from_slice(&[r, g, b, a]);
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(&data).ok()?;
    Some(out)
}
