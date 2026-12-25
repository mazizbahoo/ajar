use super::currency::CurrencyDef;
use super::parser;
use super::token::{Op, Token};
use super::{currency, format};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

/// Length, mass, time, data, current, pixels, currency, substance.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Dimension(pub [f64; 8]);
impl Dimension {
    pub const SCALAR: Self = Self([0.0; 8]);
    pub const MONEY: Self = dim(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0);
    pub fn adding(self, other: Self, scale: f64) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + other.0[i] * scale))
    }
    pub fn raised(self, power: f64) -> Self {
        Self(self.0.map(|v| v * power))
    }
    pub fn money(self) -> f64 {
        self.0[6]
    }
}
#[allow(clippy::too_many_arguments)]
const fn dim(l: f64, m: f64, t: f64, d: f64, a: f64, px: f64, cur: f64, n: f64) -> Dimension {
    Dimension([l, m, t, d, a, px, cur, n])
}
const fn phys(l: i8, m: i8, t: i8, a: i8) -> Dimension {
    dim(l as f64, m as f64, t as f64, 0.0, a as f64, 0.0, 0.0, 0.0)
}

macro_rules! categories {
    ($($case:ident $raw:literal $name:literal $dim:expr;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Category { $($case),* }
        impl Category {
            fn parse(raw: &str) -> Option<Self> { Some(match raw { $($raw => Self::$case,)* _ => return None }) }
            pub fn name(self) -> String { match self { $(Self::$case => tr!($name)),* } }
            pub fn dimension(self) -> Option<Dimension> { match self { $(Self::$case => $dim),* } }
        }
    };
}
categories! {
    Length "length" "Length" Some(phys(1, 0, 0, 0));
    Weight "weight" "Weight" Some(phys(0, 1, 0, 0));
    Temperature "temperature" "Temperature" None;
    Time "time" "Time" Some(phys(0, 0, 1, 0));
    Area "area" "Area" Some(phys(2, 0, 0, 0));
    Volume "volume" "Volume" Some(phys(3, 0, 0, 0));
    DigitalStorage "digitalStorage" "Digital Storage" Some(dim(0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0));
    Angle "angle" "Angle" None;
    Speed "speed" "Speed" Some(phys(1, 0, -1, 0));
    Pressure "pressure" "Pressure" Some(phys(-1, 1, -2, 0));
    DataRate "dataRate" "Data Transfer Rate" Some(dim(0.0, 0.0, -1.0, 1.0, 0.0, 0.0, 0.0, 0.0));
    Acceleration "acceleration" "Acceleration" Some(phys(1, 0, -2, 0));
    Force "force" "Force" Some(phys(1, 1, -2, 0));
    Energy "energy" "Energy" Some(phys(2, 1, -2, 0));
    Power "power" "Power" Some(phys(2, 1, -3, 0));
    Frequency "frequency" "Frequency" Some(phys(0, 0, -1, 0));
    ElectricCurrent "electricCurrent" "Electric Current" Some(phys(0, 0, 0, 1));
    Voltage "voltage" "Voltage" Some(phys(2, 1, -3, -1));
    Resistance "resistance" "Resistance" Some(phys(2, 1, -3, -2));
    ElectricCharge "electricCharge" "Electric Charge" Some(phys(0, 0, 1, 1));
    VolumeFlow "volumeFlow" "Volume Flow Rate" Some(phys(3, 0, -1, 0));
    Capacitance "capacitance" "Capacitance" Some(phys(-2, -1, 4, 2));
    Inductance "inductance" "Inductance" Some(phys(2, 1, -2, -2));
    Conductance "conductance" "Conductance" Some(phys(-2, -1, 3, 2));
    MagneticFlux "magneticFlux" "Magnetic Flux" Some(phys(2, 1, -2, -1));
    MagneticFluxDensity "magneticFluxDensity" "Magnetic Flux Density" Some(phys(0, 1, -2, -1));
    Torque "torque" "Torque" Some(phys(2, 1, -2, 0));
    Substance "substance" "Amount of Substance" Some(dim(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0));
    FuelEconomy "fuelEconomy" "Fuel Economy" Some(phys(-2, 0, 0, 0));
    FuelConsumption "fuelConsumption" "Fuel Consumption" Some(phys(2, 0, 0, 0));
    Pixels "pixels" "Pixels" Some(dim(0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0));
    PixelArea "pixelArea" "Pixel Area" Some(dim(0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0));
    PixelDensity "pixelDensity" "Pixel Density" Some(dim(-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0));
    Compound "compound" "Compound Units" None;
}

/// A unit as a line onto its base: `base = value * factor + offset`. Only temperatures have an offset.
#[derive(Clone, PartialEq, Debug)]
pub struct UnitDef {
    pub symbol: String,
    pub name: String,
    pub category: Category,
    pub factor: f64,
    pub offset: f64,
    pub derived: Option<Dimension>,
    pub currency: Option<&'static CurrencyDef>,
}
pub type Unit = Arc<UnitDef>;
impl UnitDef {
    fn new(symbol: impl Into<String>, name: impl Into<String>, category: Category, factor: f64) -> Self {
        Self { symbol: symbol.into(), name: name.into(), category, factor, offset: 0.0, derived: None, currency: None }
    }
    fn compound(symbol: String, factor: f64, dimension: Dimension, currency: Option<&'static CurrencyDef>) -> Unit {
        let currency = currency.filter(|_| dimension.money() != 0.0);
        let mut unit = Self::new(symbol, tr!("Compound Units"), Category::Compound, factor);
        (unit.derived, unit.currency) = (Some(dimension), currency);
        Arc::new(unit)
    }
    pub fn dimension(&self) -> Option<Dimension> {
        self.derived.or(self.category.dimension())
    }
    pub fn fits(&self, other: &Self) -> bool {
        (self.category != Category::Compound && self.category == other.category)
            || self.dimension().is_some_and(|d| other.dimension() == Some(d))
    }
}

static BY_NAME: LazyLock<HashMap<String, Unit>> = LazyLock::new(index);
pub fn by_name(name: &str) -> Option<&'static Unit> {
    BY_NAME.get(name)
}
pub fn by_any_case(name: &str) -> Option<&'static Unit> {
    by_name(name).or_else(|| by_name(&name.to_lowercase()))
}

