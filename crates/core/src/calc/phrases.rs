//! Sums asked in words: percentages, shares, growth, loans, lists, proportions, recipes, screens and notes.

use super::currency::Rates;
use super::format::{self, blank_words, squeeze};
use super::math;
use super::parser::{self, Kind, Value};
use super::token::{fill, first_match, id, names_unit_or_currency, operands, Op, Token};
use super::units::{self, Category};
use super::{quantity, tokenizer, CalcResult, Payload};

type Part<'a> = &'a [Token];
const PERCENT: Token = Token::Op(Op::Percent);

fn has(tokens: &[Token], word: &str) -> bool {
    tokens.iter().any(|t| t.is(word))
}
fn solve(template: &str, parts: &[Part]) -> Option<Value> {
    parser::value(&fill(template, parts))
}
fn number(template: &str, parts: &[Part]) -> Option<f64> {
    parser::scalar(&fill(template, parts))
}
fn percent_card(value: f64, query: &str, badge: String) -> Option<CalcResult> {
    value.is_finite().then(|| CalcResult::phrase(query, Payload::suffixed(value, "%"), badge))
}
fn value_card(value: Value, query: &str, badge: String) -> Option<CalcResult> {
    value.amount.is_finite().then(|| CalcResult::phrase(query, value.payload(), badge))
}

// Percentages.

