use super::token::Op;
use std::f64::consts::{E, PI};

pub const EXACT: f64 = 9_007_199_254_740_992.0;

pub fn function(name: &str) -> Option<fn(f64) -> f64> {
    Some(match name {
        "sqrt" => f64::sqrt,
        "log" => f64::log10,
        "ln" => f64::ln,
        "sin" => f64::sin,
        "cos" => f64::cos,
        "tan" => f64::tan,
        "abs" => f64::abs,
        "floor" => f64::floor,
        "ceil" => f64::ceil,
        "round" => f64::round,
        "cot" => |x| 1.0 / x.tan(),
        "sec" => |x| 1.0 / x.cos(),
        "csc" => |x| 1.0 / x.sin(),
        "asin" | "arcsin" => f64::asin,
        "acos" | "arccos" => f64::acos,
        "atan" | "arctan" => f64::atan,
        "sinh" => f64::sinh,
        "cosh" => f64::cosh,
        "tanh" => f64::tanh,
        "asinh" => f64::asinh,
        "acosh" => f64::acosh,
        "atanh" => f64::atanh,
        "cbrt" => f64::cbrt,
        "exp" => f64::exp,
        "log2" => f64::log2,
        "sign" => |x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 },
        "trunc" => f64::trunc,
        _ => return None,
    })
}
pub fn constant(name: &str) -> Option<f64> {
    Some(match name {
        "pi" | "π" => PI,
        "e" => E,
        "tau" | "τ" => 2.0 * PI,
        "phi" => (1.0 + 5f64.sqrt()) / 2.0,
        "half" => 0.5,
        _ => return None,
    })
}
/// 170! is the last value a Double can hold.
pub fn factorial(value: f64) -> Option<f64> {
    if !(0.0..=170.0).contains(&value) || value.round() != value {
        return None;
    }
    Some((2..=value as u32).fold(1.0, |r, n| r * f64::from(n)))
}
pub fn takes_many(name: &str) -> bool {
    keeps_unit(name) || matches!(name, "log" | "gcd" | "lcm" | "atan2" | "pow" | "root" | "fmod" | "sum" | "count")
}
pub fn keeps_unit(name: &str) -> bool {
    matches!(
        name,
        "hypot" | "round" | "min" | "max" | "sum" | "avg" | "mean" | "average" | "median" | "stddev" | "stdev"
    )
}
pub fn is_function(name: &str) -> bool {
    function(name).is_some() || takes_many(name)
}
pub fn mean(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |s, v| s + v / values.len() as f64)
}
pub fn evaluate(name: &str, values: &[f64]) -> Option<f64> {
    let first = *values.first()?;
    if !values.iter().all(|v| v.is_finite()) {
        return None;
    }
    let result = match (name, values) {
        ("min", _) => values.iter().copied().fold(first, f64::min),
        ("max", _) => values.iter().copied().fold(first, f64::max),
        ("sum", _) => values.iter().fold(0.0, |a, b| a + b),
        ("avg" | "mean" | "average", _) => mean(values),
        ("median", _) => {
            let mut sorted = values.to_vec();
            sorted.sort_by(f64::total_cmp);
            let middle = sorted.len() / 2;
            if sorted.len() % 2 == 1 { sorted[middle] } else { (sorted[middle - 1] + sorted[middle]) / 2.0 }
        }
        ("count", _) => values.len() as f64,
        // The sample deviation, as spreadsheets do: a typed list is a sample, not a population.
        ("stddev" | "stdev", _) => {
            if values.len() < 2 {
                return None;
            }
            let mean = mean(values);
            (values.iter().fold(0.0, |s, v| s + (v - mean) * (v - mean)) / (values.len() - 1) as f64).sqrt()
        }
        ("hypot", _) => values.iter().fold(0.0, |a: f64, b| a.hypot(*b)),
        ("gcd" | "lcm", _) => {
            let mut acc: i64 = if name == "gcd" { 0 } else { 1 };
            for value in values {
                let positive = exact_integer(*value)?.abs();
                let (mut a, mut b) = (acc, positive);
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                acc = if name == "gcd" {
                    a
                } else if a == 0 {
                    0
                } else {
                    (acc / a).checked_mul(positive)?
                };
            }
            return ((acc as f64).abs() < EXACT).then_some(acc as f64);
        }
        (_, [x]) => function(name)?(*x),
        ("round", [x, digits]) => {
            if digits.fract() != 0.0 || digits.abs() > 308.0 {
                return None;
            }
            let factor = 10f64.powf(*digits);
            let scaled = x * factor;
            if scaled.is_finite() { scaled.round() / factor } else { *x }
        }
        ("log", [x, base]) if *x > 0.0 && *base > 0.0 && *base != 1.0 => x.ln() / base.ln(),
        ("atan2", [y, x]) => y.atan2(*x),
        ("pow", [x, y]) => x.powf(*y),
        ("root", [x, n]) if *n != 0.0 => {
            if *x < 0.0 && n % 2.0 != 0.0 && n.round() == *n { -(-x).powf(1.0 / n) } else { x.powf(1.0 / n) }
        }
        ("fmod", [x, y]) => x % y,
        _ => return None,
    };
    result.is_finite().then_some(result)
}
fn exact_integer(value: f64) -> Option<i64> {
    (value.abs() < EXACT && value.fract() == 0.0).then_some(value as i64)
}
pub fn bitwise(op: Op, left: f64, right: f64) -> Option<f64> {
    let (l, r) = (exact_integer(left)?, exact_integer(right)?);
    let result = match op {
        Op::BitAnd => l & r,
        Op::BitOr => l | r,
        Op::BitXor => l ^ r,
        Op::BitNot => !l,
        Op::ShiftLeft if (0..64).contains(&r) => {
            let shifted = l.wrapping_shl(r as u32);
            if shifted >> r != l {
                return None;
            }
            shifted
        }
        Op::ShiftRight if (0..64).contains(&r) => l >> r,
        _ => return None,
    };
    ((result as f64).abs() < EXACT).then_some(result as f64)
}
