//! The calendar's icon in the notification area: a plain symbol, with a dot in the calendar's colour.

use image::RgbaImage;

#[derive(Clone, Debug, PartialEq)]
pub struct TrayIcon {
    pub symbol: &'static str,
    /// `#rrggbb`.
    pub dot: Option<String>,
    pub tip: String,
}
const FINE: usize = 4;

fn mask(symbol: &str) -> RgbaImage {
    let file: &[u8] = match symbol {
        "video.fill" => include_bytes!("marks/video.png"),
        "link" => include_bytes!("marks/link.png"),
        _ => include_bytes!("marks/calendar.png"),
    };
    image::load_from_memory(file).expect("the marks are part of the program").into_rgba8()
}
fn rgb(hex: &str) -> Option<[f64; 3]> {
    let n = u32::from_str_radix(hex.strip_prefix('#')?.get(..6)?, 16).ok()?;
    Some([n >> 16, n >> 8 & 255, n & 255].map(f64::from))
}

impl TrayIcon {
    /// `size` by `size` points of RGBA, for a taskbar that is dark or light.
    pub fn draw(&self, dark: bool, size: u32) -> Vec<u8> {
        let mask = mask(self.symbol);
        let ink = if dark { [255.0; 3] } else { [0.0; 3] };
        let dot = self.dot.as_deref().and_then(rgb);
        // Measured from 0 to 1. A ring of nothing keeps the dot off the symbol.
        let (at, radius, gap) = (0.79, 0.21, 0.29);
        let point = |x: f64, y: f64| -> ([f64; 3], f64) {
            let away = (x - at).hypot(y - at);
            match dot {
                Some(color) if away <= radius => (color, 1.0),
                Some(_) if away <= gap => (ink, 0.0),
                _ => {
                    let pixel = |v: f64| ((v * f64::from(mask.width())) as u32).min(mask.width() - 1);
                    (ink, f64::from(mask.get_pixel(pixel(x), pixel(y))[3]) / 255.0)
                }
            }
        };
        let mut out = Vec::with_capacity((size * size * 4) as usize);
        for py in 0..size {
            for px in 0..size {
                let (mut color, mut alpha) = ([0.0; 3], 0.0);
                for i in 0..FINE * FINE {
                    let step = |n: usize| (n as f64 + 0.5) / FINE as f64;
                    let (c, a) = point(
                        (f64::from(px) + step(i % FINE)) / f64::from(size),
                        (f64::from(py) + step(i / FINE)) / f64::from(size),
                    );
                    (0..3).for_each(|n| color[n] += c[n] * a);
                    alpha += a;
                }
                out.extend(color.map(|c| if alpha > 0.0 { (c / alpha).round() as u8 } else { 0 }));
                out.push((alpha / (FINE * FINE) as f64 * 255.0).round() as u8);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_symbol_takes_the_taskbars_ink_and_the_dot_its_own() {
        let icon = TrayIcon { symbol: "calendar", dot: Some("#ff0000".into()), tip: String::new() };
        let drawn = icon.draw(true, 32);
        let at = |x: usize, y: usize| <[u8; 4]>::try_from(&drawn[(y * 32 + x) * 4..][..4]).unwrap();
        assert_eq!(at(25, 25), [255, 0, 0, 255]);
        assert_eq!(at(17, 25)[3], 0, "a gap stands around it");
        let lit = |icon: &TrayIcon, dark| icon.draw(dark, 32).chunks(4).filter(|p| p[3] > 200).map(|p| p[0]).collect::<Vec<_>>();
        let plain = TrayIcon { dot: None, ..icon };
        assert!(lit(&plain, true).len() > 60 && lit(&plain, true).iter().all(|v| *v == 255));
        assert!(lit(&plain, false).iter().all(|v| *v == 0));
    }
}