fn index() -> HashMap<String, Unit> {
    let mut table: HashMap<String, Unit> = HashMap::with_capacity(1500);
    let mut category = Category::Length;
    for line in include_str!("units.txt").lines() {
        let fields: Vec<&str> = line.split('|').collect();
        if let [raw] = fields[..] {
            category = Category::parse(raw).expect("a unit category");
            continue;
        }
        let mut unit = UnitDef::new(fields[0], fields[1], category, fields[2].parse().expect("a factor"));
        unit.offset = fields.get(4).map_or(0.0, |o| o.parse().expect("an offset"));
        let unit = Arc::new(unit);
        for name in fields[3].split(',') {
            table.insert(name.to_owned(), unit.clone());
        }
    }
    for (prefix, name, factor) in [
        ("p", "Pico", 1e-12),
        ("n", "Nano", 1e-9),
        ("µ", "Micro", 1e-6),
        ("m", "Milli", 1e-3),
        ("c", "Centi", 1e-2),
        ("d", "Deci", 1e-1),
        ("k", "Kilo", 1e3),
        ("M", "Mega", 1e6),
        ("G", "Giga", 1e9),
        ("T", "Tera", 1e12),
        ("P", "Peta", 1e15),
    ] {
        for key in ["m", "g", "s", "hz", "n", "j", "w", "pa"] {
            let base = table[key].clone();
            let symbol = format!("{prefix}{}", base.symbol);
            let label = format!("{name}{}", base.name.to_lowercase());
            let noun = label.to_lowercase();
            let mut aliases = vec![symbol.clone(), noun.clone(), noun.strip_suffix('s').unwrap_or(&noun).to_owned()];
            if prefix == "µ" {
                aliases.extend([format!("u{}", base.symbol), format!("μ{}", base.symbol)]);
            }
            let unit = Arc::new(UnitDef::new(symbol, label, base.category, base.factor * factor));
            for alias in aliases {
                table.entry(alias).or_insert_with(|| unit.clone());
            }
        }
    }
    for (prefix, label, factor) in [
        ("", "", 1.0),
        ("k", "Kilo", 1e3),
        ("M", "Mega", 1e6),
        ("G", "Giga", 1e9),
        ("T", "Tera", 1e12),
        ("Ki", "Kibi", 1024.0),
        ("Mi", "Mebi", 1048576.0),
        ("Gi", "Gibi", 1073741824.0),
        ("Ti", "Tebi", 1099511627776.0),
    ] {
        let mut add = |symbol: String, name: String, category, factor| {
            table.insert(symbol.clone(), Arc::new(UnitDef::new(symbol, name, category, factor)));
        };
        let bytes = if label.is_empty() { "Bytes".to_owned() } else { format!("{label}bytes") };
        add(format!("{prefix}B/s"), format!("{bytes} per Second"), Category::DataRate, factor);
        if !prefix.is_empty() {
            add(format!("{prefix}bit"), format!("{label}bits"), Category::DigitalStorage, factor / 8.0);
            add(format!("{prefix}bit/s"), format!("{label}bits per Second"), Category::DataRate, factor / 8.0);
        }
    }
    table
}

