//! Number formatting that no locale can change; `NumberFormat` puts the answer in the user's own style last.

use super::math::EXACT;

pub fn is_blank(c: char) -> bool {
    if c.is_ascii() { c == ' ' || ('\t'..='\r').contains(&c) } else { c.is_whitespace() }
}
pub fn blank_words(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    text.split(is_blank).filter(|w| !w.is_empty())
}
pub fn squeeze(text: &str) -> String {
    blank_words(text).collect::<Vec<_>>().join(" ")
}
pub fn expression(query: &str) -> String {
    squeeze(query).replace('*', "×").replace('/', "÷")
}
/// At most ten significant digits, no trailing zeros, thousands separated.
pub fn display(value: f64) -> String {
    grouped(&copy_text(value))
}
/// The same rounding without grouping, for the clipboard.
pub fn copy_text(value: f64) -> String {
    // Past 2^53 the precision is gone, so the exponent form is the honest answer there.
    if value.round() == value && value.abs() <= EXACT {
        return (value as i64).to_string();
    }
    general(value, 10)
}
/// C's `%.<digits>g`.
pub fn general(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return if value.is_nan() { "nan" } else if value > 0.0 { "inf" } else { "-inf" }.into();
    }
    let text = format!("{value:.*e}", digits - 1);
    let (mantissa, exponent) = text.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    if exponent < -4 || exponent >= digits as i32 {
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{}e{sign}{:02}", trimmed(mantissa), exponent.abs());
    }
    trimmed(&format!("{value:.*}", (digits as i32 - 1 - exponent) as usize)).to_owned()
}
pub fn trimmed(text: &str) -> &str {
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { text }
}
/// Money: two decimals, more below a cent.
pub fn currency(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude < 1e-9 || magnitude.is_nan() {
        return "0.00".into();
    }
    if magnitude >= 0.01 {
        return format!("{value:.2}");
    }
    let places = 3 - magnitude.log10().floor() as i32;
    format!("{value:.*}", places as usize).trim_end_matches('0').to_owned()
}
pub fn compound_feet_inches(feet: f64) -> String {
    let sign = if feet < 0.0 { "-" } else { "" };
    let whole = feet.abs().trunc();
    let inches = display((feet.abs() - whole) * 12.0);
    let inches = format!("{inches} {}", if inches == "1" { "inch" } else { "inches" });
    if whole == 0.0 {
        return format!("{sign}{inches}");
    }
    format!("{sign}{} {} {inches}", display(whole), if whole == 1.0 { "foot" } else { "feet" })
}
/// Seconds as the largest units that fit: `8,700` is `2 hr 25 min`. A month has no fixed length, so weeks lead.
pub fn timespan(seconds: f64) -> String {
    if !seconds.is_finite() {
        return display(seconds);
    }
    let mut rest = seconds.abs().round();
    let mut parts = vec![];
    for (step, symbol) in [(604800.0, "wk"), (86400.0, "day"), (3600.0, "hr"), (60.0, "min"), (1.0, "s")] {
        if rest >= step {
            let count = (rest / step).trunc();
            rest -= count * step;
            parts.push(format!("{} {symbol}", grouped(&format!("{count:.0}"))));
        }
    }
    if parts.is_empty() {
        return format!("{} s", display(seconds));
    }
    format!("{}{}", if seconds < 0.0 { "-" } else { "" }, parts.join(" "))
}
pub fn grouped(text: &str) -> String {
    if text.contains(['e', 'E']) {
        return text.to_owned();
    }
    let (sign, body) = text.strip_prefix('-').map_or(("", text), |b| ("-", b));
    let (whole, fraction) = body.split_at(body.find('.').unwrap_or(body.len()));
    let mut out = String::from(sign);
    let count = whole.chars().count();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (count - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out + fraction
}
