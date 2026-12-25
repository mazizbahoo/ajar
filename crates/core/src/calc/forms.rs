//! Answers in another notation (`1234567 to sci`, `5400 s to hms`), rounding, fractions, and text in quotes.

use super::format::{self, blank_words, is_blank};
use super::math;
use super::parser::{self, Kind, Value};
use super::phrases::multiplier_card;
use super::token::{first_match, operands, Token};
use super::units::{self, Category};
use super::{CalcResult, Payload};
use unicode_segmentation::UnicodeSegmentation;

pub fn number_form(tokens: &[Token], query: &str) -> Option<CalcResult> {
    const FORMS: &[(&str, &str)] = &[
        ("scientific notation", "sci"),
        ("sci not", "sci"),
        ("scientific", "sci"),
        ("sci", "sci"),
        ("dms", "dms"),
        ("hms", "hms"),
        ("laptime", "lap"),
        ("lap time", "lap"),
        ("multiplier", "multiplier"),
        ("multiple", "multiplier"),
        ("plain number", "plain"),
        ("number", "plain"),
        ("num", "plain"),
    ];
    let last = tokens.last()?.ident().filter(|_| tokens.len() >= 3)?;
    let (value, form) = FORMS.iter().filter(|(words, _)| words.ends_with(last)).find_map(|(words, form)| {
        let words: Vec<&str> = words.split(' ').collect();
        let start = tokens.len().checked_sub(words.len() + 1).filter(|s| *s > 0)?;
        let named = tokens[start].is_connector() && tokens[start + 1..].iter().zip(&words).all(|(t, w)| t.is(w));
        named.then(|| parser::value(&tokens[..start])).flatten().map(|v| (v, *form))
    })?;
    let time = || value.unit().filter(|u| u.category == Category::Time);
    let text = |text: String, badge| Some(CalcResult::phrase(query, Payload::text(&text), badge));
    match form {
        "sci" => text(scientific(value.is_scalar().then(|| value.effective())?)?, tr!("Scientific")),
        "dms" => {
            let degrees = match &value.kind {
                Kind::Scalar => value.effective(),
                Kind::Unit(u) if u.category == Category::Angle => {
                    value.amount * u.factor / units::by_name("deg")?.factor
                }
                _ => return None,
            };
            text(sexagesimal(degrees, ["° ", "′ ", "″"]), tr!("Degrees, Minutes, Seconds")).map(CalcResult::unchained)
        }
        "hms" => {
            let hours = value.amount * time()?.factor / 3600.0;
            text(sexagesimal(hours, ["h ", "m ", "s"]), tr!("Hours, Minutes, Seconds")).map(CalcResult::unchained)
        }
        "lap" => {
            let seconds = value.amount * time()?.factor;
            (value.amount >= 0.0).then(|| text(lap_time(seconds), tr!("Lap Time"))).flatten().map(CalcResult::unchained)
        }
        "multiplier" => value.is_scalar().then(|| multiplier_card(value.effective(), query)).flatten(),
        _ => value
            .is_scalar()
            .then(|| CalcResult::phrase(query, Payload::number(value.effective()), tr!("Result"))),
    }
}
/// `1.234567e6`, which the tokenizer reads back as the same number.
fn scientific(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some("0e0".into());
    }
    let exponent = value.abs().log10().floor() as i32;
    let text = format!("{:.9}", value / 10f64.powi(exponent));
    let mantissa = format::trimmed(&text);
    // Rounding can carry the mantissa to ten: 9.9999999999 is 1e1.
    if let "10" | "-10" = mantissa {
        return Some(format!("{}e{}", &mantissa[..mantissa.len() - 1], exponent + 1));
    }
    Some(format!("{mantissa}e{exponent}"))
}
fn lap_time(seconds: f64) -> String {
    let milliseconds = (seconds * 1000.0).round();
    let whole = (milliseconds / 1000.0) as i64;
    let text = format!("{:02}:{:02}:{:02}", whole / 3600, whole / 60 % 60, whole % 60);
    match milliseconds % 1000.0 {
        f if f > 0.0 => format!("{text}.{}", format!("{:03}", f as i64).trim_end_matches('0')),
        _ => text,
    }
}
/// A whole unit, its sixtieths and their sixtieths, the last to two decimals.
fn sexagesimal(value: f64, marks: [&str; 3]) -> String {
    let hundredths = (value.abs() * 360_000.0).round();
    let whole = (hundredths / 360_000.0).floor();
    let minutes = ((hundredths - whole * 360_000.0) / 6_000.0).floor();
    let seconds = (hundredths - whole * 360_000.0 - minutes * 6_000.0) / 100.0;
    let sign = if value < 0.0 { "-" } else { "" };
    let [a, b, c] = marks;
    format!("{sign}{}{a}{minutes}{b}{}{c}", format::display(whole), format::display(seconds))
}

