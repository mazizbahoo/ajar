//! The separators the user writes. The engine itself reads and answers in English ones only.

use super::{math, CalcResult, Payload};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NumberFormat {
    pub decimal: char,
    /// None when numbers are written without grouping.
    pub grouping: Option<char>,
    /// Digits in the last group, then in each group before it: 3 and 2 write `1,00,000`.
    pub primary: usize,
    pub secondary: Option<usize>,
}
impl Default for NumberFormat {
    fn default() -> Self {
        Self::ENGLISH
    }
}
impl NumberFormat {
    pub const ENGLISH: Self = Self { decimal: '.', grouping: Some(','), primary: 3, secondary: None };

    /// None for a decimal separator that queries can't express, such as the Arabic `٫`.
    pub fn new(decimal: &str, grouping: Option<&str>, primary: usize, secondary: Option<usize>) -> Option<Self> {
        let single = |text: &str| {
            let mut chars = text.chars();
            chars.next().filter(|_| chars.next().is_none())
        };
        let decimal = single(decimal).filter(|d| matches!(d, '.' | ','))?;
        // Only separators that can never be mistaken for a sum.
        let known = ['.', ',', '\'', '\u{2019}', '\u{a0}', '\u{202f}', '\u{2009}'];
        let grouping = grouping.and_then(single).filter(|g| *g != decimal && known.contains(g));
        // Only English separators read any grouping back, so others keep threes, which can be typed again.
        let regroups = decimal == '.' && grouping == Some(',') && (1..=3).contains(&primary);
        let primary = if regroups { primary } else { 3 };
        let secondary = secondary.filter(|s| regroups && (1..=3).contains(s) && *s != primary);
        Some(Self { decimal, grouping, primary, secondary })
    }
    fn decimal_comma(&self) -> bool {
        self.decimal == ','
    }
    /// A decimal comma can't also split arguments, so `;` does, as in spreadsheets.
    pub fn argument_separator(&self) -> char {
        if self.decimal_comma() { ';' } else { ',' }
    }

    /// The query in English separators, or None when a number in it has no single reading.
    pub fn canonical(&self, query: &str) -> Option<String> {
        if self.decimal == '.' && self.grouping == Some(',') {
            return Some(query.to_owned());
        }
        let chars: Vec<char> = query.chars().collect();
        let (mut out, mut i) = (String::new(), 0);
        while i < chars.len() {
            if self.decimal_comma() && chars[i] == ';' {
                // Spaced, so that the comma can never be read as grouping between two digits.
                out.push_str(", ");
                i += 1;
                continue;
            }
            if !starts_number(&chars, i, self.decimal) {
                out.push(chars[i]);
                i += 1;
                continue;
            }
            let end = number_end(&chars, i, self.decimal, self.grouping);
            if is_clock(&chars, i, end) || is_day_and_month(&chars, i, end) {
                out.extend(&chars[i..end]);
            } else {
                out.push_str(&self.canonical_number(&chars[i..end])?);
            }
            i = end;
        }
        Some(out)
    }
    fn canonical_number(&self, run: &[char]) -> Option<String> {
        let is_grouping = |c: &char| Some(*c) == self.grouping;
        let parts: Vec<&[char]> = run.split(|c| *c == self.decimal).collect();
        // Where the dot is the decimal, `19.2.27` is a date exactly as English reads it.
        if parts.len() > 2 {
            return (!self.decimal_comma() && !run.iter().any(is_grouping)).then(|| run.iter().collect());
        }
        if parts.len() == 2 && parts[1].iter().any(is_grouping) {
            return None;
        }
        let groups: Vec<&[char]> = parts[0].split(is_grouping).collect();
        if groups.len() > 1 && !valid_groups(&groups) {
            // A dotted date's dots are grouping dots here, and no valid grouping has short groups.
            let dotted_date = self.grouping == Some('.') && parts.len() == 1 && groups.len() > 2;
            return dotted_date.then(|| run.iter().collect());
        }
        let mut number: String = groups.concat().iter().collect();
        if let Some(fraction) = parts.get(1) {
            number.push('.');
            number.extend(*fraction);
        }
        Some(number)
    }