pub fn percent(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let tokens = &without_comment(tokens);
    if let Some((value, badge)) = adjusted(tokens).or_else(|| three_amount(tokens)).or_else(|| with_tax(tokens)) {
        return value_card(value, query, badge);
    }
    if let Some((value, badge)) = percentage(tokens).or_else(|| three_percentage(tokens)) {
        return percent_card(value, query, badge);
    }
    ratio(tokens, query)
}
/// Drops words that name a percentage without changing it: `20% discount off 100` is `20% off 100`.
fn without_comment(tokens: &[Token]) -> Vec<Token> {
    #[rustfmt::skip]
    const KEPT: &[&str] =
        &["tip", "of", "on", "off", "is", "what", "with", "change", "increase", "decrease", "after"];
    let mut tokens = tokens.to_vec();
    if let Some(sales) = tokens.iter().position(|t| t.is("sales")) {
        if tokens.get(sales + 1).is_some_and(|t| t.is("tax")) {
            tokens.remove(sales);
        }
    }
    let Some(at) = tokens.iter().position(|t| *t == PERCENT).filter(|i| i + 2 < tokens.len()) else { return tokens };
    let relation = &tokens[at + 2];
    let comment = tokens[at + 1].ident().is_some_and(|name| {
        let inside = is_tax(name) && relation.is("in");
        !KEPT.contains(&name) && !names_unit_or_currency(name) && !inside && relation.is_any(&["of", "on", "off", "in"])
    });
    if comment {
        tokens.remove(at + 1);
    }
    tokens
}
fn is_tax(name: &str) -> bool {
    matches!(name, "tax" | "vat" | "gst")
}
fn with_tax(tokens: &[Token]) -> Option<(Value, String)> {
    let [body @ .., last] = tokens else { return None };
    if tokens.len() < 4 || !last.ident().is_some_and(is_tax) || body.last() != Some(&PERCENT) {
        return None;
    }
    parser::value(body).filter(|v| !v.percent).map(|v| (v, tr!("Total")))
}
/// The pattern, which part keeps its unit, and what the percentage makes of it.
type Adjustment = (&'static str, usize, fn(f64) -> f64, &'static str);
#[rustfmt::skip]
const ADJUSTMENTS: &[Adjustment] = &[
    ("_ % tip on _", 1, |p| p / 100.0, "Tip"),
    ("_ % tip of _", 1, |p| p / 100.0, "Tip"),
    ("_ % off _", 1, |p| 1.0 - p / 100.0, "Discounted"),
    ("_ % off of _", 1, |p| 1.0 - p / 100.0, "Discounted"),
    ("take _ % off _", 1, |p| 1.0 - p / 100.0, "Discounted"),
    ("_ % of _", 1, |p| p / 100.0, "Result"),
    ("_ % from _", 1, |p| p / 100.0, "Result"),
    ("_ % on _", 1, |p| 1.0 + p / 100.0, "Increased"),
    ("_ is _ % of what", 0, |p| 100.0 / p, "Total"),
    ("_ is _ % off what", 0, |p| 1.0 / (1.0 - p / 100.0), "Total"),
    ("_ is _ % on what", 0, |p| 1.0 / (1.0 + p / 100.0), "Total"),
    ("_ % of what is _", 1, |p| 100.0 / p, "Total"),
    ("_ % off what is _", 1, |p| 1.0 / (1.0 - p / 100.0), "Total"),
    ("_ % on what is _", 1, |p| 1.0 / (1.0 + p / 100.0), "Total"),
    ("_ % tax in _", 1, |p| p / (100.0 + p), "Tax"),
    ("_ % vat in _", 1, |p| p / (100.0 + p), "Tax"),
    ("_ % gst in _", 1, |p| p / (100.0 + p), "Tax"),
    ("_ % increase from _", 1, |p| 1.0 + p / 100.0, "Increased"),
    ("_ % decrease from _", 1, |p| 1.0 - p / 100.0, "Decreased"),
    ("_ % increase on _", 1, |p| 1.0 + p / 100.0, "Increased"),
    ("_ % decrease on _", 1, |p| 1.0 - p / 100.0, "Decreased"),
    ("_ % increase of _", 1, |p| 1.0 + p / 100.0, "Increased"),
    ("_ % decrease of _", 1, |p| 1.0 - p / 100.0, "Decreased"),
];
fn adjusted(tokens: &[Token]) -> Option<(Value, String)> {
    for (pattern, amount, factor, badge) in ADJUSTMENTS {
        let Some(parts) = operands(tokens, pattern) else { continue };
        let Some(mut value) = parser::value(parts[*amount]).filter(|v| !v.percent) else { continue };
        let Some(percent) = parser::scalar(parts[1 - amount]) else { continue };
        value.amount *= factor(percent);
        return value.amount.is_finite().then(|| (value, crate::l10n::tr(badge)));
    }
    None
}
#[derive(Clone, Copy)]
enum Share {
    /// The first as a share of the second.
    Of,
    /// How far the first is below, or above, the second.
    Below,
    Above,
    /// How far the second is above the first.
    Change,
    With,
    After,
    Alone,
}
#[rustfmt::skip]
const SHARES: &[(&str, Share)] = &[
    ("_ as % of _", Share::Of), ("_ as a % of _", Share::Of), ("_ is what % of _", Share::Of),
    ("_ is what % off _", Share::Below), ("_ is what % on _", Share::Above),
    ("_ to _ is what %", Share::Change), ("_ to _ as %", Share::Change),
    ("what % is _ of _", Share::Of), ("_ is % of _", Share::Of), ("_ is what % _", Share::Of), ("_ as % _", Share::Of),
    ("_ is what % with _", Share::With), ("_ as % with _", Share::With), ("_ out of _", Share::Of),
    ("_ as discount off _", Share::Below), ("_ is what discount off _", Share::Below),
    ("% change from _ to _", Share::Change), ("% increase from _ to _", Share::Change),
    ("% decrease from _ to _", Share::Change), ("what % change is _ to _", Share::Change),
    ("_ as % after adding _", Share::After), ("_ as % after _", Share::After),
    ("_ is what % after adding _", Share::After), ("_ is what % after _", Share::After),
    ("_ as %", Share::Alone), ("_ is what %", Share::Alone),
];
fn percentage(tokens: &[Token]) -> Option<(f64, String)> {
    let of = |a: Part, b: Part| number("_ / _", &[a, b]).map(|v| v * 100.0);
    SHARES.iter().find_map(|(pattern, share)| {
        let parts = operands(tokens, pattern)?;
        let (value, whole) = match share {
            Share::Of => (of(parts[0], parts[1]), true),
            Share::Below => (of(parts[0], parts[1]).map(|v| 100.0 - v), false),
            Share::Above => (of(parts[0], parts[1]).map(|v| v - 100.0), false),
            Share::Change => (of(parts[1], parts[0]).map(|v| v - 100.0), false),
            Share::With => (of(parts[0], &fill("_ + _", &parts[..2])), true),
            Share::After => (of(parts[1], &fill("_ - _", &parts[..2])), false),
            Share::Alone => (parser::scalar(parts[0]).map(|v| v * 100.0), true),
        };
        let badge = if whole { tr!("Percentage") } else { tr!("Percent Change") };
        value.filter(|v| v.is_finite()).map(|v| (v, badge))
    })
}
/// `if 30 is 20%, what is 50%`: the known amount, its percentage and what is asked, in either order.
fn three(tokens: &[Token], ask: &str) -> Option<[Vec<Token>; 3]> {
    let words: Vec<Token> =
        tokens[usize::from(tokens.first()?.is("if"))..].iter().filter(|t| **t != Token::Comma).cloned().collect();
    if let Some(p) = operands(&words, &format!("_ is _ % {ask}")) {
        return Some([p[0].to_vec(), p[1].to_vec(), p[2].to_vec()]);
    }
    let p = operands(&words, &format!("_ % is _ {ask}"))?;
    Some([p[1].to_vec(), p[0].to_vec(), p[2].to_vec()])
}
fn three_amount(tokens: &[Token]) -> Option<(Value, String)> {
    let [known, percent, asked] = three(tokens, "what is _ %")?;
    let mut value = parser::value(&known).filter(|v| !v.percent)?;
    let given = parser::scalar(&percent).filter(|g| *g != 0.0)?;
    value.amount *= parser::scalar(&asked)? / given;
    value.amount.is_finite().then(|| (value, tr!("Proportion")))
}
fn three_percentage(tokens: &[Token]) -> Option<(f64, String)> {
    let [known, percent, asked] = three(tokens, "what is _")?;
    let value = number("_ / _", &[&asked, &known])? * parser::scalar(&percent)?;
    value.is_finite().then(|| (value, tr!("Percentage")))
}
/// Whole numbers only, so the reduced pair stays exact.
fn ratio(tokens: &[Token], query: &str) -> Option<CalcResult> {
    if tokens.len() < 5 || !tokens[0].is("ratio") || !tokens[1].is("of") {
        return None;
    }
    let to = tokens.iter().position(|t| t.is("to")).filter(|t| *t >= 2)?;
    let whole = |t: Part| parser::scalar(t).filter(|v| v.fract() == 0.0 && v.abs() <= 1e15);
    let (a, b) = (whole(&tokens[2..to])?, whole(&tokens[to + 1..])?);
    let (mut divisor, mut y) = (a.abs(), b.abs());
    while y > 0.0 {
        (divisor, y) = (y, divisor % y);
    }
    let text = format!("{} : {}", format::display(a / divisor), format::display(b / divisor));
    (divisor > 0.0).then(|| CalcResult::phrase(query, Payload::text(&text), tr!("Ratio")).unchained())
}

// A shared amount: `85 + 20% split 3`, `split $120 between 4`, `120 / 4 people`.

