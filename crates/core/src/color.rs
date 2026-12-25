//! Colours as people write them. Stored as sRGB parts, from which every notation is derived.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ColorValue {
    /// Each 0 to 1; alpha is 1 for a notation that carries none.
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

/// Longer than any single colour, and more white space than one is worth trimming out of.
const LONGEST: usize = 64;
const SCANNED: usize = 2048;

impl ColorValue {
    pub fn new(red: f64, green: f64, blue: f64, alpha: f64) -> Self {
        let part = |v: f64| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        Self { red: part(red), green: part(green), blue: part(blue), alpha: part(alpha) }
    }
    /// Every notation states 8 bits, so alpha that rounds back to opaque is opaque.
    pub fn has_alpha(&self) -> bool {
        (self.alpha * 255.0).round() < 255.0
    }

    pub fn from_hsl(hue: f64, saturation: f64, lightness: f64, alpha: f64) -> Self {
        let (saturation, lightness) = (saturation.clamp(0.0, 1.0), lightness.clamp(0.0, 1.0));
        let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
        let sector = hue / 60.0;
        let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
        let base = lightness - chroma / 2.0;
        let (r, g, b) = match sector {
            s if s < 1.0 => (chroma, second, 0.0),
            s if s < 2.0 => (second, chroma, 0.0),
            s if s < 3.0 => (0.0, chroma, second),
            s if s < 4.0 => (0.0, second, chroma),
            s if s < 5.0 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };
        Self::new(r + base, g + base, b + base, alpha)
    }
    /// Hue in degrees, then saturation and lightness from 0 to 1.
    pub fn hsl(&self) -> (f64, f64, f64) {
        let (max, min) = (self.red.max(self.green).max(self.blue), self.red.min(self.green).min(self.blue));
        let (chroma, lightness) = (max - min, (max + min) / 2.0);
        // Rounding leaves a trace of chroma at full lightness, where the divisor below is 0.
        let span = 1.0 - (2.0 * lightness - 1.0).abs();
        if chroma <= 0.0 || span <= 0.0 {
            return (0.0, 0.0, lightness);
        }
        let hue = if max == self.red {
            60.0 * (((self.green - self.blue) / chroma) % 6.0)
        } else if max == self.green {
            60.0 * ((self.blue - self.red) / chroma + 2.0)
        } else {
            60.0 * ((self.red - self.green) / chroma + 4.0)
        };
        (if hue < 0.0 { hue + 360.0 } else { hue }, (chroma / span).min(1.0), lightness)
    }

    /// Lightness, chroma, and hue in degrees. Oklab is defined on light, not on the encoded numbers.
    pub fn oklch(&self) -> (f64, f64, f64) {
        let linear = |c: f64| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (linear(self.red), linear(self.green), linear(self.blue));
        let long = (0.4122215 * r + 0.5363325 * g + 0.0514460 * b).cbrt();
        let medium = (0.2119035 * r + 0.6806995 * g + 0.1073970 * b).cbrt();
        let short = (0.0883025 * r + 0.2817188 * g + 0.6299787 * b).cbrt();
        let l = 0.2104543 * long + 0.7936178 * medium - 0.0040720 * short;
        let a = 1.9779985 * long - 2.4285922 * medium + 0.4505937 * short;
        let b = 0.0259040 * long + 0.7827718 * medium - 0.8086758 * short;
        // A neutral has no hue, though its rounding errors would still name one.
        let hue = if a.abs() > 1e-6 || b.abs() > 1e-6 { b.atan2(a).to_degrees() } else { 0.0 };
        (l, a.hypot(b), if hue < 0.0 { hue + 360.0 } else { hue })
    }
    pub fn from_oklch(lightness: f64, chroma: f64, hue: f64, alpha: f64) -> Self {
        let (a, b) = (chroma * hue.to_radians().cos(), chroma * hue.to_radians().sin());
        let long = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let medium = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let short = (lightness - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        let gamma = |c: f64| if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        Self::new(
            gamma(4.0767416621 * long - 3.3077115913 * medium + 0.2309699292 * short),
            gamma(-1.2684380046 * long + 2.6097574011 * medium - 0.3413193965 * short),
            gamma(-0.0041960863 * long - 0.7034186147 * medium + 1.7076147010 * short),
            alpha,
        )
    }

    /// Reads text that is one colour and nothing else. Runs for every visible row, so it refuses early.
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > SCANNED {
            return None;
        }
        let token = text.trim_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c));
        let bytes = token.as_bytes();
        let (first, last) = (*bytes.first()?, *bytes.last()?);
        if bytes.len() > LONGEST {
            return None;
        }
        if last == b')' && first.is_ascii_alphabetic() {
            return Self::functional(token);
        }
        // Six bare digits are far more often a number than a colour.
        let bare = bytes.len() == 6 && bytes.iter().any(u8::is_ascii_alphabetic);
        if !last.is_ascii_hexdigit() || !(first == b'#' || bare) {
            return None;
        }
        Self::hex(token.strip_prefix('#').unwrap_or(token))
    }
    fn hex(digits: &str) -> Option<Self> {
        let values: Vec<u32> =
            digits.chars().map(|c| if c.is_ascii() { c.to_digit(16) } else { None }).collect::<Option<_>>()?;
        let parts: Vec<f64> = match values.len() {
            3 | 4 => values.iter().map(|d| f64::from(d * 17) / 255.0).collect(),
            6 | 8 => values.chunks(2).map(|p| f64::from(p[0] * 16 + p[1]) / 255.0).collect(),
            _ => return None,
        };
        Some(Self::new(parts[0], parts[1], parts[2], parts.get(3).copied().unwrap_or(1.0)))
    }
    fn functional(token: &str) -> Option<Self> {
        let (function, body) = token.strip_suffix(')')?.split_once('(')?;
        let parts = arguments(body)?;
        let alpha = match parts.len() {
            3 => 1.0,
            4 => component(parts[3], 1.0)?,
            _ => return None,
        };
        match function.to_lowercase().as_str() {
            "rgb" | "rgba" => Some(Self::new(
                component(parts[0], 255.0)?,
                component(parts[1], 255.0)?,
                component(parts[2], 255.0)?,
                alpha,
            )),
            // CSS spells both as percentages; a bare `100` would read as 1.0 and answer white.
            "hsl" | "hsla" => Some(Self::from_hsl(angle(parts[0])?, percentage(parts[1])?, percentage(parts[2])?, alpha)),
            "oklch" => {
                // A percentage chroma is a fraction of 0.4, the bound CSS gives the axis.
                let chroma = component(parts[1], 1.0)? * if parts[1].ends_with('%') { 0.4 } else { 1.0 };
                Some(Self::from_oklch(component(parts[0], 1.0)?, chroma, angle(parts[2])?, alpha))
            }
            _ => None,
        }
    }
}