static BASE: LazyLock<Vec<(Dimension, Unit)>> = LazyLock::new(|| {
    "m kg s m2 m3 b m/s pa bps m/s2 n j w hz a v ohm as m3/s px px2 ppi farad henry siemens wb tesla mol"
        .split(' ')
        .filter_map(|n| by_name(n).and_then(|u| Some((u.category.dimension()?, u.clone()))))
        .collect()
});
pub fn base_unit(dimension: Dimension) -> Option<Unit> {
    BASE.iter().find(|(d, _)| *d == dimension).map(|(_, u)| u.clone())
}

pub fn product_unit(lhs: &Unit, rhs: &Unit) -> Option<Unit> {
    let (measure, duration) = if lhs.category == Category::Time { (rhs, lhs) } else { (lhs, rhs) };
    if duration.category != Category::Time {
        return None;
    }
    if let Some(unit) = accrued(measure) {
        return Some(unit);
    }
    if duration.factor < 60.0 {
        return None;
    }
    by_name(match measure.category {
        Category::Power => if measure.factor >= 1000.0 { "kwh" } else { "wh" },
        Category::ElectricCurrent => if measure.factor <= 0.001 { "mah" } else { "ah" },
        _ => return None,
    })
    .cloned()
}
/// A rate over time adds up in its own numerator, so `60 mph * 2 h` is miles, not metres.
fn accrued(rate: &Unit) -> Option<Unit> {
    let symbol = rate.symbol.replace('²', "2").replace('³', "3");
    let numerator = match symbol.as_str() {
        "mph" => "mi",
        "kn" => "nmi",
        s => s.split('/').find(|p| !p.is_empty())?,
    };
    if numerator == symbol {
        return None;
    }
    let unit = by_any_case(numerator)?;
    (unit.dimension()? == rate.dimension()?.adding(phys(0, 0, 1, 0), 1.0)).then(|| unit.clone())
}

pub fn convert(amount: f64, from: &UnitDef, to: &UnitDef) -> f64 {
    (amount * from.factor + from.offset - to.offset) / to.factor
}
/// `30 mpg to l/100km`, `10 km/h to min/km`. Area shares fuel's dimension, so fuel goes by name.
pub fn reciprocal(from: &UnitDef, to: &UnitDef, fuel_ratio: bool) -> bool {
    let (Some(l), Some(r)) = (from.dimension(), to.dimension()) else { return false };
    let fuel = |u: &UnitDef| matches!(u.category, Category::FuelEconomy | Category::FuelConsumption);
    if fuel(to) && (fuel(from) || fuel_ratio) {
        return l.adding(r, 1.0) == Dimension::SCALAR;
    }
    let (speed, pace) = (phys(1, 0, -1, 0), phys(-1, 0, 1, 0));
    (l == speed && r == pace) || (l == pace && r == speed)
}
pub fn reciprocal_value(amount: f64, from: &UnitDef, to: &UnitDef) -> Option<f64> {
    let base = amount * from.factor;
    let output = 1.0 / base / to.factor;
    (base != 0.0 && output.is_finite()).then_some(output)
}
/// A nautical mile is an arcminute of latitude: `4° in nmi`.
pub fn arc_value(amount: f64, from: &UnitDef, to: &UnitDef) -> Option<f64> {
    let meters_per_radian = 1852.0 * 10800.0 / std::f64::consts::PI;
    if from.category == Category::Angle && to.symbol == "nmi" {
        return Some(amount * from.factor * meters_per_radian / to.factor);
    }
    (from.symbol == "nmi" && to.category == Category::Angle)
        .then(|| amount * from.factor / meters_per_radian / to.factor)
}