const HEADS: &[&str] = &["people", "persons", "person", "ways", "way", "guests", "friends", "diners"];
pub fn mentions_split(tokens: &[Token]) -> bool {
    tokens.iter().any(|t| t.is_any(&["split", "between", "among"]) || t.is_any(HEADS))
}
fn split_parts(query: &str) -> Option<(String, f64)> {
    const JOINERS: [&str; 5] = ["between", "among", "by", "into", "in"];
    let words: Vec<&str> = blank_words(query).collect();
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let is = |i: usize, set: &[&str]| set.contains(&lower[i].as_str());
    let n = words.len();
    if n < 3 || query.chars().count() > 128 {
        return None;
    }
    let (amount, mut tail) = if let Some(j) = (2..n).find(|i| lower[0] == "split" && is(*i, &JOINERS)) {
        (&words[1..j], &lower[j + 1..])
    } else if let Some(m) = (1..n).find(|i| is(*i, &["split", "between", "among"])) {
        let from = m + 1 + usize::from(m + 1 < n && is(m + 1, &JOINERS));
        (&words[..m], &lower[from..])
    } else if is(n - 1, HEADS) && is(n - 3, &["/", "÷"]) {
        // The division is already there, so only the noun at the end goes.
        (&words[..n - 3], &lower[n - 2..n - 1])
    } else {
        return None;
    };
    if tail.last().is_some_and(|w| HEADS.contains(&w.as_str())) {
        tail = &tail[..tail.len() - 1];
    }
    let [count] = tail else { return None };
    let count: u32 = count.parse().ok().filter(|c| (1..=10_000).contains(c))?;
    (!amount.is_empty()).then(|| (amount.join(" "), f64::from(count)))
}
/// Divides before rounding and before any `to`, so `$1 / 6 split 2` matches `$1 / 6 / 2`.
pub fn split(query: &str, rates: &Rates, region: Option<&str>) -> Option<CalcResult> {
    let (amount, count) = split_parts(query)?;
    let tokens = tokenizer::tokenize(&amount).filter(|t| !t.is_empty())?;
    if let Some((mut share, _)) = adjusted(&without_comment(&tokens)) {
        share.amount /= count;
        return Some(CalcResult::phrase(query, share.payload(), tr!("Per Person")));
    }
    let end = quantity::conversion_target(&tokens, 0, tokens.len()).map_or(tokens.len(), |t| t.0);
    let divided = fill("_ / . .", &[&tokens[..end], &[Token::Number(count)], &tokens[end..]]);
    let each = quantity::evaluate(&divided, &amount, rates, region, true)
        .filter(|e| (e.is_actionable() || !e.rate_feeds.is_empty()) && e.can_chain)?;
    Some(CalcResult { expression: squeeze(query), target_badge: Some(tr!("Per Person")), ..each })
}

// Lists: `average of 10, 20 and 30`.

pub fn statistics(tokens: &[Token], query: &str) -> Option<CalcResult> {
    #[rustfmt::skip]
    const ROWS: &[(&str, &str, &str)] = &[
        ("average of", "average", "Average"), ("avg of", "average", "Average"), ("mean of", "average", "Average"),
        ("midpoint between", "average", "Average"), ("midpoint of", "average", "Average"),
        ("halfway between", "average", "Average"), ("sum of", "sum", "Sum"), ("total of", "sum", "Sum"),
        ("min of", "min", "Minimum"), ("smaller of", "min", "Minimum"), ("lesser of", "min", "Minimum"),
        ("max of", "max", "Maximum"), ("larger of", "max", "Maximum"), ("greater of", "max", "Maximum"),
        ("median of", "median", "Median"), ("count of", "count", "Count"),
        ("standard deviation of", "stddev", "Standard Deviation"), ("std dev of", "stddev", "Standard Deviation"),
        ("stddev of", "stddev", "Standard Deviation"), ("gcd of", "gcd", "Result"), ("gcf of", "gcd", "Result"),
        ("greatest common divisor of", "gcd", "Result"), ("greatest common factor of", "gcd", "Result"),
        ("lcm of", "lcm", "Result"), ("lowest common multiple of", "lcm", "Result"),
        ("least common multiple of", "lcm", "Result"),
    ];
    let first = tokens.first()?.ident().filter(|_| tokens.len() >= 3)?;
    let (words, function, badge) = ROWS.iter().find(|(head, ..)| {
        let mut words = head.split(' ');
        head.starts_with(first) && tokens.iter().zip(&mut words).all(|(t, w)| t.is(w)) && words.next().is_none()
    })?;
    let mut call = vec![id(function), Token::Op(Op::Open)];
    let (mut depth, mut items, mut open) = (0, 1, false);
    for token in &tokens[words.split(' ').count()..] {
        match token {
            Token::Op(Op::Open) => depth += 1,
            Token::Op(Op::Close) => depth -= 1,
            _ => {}
        }
        if depth == 0 && (*token == Token::Comma || token.is("and")) {
            if !std::mem::take(&mut open) {
                return None;
            }
            items += 1;
            call.push(Token::Comma);
        } else {
            open = true;
            call.push(token.clone());
        }
    }
    call.push(Token::Op(Op::Close));
    if !open || items < 2 {
        return None;
    }
    Some(CalcResult::phrase(query, parser::value(&call)?.payload(), crate::l10n::tr(badge)))
}

// Steady change: `20 after 5 years at 5% every year`.

