//! Named constants inside any sum, and molar masses.

use super::{format, CalcResult, Payload};

#[rustfmt::skip]
const CONSTANTS: &[(&str, &str)] = &[
    ("speed of light", "299792458 m/s"), ("light speed", "299792458 m/s"), ("speed of sound", "343 m/s"),
    ("standard gravity", "9.80665 m/s2"), ("gravity", "9.80665 m/s2"),
    ("gravitational constant", "6.6743e-11 m³/(kg·s²)"), ("planck constant", "6.62607015e-34 J*s"),
    ("planck's constant", "6.62607015e-34 J*s"), ("boltzmann constant", "1.380649e-23 J/K"),
    ("avogadro constant", "6.02214076e23 /mol"), ("avogadro number", "6.02214076e23"),
    ("avogadro's number", "6.02214076e23"), ("gas constant", "8.314462618 J/(mol·K)"),
    ("elementary charge", "1.602176634e-19 coulomb"), ("electron mass", "9.1093837015e-31 kg"),
    ("proton mass", "1.67262192369e-27 kg"), ("neutron mass", "1.67492749804e-27 kg"),
    ("earth mass", "5.9722e24 kg"), ("mass of earth", "5.9722e24 kg"), ("earth radius", "6371 km"),
    ("radius of earth", "6371 km"), ("solar mass", "1.98847e30 kg"), ("mass of the sun", "1.98847e30 kg"),
    ("absolute zero", "-273.15 °C"),
];
#[rustfmt::skip]
const ANCHORS: &[&str] = &[
    "molar", "molecular", "light", "sound", "gravity", "gravitational", "planck", "boltzmann", "avogadro", "gas",
    "elementary", "electron", "proton", "neutron", "earth", "solar", "sun", "absolute",
];

/// `Some(None)` when a phrase is named but does not solve, so that the engine stops there.
pub fn evaluate(query: &str, solve: impl Fn(&str) -> Option<CalcResult>) -> Option<Option<CalcResult>> {
    let lower = query.to_ascii_lowercase();
    let found: Vec<&str> =
        lower.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| ANCHORS.contains(w)).collect();
    if found.is_empty() {
        return None;
    }
    if found.contains(&"molar") || found.contains(&"molecular") {
        if let Some(answer) = molar_mass(query, &lower) {
            return Some(answer);
        }
    }
    let letter = |c: Option<char>| c.is_some_and(char::is_alphabetic);
    for word in found {
        let named = CONSTANTS.iter().filter(|(p, _)| p.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w == word));
        for (phrase, literal) in named {
            let Some(at) = lower.find(phrase) else { continue };
            let (before, after) = (&query[..at], &query[at + phrase.len()..]);
            if letter(before.chars().next_back()) || letter(after.chars().next()) {
                continue;
            }
            let name = super::capitalized(phrase);
            let rest = format!("{before}{after}");
            if rest.trim_matches(' ').is_empty() || rest.trim().eq_ignore_ascii_case("the") {
                let (value, unit) = literal.split_at(literal.find(' ').unwrap_or(literal.len()));
                let copy = format::copy_text(value.parse().unwrap_or(0.0));
                let payload =
                    Payload::Value { display: format!("{}{unit}", format::grouped(&copy)), copy: format!("{copy}{unit}") };
                return Some(Some(CalcResult::new(query, payload).badges(name, tr!("Value"))));
            }
            let solved = solve(&format!("{before}{literal}{after}"))
                .filter(|s| s.is_actionable() || !s.rate_feeds.is_empty());
            return Some(solved.map(|s| CalcResult { expression: query.into(), source_badge: Some(name), ..s }));
        }
    }
    None
}

