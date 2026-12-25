use super::currency;
use super::currency_data::SIGNS;
use super::math;
use super::token::{id, Base, Op, Token};
use super::units::{self, Category};
use unicode_general_category::{get_general_category, GeneralCategory as G};

pub fn is_letter(c: char) -> bool {
    if c.is_ascii() { c.is_ascii_alphabetic() } else { c.is_alphabetic() || is_mark(c) }
}
fn is_mark(c: char) -> bool {
    matches!(get_general_category(c), G::NonspacingMark | G::SpacingMark)
}
fn digit(c: char) -> bool {
    c.is_ascii_digit()
}
fn text(chars: &[char]) -> String {
    chars.iter().collect()
}
fn lower(chars: &[char]) -> String {
    text(chars).to_lowercase()
}
fn skip(chars: &[char], mut at: usize, f: impl Fn(char) -> bool) -> usize {
    while at < chars.len() && f(chars[at]) {
        at += 1;
    }
    at
}
fn spaces(chars: &[char], at: usize) -> usize {
    skip(chars, at, char::is_whitespace)
}

/// `None` for any character that cannot be calculator input: that is not a calculation, not an error.
pub fn tokenize(input: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = input.chars().collect();
    let c = &chars[..];
    let n = c.len();
    let mut out: Vec<Token> = Vec::with_capacity(n / 2 + 1);
    let (mut i, mut depth, mut function_depth) = (0, 0, None);
    while i < n {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '0' && i + 2 < n {
            if let Some(base) = literal_base(c[i + 1]) {
                let end = skip(c, i + 2, |c| c.is_ascii_hexdigit());
                if let Some(v) = (end > i + 2).then(|| u64::from_str_radix(&text(&c[i + 2..end]), base as u32).ok()).flatten() {
                    out.push(Token::Int(v, base));
                    i = end;
                    continue;
                }
            }
        }
        if digit(ch) {
            if let Some((value, end)) = unit_fraction(c, i) {
                out.push(Token::Number(value));
                i = end;
                continue;
            }
        }
        if digit(ch) || (ch == '.' && i + 1 < n && digit(c[i + 1])) {
            let (mut number, mut dot) = (String::new(), false);
            while i < n {
                match c[i] {
                    d if digit(d) => number.push(d),
                    ',' if function_depth.is_none() && i + 1 < n && digit(c[i + 1]) => {}
                    '.' if !dot => {
                        dot = true;
                        number.push('.');
                    }
                    _ => break,
                }
                i += 1;
            }
            // Only while the exponent hugs the mantissa: a spaced `2 e` stays 2 × e.
            let mut shorthand = false;
            if i < n && matches!(c[i], 'e' | 'E') {
                let digits = i + 1 + usize::from(i + 1 < n && matches!(c[i + 1], '+' | '-'));
                let end = skip(c, digits, digit);
                if end > digits {
                    number += &text(&c[i..end]);
                    i = end;
                    shorthand = true;
                }
            }
            let value: f64 = number.parse().ok().filter(|v: &f64| v.is_finite())?;
            // An attached `k` is a thousand; a space keeps Kelvin, and `10kg` stays a unit.
            let scaled = if i < n && matches!(c[i], 'k' | 'K') && is_compact_suffix(c, i) {
                Some((1e3, i + 1))
            } else {
                magnitude_word(c, i).or_else(|| currency_magnitude(c, i, out.last()))
            };
            out.push(match scaled {
                Some((scale, end)) => {
                    i = end;
                    Token::Compact(Some(value * scale).filter(|v| v.is_finite())?)
                }
                None if shorthand => Token::Compact(value),
                None => Token::Number(value),
            });
            continue;
        }
        if matches!(ch, 'x' | 'X') && is_times(c, i, out.last()) {
            out.push(Token::Op(Op::Multiply));
            i += 1;
            continue;
        }
        if is_letter(ch) || ch == '°' {
            let start = i;
            i = skip(c, i, is_letter);
            if i < n && digit(c[i]) {
                let prefix = lower(&c[start..i]);
                if units::by_name(&prefix).is_none() && currency::by_name(&prefix).is_some() {
                    out.push(Token::Ident(prefix));
                    continue;
                }
            }
            let mut word = text(&c[start..i]);
            while i < n {
                match c[i] {
                    '²' => word.push('2'),
                    '³' => word.push('3'),
                    l if is_letter(l) || is_mark(l) || l == '°' || digit(l) => word.push(l),
                    _ => break,
                }
                i += 1;
            }
            if out.last().is_some_and(ends_operand) {
                if let Some((tokens, end)) = word_operator(&word.to_lowercase(), c, i) {
                    out.extend(tokens);
                    i = end;
                    continue;
                }
            }
            let root = match word.to_lowercase().as_str() {
                "squared" => Some("square"),
                "cubed" => Some("cube"),
                _ => None,
            };
            if let Some(head) = root.filter(|_| following(&["root"], c, i).is_some()) {
                out.push(id(head));
                continue;
            }
            if let Some((name, end)) = compound_unit(c, i, &word) {
                out.push(Token::Ident(name));
                i = end;
            } else {
                out.push(Token::Ident(if units::by_name(&word).is_some() { word } else { word.to_lowercase() }));
            }
            continue;
        }
        // A sign is punctuation, so `€20 to gbp` reads as `eur 20 to gbp`.
        if let Some((_, code)) = SIGNS.iter().find(|(sign, _)| *sign == ch) {
            out.push(id(code));
            i += 1;
            continue;
        }
        if let Some(mark) = length_mark(ch).filter(|_| i > 0 && digit(c[i - 1])) {
            out.push(id(mark));
            i += 1;
            continue;
        }
        let double = match (ch, c.get(i + 1)) {
            ('*', Some('*')) => Some(Op::Power),
            ('<', Some('<')) => Some(Op::ShiftLeft),
            ('>', Some('>')) => Some(Op::ShiftRight),
            ('=', Some('=')) => Some(Op::Equal),
            ('!', Some('=')) => Some(Op::NotEqual),
            ('<', Some('=')) => Some(Op::LessEqual),
            ('>', Some('=')) => Some(Op::GreaterEqual),
            _ => None,
        };
        if let Some(op) = double {
            out.push(Token::Op(op));
            i += 2;
            continue;
        }
        if ch == '(' {
            if function_depth.is_none() && out.last().and_then(Token::ident).is_some_and(math::is_function) {
                function_depth = Some(depth);
            }
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if function_depth == Some(depth) {
                function_depth = None;
            }
        }
        out.push(match ch {
            '%' if is_spaced_remainder(c, i, out.last()) => id("mod"),
            '+' => Token::Op(Op::Add),
            '(' => Token::Op(Op::Open),
            ')' => Token::Op(Op::Close),
            '!' => Token::Op(Op::Factorial),
            '%' => Token::Op(Op::Percent),
            '^' => Token::Op(Op::Power),
            '&' => Token::Op(Op::BitAnd),
            '|' => Token::Op(Op::BitOr),
            '~' => Token::Op(Op::BitNot),
            '<' => Token::Op(Op::Less),
            '>' => Token::Op(Op::Greater),
            '≤' => Token::Op(Op::LessEqual),
            '≥' => Token::Op(Op::GreaterEqual),
            '≠' => Token::Op(Op::NotEqual),
            '⊻' => Token::Op(Op::BitXor),
            ',' => Token::Comma,
            '*' | '×' => Token::Op(Op::Multiply),
            '/' | '÷' => Token::Op(Op::Divide),
            '-' if c.get(i + 1) == Some(&'>') => {
                i += 1;
                Token::Arrow
            }
            '-' | '−' => Token::Op(Op::Subtract),
            '→' => Token::Arrow,
            // `2+2=` is fine; an equals sign anywhere else is not calculator input.
            '=' if i == n - 1 => return Some(out),
            _ => return None,
        });
        i += 1;
    }
    Some(out)
}