pub fn growth(tokens: &[Token], query: &str) -> Option<CalcResult> {
    if !has(tokens, "every") {
        return None;
    }
    compounded(tokens, query).or_else(|| time_to_reach(tokens, query)).or_else(|| rate_over(tokens, query))
}
const MODIFIERS: [&str; 3] = ["", "growth ", "decay "];
fn rate(tokens: Part, modifier: &str) -> Option<f64> {
    let rate = parser::scalar(tokens)? / 100.0;
    Some(match modifier {
        "" => rate,
        "growth " => rate.abs(),
        _ => -rate.abs(),
    })
}
fn compounded(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let (mut start, per_period, periods) = MODIFIERS.iter().find_map(|m| {
        let parts = operands(tokens, &format!("_ after _ at _ % {m}every _"))?;
        let start = parser::value(parts[0]).filter(|v| !v.percent)?;
        let periods = number("_ / _", &[parts[1], parts[3]]).filter(|p| *p >= 0.0)?;
        Some((start, rate(parts[2], m)?, periods))
    })?;
    start.amount *= (1.0 + per_period).powf(periods);
    value_card(start, query, tr!("Future Value"))
}
fn time_to_reach(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let [lead, from, rest @ ..] = tokens else { return None };
    let unit = units::by_name(lead.ident()?);
    if !from.is("from") || !(lead.is("time") || unit.is_some_and(|u| u.category == Category::Time)) {
        return None;
    }
    let compounded = MODIFIERS.iter().find_map(|m| {
        let parts = operands(rest, &format!("_ to _ at _ % {m}every _"))?;
        let rate = rate(parts[2], m).filter(|r| *r > -1.0 && *r != 0.0)?;
        let growth = number("_ / _", &[parts[1], parts[0]]).filter(|g| *g > 0.0)?;
        Some((growth.ln() / (1.0 + rate).ln(), parts[3]))
    });
    let (periods, period) = compounded.or_else(|| {
        let parts = operands(rest, "_ to _ at _ every _")?;
        Some((number("_ / _", &[&fill("_ - _", &[parts[1], parts[0]]), parts[2]])?, parts[3]))
    })?;
    let mut duration = solve("_", &[period])?;
    let period = duration.unit().filter(|u| u.category == Category::Time)?.clone();
    if !periods.is_finite() || periods < 0.0 {
        return None;
    }
    duration.amount *= periods;
    if let Some(unit) = unit.filter(|u| **u != period) {
        duration = Value::new(units::convert(duration.amount, &period, unit), Kind::Unit(unit.clone()));
    }
    Some(CalcResult::phrase(query, duration.payload(), tr!("Duration")))
}
fn rate_over(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let lead = tokens.first()?.ident().filter(|l| matches!(*l, "growth" | "decay"))?;
    let parts = operands(tokens, &format!("{lead} every _ from _ to _ over _"))?;
    let change = number("_ / _", &[parts[2], parts[1]]).filter(|c| *c > 0.0)?;
    let periods = number("_ / _", &[parts[3], parts[0]]).filter(|p| *p > 0.0)?;
    let per_period = change.powf(1.0 / periods) - 1.0;
    percent_card(if lead == "decay" { -per_period } else { per_period } * 100.0, query, tr!("Growth Rate"))
}

// Rates over time: `$50/hr for 3 hours`, `download 20 GB at 10 MB/s`, `1 hour at 1.5x`.

pub fn rates(tokens: &[Token], query: &str) -> Option<CalcResult> {
    if !tokens.iter().any(|t| t.is_any(&["for", "at", "is", "as"])) {
        return None;
    }
    transfer(tokens, query)
        .or_else(|| playback(tokens, query))
        .or_else(|| per_unit(tokens, query))
        .or_else(|| {
            let parts = operands(tokens, "_ for _")?;
            parser::value(parts[0]).filter(is_rate)?;
            parser::value(parts[1]).filter(is_duration)?;
            Some(CalcResult::phrase(query, solve("_ * _", &parts)?.payload(), tr!("Total")))
        })
}
fn is_rate(value: &Value) -> bool {
    value.unit().and_then(|u| u.dimension()).is_some_and(|d| d.0[2] < 0.0)
}
fn is_duration(value: &Value) -> bool {
    value.unit().is_some_and(|u| u.category == Category::Time)
}
fn transfer(tokens: &[Token], query: &str) -> Option<CalcResult> {
    #[rustfmt::skip]
    const VERBS: &[&str] =
        &["download", "downloading", "upload", "uploading", "transfer", "transferring", "send", "sending"];
    tokens.first().filter(|t| t.is_any(VERBS))?;
    let duration = solve("_ / _", &operands(&tokens[1..], "_ at _")?).filter(is_duration)?;
    let seconds = duration.amount * duration.unit()?.factor;
    (seconds.is_finite() && seconds >= 0.0)
        .then(|| CalcResult::phrase(query, Payload::text(&format::timespan(seconds)), tr!("Duration")))
}
fn playback(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let at = tokens.iter().rposition(|t| t.is("at"))?;
    let mut speed = &tokens[at + 1..];
    if speed.last().is_some_and(|t| t.is("speed")) {
        speed = &speed[..speed.len() - 1];
    }
    // The tokenizer reads a trailing `x` as a word or as a product.
    let [factor, x] = speed else { return None };
    let factor = factor.number().filter(|f| *f > 0.0 && (x.is("x") || *x == Token::Op(Op::Multiply)))?;
    let mut lead = &tokens[..at];
    let saved = lead.len() >= 2 && lead[0].is("time") && lead[1].is("saved");
    if saved {
        lead = &lead[2..];
        lead = &lead[usize::from(lead.first().is_some_and(|t| t.is_any(&["for", "on"])))..];
    }
    let mut duration = parser::value(lead).filter(is_duration)?;
    duration.amount *= if saved { 1.0 - 1.0 / factor } else { 1.0 / factor };
    value_card(duration, query, if saved { tr!("Time Saved") } else { tr!("Duration") })
}
fn per_unit(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let parts = first_match(tokens, &["_ is what / _", "_ is how much / _", "_ as / _"])?;
    let [Token::Ident(name)] = parts[1] else { return None };
    let per = units::by_name(name).filter(|u| u.category == Category::Time)?;
    parser::value(parts[0]).filter(is_rate)?;
    let Payload::Value { display, copy } = solve("_ * _", &parts)?.payload() else { return None };
    let payload = Payload::Value { display: format!("{display}/{}", per.symbol), copy: format!("{copy}/{}", per.symbol) };
    Some(CalcResult::phrase(query, payload, tr!("Rate")).unchained())
}

// Money over time: `$1,000 after 3 years at 7%`, `monthly payment on $200,000 over 30 years at 5%`.

