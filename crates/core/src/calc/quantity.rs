//! Arithmetic whose operands carry units or money, and the conversion it may end in.

use super::currency::{self, CurrencyRef, Rates};
use super::format;
use super::math;
use super::parser::{Kind, Parser, Value};
use super::token::{Op, Token};
use super::units::{self, Category};
use super::{CalcResult, Payload};

pub fn evaluate(
    tokens: &[Token],
    query: &str,
    rates: &Rates,
    region: Option<&str>,
    keep_unit: bool,
) -> Option<CalcResult> {
    if let [Token::Int(..)] = tokens {
        return None;
    }
    let target = conversion_target(tokens, 0, tokens.len());
    let source = target.as_ref().map_or(tokens, |t| &tokens[..t.0]);
    let target = target.as_ref().map(|t| t.1.as_str());
    if let Some(name) = target {
        let simple = match source {
            [Token::Ident(_)] => true,
            [a, b] => {
                (a.number().is_some() && b.ident().is_some()) || (a.ident().is_some() && b.number().is_some())
            }
            _ => false,
        };
        if simple && !is_span(name) && (units::by_name(name).is_some() || currency::by_name(name).is_some()) {
            return None;
        }
    }
    let mut parser = Parser::new(source, rates);
    let result = solve(&mut parser, query, target, region, keep_unit);
    if let Some(issue) = parser.issue {
        return Some(CalcResult::new(query, Payload::Error(issue)));
    }
    parser.currency.result(result, query)
}
fn is_span(target: &str) -> bool {
    matches!(target, "timespan" | "duration")
}
fn card(expression: String, badge: String, payload: Payload) -> CalcResult {
    CalcResult::new(expression, payload).badges(tr!("Expression"), badge)
}
fn solve(
    parser: &mut Parser,
    query: &str,
    target: Option<&str>,
    region: Option<&str>,
    keep_unit: bool,
) -> Option<CalcResult> {
    let tokens = parser.tokens;
    let value = parser.parse()?;
    if parser.dimensions == 0 && !value.boolean {
        let enough = parser.operations > 0 || (!keep_unit && tokens.len() > 1);
        return (target.is_none() && enough)
            .then(|| card(format::expression(query), tr!("Result"), Payload::number(value.effective())));
    }
    if value.boolean {
        let text = if value.amount == 0.0 { "false" } else { "true" };
        return target
            .is_none()
            .then(|| card(echo(tokens), tr!("Boolean"), Payload::text(text)).unchained());
    }
    if let Some(target) = target {
        let source_badge = |unit: &units::Unit| {
            if parser.operations == 0 { unit.name.clone() } else { tr!("Expression") }
        };
        if is_span(target) {
            let unit = value.unit().filter(|u| u.category == Category::Time)?;
            let seconds = value.amount * unit.factor;
            let payload = Payload::text(&format::timespan(seconds));
            return seconds
                .is_finite()
                .then(|| CalcResult::new(echo(tokens), payload).badges(source_badge(unit), tr!("Timespan")));
        }
        if let Some(pair) = units::mixed_pair(target) {
            let unit = value.unit().filter(|u| u.category == pair.0.category)?;
            let payload = Payload::text(&units::mixed_text(value.amount, unit, &pair)?);
            let badge = if unit.category == Category::Time {
                tr!("Timespan")
            } else {
                tr!("%@ and %@", pair.0.name, pair.1.name)
            };
            return Some(CalcResult::new(echo(tokens), payload).badges(source_badge(unit), badge));
        }
        return converted_card(&parser.converted(&value, target)?, echo(tokens));
    }
    match &value.kind {
        Kind::Scalar => {
            (parser.operations > 0).then(|| card(echo(tokens), tr!("Result"), Payload::number(value.effective())))
        }
        Kind::Unit(unit) => {
            // A bare `50cm` converts by itself later; with an operator the typed units stay.
            let ends_in_unit = || tokens.last().and_then(Token::ident).and_then(units::by_name).is_some();
            if !keep_unit && parser.operations == 0 && parser.dimensions == 1 && ends_in_unit() {
                return None;
            }
            if parser.operations == 0 && parser.dimensions <= 1 && !keep_unit {
                return None;
            }
            if !keep_unit {
                if let Some(rate) = region_rate(tokens, unit, &value, parser, region) {
                    return Some(rate);
                }
            }
            converted_card(&value, echo(tokens))
        }
        Kind::Currency(money) => {
            if parser.operations > 0 {
                return converted_card(&value, echo(tokens));
            }
            let expression = format!("{} {}", format::display(value.amount), money.code);
            // A bare amount names no target, so the computer's own currency becomes one.
            let regional = region_target(region, money).filter(|_| !keep_unit).and_then(|to| {
                parser.currency.convert(value.amount, money, to).map(|amount| (amount, to))
            });
            match regional {
                Some((amount, to)) => {
                    Some(CalcResult::new(expression, Payload::money(amount, &to.code)).badges(&money.name, &to.name))
                }
                None => converted_card(&value, expression),
            }
        }
    }
}
/// `5 usd per gallon` names no target, so its currency becomes the computer's own and the unit stays.
fn region_rate(
    tokens: &[Token],
    unit: &units::Unit,
    value: &Value,
    parser: &mut Parser,
    region: Option<&str>,
) -> Option<CalcResult> {
    let source = unit.currency?;
    let [a, b, Token::Op(Op::Divide), per @ ..] = tokens else { return None };
    let name = match (a, b) {
        (Token::Number(_), Token::Ident(n)) | (Token::Ident(n), Token::Number(_)) => n,
        _ => return None,
    };
    if units::by_name(name).is_some() || currency::by_name(name).is_none() {
        return None;
    }
    let rest = unit.symbol.strip_prefix(&source.code)?.strip_prefix('/')?;
    units::parse(per)?;
    let target = region_target(region, source)?;
    converted_card(&parser.converted(value, &format!("{} / {rest}", target.code))?, echo(tokens))
}
/// Converting is the only reason to type a lone amount, so it pairs with the region's own money.
fn region_target(region: Option<&str>, from: CurrencyRef) -> Option<CurrencyRef> {
    let regional = currency::by_name(&region?.to_lowercase())?;
    if regional.code != from.code {
        return Some(regional);
    }
    currency::by_name(if from.code == "USD" { "eur" } else { "usd" })
}
fn converted_card(value: &Value, expression: String) -> Option<CalcResult> {
    let name = match &value.kind {
        Kind::Scalar => return None,
        Kind::Unit(unit) => &unit.name,
        Kind::Currency(money) => &money.name,
    };
    Some(card(expression, name.clone(), value.payload()))
}
/// Where the trailing `to unit` starts, and what it names.
pub fn conversion_target(tokens: &[Token], start: usize, end: usize) -> Option<(usize, String)> {
    let mut depth = 0;
    for i in start..end {
        match tokens[i] {
            Token::Op(Op::Open) => depth += 1,
            Token::Op(Op::Close) => depth -= 1,
            _ => {}
        }
        if depth != 0 || i + 1 >= end || !tokens[i].is_connector() {
            continue;
        }
        let target = &tokens[i + 1..end];
        if let [Token::Ident(name)] = target {
            return Some((i, name.clone()));
        }
        let name = target_name(target);
        if (matches!(target.len(), 2 | 3) && units::mixed_pair(&name).is_some()) || units::parse(target).is_some() {
            return Some((i, name));
        }
    }
    None
}
pub fn conversion_prefix(tokens: &[Token], start: usize) -> Option<(String, usize)> {
    let (_, end) = units::prefix(tokens, start)?;
    Some((target_name(&tokens[start..end]), end))
}
fn target_name(tokens: &[Token]) -> String {
    let words: Vec<String> = tokens
        .iter()
        .map(|t| match t {
            Token::Ident(name) => name.clone(),
            Token::Op(op) => op.text().into(),
            Token::Number(v) => format::copy_text(*v),
            _ => String::new(),
        })
        .collect();
    words.join(" ")
}
/// The tidy echo in the card's left column: symbols, proper signs, money as `amount code`.
fn echo(tokens: &[Token]) -> String {
    let mut parts: Vec<String> = vec![];
    let mut attach_next = true;
    let mut add = |piece: &str, attached: bool, attach_next: &mut bool| {
        match parts.last_mut().filter(|_| *attach_next || attached) {
            Some(last) => last.push_str(piece),
            None => parts.push(piece.to_owned()),
        }
        *attach_next = false;
    };
    let mut i = 0;
    while i < tokens.len() {
        // Money is written sign first (`$10`), so say the amount ahead of its code.
        if let (Token::Ident(name), Some(amount)) = (&tokens[i], tokens.get(i + 1).and_then(Token::number)) {
            if let Some(money) = currency::by_name(name).filter(|_| units::by_name(name).is_none()) {
                add(&format::copy_text(amount), false, &mut attach_next);
                add(&money.code, false, &mut attach_next);
                i += 2;
                continue;
            }
        }
        match &tokens[i] {
            Token::Number(v) | Token::Compact(v) => add(&format::copy_text(*v), false, &mut attach_next),
            Token::Int(v, _) => add(&v.to_string(), false, &mut attach_next),
            Token::Ident(name) => {
                let shown = units::by_name(name)
                    .map(|u| u.symbol.as_str())
                    .or_else(|| currency::by_name(name).map(|c| c.code.as_str()))
                    .unwrap_or(name);
                add(shown, false, &mut attach_next);
                attach_next = tokens.get(i + 1) == Some(&Token::Op(Op::Open)) && math::is_function(name);
            }
            Token::Op(Op::Open) => {
                add("(", false, &mut attach_next);
                attach_next = true;
            }
            Token::Op(op @ (Op::Close | Op::Percent | Op::Factorial)) => add(op.text(), true, &mut attach_next),
            Token::Op(Op::Multiply) => add("×", false, &mut attach_next),
            Token::Op(Op::Divide) => add("÷", false, &mut attach_next),
            Token::Op(op) => {
                add(op.text(), false, &mut attach_next);
                attach_next = matches!(op, Op::Add | Op::Subtract) && is_sign(tokens, i);
            }
            Token::Arrow => add("→", false, &mut attach_next),
            Token::Comma => add(",", true, &mut attach_next),
        }
        i += 1;
    }
    parts.join(" ")
}
/// Whether `+` or `-` belongs to the operand after it rather than joining two.
fn is_sign(tokens: &[Token], at: usize) -> bool {
    match at.checked_sub(1).map(|p| &tokens[p]) {
        None => true,
        Some(Token::Op(op)) => !matches!(op, Op::Close | Op::Percent | Op::Factorial),
        // A word such as `of` or `sqrt` introduces an operand, so the sign is that operand's.
        Some(Token::Ident(name)) => {
            units::by_name(name).is_none() && currency::by_name(name).is_none() && math::constant(name).is_none()
        }
        _ => false,
    }
}