    /// An answer's numbers in this format; all other text stays as written.
    pub fn localized(&self, text: &str) -> String {
        self.rewrite(text, false)
    }
    /// An echoed sum, whose argument commas also take this format's separator.
    pub fn localized_expression(&self, text: &str) -> String {
        self.rewrite(text, true)
    }
    pub fn localize(&self, result: CalcResult) -> CalcResult {
        if *self == Self::ENGLISH {
            return result;
        }
        let payload = match result.payload {
            Payload::Value { display, copy } => {
                Payload::Value { display: self.localized(&display), copy: self.localized(&copy) }
            }
            error => error,
        };
        CalcResult { expression: self.localized_expression(&result.expression), payload, ..result }
    }
    fn rewrite(&self, text: &str, arguments: bool) -> String {
        if *self == Self::ENGLISH {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut out, mut depth, mut i) = (String::new(), 0, 0);
        // Inside a call every comma separates arguments, exactly as the tokenizer reads it.
        let mut call: Option<i32> = None;
        while i < chars.len() {
            let c = chars[i];
            if !starts_number(&chars, i, '.') {
                if c == '(' {
                    if call.is_none() && names_function(&chars[..i]) {
                        call = Some(depth);
                    }
                    depth += 1;
                } else if c == ')' {
                    depth -= 1;
                    if call == Some(depth) {
                        call = None;
                    }
                }
                out.push(if arguments && self.decimal_comma() && c == ',' { ';' } else { c });
                i += 1;
                continue;
            }
            let end = number_end(&chars, i, '.', call.is_none().then_some(','));
            let run = &chars[i..end];
            let skip = is_clock(&chars, i, end) || is_day_and_month(&chars, i, end);
            match self.localized_number(run).filter(|_| !skip) {
                Some(number) => out.push_str(&number),
                None => out.extend(run),
            }
            i = end;
        }
        out
    }
    /// None for a run that isn't one number, so a dotted date stays as written.
    fn localized_number(&self, run: &[char]) -> Option<String> {
        let parts: Vec<&[char]> = run.split(|c| *c == '.').collect();
        if parts.len() > 2 || parts.get(1).is_some_and(|f| f.contains(&',')) {
            return None;
        }
        let groups: Vec<&[char]> = parts[0].split(|c| *c == ',').collect();
        if groups.len() > 1 && !valid_groups(&groups) {
            return None;
        }
        let digits = groups.concat();
        let mut number = String::new();
        for (i, digit) in digits.iter().enumerate() {
            if let Some(separator) = self.grouping.filter(|_| i > 0 && groups.len() > 1 && self.breaks(digits.len() - i)) {
                number.push(separator);
            }
            number.push(*digit);
        }
        if let Some(fraction) = parts.get(1) {
            number.push(self.decimal);
            number.extend(*fraction);
        }
        Some(number)
    }
    /// Whether a group ends where this many digits remain.
    fn breaks(&self, remaining: usize) -> bool {
        let step = self.secondary.unwrap_or(self.primary);
        remaining >= self.primary && (remaining - self.primary).is_multiple_of(step)
    }
}
/// A digit, or a decimal separator before one (`,5`) that no digit precedes.
fn starts_number(chars: &[char], at: usize, decimal: char) -> bool {
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    digit(at) || (chars[at] == decimal && digit(at + 1) && !(at > 0 && digit(at - 1)))
}
/// Digits and the separators between them; a trailing decimal stays, so that `2,` still answers.
fn number_end(chars: &[char], start: usize, decimal: char, grouping: Option<char>) -> usize {
    let mut end = start;
    while end < chars.len() {
        let separator = chars[end] == decimal || Some(chars[end]) == grouping;
        if chars[end].is_ascii_digit() || separator && chars.get(end + 1).is_some_and(char::is_ascii_digit) {
            end += 1;
        } else {
            return if chars[end] == decimal && end + 1 == chars.len() && end > start { end + 1 } else { end };
        }
    }
    end
}
/// `00:18:00.123` belongs to a clock, whose fractions are always written with a dot.
fn is_clock(chars: &[char], start: usize, end: usize) -> bool {
    (start > 0 && chars[start - 1] == ':') || chars.get(end) == Some(&':')
}
/// `29.10` after `until`: no number there is a decimal, so the dot is not grouping.
fn is_day_and_month(chars: &[char], start: usize, end: usize) -> bool {
    let run = &chars[start..end];
    let run = if run.iter().filter(|c| **c == '.').count() == 2 { run.strip_suffix(&['.']).unwrap_or(run) } else { run };
    let parts: Vec<&[char]> = run.split(|c| *c == '.').collect();
    parts.len() == 2
        && parts.iter().all(|p| (1..=2).contains(&p.len()))
        && matches!(word_before(&chars[..start], false).as_str(), "until" | "till" | "til" | "since")
}
fn word_before(chars: &[char], digits: bool) -> String {
    let text: String = chars.iter().collect();
    let text = text.trim_end();
    let kept = text.trim_end_matches(|c: char| c.is_alphabetic() || (digits && c.is_ascii_digit()));
    text[kept.len()..].to_lowercase()
}
/// Whether the word before a bracket is a function; `2max(` is `2 × max(`.
fn names_function(chars: &[char]) -> bool {
    math::is_function(word_before(chars, true).trim_start_matches(|c: char| c.is_ascii_digit()))
}
fn valid_groups(groups: &[&[char]]) -> bool {
    (1..=3).contains(&groups[0].len()) && groups[1..].iter().all(|g| g.len() == 3)
}