pub enum Conversion {
    Value { input: f64, from: Unit, to: Unit, output: f64 },
    Mismatch { from: Unit, to: Unit },
}
/// `expr unit (to|in|->) unit`. The last position decides, so `in` can also mean inches.
pub fn parse_conversion(tokens: &[Token]) -> Option<Conversion> {
    let [value @ .., from, connector, to] = tokens else { return None };
    if !connector.is_connector() {
        return None;
    }
    let to = by_name(to.ident()?)?.clone();
    let from = by_name(from.ident()?)?.clone();
    let input = if value.is_empty() { 1.0 } else { parser::scalar(value)? };
    let output = if from.category != to.category && reciprocal(&from, &to, false) {
        reciprocal_value(input, &from, &to)?
    } else if let Some(output) = arc_value(input, &from, &to) {
        output
    } else if from.category != to.category {
        return Some(Conversion::Mismatch { from, to });
    } else {
        convert(input, &from, &to)
    };
    output.is_finite().then_some(Conversion::Value { input, from, to, output })
}
/// `day s` is one day in seconds. Same category only, so two-word searches make no card.
pub fn parse_pair(tokens: &[Token]) -> Option<Conversion> {
    let [from, to] = tokens else { return None };
    let (from, to) = (by_name(from.ident()?)?.clone(), by_name(to.ident()?)?.clone());
    let output = convert(1.0, &from, &to);
    (from.category == to.category && output.is_finite())
        .then_some(Conversion::Value { input: 1.0, from, to, output })
}
pub struct Bare {
    pub input: f64,
    pub from: Unit,
    pub to: Unit,
    pub output: f64,
    pub compound: bool,
}
/// `expr unit` alone. A spaced `k` is left out, so `5 k` stays an app search.
pub fn parse_bare(tokens: &[Token]) -> Option<Bare> {
    let [value @ .., from] = tokens else { return None };
    let name = from.ident()?;
    if value.is_empty() || name == "k" {
        return None;
    }
    let from = by_name(name)?.clone();
    let to = by_name(AUTO.iter().find(|(symbol, _)| *symbol == from.symbol)?.1)?.clone();
    let input = parser::scalar(value)?;
    let output = convert(input, &from, &to);
    let compound = from.symbol == "m";
    output.is_finite().then_some(Bare { input, from, to, output, compound })
}
/// What a unit converts to when no target is named.
#[rustfmt::skip]
const AUTO: &[(&str, &str)] = &[
    ("mm", "in"), ("cm", "in"), ("m", "ft"), ("km", "mi"), ("dm", "cm"), ("in", "cm"), ("ft", "m"), ("yd", "m"),
    ("mi", "km"), ("mg", "g"), ("g", "oz"), ("kg", "lb"), ("oz", "g"), ("lb", "kg"),
    ("°C", "f"), ("°F", "c"), ("K", "c"),
    ("ms", "s"), ("s", "ms"), ("min", "s"), ("hr", "min"), ("day", "hr"), ("week", "day"), ("mo", "day"),
    ("yr", "day"), ("workdays", "hr"),
    ("mm²", "in2"), ("cm²", "in2"), ("m²", "ft2"), ("km²", "mi2"), ("in²", "cm2"), ("ft²", "m2"), ("yd²", "m2"),
    ("mi²", "km2"), ("acre", "m2"), ("ha", "acre"), ("dm²", "cm2"),
    ("mL", "floz"), ("L", "gal"), ("cup", "ml"), ("tbsp", "ml"), ("tsp", "ml"), ("gal", "l"), ("qt", "l"),
    ("pt", "ml"), ("fl oz", "ml"), ("cL", "ml"), ("dL", "ml"),
    ("mm³", "ml"), ("cm³", "ml"), ("dm³", "l"), ("m³", "l"), ("in³", "ml"), ("ft³", "l"), ("yd³", "l"),
    ("L/s", "l/min"), ("L/min", "l/h"), ("L/h", "l/min"), ("m³/s", "l/s"), ("m³/h", "l/min"), ("gal/min", "l/min"),
    ("mpg", "km/l"), ("km/L", "mpg"),
    ("bit", "b"), ("B", "bit"), ("kB", "kib"), ("MB", "mib"), ("GB", "gib"), ("TB", "tib"), ("PB", "tb"),
    ("KiB", "kb"), ("MiB", "mb"), ("GiB", "gb"), ("TiB", "tb"),
    ("deg", "rad"), ("rad", "deg"), ("grad", "deg"), ("turn", "deg"), ("arcmin", "deg"), ("arcsec", "deg"),
    ("km/h", "mph"), ("mph", "kmh"), ("m/s", "kmh"), ("kn", "kmh"), ("ft/s", "mph"),
    ("bar", "psi"), ("psi", "bar"), ("atm", "psi"), ("mbar", "psi"), ("kPa", "psi"), ("hPa", "psi"),
    ("mmHg", "psi"), ("Torr", "psi"),
    ("Mbps", "kbps"), ("Gbps", "mbps"), ("Kbps", "bps"), ("bps", "kbps"), ("Tbps", "gbps"),
    ("Bps", "bps"), ("kBps", "kbps"), ("MBps", "mbps"), ("GBps", "gbps"), ("TBps", "tbps"),
    ("Wh", "kwh"), ("mWh", "wh"), ("kWh", "wh"), ("MWh", "kwh"), ("W", "kw"), ("mW", "w"), ("kW", "w"), ("MW", "kw"),
    ("A", "ma"), ("mA", "a"), ("µA", "ma"), ("MA", "a"), ("V", "mv"), ("mV", "v"), ("kV", "v"), ("MV", "kv"),
    ("Ω", "kohm"), ("mΩ", "ohm"), ("kΩ", "ohm"), ("MΩ", "kohm"),
    ("As", "ah"), ("Ah", "mah"), ("mAh", "ah"), ("MAh", "ah"),
    ("px", "rem"), ("rem", "px"), ("em", "px"),
    ("ppi", "px/cm"), ("px/cm", "ppi"), ("px/mm", "ppi"), ("px/m", "ppi"),
];