pub fn finance(tokens: &[Token], query: &str) -> Option<CalcResult> {
    if let Some(card) = investment_return(tokens, query) {
        return Some(card);
    }
    if !has(tokens, "at") || !tokens.contains(&PERCENT) {
        return None;
    }
    if let Some(parts) = operands(tokens, "investment required for _ at _ %") {
        // The capital whose yield pays that rate for ever.
        let rate = parser::scalar(parts[1]).filter(|r| *r > 0.0);
        let yearly = solve("_ * ( yr )", &parts[..1]).filter(|v| !v.percent);
        if let (Some(rate), Some(mut yearly)) = (rate, yearly) {
            yearly.amount /= rate / 100.0;
            if yearly.amount.is_finite() {
                return value_card(yearly, query, tr!("Investment"));
            }
        }
    }
    terms(tokens, query)
}
fn years(tokens: Part) -> Option<f64> {
    let duration = parser::value(tokens).filter(is_duration)?;
    Some(duration.amount * duration.unit()?.factor / units::by_name("yr")?.factor)
}
#[derive(Clone, Copy)]
enum Ask {
    Future,
    Interest,
    Present,
    Payment(Every),
    LoanInterest(Every),
}
#[derive(Clone, Copy)]
enum Every {
    Month,
    Year,
    Term,
}
fn ask(rest: &mut &[Token]) -> Ask {
    let leads = |tokens: &[Token], words: &str| {
        let words: Vec<&str> = words.split(' ').collect();
        tokens.len() >= words.len() && tokens.iter().zip(&words).all(|(t, w)| t.is(w))
    };
    let every = match rest.first().and_then(Token::ident) {
        Some("monthly") => Some(Every::Month),
        Some("annual" | "yearly") => Some(Every::Year),
        Some("total") => Some(Every::Term),
        _ => None,
    };
    let (ask, used) = if leads(rest, "interest on") {
        (Ask::Interest, 2)
    } else if leads(rest, "present value of") {
        (Ask::Present, 3)
    } else if leads(rest, "interest repayment on") {
        (Ask::LoanInterest(Every::Term), 3)
    } else if let Some(every) = every.filter(|_| rest.len() > 3) {
        let tail = &rest[1..];
        if tail[0].is_any(&["payment", "payments", "repayment", "repayments"]) && tail[1].is("on") {
            (Ask::Payment(every), 3)
        } else if leads(tail, "interest on") {
            (Ask::LoanInterest(every), 3)
        } else if leads(tail, "interest repayment on") {
            (Ask::LoanInterest(every), 4)
        } else {
            (Ask::Future, 0)
        }
    } else {
        (Ask::Future, 0)
    };
    *rest = &rest[used..];
    ask
}
fn terms(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let mut rest = tokens;
    let ask = ask(&mut rest);
    // A trailing `compounding monthly` says how often interest is added; yearly otherwise.
    let mut per_year = 1.0;
    if let [body @ .., word, Token::Ident(name)] = rest {
        let count = match name.as_str() {
            "daily" => 365.0,
            "weekly" => 52.0,
            "monthly" => 12.0,
            "quarterly" => 4.0,
            "yearly" | "annually" => 1.0,
            _ => 0.0,
        };
        if count > 0.0 && word.is_any(&["compounding", "compounded"]) && !body.is_empty() {
            (per_year, rest) = (count, body);
        }
    }
    let normal: Vec<Token> =
        rest.iter().map(|t| if t.is_any(&["after", "over"]) { id("for") } else { t.clone() }).collect();
    let (principal, term, rate) = operands(&normal, "_ for _ at _ %")
        .map(|p| (p[0], p[1], p[2]))
        .or_else(|| operands(&normal, "_ at _ % for _").map(|p| (p[0], p[2], p[1])))?;
    let mut answer = parser::value(principal).filter(|v| !v.percent)?;
    let years = years(term).filter(|y| *y > 0.0 && *y <= 1000.0)?;
    let rate = parser::scalar(rate)? / 100.0;
    let growth = (1.0 + rate / per_year).powf(per_year * years);
    let months = years * 12.0;
    let payment = if rate == 0.0 { 1.0 / months } else { rate / 12.0 / (1.0 - (1.0 + rate / 12.0).powf(-months)) };
    let span = |every| match every {
        Every::Month => 1.0,
        Every::Year => 12.0,
        Every::Term => months,
    };
    let (factor, badge) = match ask {
        Ask::Future => (growth, tr!("Future Value")),
        Ask::Interest => (growth - 1.0, tr!("Interest")),
        Ask::Present => (1.0 / growth, tr!("Present Value")),
        Ask::Payment(every) => (
            payment * span(every),
            match every {
                Every::Month => tr!("Monthly Payment"),
                Every::Year => tr!("Annual Payment"),
                Every::Term => tr!("Total Payment"),
            },
        ),
        // Interest is what the payments add to the principal, spread as the payments are.
        Ask::LoanInterest(every) => (
            (payment * months - 1.0) * span(every) / months,
            match every {
                Every::Month => tr!("Monthly Interest"),
                Every::Year => tr!("Annual Interest"),
                Every::Term => tr!("Total Interest"),
            },
        ),
    };
    answer.amount *= factor;
    value_card(answer, query, badge)
}
fn investment_return(tokens: &[Token], query: &str) -> Option<CalcResult> {
    if !has(tokens, "invested") && !has(tokens, "grew") {
        return None;
    }
    let mut rest = tokens;
    for words in [3, 2] {
        if rest.len() > words && operands(&rest[rest.len() - words..], if words == 3 { "as a %" } else { "as %" }).is_some() {
            rest = &rest[..rest.len() - words];
        }
    }
    if let Some(gain) = operands(rest, "_ invested _ returned").and_then(|p| number("_ / _", &[p[1], p[0]])) {
        return percent_card((gain - 1.0) * 100.0, query, tr!("Return"));
    }
    let [lead, a, b, body @ ..] = rest else { return None };
    let periods = match lead.ident()? {
        "annual" | "annualized" | "yearly" => 1.0,
        "quarterly" => 4.0,
        "monthly" => 12.0,
        "weekly" => 52.0,
        "daily" => 365.0,
        _ => return None,
    };
    if !a.is("return") || !b.is("on") {
        return None;
    }
    let body: Vec<Token> = body.iter().map(|t| if t.is("over") { id("after") } else { t.clone() }).collect();
    let parts = first_match(&body, &["_ invested _ returned after _", "_ that grew to _ after _"])?;
    let gain = number("_ / _", &[parts[1], parts[0]]).filter(|g| *g > 0.0)?;
    let years = years(parts[2]).filter(|y| *y > 0.0)?;
    percent_card((gain.powf(1.0 / (years * periods)) - 1.0) * 100.0, query, tr!("Return"))
}

