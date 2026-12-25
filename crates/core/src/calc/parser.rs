use super::currency::{self, Converter, CurrencyRef, Rates};
use super::math;
use super::quantity;
use super::token::{Op, Token};
use super::units::{self, Category, Dimension, Unit};
use super::{tokenizer, Payload};

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Scalar,
    Unit(Unit),
    Currency(CurrencyRef),
}
#[derive(Clone, PartialEq, Debug)]
pub struct Value {
    pub amount: f64,
    pub kind: Kind,
    pub percent: bool,
    pub boolean: bool,
    /// `24.5 l / 350 km` has the dimension of an area, so only the division knows it was fuel.
    pub fuel_ratio: bool,
}
impl Value {
    pub fn new(amount: f64, kind: Kind) -> Self {
        Self { amount, kind, percent: false, boolean: false, fuel_ratio: false }
    }
    pub fn scalar(amount: f64) -> Self {
        Self::new(amount, Kind::Scalar)
    }
    pub fn effective(&self) -> f64 {
        if self.percent { self.amount / 100.0 } else { self.amount }
    }
    pub fn is_scalar(&self) -> bool {
        self.kind == Kind::Scalar
    }
    pub fn unit(&self) -> Option<&Unit> {
        if let Kind::Unit(u) = &self.kind { Some(u) } else { None }
    }
    pub fn payload(&self) -> Payload {
        match &self.kind {
            Kind::Scalar => Payload::number(self.effective()),
            Kind::Unit(unit) => Payload::measurement(self.amount, unit),
            Kind::Currency(c) => Payload::money(self.amount, &c.code),
        }
    }
}
pub fn scalar(tokens: &[Token]) -> Option<f64> {
    value(tokens).filter(Value::is_scalar).map(|v| v.effective())
}
/// A phrase's operand with its unit or currency. No exchange rates here, so nothing converts.
pub fn value(tokens: &[Token]) -> Option<Value> {
    Parser::new(tokens, Rates::NONE).parse().filter(|v| !v.boolean)
}

const UNARY: i32 = 25;
const COMPOSITE: i32 = 40;
/// Between `+` and `*`: `2 * 500 usd in eur` converts the product, `5 ft 3 in in cm` the height.
const CONVERSION: i32 = 15;

