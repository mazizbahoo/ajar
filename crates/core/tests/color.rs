use ajar_core::color::{ColorFormat, ColorValue};

fn rgb(r: f64, g: f64, b: f64, a: f64) -> ColorValue {
    ColorValue::new(r / 255.0, g / 255.0, b / 255.0, a)
}
fn close(a: &ColorValue, b: &ColorValue, alpha: bool) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() < 1.0 / 255.0;
    near(a.red, b.red) && near(a.green, b.green) && near(a.blue, b.blue) && (!alpha || near(a.alpha, b.alpha))
}

#[test]
fn recognised_notations_resolve_to_srgb() {
    let rows = [
        ("#FF5733", rgb(255.0, 87.0, 51.0, 1.0)),
        ("#645075", rgb(100.0, 80.0, 117.0, 1.0)),
        ("#0f0", rgb(0.0, 255.0, 0.0, 1.0)),
        ("#0f08", rgb(0.0, 255.0, 0.0, 136.0 / 255.0)),
        ("rgb(255, 87, 51)", rgb(255.0, 87.0, 51.0, 1.0)),
        ("rgb(0 255 0 / 0.5)", rgb(0.0, 255.0, 0.0, 0.5)),
        ("rgba(255,87,51,0.5)", rgb(255.0, 87.0, 51.0, 0.5)),
        ("hsl(120, 100%, 50%)", rgb(0.0, 255.0, 0.0, 1.0)),
        ("hsl(10.6deg 100% 60%)", rgb(255.0, 87.0, 51.0, 1.0)),
        ("oklch(62.7955% 0.257683 29.2338)", rgb(255.0, 0.0, 0.0, 1.0)),
        ("oklch(0.627955 64.42% 29.2338deg / 0.5)", rgb(255.0, 0.0, 0.0, 0.5)),
    ];
    for (text, expected) in rows {
        assert!(close(&ColorValue::parse(text).expect(text), &expected, true), "{text}");
    }
}
#[test]
fn six_hex_digits_need_a_letter_or_a_hash() {
    for (text, hex) in [("FF5733", "#FF5733"), ("abcdef", "#ABCDEF"), ("12345a", "#12345A"), (" \t0aBcD0\n", "#0ABCD0")] {
        assert!(ColorValue::parse(text).is_some() && ColorValue::parse(text) == ColorValue::parse(hex), "{text}");
    }
    for text in ["645075", "127606", "859367", "123456", "000000", " \t012345\n"] {
        assert_eq!(ColorValue::parse(text), None, "{text}");
    }
}
#[test]
fn malformed_colours_and_partial_matches_are_rejected() {
    let long = format!("#{}", "f".repeat(96));
    #[rustfmt::skip]
    let rows = [
        "#FF5733 and more", "rgb(255, 87, 51) plus", "(255, 87, 51)", "#", "rgb",
        "abc", "abcd", "abcde", "abcdef0", "FF573380", "FF5G33", "FF 733", "FF5733 and more",
        "#GGGGGG", "#12345", "report.pdf", "rgb(1, 2)", "rgb(1, 2, 3", "hsl(1, 2, 3, 4, 5)",
        "cmyk(0, 1, 1, 0)", "255, 87, 51", &long,
        "rgb(nan, 0, 0)", "hsl(inf, 100%, 50%)", "rgb(1e400, 0, 0)", "rgba(0, 0, 0, nan)",
        "hsl(120, 100, 50)", "hsl(120 100 50)", "hsla(120, 100, 50, 1)",
        "rgb(255,,87,51)", "rgb(255,87,51,)", "rgb(255, 87)", "rgb()", "rgb(1,2,3,4,5)",
        "rgb(1/2, 3, 4)", "rgb(255, 87, 51 / 0.5)", "rgb(0 255 0 / 0.5 / 1)", "rgb(/0.5)",
        "rgb(0 255 / 0.5)", "hsl(120 100% / 50%)", "rgb(0 / 255 0)", "rgb(0 255 0 0)",
        "rgb(0x10, 0, 0)", "rgb(1e2, 0, 0)", "rgb(+255, 0, 0)", "#\u{ff46}\u{ff46}\u{ff46}",
    ];
    for text in rows {
        assert_eq!(ColorValue::parse(text), None, "{text}");
    }
}
#[test]
fn css_aliases_accept_optional_alpha_and_multiline_space() {
    #[rustfmt::skip]
    let rows = [
        "rgba(255, 87, 51)", "rgb(255, 87, 51, 0.5)", "hsla(120, 100%, 50%)", "hsl(120, 100%, 50%, 0.5)",
        "hsl(120, 100%, 50%, 50%)", "rgb(0 255 0)", "rgb(255,\n87,\n51)", "rgb(0\n255\n0)",
    ];
    for text in rows {
        assert!(ColorValue::parse(text).is_some(), "{text}");
    }
}
#[test]
fn edges_of_white_and_alpha() {
    let almost = ColorValue::parse("rgb(100%, 100%, 99.99999999999999%)").unwrap();
    assert!(almost.hsl().1.is_finite() && !ColorFormat::Oklch.write(&almost).contains("NaN"));
    assert_eq!(ColorFormat::HexWithAlpha.write(&ColorValue::parse("#0f0f").unwrap()), "#00FF00FF");
    assert!(!ColorValue::parse("#000000FF").unwrap().has_alpha());
}
#[test]
fn formats_keep_their_precision_and_alpha() {
    use ColorFormat::*;
    let rows = [
        ("#FF5733", Hex, "#FF5733"),
        ("#FF5733", Rgba, "rgba(255, 87, 51, 1)"),
        ("#FF5733", Hsl, "hsl(10.6deg, 100%, 60%)"),
        ("#FF5733", Oklch, "oklch(68% 0.21 33.7deg)"),
        ("rgba(255, 87, 51, 0.5)", HexWithAlpha, "#FF573380"),
        ("#DDDDDD", Oklch, "oklch(89.8% 0 0deg)"),
        ("rgba(0, 255, 0, 0.5)", Oklch, "oklch(86.6% 0.295 142.5deg / 0.5)"),
    ];
    for (input, format, expected) in rows {
        assert_eq!(format.write(&ColorValue::parse(input).unwrap()), expected);
    }
}
#[test]
fn only_a_translucent_colour_offers_the_alpha_notations() {
    let opaque = ColorValue::parse("#FF5733").unwrap();
    assert_eq!(ColorFormat::offered(&opaque), [ColorFormat::Hex, ColorFormat::Rgba, ColorFormat::Hsl, ColorFormat::Oklch]);
    assert_eq!(ColorFormat::primary(&opaque), ColorFormat::Hex);
    let clear = ColorValue::parse("rgba(255, 87, 51, 0.5)").unwrap();
    assert_eq!(ColorFormat::offered(&clear), ColorFormat::ALL);
    assert_eq!(ColorFormat::primary(&clear), ColorFormat::HexWithAlpha);
}
#[test]
fn offered_formats_round_trip_to_within_one_step() {
    let mut trips = 0;
    for r in (0..=255).step_by(17) {
        for g in (0..=255).step_by(29) {
            for b in (0..=255).step_by(43) {
                for a in [255, 128] {
                    let color = rgb(r as f64, g as f64, b as f64, a as f64 / 255.0);
                    for format in ColorFormat::offered(&color).into_iter().filter(|f| *f != ColorFormat::Oklch) {
                        let text = format.write(&color);
                        let back = ColorValue::parse(&text).expect(&text);
                        assert!(close(&back, &color, back.has_alpha() == color.has_alpha()), "{text}");
                        trips += 1;
                    }
                }
            }
        }
    }
    assert!(trips > 500);
}