// Maths in words: `is 97 prime`, `5 choose 3`, `6 is to 600 as 8 is to what`.

pub fn spoken(tokens: &[Token], query: &str) -> Option<CalcResult> {
    #[rustfmt::skip]
    const WORDS: &[&str] = &[
        "remainder", "prime", "clamp", "root", "to", "choose", "combination", "combinations", "permutation",
        "permutations", "logarithm", "log", "what", "multiplier",
    ];
    if !tokens.iter().any(|t| t.is_any(WORDS)) {
        return None;
    }
    let card = |value: f64, badge| Some(CalcResult::phrase(query, Payload::number(value), badge));
    let remainder = || {
        let parts = operands(tokens, "remainder of _ / _")?;
        let value = parser::scalar(parts[0])? % parser::scalar(parts[1]).filter(|d| *d != 0.0)?;
        value.is_finite().then(|| card(value, tr!("Remainder"))).flatten()
    };
    let prime = || {
        let patterns = ["is _ a prime number", "is _ a prime", "is _ prime", "is prime _"];
        let value = super::forms::first_scalar(tokens, &patterns)?;
        let text = if is_prime(value as u64) { "true" } else { "false" };
        Some(CalcResult::phrase(query, Payload::text(text), tr!("Prime Number")).unchained())
    };
    // `5 root of 100` is the fifth root; the parser already reads `root 5 of 100`.
    let root = || {
        let parts = operands(tokens, "_ root of _")?;
        let degree = parser::scalar(parts[0]).filter(|d| *d >= 2.0 && d.fract() == 0.0)?;
        card(math::evaluate("root", &[parser::scalar(parts[1])?, degree])?, tr!("Root"))
    };
    remainder()
        .or_else(prime)
        .or_else(|| clamp(tokens, query))
        .or_else(root)
        .or_else(|| proportion(tokens, query))
        .or_else(|| arrangements(tokens, query))
        .or_else(|| card(logarithm(tokens)?, tr!("Logarithm")))
        .or_else(|| multiplier(tokens, query))
}
/// Miller–Rabin with bases that settle every 64-bit integer.
fn is_prime(n: u64) -> bool {
    const BASES: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    if n < 2 {
        return false;
    }
    if let Some(base) = BASES.iter().find(|b| n.is_multiple_of(**b)) {
        return n == *base;
    }
    let times = |a: u64, b: u64| (u128::from(a) * u128::from(b) % u128::from(n)) as u64;
    let twos = (n - 1).trailing_zeros();
    BASES.iter().all(|base| {
        let (mut x, mut b, mut e) = (1, *base, (n - 1) >> twos);
        while e > 0 {
            if e & 1 == 1 {
                x = times(x, b);
            }
            b = times(b, b);
            e >>= 1;
        }
        x == 1
            || x == n - 1
            || (1..twos).any(|_| {
                x = times(x, x);
                x == n - 1
            })
    })
}
fn clamp(tokens: &[Token], query: &str) -> Option<CalcResult> {
    tokens.first().filter(|t| t.is("clamp"))?;
    let parts = first_match(tokens, &["clamp _ between _ and _", "clamp _ from _ to _"]).or_else(|| {
        (tokens.len() == 4 && tokens[1..].iter().all(|t| t.number().is_some()))
            .then(|| tokens[1..].chunks(1).collect())
    })?;
    solve("_ - _", &[parts[2], parts[1]]).filter(|v| v.amount >= 0.0)?;
    let clamped = solve("max ( . , min ( . , . ) )", &[parts[1], parts[0], parts[2]])?;
    Some(CalcResult::phrase(query, clamped.payload(), tr!("Clamped")))
}
fn proportion(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let third = ["_ is to _ as what is to _", "_ to _ as what to _", "_ to _ is what to _"];
    let fourth = ["_ is to _ as _ is to what", "_ to _ as _ to what", "_ to _ is _ to what"];
    let product = if let Some(p) = first_match(tokens, &third) {
        fill("_ / _", &[&fill("_ * _", &[p[0], p[2]]), p[1]])
    } else {
        let p = first_match(tokens, &fourth)?;
        fill("_ / _", &[&fill("_ * _", &[p[1], p[2]]), p[0]])
    };
    value_card(parser::value(&product)?, query, tr!("Proportion"))
}
fn arrangements(tokens: &[Token], query: &str) -> Option<CalcResult> {
    // The pattern, whether order is ignored, and whether the number taken comes first.
    const SHAPES: &[(&str, bool, bool)] = &[
        ("_ combinations of _", true, true),
        ("_ combination of _", true, true),
        ("_ permutations of _", false, true),
        ("_ permutation of _", false, true),
        ("_ choose _", true, false),
        ("_ combination _", true, false),
        ("_ permutation _", false, false),
    ];
    let (parts, combination, taken_first) =
        SHAPES.iter().find_map(|(p, c, t)| operands(tokens, p).map(|parts| (parts, *c, *t)))?;
    let (n, k) = if taken_first { (parts[1], parts[0]) } else { (parts[0], parts[1]) };
    let (n, k) = (parser::scalar(n)?, parser::scalar(k)?);
    if n.fract() != 0.0 || k.fract() != 0.0 || k < 0.0 || n < k || n > 1e15 {
        return None;
    }
    let steps = if combination { k.min(n - k) } else { k };
    let (mut result, mut step) = (1.0, 0.0);
    while step < steps {
        result *= n - step;
        if combination {
            result /= step + 1.0;
        }
        if !f64::is_finite(result) {
            return None;
        }
        step += 1.0;
    }
    let badge = if combination { tr!("Combinations") } else { tr!("Permutations") };
    Some(CalcResult::phrase(query, Payload::number(if combination { result.round() } else { result }), badge))
}
fn logarithm(tokens: &[Token]) -> Option<f64> {
    #[rustfmt::skip]
    const VALUE_FIRST: &[&str] = &[
        "logarithm _ base _", "logarithm of _ to base _", "logarithm of _ with base _", "_ is _ ^ what",
        "_ is _ to what power",
    ];
    #[rustfmt::skip]
    const BASE_FIRST: &[&str] = &[
        "logarithm base _ of _", "log base _ of _", "logarithm _ of _", "_ to what power is _", "_ to what ^ is _",
        "_ with what power is _", "_ with what ^ is _",
    ];
    let solve = |value: Part, base: Part| math::evaluate("log", &[parser::scalar(value)?, parser::scalar(base)?]);
    VALUE_FIRST
        .iter()
        .find_map(|p| operands(tokens, p).and_then(|o| solve(o[0], o[1])))
        .or_else(|| BASE_FIRST.iter().find_map(|p| operands(tokens, p).and_then(|o| solve(o[1], o[0]))))
}
fn multiplier(tokens: &[Token], query: &str) -> Option<CalcResult> {
    if !has(tokens, "multiplier") {
        return None;
    }
    let over = |a: Part, b: Part| number("_ / _", &[a, b]);
    for lead in ["as multiplier", "as a multiplier", "is what multiplier"] {
        #[allow(clippy::type_complexity)]
        let relations: [(&str, fn(f64) -> f64); 3] = [("of", |r| r), ("on", |r| r - 1.0), ("off", |r| 1.0 - r)];
        for (relation, adjust) in relations {
            let ratio = operands(tokens, &format!("_ {lead} {relation} _")).and_then(|p| over(p[0], p[1]));
            if let Some(ratio) = ratio {
                return multiplier_card(adjust(ratio), query);
            }
        }
        if let Some(ratio) = operands(tokens, &format!("_ to _ {lead}")).and_then(|p| over(p[1], p[0])) {
            return multiplier_card(ratio, query);
        }
    }
    None
}
pub fn multiplier_card(value: f64, query: &str) -> Option<CalcResult> {
    value.is_finite().then(|| CalcResult::phrase(query, Payload::suffixed(value, "x"), tr!("Multiplier")).unchained())
}