fn literal_base(prefix: char) -> Option<Base> {
    match prefix {
        'x' | 'X' => Some(Base::Hexadecimal),
        'b' | 'B' => Some(Base::Binary),
        'o' | 'O' => Some(Base::Octal),
        _ => None,
    }
}
fn is_times(c: &[char], at: usize, previous: Option<&Token>) -> bool {
    if at == 0 || is_letter(c[at - 1]) || !previous.is_some_and(ends_operand) {
        return false;
    }
    let end = skip(c, at + 1, is_letter);
    if end > at + 1 {
        let name = lower(&c[at..end]);
        if name == "xor" || currency::by_name(&name).is_some() {
            return false;
        }
    }
    match c.get(spaces(c, at + 1)) {
        None => c[at - 1].is_whitespace(),
        Some(next) => !")!%^/,=*×÷−→".contains(*next),
    }
}
fn word_operator(word: &str, c: &[char], after: usize) -> Option<(Vec<Token>, usize)> {
    if c.get(after).is_some_and(|c| c.is_numeric() || is_mark(*c)) {
        return None;
    }
    let op = |op| Some((vec![Token::Op(op)], after));
    match word {
        "per" => match following(&["cent"], c, after) {
            Some(end) => Some((vec![Token::Op(Op::Percent)], end)),
            None => op(Op::Divide),
        },
        "percent" | "percentage" => op(Op::Percent),
        "exponent" => op(Op::Power),
        "raised" => {
            let end = following(&["to"], c, after)?;
            Some((vec![Token::Op(Op::Power)], following(&["the", "power", "of"], c, end).unwrap_or(end)))
        }
        "plus" => op(Op::Add),
        "minus" => op(Op::Subtract),
        "times" => op(Op::Multiply),
        "squared" => Some((vec![Token::Op(Op::Power), Token::Number(2.0)], after)),
        "cubed" => Some((vec![Token::Op(Op::Power), Token::Number(3.0)], after)),
        "divided" => Some((vec![Token::Op(Op::Divide)], following(&["by"], c, after)?)),
        "multiplied" => Some((vec![Token::Op(Op::Multiply)], following(&["by"], c, after)?)),
        "to" => {
            if let Some(end) = following(&["the", "power", "of"], c, after) {
                return Some((vec![Token::Op(Op::Power)], end));
            }
            // `3 to the 9`: only before a digit, so `to the nearest 10` keeps rounding.
            let end = following(&["the"], c, after)?;
            let spaced = c.get(end)?.is_whitespace();
            (spaced && c.get(spaces(c, end + 1))?.is_numeric()).then(|| (vec![Token::Op(Op::Power)], end))
        }
        _ => None,
    }
}
fn following(expected: &[&str], c: &[char], after: usize) -> Option<usize> {
    expected.iter().try_fold(after, |at, word| {
        let start = spaces(c, at);
        let end = skip(c, start, is_letter);
        (lower(&c[start..end]) == *word).then_some(end)
    })
}
/// Only before a unit, so a spaced `1 / 20ms` and a bare `5/2 - 1/2` keep dividing.
fn unit_fraction(c: &[char], start: usize) -> Option<(f64, usize)> {
    let first = integer(c, start)?;
    let (whole, numerator) = if c.get(first.1).is_some_and(|c| c.is_whitespace()) {
        (first.0, integer(c, spaces(c, first.1))?)
    } else {
        (0.0, first)
    };
    if c.get(numerator.1) != Some(&'/') {
        return None;
    }
    let denominator = integer(c, numerator.1 + 1)?;
    (denominator.0 != 0.0 && names_unit(c, denominator.1))
        .then(|| (whole + numerator.0 / denominator.0, denominator.1))
}
fn integer(c: &[char], start: usize) -> Option<(f64, usize)> {
    let end = skip(c, start.min(c.len()), digit);
    if end <= start || end - start > 15 || c.get(end) == Some(&'.') {
        return None;
    }
    Some((text(&c[start..end]).parse().ok()?, end))
}
/// A percent hugs its number, so only `12 % 5` is a remainder; `12% 5` and `12 % 5%` stay percents.
fn is_spaced_remainder(c: &[char], at: usize, previous: Option<&Token>) -> bool {
    let number = matches!(
        previous,
        Some(Token::Number(_) | Token::Compact(_) | Token::Int(..) | Token::Op(Op::Close))
    );
    if at == 0 || !c[at - 1].is_whitespace() || !number {
        return false;
    }
    let next = spaces(c, at + 1);
    if !c.get(next).copied().is_some_and(digit) {
        return false;
    }
    let end = skip(c, next, |c| digit(c) || c == '.');
    c.get(spaces(c, end)) != Some(&'%')
}
fn names_unit(c: &[char], at: usize) -> bool {
    if c.get(at).copied().and_then(length_mark).is_some() {
        return true;
    }
    let start = spaces(c, at);
    let end = skip(c, start, is_letter);
    if end == start {
        return false;
    }
    let end = skip(c, end, |c| is_letter(c) || c.is_numeric());
    let name = text(&c[start..end]);
    units::by_any_case(&name).is_some() || compound_unit(c, end, &name).is_some()
}
fn length_mark(c: char) -> Option<&'static str> {
    match c {
        '"' | '″' | '”' => Some("inch"),
        '\'' | '′' | '’' => Some("ft"),
        _ => None,
    }
}
/// `$5M`, `€2bn`: only right after money, where `m` and `b` cannot mean metre or byte.
fn currency_magnitude(c: &[char], after: usize, previous: Option<&Token>) -> Option<(f64, usize)> {
    currency::by_name(previous?.ident()?)?;
    let end = skip(c, after, is_letter);
    if c.get(end).is_some_and(|c| c.is_numeric()) {
        return None;
    }
    let scale = match text(&c[after..end]).as_str() {
        "m" | "M" => 1e6,
        "b" | "B" | "bn" => 1e9,
        "t" | "T" | "tn" => 1e12,
        _ => return None,
    };
    Some((scale, end))
}
fn ends_operand(token: &Token) -> bool {
    match token {
        Token::Number(_) | Token::Compact(_) | Token::Int(..) => true,
        Token::Op(op) => matches!(op, Op::Close | Op::Factorial | Op::Percent),
        Token::Ident(name) => !matches!(name.as_str(), "to" | "in" | "of" | "mod" | "power" | "and"),
        Token::Arrow | Token::Comma => false,
    }
}
/// Only a spelling the table knows, so `6/2(1+2)` keeps dividing.
fn compound_unit(c: &[char], after: usize, prefix: &str) -> Option<(String, usize)> {
    let separator = match c.get(after)? {
        '/' => '/',
        s if s.is_whitespace() => ' ',
        _ => return None,
    };
    let start = spaces(c, after + 1);
    let end = skip(c, start, |c| is_letter(c) || c.is_numeric());
    if end == start {
        return None;
    }
    let spelling = format!("{prefix}{separator}{}", text(&c[start..end])).replace('²', "2").replace('³', "3");
    let name = if units::by_name(&spelling).is_some() { spelling } else { spelling.to_lowercase() };
    units::by_name(&name).is_some().then_some((name, end))
}
/// Short scale only: the engine reads English, where a billion is 10⁹.
fn magnitude_word(c: &[char], after: usize) -> Option<(f64, usize)> {
    let start = spaces(c, after);
    let end = skip(c, start, is_letter);
    if end == start || c.get(end).is_some_and(|c| c.is_numeric() || is_mark(*c)) {
        return None;
    }
    let scale = match lower(&c[start..end]).as_str() {
        "thousand" => 1e3,
        "million" => 1e6,
        "billion" => 1e9,
        "trillion" => 1e12,
        "quadrillion" => 1e15,
        _ => return None,
    };
    Some((scale, end))
}
/// Whether an attached `k` means thousands rather than Kelvin or the start of a unit.
fn is_compact_suffix(c: &[char], at: usize) -> bool {
    let Some(next) = c.get(at + 1) else { return true };
    let rest = lower(&c[at + 1..]);
    let rest = rest.trim();
    let to_temperature = ["to", "in", "->", "→"].iter().any(|word| {
        rest.strip_prefix(word)
            .and_then(|t| units::by_name(t.trim()))
            .is_some_and(|u| u.category == Category::Temperature)
    });
    if to_temperature {
        return false;
    }
    !is_letter(*next) || currency::by_name(&lower(&c[at + 1..skip(c, at + 1, is_letter)])).is_some()
}