// Expressions of units: `kg * m / s^2`.

pub fn named(name: &str) -> Option<Unit> {
    if let Some(unit) = by_name(name) {
        return Some(unit.clone());
    }
    let money = currency::by_name(name)?;
    let mut unit = UnitDef::new(&money.code, &money.name, Category::Compound, 1.0);
    (unit.derived, unit.currency) = (Some(Dimension::MONEY), Some(money));
    Some(Arc::new(unit))
}
pub fn parse(tokens: &[Token]) -> Option<Unit> {
    prefix(tokens, 0).filter(|(_, end)| *end == tokens.len()).map(|(u, _)| u)
}
pub fn prefix(tokens: &[Token], at: usize) -> Option<(Unit, usize)> {
    let (mut left, mut at) = factor(tokens, at)?;
    while let Some(Token::Op(op @ (Op::Multiply | Op::Divide))) = tokens.get(at) {
        let Some((right, end)) = factor(tokens, at + 1) else { break };
        let Some(joined) = combine(&left, &right, *op == Op::Divide) else { break };
        (left, at) = (joined, end);
    }
    Some((left, at))
}
pub fn factor(tokens: &[Token], at: usize) -> Option<(Unit, usize)> {
    let (unit, mut at) = match tokens.get(at)? {
        Token::Ident(name) => (named(name)?, at + 1),
        Token::Op(Op::Open) => {
            let (unit, end) = prefix(tokens, at + 1)?;
            (tokens.get(end) == Some(&Token::Op(Op::Close))).then_some((unit, end + 1))?
        }
        _ => return None,
    };
    if tokens.get(at) != Some(&Token::Op(Op::Power)) {
        return Some((unit, at));
    }
    at += 1;
    let negative = tokens.get(at) == Some(&Token::Op(Op::Subtract));
    at += usize::from(negative);
    let Some(Token::Number(n)) = tokens.get(at).filter(|t| t.number().is_some_and(|n| n <= 16.0)) else { return None };
    Some((power(&unit, if negative { -n } else { *n })?, at + 1))
}
pub fn combine(left: &Unit, right: &Unit, dividing: bool) -> Option<Unit> {
    if left.currency.is_some() && right.currency.is_some() && left.currency != right.currency {
        return None;
    }
    let dimension = left.dimension()?.adding(right.dimension()?, if dividing { -1.0 } else { 1.0 });
    let factor = if dividing { left.factor / right.factor } else { left.factor * right.factor };
    if dimension.money().abs() > 1.0 || !factor.is_finite() || factor <= 0.0 {
        return None;
    }
    let symbol = if dividing { wrapped(&right.symbol) } else { right.symbol.clone() };
    let symbol = format!("{}{}{symbol}", left.symbol, if dividing { "/" } else { "·" });
    Some(UnitDef::compound(symbol, factor, dimension, left.currency.or(right.currency)))
}
fn wrapped(symbol: &str) -> String {
    if symbol.contains(['/', '·']) { format!("({symbol})") } else { symbol.to_owned() }
}
pub fn power(unit: &Unit, exponent: f64) -> Option<Unit> {
    let raised = unit.dimension()?.raised(exponent);
    let factor = unit.factor.powf(exponent);
    if raised.money().abs() > 1.0 || raised.money().fract() != 0.0 || !factor.is_finite() || factor <= 0.0 {
        return None;
    }
    let suffix = match exponent {
        2.0 => "²".to_owned(),
        3.0 => "³".to_owned(),
        e => format!("^{}", format::copy_text(e)),
    };
    Some(UnitDef::compound(wrapped(&unit.symbol) + &suffix, factor, raised, unit.currency))
}