// Notes against frequency, A4 at 440 Hz.

pub fn pitch(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let [source @ .., connector, target] = tokens else { return None };
    let target = target.ident().filter(|_| connector.is_connector())?;
    if matches!(target, "pitch" | "note") {
        const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        let value = parser::value(source)?;
        let hertz = value.amount * value.unit().filter(|u| u.category == Category::Frequency)?.factor;
        let midi = (69.0 + 12.0 * (hertz / 440.0).log2()).round();
        if hertz <= 0.0 || !(0.0..=127.0).contains(&midi) {
            return None;
        }
        let i = midi as i32;
        let text = format!("{}{}", NAMES[i as usize % 12], i / 12 - 1);
        return Some(CalcResult::phrase(query, Payload::text(&text), tr!("Pitch")).unchained());
    }
    let [Token::Ident(name)] = source else { return None };
    let unit = units::by_name(target).filter(|u| u.category == Category::Frequency)?;
    let hertz = 440.0 * 2f64.powf((midi_number(name)? - 69.0) / 12.0);
    Some(CalcResult::phrase(query, Payload::measurement(hertz / unit.factor, unit), unit.name.clone()))
}
/// `a4`, `bb3`: a natural or flat note and its octave.
fn midi_number(name: &str) -> Option<f64> {
    let name = name.to_lowercase();
    let step = match name.as_bytes().first()? {
        b'c' => 0,
        b'd' => 2,
        b'e' => 4,
        b'f' => 5,
        b'g' => 7,
        b'a' => 9,
        b'b' => 11,
        _ => return None,
    };
    let rest = &name[1..];
    let (rest, step) = rest.strip_prefix('b').filter(|r| !r.is_empty()).map_or((rest, step), |r| (r, step - 1));
    let octave: i32 = rest.parse().ok().filter(|o| (-1..=9).contains(o))?;
    Some(f64::from((octave + 1) * 12 + step)).filter(|m| (0.0..=127.0).contains(m))
}

// Pixels against real size: `3000 px to inches at 300 ppi`, `ppi of 27 inch display at 3840x2160`.