/// One part as a fraction of `scale`; a trailing `%` is always a fraction of the whole.
fn component(text: &str, scale: f64) -> Option<f64> {
    // `parse` also reads `nan`, `inf` and exponents, which CSS never writes here.
    if !text.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '%')) {
        return None;
    }
    let value = match text.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok()? / 100.0,
        None => text.parse::<f64>().ok()? / scale,
    };
    value.is_finite().then_some(value)
}
fn percentage(text: &str) -> Option<f64> {
    text.ends_with('%').then(|| component(text, 1.0))?
}
/// Commas, or spaces with a slash before the alpha; never a mixture.
fn arguments(body: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = if body.contains(',') {
        if body.contains('/') {
            return None;
        }
        body.split(',').map(str::trim).collect()
    } else {
        // Counted on each side, or `rgb(0 255 / 0.5)` would read its alpha as blue.
        let sides: Vec<Vec<&str>> = body.split('/').map(|s| s.split_whitespace().collect()).collect();
        match &sides[..] {
            [a] if a.len() == 3 => a.clone(),
            [a, b] if a.len() == 3 && b.len() == 1 => [a.clone(), b.clone()].concat(),
            _ => return None,
        }
    };
    parts.iter().all(|p| !p.is_empty()).then_some(parts)
}
/// Degrees from 0 up to 360, so `-30deg` and `330` agree.
fn angle(text: &str) -> Option<f64> {
    let digits = text.to_lowercase();
    let degrees: f64 = digits.strip_suffix("deg").unwrap_or(&digits).parse().ok()?;
    degrees.is_finite().then(|| degrees % 360.0 + if degrees < 0.0 { 360.0 } else { 0.0 })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorFormat {
    Hex,
    HexWithAlpha,
    Rgba,
    Hsl,
    HslWithAlpha,
    Oklch,
}
impl ColorFormat {
    pub const ALL: [Self; 6] =
        [Self::Hex, Self::HexWithAlpha, Self::Rgba, Self::Hsl, Self::HslWithAlpha, Self::Oklch];

    pub fn title(self) -> String {
        match self {
            Self::Hex => tr!("Hex"),
            Self::HexWithAlpha => tr!("Hex with Alpha"),
            Self::Rgba => "RGBA".into(),
            Self::Hsl => "HSL".into(),
            Self::HslWithAlpha => tr!("HSL with Alpha"),
            Self::Oklch => "Oklch".into(),
        }
    }
    fn carries_alpha(self) -> bool {
        matches!(self, Self::HexWithAlpha | Self::HslWithAlpha)
    }
    /// An opaque colour is offered without the notations that only add an alpha.
    pub fn offered(color: &ColorValue) -> Vec<Self> {
        Self::ALL.into_iter().filter(|f| color.has_alpha() || !f.carries_alpha()).collect()
    }
    /// What the card shows and Enter copies: the shortest notation that keeps the colour whole.
    pub fn primary(color: &ColorValue) -> Self {
        if color.has_alpha() { Self::HexWithAlpha } else { Self::Hex }
    }
    pub fn write(self, c: &ColorValue) -> String {
        let byte = |v: f64| (v * 255.0).round() as u8;
        match self {
            Self::Hex => format!("#{:02X}{:02X}{:02X}", byte(c.red), byte(c.green), byte(c.blue)),
            Self::HexWithAlpha => format!("{}{:02X}", Self::Hex.write(c), byte(c.alpha)),
            Self::Rgba => {
                format!("rgba({}, {}, {}, {})", byte(c.red), byte(c.green), byte(c.blue), decimal(c.alpha))
            }
            Self::Hsl | Self::HslWithAlpha => {
                let (h, s, l) = c.hsl();
                let alpha = if self.carries_alpha() { format!(", {}", decimal(c.alpha)) } else { String::new() };
                format!("hsl({}deg, {}%, {}%{alpha})", tenths(h), tenths(s * 100.0), tenths(l * 100.0))
            }
            Self::Oklch => {
                let (l, chroma, h) = c.oklch();
                let alpha = if c.has_alpha() { format!(" / {}", decimal(c.alpha)) } else { String::new() };
                // Oklab's axes only run to about 0.4, so chroma needs the third decimal.
                format!("oklch({}% {} {}deg{alpha})", tenths(l * 100.0), decimal(chroma), tenths(h))
            }
        }
    }
}
/// Three decimals at most, without trailing zeros.
fn decimal(v: f64) -> String {
    ((v * 1000.0).round() / 1000.0 + 0.0).to_string()
}
fn tenths(v: f64) -> String {
    ((v * 10.0).round() / 10.0 + 0.0).to_string()
}