// Rounding: `1/3 to 2 dp`, `round 17 to the nearest 5`, `0.75 as fraction`.

#[derive(Clone, Copy, PartialEq)]
enum Rule {
    Up,
    Down,
}
fn apply(amount: f64, rule: Option<Rule>) -> f64 {
    match rule {
        None => amount.round(),
        Some(Rule::Up) => amount.ceil(),
        Some(Rule::Down) => amount.floor(),
    }
}
#[rustfmt::skip]
const ROUNDING_WORDS: &[&str] = &[
    "round", "rounded", "nearest", "dp", "decimal", "decimals", "digit", "digits", "places", "fraction", "frac",
    "improper", "mixed",
];
pub fn rounding(tokens: &[Token], query: &str) -> Option<CalcResult> {
    if !tokens.iter().any(|t| t.is_any(ROUNDING_WORDS)) {
        return None;
    }
    fraction(tokens, query).or_else(|| rounded(tokens, query))
}
fn direction(rest: &mut &[Token]) -> Option<Rule> {
    let rule = match rest.first()?.ident()? {
        "up" => Rule::Up,
        "down" => Rule::Down,
        _ => return None,
    };
    *rest = &rest[1..];
    Some(rule)
}
enum Precision {
    Step(f64),
    Decimals(i32),
}
fn rounded(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let mut rest = tokens;
    let mut rule = None;
    let leads = rest.first().is_some_and(|t| t.is("round"));
    if leads {
        rest = &rest[1..];
        rule = direction(&mut rest);
    }
    let stops: &[&str] = if leads { &["rounded", "to", "up", "down"] } else { &["rounded", "to"] };
    let end = rest.iter().position(|t| t.is_any(stops))?;
    let mut value = parser::value(&rest[..end]).filter(|v| !v.percent)?;
    rest = &rest[end..];
    let named = rest[0].is("rounded");
    if named || (leads && !rest[0].is("to")) {
        if rule.is_some() {
            return None;
        }
        rest = &rest[usize::from(named)..];
        rule = direction(&mut rest);
    }
    let precision = if rest.is_empty() {
        (rule.is_some() || named).then_some(Precision::Step(1.0))?
    } else {
        rest[0].is("to").then(|| precision(&rest[1..], &mut rule)).flatten()?
    };
    value.amount = match precision {
        Precision::Step(step) => apply(value.amount / step, rule) * step,
        Precision::Decimals(places) => {
            let scale = 10f64.powi(places);
            apply(value.amount * scale, rule) / scale
        }
    };
    value.amount.is_finite().then(|| CalcResult::phrase(query, value.payload(), tr!("Rounded")))
}
/// `nearest 5`, `next 10`, `nearest 8th`, `2 dp`; a bare `10` is a step only after `up` or `down`.
fn precision(tokens: &[Token], rule: &mut Option<Rule>) -> Option<Precision> {
    let mut target = if tokens.first()?.is("the") { &tokens[1..] } else { tokens };
    match target.first()?.ident() {
        Some("nearest") => {}
        Some(word @ ("next" | "last")) => {
            let implied = if word == "next" { Rule::Up } else { Rule::Down };
            if rule.is_some_and(|r| r != implied) {
                return None;
            }
            *rule = Some(implied);
        }
        _ => {
            if rule.is_some() {
                if let Some(step) = parser::scalar(target).filter(|s| *s > 0.0) {
                    return Some(Precision::Step(step));
                }
            }
            let places = target[0].number().filter(|p| p.fract() == 0.0 && (0.0..=15.0).contains(p))?;
            let words: Vec<&str> = target[1..].iter().map(|t| t.ident().unwrap_or("?")).collect();
            return matches!(
                words[..],
                ["dp" | "digit" | "digits" | "decimal" | "decimals" | "places"]
                    | ["decimal", "places" | "place" | "point" | "points"]
            )
            .then_some(Precision::Decimals(places as i32));
        }
    }
    target = &target[1..];
    if let [Token::Ident(name)] = target {
        let step = match name.as_str() {
            "ten" => 10.0,
            "hundred" => 100.0,
            "thousand" => 1e3,
            "million" => 1e6,
            "half" => 0.5,
            "third" => 1.0 / 3.0,
            "quarter" => 0.25,
            "tenth" => 0.1,
            "hundredth" => 0.01,
            "thousandth" => 0.001,
            _ => 0.0,
        };
        if step > 0.0 {
            return Some(Precision::Step(step));
        }
    }
    if let [first, suffix] = target {
        if let Some(denominator) = first.number().filter(|d| *d >= 2.0 && suffix.is_any(&["st", "nd", "rd", "th"])) {
            return Some(Precision::Step(1.0 / denominator));
        }
    }
    parser::scalar(target).filter(|s| *s > 0.0).map(Precision::Step)
}
fn fraction(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let mixed = tokens.iter().any(|t| t.is("mixed"));
    let targets: &[&str] = if mixed {
        &["mixed", "mixed number", "a mixed number", "mixed fraction", "a mixed fraction"]
    } else {
        &["fraction", "a fraction", "frac", "improper", "improper fraction", "an improper fraction"]
    };
    let parts = ["as", "to", "in"]
        .iter()
        .flat_map(|c| targets.iter().map(move |t| format!("_ {c} {t}")))
        .find_map(|p| operands(tokens, &p))?;
    let value = parser::value(parts[0]).filter(Value::is_scalar)?;
    let (n, d) = simplest_fraction(value.effective())?;
    let text = if d == 1 {
        n.to_string()
    } else if mixed && n.abs() > d {
        format!("{}{} {}/{d}", if n < 0 { "-" } else { "" }, n.abs() / d, n.abs() % d)
    } else {
        format!("{n}/{d}")
    };
    Some(CalcResult::phrase(query, Payload::text(&text), tr!("Fraction")))
}
/// The continued fraction within a billionth of the value, with a denominator people can read.
fn simplest_fraction(value: f64) -> Option<(i64, i64)> {
    let target = value.abs();
    if !value.is_finite() || target >= 1e9 {
        return None;
    }
    let (mut n0, mut n, mut d0, mut d, mut rest) = (0.0, 1.0, 1.0, 0.0, target);
    for _ in 0..32 {
        let whole = f64::floor(rest);
        (n0, n) = (n, whole * n + n0);
        (d0, d) = (d, whole * d + d0);
        if d > 10_000.0 {
            return None;
        }
        if (n / d - target).abs() <= 1e-9 * target.max(1.0) {
            return Some((if value < 0.0 { -n } else { n } as i64, d as i64));
        }
        rest = 1.0 / (rest - whole);
        if !rest.is_finite() {
            return None;
        }
    }
    None
}