fn molar_mass(query: &str, lower: &str) -> Option<Option<CalcResult>> {
    let leads = ["molar mass of ", "molar mass ", "molecular weight of ", "molecular mass of "];
    let formula = if let Some(lead) = leads.iter().find(|l| lower.starts_with(**l)) {
        &query[lead.len()..]
    } else {
        &query[..lower.strip_suffix(" molar mass")?.len()]
    }
    .trim();
    let valid = !formula.is_empty() && formula.chars().count() <= 64 && !formula.starts_with("of");
    Some(valid.then(|| mass(formula)).flatten().map(|grams| {
        CalcResult::new(query, Payload::suffixed((grams * 1000.0).round() / 1000.0, " g/mol"))
            .badges(formula, tr!("Molar Mass"))
            .unchained()
    }))
}
#[rustfmt::skip]
const WEIGHTS: &str = "H 1.008 He 4.0026 Li 6.94 Be 9.0122 B 10.81 C 12.011 N 14.007 O 15.999 F 18.998 Ne 20.18 \
    Na 22.99 Mg 24.305 Al 26.982 Si 28.085 P 30.974 S 32.06 Cl 35.45 Ar 39.95 K 39.098 Ca 40.078 \
    Sc 44.956 Ti 47.867 V 50.942 Cr 51.996 Mn 54.938 Fe 55.845 Co 58.933 Ni 58.693 Cu 63.546 \
    Zn 65.38 Ga 69.723 Ge 72.63 As 74.922 Se 78.971 Br 79.904 Kr 83.798 Rb 85.468 Sr 87.62 \
    Y 88.906 Zr 91.224 Nb 92.906 Mo 95.95 Tc 98 Ru 101.07 Rh 102.91 Pd 106.42 Ag 107.87 \
    Cd 112.41 In 114.82 Sn 118.71 Sb 121.76 Te 127.6 I 126.9 Xe 131.29 Cs 132.91 Ba 137.33 \
    La 138.91 Ce 140.12 Pr 140.91 Nd 144.24 Pm 145 Sm 150.36 Eu 151.96 Gd 157.25 Tb 158.93 \
    Dy 162.5 Ho 164.93 Er 167.26 Tm 168.93 Yb 173.05 Lu 174.97 Hf 178.49 Ta 180.95 W 183.84 \
    Re 186.21 Os 190.23 Ir 192.22 Pt 195.08 Au 196.97 Hg 200.59 Tl 204.38 Pb 207.2 Bi 208.98 \
    Po 209 At 210 Rn 222 Fr 223 Ra 226 Ac 227 Th 232.04 Pa 231.04 U 238.03 Np 237 Pu 244 \
    Am 243 Cm 247 Bk 247 Cf 251 Es 252 Fm 257 Md 258 No 259 Lr 266";
fn weight(symbol: &str) -> Option<f64> {
    let mut fields = WEIGHTS.split_whitespace();
    while let (Some(name), Some(weight)) = (fields.next(), fields.next()) {
        if name == symbol {
            return weight.parse().ok();
        }
    }
    None
}
fn mass(formula: &str) -> Option<f64> {
    let cased = formula.contains(char::is_uppercase);
    // Lowercase needs a digit, or a word such as `water` would read as W·At·Er.
    if !cased && !formula.contains(char::is_numeric) {
        return None;
    }
    let written = if cased { formula.to_owned() } else { with_capitals(formula)? };
    let mut total = 0.0;
    for part in written.split(['·', '*', '•', '.']).filter(|p| !p.is_empty()) {
        let body = part.trim_start_matches(char::is_numeric);
        let digits = &part[..part.len() - body.len()];
        let chars: Vec<char> = body.chars().collect();
        let mut at = 0;
        let mass = group(&chars, &mut at, 0).filter(|_| at == chars.len())?;
        total += mass * if digits.is_empty() { 1.0 } else { digits.parse().unwrap_or(1.0) };
    }
    (total > 0.0).then_some(total)
}
fn group(chars: &[char], at: &mut usize, depth: u8) -> Option<f64> {
    let peek = |at: usize| chars.get(at).copied().unwrap_or('\0');
    let mut total = 0.0;
    if depth >= 8 {
        return None;
    }
    loop {
        let c = peek(*at);
        let part = if matches!(c, '(' | '[') {
            *at += 1;
            let inner = group(chars, at, depth + 1).filter(|_| matches!(peek(*at), ')' | ']'))?;
            *at += 1;
            inner
        } else if c.is_uppercase() {
            let mut symbol = String::from(c);
            *at += 1;
            if peek(*at).is_lowercase() {
                symbol.push(peek(*at));
                *at += 1;
            }
            weight(&symbol)?
        } else {
            return (total > 0.0).then_some(total);
        };
        let mut count = 0;
        while let Some(digit) = peek(*at).to_digit(10) {
            if count >= 100_000 {
                return None;
            }
            count = count * 10 + digit;
            *at += 1;
        }
        total += part * f64::from(count.max(1));
    }
}
/// Lowercase has no case to split on, so `co2` (CO₂ or Co₂) says nothing rather than guess.
fn with_capitals(formula: &str) -> Option<String> {
    let (mut out, mut run) = (String::new(), vec![]);
    for c in formula.chars().chain([' ']) {
        if c.is_alphabetic() {
            run.push(c);
            continue;
        }
        out += &symbols(&std::mem::take(&mut run))?;
        out.push(c);
    }
    out.pop();
    Some(out)
}
fn symbols(run: &[char]) -> Option<String> {
    let mut tails: Vec<(u8, String)> = vec![(0, String::new()); run.len() + 1];
    tails[run.len()].0 = 1;
    for start in (0..run.len()).rev() {
        for n in 1..=2.min(run.len() - start) {
            let symbol = super::capitalized(&run[start..start + n].iter().collect::<String>());
            let (readings, rest) = tails[start + n].clone();
            if readings > 0 && weight(&symbol).is_some() {
                tails[start] = ((tails[start].0 + readings).min(2), symbol + &rest);
            }
        }
    }
    let (readings, text) = tails.swap_remove(0);
    (readings == 1).then_some(text)
}
