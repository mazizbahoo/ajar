//! The softness of glass: three box blurs in a row, which the eye can't tell from a Gaussian one.

/// Blurs a picture of four bytes a pixel, top row first, and makes it opaque. The edges repeat outwards.
pub fn blur(pixels: &mut [u8], width: usize, height: usize, radius: usize) {
    if width == 0 || height == 0 || pixels.len() < width * height * 4 {
        return;
    }
    let mut other = vec![0u8; width * height * 4];
    for _ in 0..3 {
        // Each turn leaves the picture on its side, so both go along the rows, where memory is quick.
        across(pixels, &mut other, width, height, radius);
        across(&other, pixels, height, width, radius);
    }
    pixels.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
}

/// Means along each row of `from`, written as the columns of `to`.
fn across(from: &[u8], to: &mut [u8], width: usize, height: usize, radius: usize) {
    let count = (2 * radius + 1) as u32;
    for y in 0..height {
        let row = &from[y * width * 4..][..width * 4];
        let at = |x: usize| &row[x.min(width - 1) * 4..][..3];
        let mut sum = [0u32; 3];
        for c in 0..3 {
            sum[c] = at(0)[c] as u32 * (radius as u32 + 1) + (1..=radius).map(|x| at(x)[c] as u32).sum::<u32>();
        }
        for x in 0..width {
            let out = &mut to[(x * height + y) * 4..][..3];
            let (comes, goes) = (at(x + radius + 1), at(x.saturating_sub(radius)));
            for c in 0..3 {
                out[c] = ((sum[c] + count / 2) / count) as u8;
                sum[c] = sum[c] + comes[c] as u32 - goes[c] as u32;
            }
        }
    }
}