// Text in quotes: `length of "hello"`, `"hello" to uppercase`.

pub fn text(query: &str) -> Option<CalcResult> {
    let is_quote = |c: char| matches!(c, '"' | '“' | '”');
    let (open, close) = (query.find(is_quote)?, query.rfind(is_quote)?);
    if open >= close {
        return None;
    }
    let width = |at: usize| query[at..].chars().next().map_or(1, char::len_utf8);
    let text = &query[open + width(open)..close];
    let words = |s: &str| blank_words(&s.to_lowercase()).map(str::to_owned).collect::<Vec<_>>();
    let (mut words_before, after) = (words(&query[..open]), words(&query[close + width(close)..]));
    if words_before.last().is_some_and(|w| w == "of" || w == "in") {
        words_before.pop();
    }
    let words = if words_before.is_empty() && after.first().is_some_and(|w| matches!(w.as_str(), "to" | "in" | "as")) {
        after[1..].to_vec()
    } else if after.is_empty() {
        words_before
    } else {
        return None;
    };
    let count = |n: usize, badge| {
        Some(CalcResult::new(query, Payload::number(n as f64)).badges(tr!("Text"), badge))
    };
    let out = match words.join(" ").as_str() {
        "length" | "len" | "count" | "character count" | "characters" | "chars" | "letters" | "count characters" => {
            return count(text.graphemes(true).count(), tr!("Characters"));
        }
        "word count" | "words" | "count words" => return count(blank_words(text).count(), tr!("Words")),
        "uppercase" | "upper case" | "upper" | "caps" => text.to_uppercase(),
        "lowercase" | "lower case" | "lower" => text.to_lowercase(),
        "capitalize" | "capitalized" | "title case" => super::capitalized(text),
        "reverse" | "reversed" => text.graphemes(true).rev().collect(),
        "trim" | "trimmed" => text.trim().to_owned(),
        _ => {
            let [end, n, noun] = &words[..] else { return None };
            let n: usize = n.parse().ok()?;
            let first = match end.as_str() {
                "first" => true,
                "last" => false,
                _ => return None,
            };
            let take = |all: Vec<&str>, joiner: &str| {
                let from = if first { 0 } else { all.len().saturating_sub(n) };
                all[from..(from + n).min(all.len())].join(joiner)
            };
            match noun.as_str() {
                "characters" | "character" | "chars" | "char" | "letters" => take(text.graphemes(true).collect(), ""),
                "words" | "word" => take(text.split(is_blank).filter(|w| !w.is_empty()).collect(), " "),
                _ => return None,
            }
        }
    };
    (!out.is_empty())
        .then(|| CalcResult::new(query, Payload::text(&out)).badges(tr!("Text"), tr!("Result")).unchained())
}
/// `remainder of 17 / 5` and friends share this shape.
pub fn first_scalar(tokens: &[Token], patterns: &[&str]) -> Option<f64> {
    parser::scalar(first_match(tokens, patterns)?[0]).filter(|v| (0.0..=math::EXACT).contains(v) && v.fract() == 0.0)
}