pub struct Parser<'a> {
    pub tokens: &'a [Token],
    pub currency: Converter<'a>,
    position: usize,
    pub operations: usize,
    pub dimensions: usize,
    pub issue: Option<String>,
}
struct Binary {
    op: Op,
    power: i32,
    right: i32,
    consumes: bool,
}
impl<'a> Parser<'a> {
    pub fn new(tokens: &'a [Token], rates: &'a Rates) -> Self {
        Self { tokens, currency: Converter::new(rates), position: 0, operations: 0, dimensions: 0, issue: None }
    }
    fn at(&self, ahead: usize) -> Option<&'a Token> {
        self.tokens.get(self.position + ahead)
    }
    fn word(&self, ahead: usize) -> Option<&'a str> {
        self.at(ahead)?.ident()
    }
    fn number(&self, ahead: usize) -> Option<f64> {
        self.at(ahead)?.number()
    }
    pub fn parse(&mut self) -> Option<Value> {
        let value = self.expression(0)?;
        if self.position != self.tokens.len() || !value.effective().is_finite() {
            return None;
        }
        if let Some(unit) = value.unit().filter(|u| u.category == Category::Compound) {
            let dimension = unit.dimension()?;
            if dimension == Dimension::SCALAR || dimension == Dimension::MONEY {
                if let Some(simple) = derived(value.effective() * unit.factor, dimension, Some(unit.clone())) {
                    self.operations += 1;
                    return Some(simple);
                }
            }
        }
        Some(value)
    }
    fn expression(&mut self, minimum: i32) -> Option<Value> {
        let mut left = self.operand().filter(|v| v.effective().is_finite())?;
        loop {
            if CONVERSION >= minimum {
                if let Some((name, end)) = self.peek_conversion() {
                    self.position = end;
                    self.operations += 1;
                    left = self.converted(&left, &name)?;
                    continue;
                }
            }
            let Some(binary) = self.peek_binary(&left).filter(|b| b.power >= minimum) else { return Some(left) };
            self.position += usize::from(binary.consumes);
            self.operations += 1;
            let right = self.expression(binary.right)?;
            left = self.apply(binary.op, &left, &right, !binary.consumes).filter(|v| v.effective().is_finite())?;
        }
    }
    /// A target that ends its scope stays trailing, so `10kg + 500g to lb` converts the whole sum.
    fn peek_conversion(&self) -> Option<(String, usize)> {
        self.at(0).filter(|t| t.is_connector())?;
        let (name, end) = quantity::conversion_prefix(self.tokens, self.position + 1)?;
        let Some(Token::Op(next)) = self.tokens.get(end) else { return None };
        next.binding_power().map(|_| (name, end))
    }
    fn peek_binary(&self, left: &Value) -> Option<Binary> {
        let token = self.at(0)?;
        if let Token::Op(op) = token {
            if let Some(power) = op.binding_power() {
                return Some(Binary { op: *op, power, right: power + i32::from(*op != Op::Power), consumes: true });
            }
            if *op == Op::Open {
                return Some(Binary { op: Op::Multiply, power: 20, right: 21, consumes: false });
            }
        }
        if let Some(name) = token.ident() {
            let word = match name {
                "mod" => Some((Op::Percent, 20, 21)),
                "power" => Some((Op::Power, 30, 30)),
                "xor" => Some((Op::BitXor, 6, 7)),
                "of" => Some((Op::Multiply, 20, 21)),
                _ => None,
            };
            if let Some((op, power, right)) = word {
                return Some(Binary { op, power, right, consumes: true });
            }
            let spoken_root = matches!(name, "square" | "cube") && self.word(1) == Some("root");
            if math::constant(name).is_some() || math::is_function(name) || spoken_root {
                return Some(Binary { op: Op::Multiply, power: 20, right: 21, consumes: false });
            }
        }
        (!left.is_scalar() && self.starts_quantity(token))
            .then_some(Binary { op: Op::Add, power: COMPOSITE, right: COMPOSITE + 1, consumes: false })
    }
    fn starts_quantity(&self, token: &Token) -> bool {
        match token {
            Token::Number(_) | Token::Compact(_) | Token::Int(..) => true,
            Token::Ident(name) => {
                units::by_name(name).is_none() && currency::by_name(name).is_some() && self.number(1).is_some()
            }
            _ => false,
        }
    }
    fn apply(&mut self, op: Op, left: &Value, right: &Value, implicit: bool) -> Option<Value> {
        if left.boolean || right.boolean {
            return None;
        }
        let scalars = left.is_scalar() && right.is_scalar();
        match op {
            Op::Equal | Op::NotEqual | Op::Less | Op::Greater | Op::LessEqual | Op::GreaterEqual => {
                let l = left.effective();
                let r = self.comparable(right, left).filter(|v| v.is_finite())?;
                let holds = match op {
                    Op::Equal => l == r,
                    Op::NotEqual => l != r,
                    Op::Less => l < r,
                    Op::Greater => l > r,
                    Op::LessEqual => l <= r,
                    _ => l >= r,
                };
                Some(Value { boolean: true, ..Value::scalar(f64::from(u8::from(holds))) })
            }
            Op::Percent => scalars.then(|| Value::scalar(left.effective() % right.effective())),
            Op::BitAnd | Op::BitOr | Op::BitXor | Op::ShiftLeft | Op::ShiftRight => {
                scalars.then(|| math::bitwise(op, left.effective(), right.effective())).flatten().map(Value::scalar)
            }
            Op::Add | Op::Subtract => self.add(op == Op::Add, left, right, implicit),
            Op::Multiply => self.multiply(left, right),
            Op::Divide => self.divide(left, right),
            Op::Power => right.is_scalar().then(|| power(left, right.effective())).flatten(),
            _ => None,
        }
    }
    fn add(&mut self, plus: bool, left: &Value, right: &Value, implicit: bool) -> Option<Value> {
        let sign = if plus { 1.0 } else { -1.0 };
        if right.percent {
            return Some(Value::new(left.effective() * (1.0 + sign * right.amount / 100.0), left.kind.clone()));
        }
        let mut clash = |a: String, b: String| {
            self.issue = Some(if plus { tr!("Cannot add %@ and %@.", a, b) } else { tr!("Cannot subtract %@ and %@.", a, b) });
            None
        };
        match (&left.kind, &right.kind) {
            (Kind::Scalar, Kind::Scalar) => Some(Value::scalar(left.effective() + sign * right.effective())),
            (Kind::Unit(l), Kind::Unit(r)) => {
                if !l.fits(r) {
                    return clash(l.category.name(), r.category.name());
                }
                if l.category == Category::Temperature && l.symbol != r.symbol {
                    return self.fail(tr!("Cannot combine temperatures with different units."));
                }
                // `5 feet 3 inches` answers in its leading unit, `+` and `-` in the last.
                if implicit {
                    let converted = self.measured(right.amount, r, l)?;
                    return Some(Value::new(left.amount + sign * converted, left.kind.clone()));
                }
                let converted = self.measured(left.amount, l, r)?;
                Some(Value::new(converted + sign * right.amount, right.kind.clone()))
            }
            (Kind::Currency(l), Kind::Currency(r)) => {
                if implicit {
                    let converted = self.currency.convert(right.amount, r, l)?;
                    return Some(Value::new(left.amount + sign * converted, left.kind.clone()));
                }
                let converted = self.currency.convert(left.amount, l, r)?;
                Some(Value::new(converted + sign * right.amount, right.kind.clone()))
            }
            (Kind::Unit(l), Kind::Currency(_)) => clash(l.category.name(), currency::category_name()),
            (Kind::Currency(_), Kind::Unit(r)) => clash(currency::category_name(), r.category.name()),
            // A bare number takes the unit beside it. Side by side it is a half-typed unit, so nothing is said.
            _ if implicit => None,
            (_, Kind::Scalar) => Some(Value::new(left.amount + sign * right.effective(), left.kind.clone())),
            (Kind::Scalar, _) => Some(Value::new(left.effective() + sign * right.amount, right.kind.clone())),
        }
    }
    fn multiply(&mut self, left: &Value, right: &Value) -> Option<Value> {
        let product = left.effective() * right.effective();
        match (&left.kind, &right.kind) {
            (Kind::Scalar, _) => Some(Value::new(product, right.kind.clone())),
            (_, Kind::Scalar) => Some(Value::new(product, left.kind.clone())),
            (Kind::Currency(_), Kind::Currency(_)) => self.fail_product(),
            _ => self.combine(left, right, false),
        }
    }
    fn fail_product(&mut self) -> Option<Value> {
        self.fail(tr!("Multiplication of these unit values is not supported."))
    }
    fn divide(&mut self, left: &Value, right: &Value) -> Option<Value> {
        if right.effective() == 0.0 {
            return None;
        }
        let quotient = |a: f64, b: f64, kind| Some(a / b).filter(|v| v.is_finite()).map(|v| Value::new(v, kind));
        match (&left.kind, &right.kind) {
            (_, Kind::Scalar) => quotient(left.effective(), right.effective(), left.kind.clone()),
            (Kind::Scalar, _) => {
                let unit = as_unit(&right.kind)?;
                let inverted = units::power(&unit, -1.0)?;
                let dimension = inverted.dimension()?;
                let amount = left.effective() / (right.effective() * unit.factor);
                derived(amount, dimension, units::base_unit(dimension).or(Some(inverted)))
            }
            (Kind::Unit(l), Kind::Unit(r)) => {
                if !l.fits(r) || l.currency.is_some() || r.currency.is_some() {
                    use Category::{Length, Volume};
                    let fuel = matches!((l.category, r.category), (Volume, Length) | (Length, Volume));
                    return self.combine(left, right, true).map(|v| Value { fuel_ratio: fuel, ..v });
                }
                if l.category == Category::Temperature {
                    return self.fail(tr!("Division of temperature values is not supported."));
                }
                quotient(left.amount * l.factor, right.amount * r.factor, Kind::Scalar)
            }
            (Kind::Currency(l), Kind::Currency(r)) => {
                let denominator = self.currency.convert(right.amount, r, l)?;
                quotient(left.amount, denominator, Kind::Scalar)
            }
            _ => self.combine(left, right, true),
        }
    }
    fn combine(&mut self, left: &Value, right: &Value, dividing: bool) -> Option<Value> {
        let (l, mut r) = (as_unit(&left.kind)?, as_unit(&right.kind)?);
        let joined = |amount: f64, r: &Unit| {
            let (a, b) = (left.effective() * l.factor, amount * r.factor);
            if dividing { a / b } else { left.effective() * l.factor * amount * r.factor }
        };
        let preferred = |r: &Unit| if dividing { None } else { units::product_unit(&l, r) };
        if l.currency.is_none() && r.currency.is_none() {
            if let (Some(a), Some(b)) = (l.dimension(), r.dimension()) {
                let dimension = a.adding(b, if dividing { -1.0 } else { 1.0 });
                let unit = preferred(&r).or_else(|| units::base_unit(dimension));
                if dimension == Dimension::SCALAR || unit.is_some() {
                    return derived(joined(right.effective(), &r), dimension, unit);
                }
            }
        }
        let mut amount = right.effective();
        if let (Some(source), Some(target)) = (r.currency, l.currency) {
            if source != target {
                let factor = self.currency.convert(1.0, source, target)?;
                amount *= factor.powf(r.dimension()?.money());
                let mut priced = (*r).clone();
                priced.symbol = priced.symbol.replace(&source.code, &target.code);
                priced.offset = 0.0;
                priced.derived = r.dimension();
                priced.currency = Some(target);
                r = Unit::new(priced);
            }
        }
        let Some(combined) = units::combine(&l, &r, dividing) else { return self.fail_product() };
        let dimension = combined.dimension()?;
        let unit = preferred(&r).or_else(|| units::base_unit(dimension)).unwrap_or(combined);
        derived(joined(amount, &r), dimension, Some(unit))
    }
    fn operand(&mut self) -> Option<Value> {
        let mut value = self.prefix()?;
        loop {
            match self.at(0) {
                Some(Token::Ident(name)) => {
                    if !value.is_scalar() || value.percent || value.boolean {
                        return Some(value);
                    }
                    let Some(kind) = kind_named(name) else { return Some(value) };
                    value.kind = kind;
                    self.dimensions += 1;
                    self.position += 1;
                }
                Some(Token::Op(op @ (Op::Multiply | Op::Divide))) => {
                    let Some(unit) = self.word(1).and_then(|_| as_unit(&value.kind)) else { return Some(value) };
                    let next = units::factor(self.tokens, self.position + 1)
                        .filter(|(_, end)| self.tokens.get(*end).is_none_or(|t| t.number().is_none()));
                    let Some((next, end)) = next else { return Some(value) };
                    let Some(combined) = units::combine(&unit, &next, *op == Op::Divide) else { return Some(value) };
                    value.kind = Kind::Unit(combined);
                    self.dimensions += 1;
                    self.position = end;
                }
                Some(Token::Op(op @ (Op::Percent | Op::Factorial))) => {
                    if !value.is_scalar() || value.percent || value.boolean {
                        return None;
                    }
                    if *op == Op::Percent {
                        value.percent = true;
                    } else {
                        value.amount = math::factorial(value.amount)?;
                    }
                    self.position += 1;
                }
                _ => return Some(value),
            }
        }
    }
    fn unary(&mut self) -> Option<Value> {
        self.position += 1;
        self.expression(UNARY).filter(|v| !v.boolean)
    }
    fn prefix(&mut self) -> Option<Value> {
        match self.at(0)? {
            Token::Number(v) | Token::Compact(v) => {
                self.position += 1;
                Some(Value::scalar(*v))
            }
            Token::Int(v, _) => {
                self.position += 1;
                Some(Value::scalar(*v as f64))
            }
            Token::Op(Op::BitNot) => {
                let value = self.unary().filter(Value::is_scalar)?;
                math::bitwise(Op::BitNot, value.effective(), 0.0).map(Value::scalar)
            }
            Token::Op(Op::Subtract) => self.unary().map(|v| Value::new(-v.effective(), v.kind)),
            Token::Op(Op::Add) => self.unary(),
            Token::Op(Op::Open) => {
                let close = self.closing()?;
                self.position += 1;
                let value = self.scope(close)?;
                self.position = close + 1;
                Some(value)
            }
            Token::Ident(name) => self.named(name),
            _ => None,
        }
    }
    fn plain_operand(&mut self) -> Option<Value> {
        self.operand().filter(|v| !v.boolean)
    }
    fn named(&mut self, name: &str) -> Option<Value> {
        if matches!(name, "square" | "cube") && self.word(1) == Some("root") {
            self.position += 2;
            self.position += usize::from(self.word(0) == Some("of"));
            let value = self.plain_operand()?;
            self.operations += 1;
            return root(&value, if name == "square" { 2.0 } else { 3.0 });
        }
        if let ("root", Some(degree), Some("of")) = (name, self.number(1), self.word(2)) {
            self.position += 3;
            if degree < 2.0 || degree.fract() != 0.0 {
                return None;
            }
            let value = self.plain_operand()?;
            self.operations += 1;
            return root(&value, degree);
        }
        if let Some(constant) = math::constant(name) {
            self.position += 1;
            return Some(Value::scalar(constant));
        }
        if math::takes_many(name) && self.at(1) == Some(&Token::Op(Op::Open)) {
            return self.function(name);
        }
        if let Some(function) = math::function(name) {
            self.position += 1;
            let argument = self.plain_operand()?;
            self.operations += 1;
            if name == "log" && self.word(0) == Some("base") {
                self.position += 1;
                let base = self.plain_operand().filter(|b| b.is_scalar() && argument.is_scalar())?;
                let result = math::evaluate("log", &[argument.effective(), base.effective()])?;
                return derived(result, Dimension::SCALAR, None);
            }
            if argument.is_scalar() {
                return derived(function(argument.effective()), Dimension::SCALAR, None);
            }
            if let Some(unit) = argument.unit().filter(|u| u.category == Category::Angle) {
                if matches!(name, "sin" | "cos" | "tan" | "cot" | "sec" | "csc") {
                    return derived(function(argument.amount * unit.factor), Dimension::SCALAR, None);
                }
            }
            return match name {
                "sqrt" => power(&argument, 0.5),
                "cbrt" => root(&argument, 3.0),
                "abs" | "floor" | "ceil" | "round" | "trunc" => {
                    Some(Value::new(function(argument.amount), argument.kind))
                }
                _ => None,
            };
        }
        let unit = units::by_name(name);
        // `100 / s` is a hundred over one second; only here, so `m s` keeps meaning a pair of units.
        if let Some(unit) = unit.filter(|_| self.position > 0 && self.tokens[self.position - 1] == Token::Op(Op::Divide)) {
            self.position += 1;
            self.dimensions += 1;
            return Some(Value::new(1.0, Kind::Unit(unit.clone())));
        }
        if unit.is_some() {
            return None;
        }
        let (money, amount) = (currency::by_name(name)?, self.number(1)?);
        self.position += 2;
        self.dimensions += 1;
        Some(Value::new(amount, Kind::Currency(money)))
    }
    /// The value's amount in the reference's unit.
    fn comparable(&mut self, value: &Value, reference: &Value) -> Option<f64> {
        if value.boolean || reference.boolean {
            return None;
        }
        match (&reference.kind, &value.kind) {
            (Kind::Scalar, Kind::Scalar) => return Some(value.effective()),
            (Kind::Unit(to), Kind::Unit(from)) if to.fits(from) => return self.measured(value.effective(), from, to),
            (Kind::Currency(to), Kind::Currency(from)) => return self.currency.convert(value.effective(), from, to),
            _ => {}
        }
        self.issue = Some(tr!("Cannot compare values with different dimensions."));
        None
    }
    fn function(&mut self, name: &str) -> Option<Value> {
        self.position += 2;
        let mut values = vec![];
        loop {
            let end = self.argument_end()?;
            values.push(self.scope(end).filter(|v| !v.boolean)?);
            self.position = end + 1;
            if self.tokens[end] == Token::Op(Op::Close) {
                break;
            }
        }
        self.operations += 1;
        let keeps = math::keeps_unit(name);
        let mut amounts = vec![];
        for (i, value) in values.iter().enumerate() {
            amounts.push(if keeps && !(name == "round" && i == 1) {
                self.comparable(value, &values[0])?
            } else {
                value.is_scalar().then(|| value.effective())?
            });
        }
        let result = math::evaluate(name, &amounts)?;
        Some(Value::new(result, if keeps { values[0].kind.clone() } else { Kind::Scalar }))
    }
    /// A group or an argument converts on its own, so `(20 sgd to usd) * 30` converts first.
    fn scope(&mut self, end: usize) -> Option<Value> {
        let target = quantity::conversion_target(self.tokens, self.position, end);
        let value = self.scoped(target.as_ref().map_or(end, |t| t.0))?;
        self.position = end;
        let Some((_, name)) = target else { return Some(value) };
        self.operations += 1;
        self.converted(&value, &name)
    }
    /// A lone unit or currency means one of it, as in `eur to usd`.
    fn scoped(&mut self, end: usize) -> Option<Value> {
        if self.position < end && self.word(0).is_some() {
            let run = &self.tokens[self.position..end];
            let kind = match run {
                [Token::Ident(name)] => kind_named(name),
                _ => None,
            };
            if let Some(kind) = kind.or_else(|| units::parse(run).map(Kind::Unit)) {
                self.position = end;
                self.dimensions += 1;
                return Some(Value::new(1.0, kind));
            }
        }
        self.expression(0).filter(|_| self.position == end)
    }
    fn argument_end(&self) -> Option<usize> {
        let mut depth = 0;
        for (i, token) in self.tokens.iter().enumerate().skip(self.position) {
            match token {
                Token::Op(Op::Open) => depth += 1,
                Token::Op(Op::Close) if depth == 0 => return Some(i),
                Token::Op(Op::Close) => depth -= 1,
                Token::Comma if depth == 0 => return Some(i),
                _ => {}
            }
        }
        None
    }
    fn closing(&self) -> Option<usize> {
        let mut depth = 0;
        for (i, token) in self.tokens.iter().enumerate().skip(self.position) {
            match token {
                Token::Op(Op::Open) => depth += 1,
                Token::Op(Op::Close) => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        None
    }
    pub fn converted(&mut self, value: &Value, target: &str) -> Option<Value> {
        match &value.kind {
            Kind::Scalar => None,
            Kind::Unit(from) => {
                if let Some(to) = units::by_name(target).cloned().or_else(|| compound_target(target)) {
                    let amount = value.effective();
                    let output = if from.fits(&to) {
                        self.measured(amount, from, &to)?
                    } else if units::reciprocal(from, &to, value.fuel_ratio) {
                        units::reciprocal_value(amount, from, &to)?
                    } else if let Some(output) = units::arc_value(amount, from, &to) {
                        output
                    } else {
                        return self.fail(tr!("Cannot convert %@ to %@.", from.category.name(), to.category.name()));
                    };
                    return output.is_finite().then(|| Value::new(output, Kind::Unit(to)));
                }
                currency::by_name(target)?;
                self.fail(tr!("Cannot convert %@ to %@.", from.category.name(), currency::category_name()))
            }
            Kind::Currency(from) => {
                if let Some(to) = currency::by_name(target) {
                    return self.currency.convert(value.amount, from, to).map(|v| Value::new(v, Kind::Currency(to)));
                }
                let to = units::by_name(target)?;
                self.fail(tr!("Cannot convert %@ to %@.", currency::category_name(), to.category.name()))
            }
        }
    }
    fn measured(&mut self, mut amount: f64, from: &Unit, to: &Unit) -> Option<f64> {
        if let (Some(source), Some(target)) = (from.currency, to.currency) {
            if source != target {
                amount *= self.currency.convert(1.0, source, target)?.powf(from.dimension()?.money());
            }
        }
        Some(units::convert(amount, from, to))
    }
    fn fail(&mut self, message: String) -> Option<Value> {
        self.issue = Some(message);
        None
    }
}
fn compound_target(name: &str) -> Option<Unit> {
    if !name.contains(' ') {
        return None;
    }
    units::parse(&tokenizer::tokenize(name)?)
}
fn kind_named(name: &str) -> Option<Kind> {
    units::by_name(name).map(|u| Kind::Unit(u.clone())).or_else(|| currency::by_name(name).map(Kind::Currency))
}
fn as_unit(kind: &Kind) -> Option<Unit> {
    match kind {
        Kind::Unit(unit) => Some(unit.clone()),
        Kind::Currency(c) => currency::as_unit(c),
        Kind::Scalar => None,
    }
}
fn derived(amount: f64, dimension: Dimension, unit: Option<Unit>) -> Option<Value> {
    if !amount.is_finite() {
        return None;
    }
    if dimension == Dimension::SCALAR {
        return Some(Value::scalar(amount));
    }
    let unit = unit.or_else(|| units::base_unit(dimension))?;
    if let Some(money) = unit.currency.filter(|_| dimension == Dimension::MONEY) {
        return Some(Value::new(amount, Kind::Currency(money)));
    }
    Some(amount / unit.factor).filter(|v| v.is_finite()).map(|v| Value::new(v, Kind::Unit(unit)))
}
/// Odd roots keep the sign, so `cube root of -8m3` is `-2 m`.
fn root(value: &Value, degree: f64) -> Option<Value> {
    if degree % 2.0 != 1.0 || value.effective() >= 0.0 {
        return power(value, 1.0 / degree);
    }
    let mut result = power(&Value { amount: -value.amount, ..value.clone() }, 1.0 / degree)?;
    result.amount = -result.amount;
    Some(result)
}
fn power(value: &Value, exponent: f64) -> Option<Value> {
    match &value.kind {
        Kind::Scalar => derived(value.effective().powf(exponent), Dimension::SCALAR, None),
        Kind::Unit(unit) => {
            let raised = unit.dimension()?.raised(exponent);
            let named = units::base_unit(raised).or_else(|| units::power(unit, exponent));
            derived((value.amount * unit.factor).powf(exponent), raised, named)
        }
        Kind::Currency(_) => None,
    }
}
