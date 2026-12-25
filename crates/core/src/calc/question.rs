//! Questions in words, reduced to the expression they ask about: `how many feet in a mile`.

use super::token::{first_match, id, names_unit_or_currency, Op, Token};
use super::currency;

const LEADS: [&str; 7] =
    ["what is ", "what's ", "whats ", "how much is ", "calculate ", "compute ", "evaluate "];

/// What follows a leading `what is` or `calculate`, to try before the whole query.
pub fn asked(query: &str) -> Option<&str> {
    let lead = LEADS.iter().find(|l| query.get(..l.len()).is_some_and(|q| q.eq_ignore_ascii_case(l)))?;
    Some(query[lead.len()..].trim()).filter(|r| !r.is_empty())
}
/// The `amount to unit` conversion that a worded one asks for.
pub fn conversion(tokens: &[Token]) -> Option<Vec<Token>> {
    let lead = tokens.first().and_then(Token::ident).filter(|_| tokens.len() >= 3);
    match lead {
        Some("convert") => {
            let rest: Vec<Token> =
                tokens[1..].iter().map(|t| if t.is("into") { id("to") } else { t.clone() }).collect();
            (rest.iter().any(Token::is_connector) || currency::is_pair(&rest)).then_some(rest)
        }
        Some("how") => {
            if !tokens[1].is_any(&["many", "much"]) {
                return None;
            }
            let rest: Vec<Token> = tokens[2..]
                .iter()
                .filter(|t| !t.is_any(&["are", "is"]))
                .map(|t| if t.is("per") || *t == Token::Op(Op::Divide) { id("in") } else { t.clone() })
                .collect();
            unit_in(&rest)
        }
        Some("exchange" | "rate") => exchange_rate(tokens),
        Some(_) => unit_in(tokens).or_else(|| asked_what(tokens)),
        None => asked_what(tokens),
    }
}
fn asked_what(tokens: &[Token]) -> Option<Vec<Token>> {
    let parts = first_match(
        tokens,
        &["_ is what in _", "_ is what as _", "_ is how many _", "_ is how much in _"],
    )?;
    Some([parts[0], &[id("to")], parts[1]].concat())
}
/// `feet in a mile`, `cm in 5 inches`: the amount comes after the unit asked about.
fn unit_in(tokens: &[Token]) -> Option<Vec<Token>> {
    let [target, connector, source @ ..] = tokens else { return None };
    if !connector.is("in") || !names_unit_or_currency(target.ident()?) || source.len() < 2 {
        return None;
    }
    let mut source = source.to_vec();
    match &source[0] {
        t if t.is_any(&["a", "an", "one"]) => source[0] = Token::Number(1.0),
        Token::Number(_) | Token::Compact(_) | Token::Op(Op::Open) => {}
        _ => return None,
    }
    source.extend([id("to"), target.clone()]);
    Some(source)
}
fn exchange_rate(tokens: &[Token]) -> Option<Vec<Token>> {
    let rest = if tokens[0].is("exchange") { &tokens[1..] } else { tokens };
    let rest = rest.split_first().filter(|(t, _)| t.is("rate"))?.1;
    let rest = if rest.first().is_some_and(|t| t.is_any(&["for", "from", "of"])) { &rest[1..] } else { rest };
    let [from, connector, to] = rest else { return None };
    currency::by_name(from.ident()?)?;
    currency::by_name(to.ident()?)?;
    connector.is_connector().then(|| [&[Token::Number(1.0)], rest].concat())
}
