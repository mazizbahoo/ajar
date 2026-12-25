//! The calculator: a query in, one card out. No clock, network or locale of its own; `Env` brings them.

use std::collections::BTreeSet;

pub mod currency;
mod currency_data;
pub mod date;
mod facts;
pub mod format;
mod forms;
pub mod history;
mod holidays;
mod math;
mod moment;
pub mod number_format;
mod parser;
mod phrases;
mod quantity;
mod question;
mod science;
pub mod store;
mod token;
mod tokenizer;
mod units;
mod zone_data;
mod zones;

pub use currency::{Feed, Rates};
pub use jiff::Timestamp;
pub use date::{Calendar, DateStyle, Zone};
pub use number_format::NumberFormat;
use token::{Base, Op, Token};
use unicode_normalization::UnicodeNormalization;

/// What an answer may depend on besides the query.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    pub now: jiff::Timestamp,
    pub calendar: &'a Calendar,
    pub rates: &'a Rates,
    /// The code of the computer's own currency.
    pub region: Option<&'a str>,
}
impl<'a> Env<'a> {
    fn with<'b>(&self, calendar: &'b Calendar) -> Env<'b>
    where
        'a: 'b,
    {
        Env { calendar, ..*self }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Payload {
    /// The same answer twice: grouped to read, and plain to paste.
    Value { display: String, copy: String },
    /// Only for a clear attempt at a conversion, never for a half-typed sum.
    Error(String),
}
impl Payload {
    fn text(text: &str) -> Self {
        Self::Value { display: text.into(), copy: text.into() }
    }
    fn number(value: f64) -> Self {
        Self::suffixed(value, "")
    }
    fn suffixed(value: f64, suffix: &str) -> Self {
        let text = format::copy_text(value);
        Self::Value { display: format::grouped(&text) + suffix, copy: text + suffix }
    }
    /// CSS lengths copy without a space (`24px`), so they paste straight into a style sheet.
    fn measurement(value: f64, unit: &units::UnitDef) -> Self {
        let text = format::copy_text(value);
        let gap = if unit.category == units::Category::Pixels { "" } else { " " };
        Self::Value {
            display: format!("{} {}", format::grouped(&text), unit.symbol),
            copy: format!("{text}{gap}{}", unit.symbol),
        }
    }
    pub fn money(amount: f64, code: &str) -> Self {
        let text = format::currency(amount);
        Self::Value { display: format!("{} {code}", format::grouped(&text)), copy: format!("{text} {code}") }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct CalcResult {
    /// What was worked out, tidied, for the card's left side.
    pub expression: String,
    pub source_badge: Option<String>,
    pub target_badge: Option<String>,
    pub payload: Payload,
    /// False when the copied text, typed back as a query, is not this answer: dates, times, booleans.
    pub can_chain: bool,
    pub rate_feeds: BTreeSet<Feed>,
    /// Whether the answer moves with the clock or calendar.
    pub uses_calendar: bool,
}
impl CalcResult {
    fn new(expression: impl Into<String>, payload: Payload) -> Self {
        Self {
            expression: expression.into(),
            source_badge: None,
            target_badge: None,
            payload,
            can_chain: true,
            rate_feeds: BTreeSet::new(),
            uses_calendar: false,
        }
    }
    /// A phrase's card: the query as typed, badged by what it answers.
    fn phrase(query: &str, payload: Payload, target: String) -> Self {
        Self::new(format::squeeze(query), payload).badges(tr!("Expression"), target)
    }
    fn badges(self, source: impl Into<String>, target: impl Into<String>) -> Self {
        Self { source_badge: Some(source.into()), target_badge: Some(target.into()), ..self }
    }
    fn unchained(self) -> Self {
        Self { can_chain: false, ..self }
    }
    fn calendar(self) -> Self {
        Self { can_chain: false, uses_calendar: true, ..self }
    }
    /// Only a value can be copied; an error has no actions.
    pub fn is_actionable(&self) -> bool {
        matches!(self.payload, Payload::Value { .. })
    }
}
pub fn capitalized(text: &str) -> String {
    let (mut out, mut start) = (String::new(), true);
    for c in text.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        start = c.is_whitespace() || c == '-';
    }
    out
}

/// The answer to a query typed in `format`; its numbers are still English, for `NumberFormat::localize`.
pub fn evaluate(raw: &str, env: &Env, format: &NumberFormat) -> Option<CalcResult> {
    // `ó` may arrive as one character or as two, and both are the same letter.
    let raw: String = raw.nfc().collect();
    let trimmed = raw.trim();
    let trimmed = trimmed.strip_suffix('?').map_or(trimmed, str::trim);
    if trimmed.is_empty() || trimmed.chars().count() > 256 {
        return None;
    }
    if let Some(text) = forms::text(trimmed) {
        return Some(text);
    }
    answer(&format.canonical(trimmed)?, env)
}
/// A query that is already canonical.
fn again(query: &str, env: &Env) -> Option<CalcResult> {
    evaluate(query, env, &NumberFormat::ENGLISH)
}
fn answer(query: &str, env: &Env) -> Option<CalcResult> {
    solve(query, env).or_else(|| if query.contains('(') { solve_brackets(query, env) } else { None })
}
fn solve(query: &str, env: &Env) -> Option<CalcResult> {
    if query.bytes().all(|b| b.is_ascii_alphabetic()) {
        return moment::named(query, env).map(CalcResult::calendar);
    }
    if let Some(answer) = question::asked(query).and_then(|asked| again(asked, env)) {
        return Some(answer);
    }
    if let Some(date) = facts::evaluate(query, env).or_else(|| moment::evaluate(query, env)) {
        return Some(sighting_noted(date, query).calendar());
    }
    // Before the tokenizer, which would reject the words of `5pm ldn in sf`.
    if query.bytes().any(|b| b.is_ascii_alphabetic() || b >= 128 || b == b':') {
        if let Some(zone) = zones::evaluate(query, env) {
            return Some(zone.calendar());
        }
    }
    if let Some(science) = science::evaluate(query, |q| again(q, env)) {
        return science;
    }
    let typed = tokenizer::tokenize(&pace_in_minutes(query)).filter(|t| !t.is_empty())?;
    let tokens = &question::conversion(&typed).unwrap_or(typed)[..];
    if phrases::mentions_split(tokens) {
        if let Some(share) = phrases::split(query, env.rates, env.region) {
            return Some(share);
        }
    }
    if let Some(partial) = partial(tokens, query, env) {
        return Some(partial);
    }
    if let [token] = tokens {
        // A lone number reads as an app search, except one that has to be worked out.
        return match token {
            Token::Int(value, base) if *base != Base::Decimal => {
                let copy = value.to_string();
                let payload = Payload::Value { display: format::grouped(&copy), copy };
                Some(CalcResult::new(query, payload).badges(base.name(), tr!("Decimal")))
            }
            Token::Compact(value) => {
                Some(CalcResult::new(query, Payload::number(*value)).badges(tr!("Expression"), tr!("Result")))
            }
            _ => None,
        };
    }
    if let Some(answer) = base_conversion(tokens, query).or_else(|| forms::number_form(tokens, query)) {
        return Some(answer);
    }
    // Typed arithmetic first, so that names such as `pounds` keep winning in longer sums.
    if let Some(quantity) = quantity::evaluate(tokens, query, env.rates, env.region, false) {
        if quantity.is_actionable() || !currency::is_pair(tokens) {
            return Some(quantity);
        }
    }
    if let Some(answer) = conversion(tokens, query, env.rates) {
        return answer;
    }
    if let Some(bare) = units::parse_bare(tokens) {
        let payload = if bare.compound {
            Payload::text(&format::compound_feet_inches(bare.output))
        } else {
            Payload::measurement(bare.output, &bare.to)
        };
        let expression = format!("{} {}", format::display(bare.input), bare.from.symbol);
        return Some(CalcResult::new(expression, payload).badges(&bare.from.name, &bare.to.name));
    }
    [
        phrases::percent,
        forms::rounding,
        phrases::finance,
        phrases::growth,
        phrases::spoken,
        phrases::statistics,
        phrases::rates,
        phrases::substance,
        phrases::pixel_density,
        phrases::pitch,
    ]
    .iter()
    .find_map(|phrase| phrase(tokens, query))
}
/// Units go before money, so that `10 pounds to kg` stays weight. `Some(None)` ends the search.
fn conversion(tokens: &[Token], query: &str, rates: &Rates) -> Option<Option<CalcResult>> {
    let mismatch = |from: String, to: String| {
        Some(CalcResult::new(query, Payload::Error(tr!("Cannot convert %@ to %@.", from, to))))
    };
    if let Some(units) = units::parse_conversion(tokens).or_else(|| units::parse_pair(tokens)) {
        return Some(match units {
            units::Conversion::Value { input, from, to, output } => {
                let expression = format!("{} {}", format::display(input), from.symbol);
                Some(CalcResult::new(expression, Payload::measurement(output, &to)).badges(&from.name, &to.name))
            }
            units::Conversion::Mismatch { from, to } => mismatch(from.category.name(), to.category.name()),
        });
    }
    Some(match currency::parse_conversion(tokens)? {
        currency::Conversion::Pair { input, from, to } => {
            let mut converter = currency::Converter::new(rates);
            let answer = converter.convert(input, from, to).map(|output| {
                CalcResult::new(format!("{} {}", format::display(input), from.code), Payload::money(output, &to.code))
                    .badges(&from.name, &to.name)
            });
            converter.result(answer, query)
        }
        currency::Conversion::Mismatch { from, to } => mismatch(from, to),
    })
}
/// `5:30 min/km` is a pace of 5.5 minutes.
fn pace_in_minutes(query: &str) -> String {
    for (colon, _) in query.match_indices(':').filter(|_| query.contains('/')) {
        let head = query[..colon].trim_end_matches(|c: char| c.is_ascii_digit());
        let (minutes, tail) = (&query[head.len()..colon], &query[colon + 1..]);
        let seconds = tail.get(..2).filter(|s| s.as_bytes()[0] < b'6' && s.bytes().all(|b| b.is_ascii_digit()));
        let unit = tail.get(2..).and_then(|t| t.trim_start().strip_prefix("min"));
        let is_pace = unit.is_some_and(|t| t.trim_start().starts_with('/'));
        if let Some(seconds) = seconds.filter(|_| is_pace && matches!(minutes.len(), 1 | 2) && !head.ends_with(':')) {
            let total = minutes.parse::<f64>().unwrap_or(0.0) + seconds.parse::<f64>().unwrap_or(0.0) / 60.0;
            return format!("{head}{}{}", format::copy_text(total), &tail[2..]);
        }
    }
    query.to_owned()
}
/// Answers each phrase in brackets by itself and puts the answer in its place.
fn solve_brackets(query: &str, env: &Env) -> Option<CalcResult> {
    let (mut text, mut from, mut changed) = (query.to_owned(), 0, false);
    let (mut feeds, mut uses_calendar) = (BTreeSet::new(), false);
    while let Some(close) = text[from..].find(')').map(|i| from + i) {
        from = close + 1;
        let Some(open) = text[..close].rfind('(') else { continue };
        let inner = &text[open + 1..close];
        let Some(result) = is_phrase(inner).then(|| again(inner, env)).flatten() else { continue };
        let copy = match &result.payload {
            Payload::Value { copy, .. } if result.can_chain || is_span(copy) => copy.replace(',', ""),
            _ if !result.rate_feeds.is_empty() && !result.is_actionable() => {
                return Some(CalcResult { expression: query.into(), ..result });
            }
            _ => continue,
        };
        feeds.extend(result.rate_feeds);
        uses_calendar |= result.uses_calendar;
        let answer = match copy.strip_prefix('-') {
            Some(positive) => format!("(-({positive}))"),
            None => format!("({copy})"),
        };
        from = open + answer.len();
        text.replace_range(open..=close, &answer);
        changed = true;
    }
    let mut answer = wrapped_quantity(&text, env).or_else(|| if changed { solve(&text, env) } else { None })?;
    answer.rate_feeds.append(&mut feeds);
    answer.uses_calendar |= uses_calendar;
    Some(CalcResult { expression: format::expression(query), ..answer })
}
/// `(2m)` is `2 m`, where a bare `2m` converts.
fn wrapped_quantity(text: &str, env: &Env) -> Option<CalcResult> {
    if !text.starts_with('(') || !text.ends_with(')') || !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    quantity::evaluate(&tokenizer::tokenize(text)?, text, env.rates, env.region, true)
        .filter(|q| q.is_actionable() || !q.rate_feeds.is_empty())
}
/// Neither a lone quantity (`2m`) nor a half-typed `2 +`.
fn is_phrase(inner: &str) -> bool {
    tokenizer::tokenize(inner).is_none_or(|t| t.len() > 2 && !matches!(t.last(), Some(Token::Op(_))))
}
fn is_span(copy: &str) -> bool {
    matches!(copy.rsplit(' ').next(), Some("day" | "days" | "wk" | "hr" | "min" | "s"))
}
/// An operator at the end keeps the last complete answer on the card while the user types on.
fn partial(tokens: &[Token], query: &str, env: &Env) -> Option<CalcResult> {
    let (Token::Op(op), prefix) = tokens.split_last().filter(|(_, p)| !p.is_empty())? else { return None };
    let sign = match op {
        Op::Multiply => "×",
        Op::Divide => "÷",
        Op::Add | Op::Subtract | Op::Power => op.text(),
        _ => return None,
    };
    let card = |value| {
        let result = CalcResult::new(format::expression(query), Payload::number(value));
        Some(result.badges(tr!("Expression"), tr!("Result")))
    };
    if let [Token::Number(value) | Token::Compact(value)] = prefix {
        return card(*value);
    }
    let text = typed(prefix);
    if let Some(quantity) = quantity::evaluate(prefix, &text, env.rates, env.region, true) {
        return Some(CalcResult { expression: format!("{} {sign}", quantity.expression), ..quantity });
    }
    // A conversion's echo drops its target, so show the text as typed; the badges name both.
    if let Some(complete) = again(&text, env) {
        return Some(CalcResult { expression: format::expression(query), ..complete });
    }
    card(parser::scalar(prefix)?)
}
fn typed(tokens: &[Token]) -> String {
    let words: Vec<String> = tokens
        .iter()
        .map(|token| match token {
            Token::Number(v) | Token::Compact(v) if v.fract() == 0.0 && v.abs() < 9.2e18 => (*v as i64).to_string(),
            Token::Number(v) | Token::Compact(v) => format!("{v:?}"),
            // The radix stays, so that `0xff -` still says it came from hexadecimal.
            Token::Int(v, base) => base.prefix().to_owned() + &in_radix(*v, *base as u32).to_lowercase(),
            Token::Ident(name) => name.clone(),
            Token::Op(op) => op.text().into(),
            Token::Arrow => "->".into(),
            Token::Comma => ",".into(),
        })
        .collect();
    words.join(" ")
}
/// A moon sighting can move the day by one, so the card says so; the copy stays exact.
fn sighting_noted(mut result: CalcResult, query: &str) -> CalcResult {
    if let Payload::Value { display, .. } = &mut result.payload {
        if holidays::mentions_sighted_day(query) {
            *display = format!("{display} {}", tr!("(±1 day)"));
        }
    }
    result
}
fn in_radix(mut value: u64, radix: u32) -> String {
    let mut digits = vec![];
    while value > 0 || digits.is_empty() {
        digits.push(char::from_digit((value % u64::from(radix)) as u32, radix).unwrap().to_ascii_uppercase());
        value /= u64::from(radix);
    }
    digits.iter().rev().collect()
}
/// `255 to hex`, `2*128 to hex`, `0xff to base 7`.
fn base_conversion(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let (value, radix) = match tokens {
        [value @ .., c, Token::Ident(name)] if c.is_connector() && Base::named(name).is_some() => {
            (value, Base::named(name)? as u32)
        }
        [value @ .., c, base, Token::Number(radix) | Token::Compact(radix)] if c.is_connector() && base.is("base") => {
            (value, Some(*radix as u32).filter(|r| (2..=36).contains(r) && radix.fract() == 0.0)?)
        }
        _ => return None,
    };
    if value.is_empty() {
        return None;
    }
    let literal = || format::blank_words(query).next().unwrap_or(query).to_owned();
    let whole = |v: f64| (v >= 0.0 && v.fract() == 0.0 && v <= math::EXACT).then_some(v as u64);
    let (source, badge, expression) = match value {
        [Token::Int(value, base)] => (*value, base.name(), literal()),
        [Token::Number(v) | Token::Compact(v)] if whole(*v).is_some() => (whole(*v)?, tr!("Decimal"), literal()),
        _ => {
            let source = whole(parser::scalar(value)?)?;
            (source, tr!("Decimal"), format::grouped(&source.to_string()))
        }
    };
    let base = Base::from_radix(radix);
    let copy = base.map_or("", Base::prefix).to_owned() + &in_radix(source, radix);
    let display = if radix == 10 { format::grouped(&copy) } else { copy.clone() };
    let name = base.map_or_else(|| tr!("Base %@", radix.to_string()), Base::name);
    Some(CalcResult::new(expression, Payload::Value { display, copy }).badges(badge, name))
}