// Two units of one kind, the larger one whole: `1.75 m to feet and inches`.

pub fn mixed_pair(target: &str) -> Option<(Unit, Unit)> {
    let names: Vec<&str> = target.split(' ').filter(|n| !n.is_empty() && *n != "and" && *n != "&").collect();
    let [first, second] = names[..] else { return None };
    let (first, second) = (by_any_case(first)?.clone(), by_any_case(second)?.clone());
    let plain = !matches!(first.category, Category::Temperature | Category::Compound);
    if first.category != second.category || first.factor == second.factor || !plain {
        return None;
    }
    Some(if first.factor > second.factor { (first, second) } else { (second, first) })
}
/// Durations keep whole smaller units, as a timespan does; anything else keeps its fraction.
pub fn mixed_text(amount: f64, from: &Unit, (larger, smaller): &(Unit, Unit)) -> Option<String> {
    let ratio = larger.factor / smaller.factor;
    let mut total = amount.abs() * from.factor / smaller.factor;
    if !total.is_finite() {
        return None;
    }
    if from.category == Category::Time {
        total = total.round();
    }
    let mut whole = (total / ratio).floor();
    let mut rest = total - whole * ratio;
    if rest < ratio * 1e-10 {
        rest = 0.0;
    }
    // Rounding for display can fill the larger unit: 11.9999999999 in is a foot.
    if format::copy_text(rest).parse::<f64>().is_ok_and(|shown| shown >= ratio) {
        (whole, rest) = (whole + 1.0, 0.0);
    }
    let mut parts = vec![];
    if whole > 0.0 {
        parts.push(format!("{} {}", format::display(whole), larger.symbol));
    }
    if rest > 0.0 || parts.is_empty() {
        parts.push(format!("{} {}", format::display(rest), smaller.symbol));
    }
    Some(format!("{}{}", if amount < 0.0 { "-" } else { "" }, parts.join(" ")))
}