pub fn pixel_density(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let at = tokens.iter().rposition(|t| t.is_any(&["at", "with"])).filter(|a| *a > 0)?;
    scaled(tokens, at, query).or_else(|| display_density(tokens, at, query))
}
fn scaled(tokens: &[Token], at: usize, query: &str) -> Option<CalcResult> {
    let connector = at.checked_sub(2).filter(|c| *c > 0 && tokens[*c].is_connector())?;
    tokens[at - 1].ident()?;
    let density = &tokens[at + 1..];
    parser::value(density)?.unit().filter(|u| u.category == Category::PixelDensity)?;
    let source = &tokens[..connector];
    let template = match parser::value(source)?.unit()?.category {
        Category::Pixels => "_ / _ .",
        Category::Length => "_ * _ .",
        _ => return None,
    };
    quantity::evaluate(&fill(template, &[source, density, &tokens[connector..at]]), query, Rates::NONE, None, false)
}
fn display_density(tokens: &[Token], at: usize, query: &str) -> Option<CalcResult> {
    if at <= 2 || tokens.len() != at + 4 || !tokens[0].is_any(&["ppi", "density"]) || !tokens[1].is("of") {
        return None;
    }
    let (width, height) = (tokens[at + 1].number()?, tokens[at + 3].number()?);
    if tokens[at + 2] != Token::Op(Op::Multiply) && !tokens[at + 2].is("x") {
        return None;
    }
    let mut size = &tokens[2..at];
    if size.last()?.is_any(&["display", "screen", "monitor", "device"]) {
        size = &size[..size.len() - 1];
    }
    let diagonal = parser::value(size)?;
    let inches = match &diagonal.kind {
        Kind::Scalar => diagonal.amount,
        Kind::Unit(u) if u.category == Category::Length => diagonal.amount * u.factor / units::by_name("in")?.factor,
        _ => return None,
    };
    let ppi = units::by_name("ppi")?;
    let density = (width * width + height * height).sqrt() / inches;
    (inches > 0.0 && density.is_finite())
        .then(|| CalcResult::phrase(query, Payload::measurement(density, ppi), ppi.name.clone()))
}

// Ingredients between weight and volume: `1 cup of flour in grams`, `density of honey`.

/// Grams in a US cup, from the household measures in USDA FoodData Central.
#[rustfmt::skip]
const CUPS: &[(&str, f64)] = &[
    ("water", CUP_ML), ("milk", 244.0), ("buttermilk", 245.0), ("heavy cream", 238.0), ("cream", 238.0),
    ("sour cream", 230.0), ("yogurt", 245.0), ("yoghurt", 245.0), ("cream cheese", 232.0), ("flour", 125.0),
    ("all purpose flour", 125.0), ("bread flour", 137.0), ("whole wheat flour", 120.0), ("sugar", 200.0),
    ("granulated sugar", 200.0), ("white sugar", 200.0), ("brown sugar", 220.0), ("powdered sugar", 120.0),
    ("icing sugar", 120.0), ("butter", 227.0), ("honey", 339.0), ("maple syrup", 315.0), ("molasses", 337.0),
    ("corn syrup", 328.0), ("oil", 218.0), ("vegetable oil", 218.0), ("olive oil", 216.0), ("coconut oil", 218.0),
    ("shortening", 205.0), ("lard", 205.0), ("salt", 292.0), ("baking soda", 220.8), ("baking powder", 220.8),
    ("cocoa", 86.0), ("cocoa powder", 86.0), ("cornstarch", 128.0), ("oats", 81.0), ("rolled oats", 81.0),
    ("rice", 185.0), ("white rice", 185.0), ("brown rice", 190.0), ("quinoa", 170.0), ("lentils", 192.0),
    ("peanut butter", 258.0), ("chocolate chips", 168.0), ("raisins", 145.0), ("almonds", 143.0), ("walnuts", 117.0),
    ("shredded cheese", 113.0), ("parmesan", 100.0), ("mayonnaise", 220.0), ("ketchup", 240.0),
];
const CUP_ML: f64 = 236.5882365;
pub fn substance(tokens: &[Token], query: &str) -> Option<CalcResult> {
    density(tokens, query).or_else(|| weighed(tokens))
}
/// The ingredient that ends the tokens, longest name first: its name, grams in a cup, and where it starts.
fn ingredient(tokens: &[Token]) -> Option<(&'static str, f64, usize)> {
    (1..=tokens.len().min(3)).rev().find_map(|n| {
        let start = tokens.len() - n;
        let words: Option<Vec<&str>> = tokens[start..].iter().map(Token::ident).collect();
        let name = words?.join(" ");
        CUPS.iter().find(|(known, _)| *known == name).map(|(name, grams)| (*name, *grams, start))
    })
}
fn density(tokens: &[Token], query: &str) -> Option<CalcResult> {
    let whole = |t: Part| ingredient(t).filter(|f| f.2 == 0);
    let (name, grams, _) = if tokens.first()?.is("density") && tokens.get(1)?.is("of") {
        whole(&tokens[2..])?
    } else {
        whole(tokens.split_last().filter(|(last, _)| last.is("density"))?.1)?
    };
    let text = Payload::text(&format!("{} g/cm³", format::display(grams / CUP_ML)));
    Some(CalcResult::new(query, text).badges(super::capitalized(name), tr!("Density")).unchained())
}
fn weighed(tokens: &[Token]) -> Option<CalcResult> {
    let [body @ .., connector, target] = tokens else { return None };
    let target = units::by_any_case(target.ident()?).filter(|_| connector.is_connector())?;
    let (name, grams, start) = ingredient(body)?;
    let amount = &body[..start];
    let amount = if amount.last()?.is("of") { &amount[..start - 1] } else { amount };
    let amount = parser::value(amount)?;
    let source = amount.unit()?;
    let per_ml = grams / CUP_ML;
    use Category::{Volume, Weight};
    let output = match (source.category, target.category) {
        (Volume, Weight) => amount.amount * source.factor * 1e6 * per_ml / 1000.0 / target.factor,
        (Weight, Volume) => amount.amount * source.factor * 1000.0 / per_ml / 1e6 / target.factor,
        (Volume, Volume) | (Weight, Weight) => units::convert(amount.amount, source, target),
        _ => return None,
    };
    let expression = format!("{} {} {name}", format::display(amount.amount), source.symbol);
    output.is_finite().then(|| {
        CalcResult::new(expression, Payload::measurement(output, target)).badges(super::capitalized(name), &target.name)
    })
}
