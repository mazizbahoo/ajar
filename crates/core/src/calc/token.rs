use super::units;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    Binary = 2,
    Octal = 8,
    Decimal = 10,
    Hexadecimal = 16,
}
impl Base {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "bin" | "binary" => Self::Binary,
            "oct" | "octal" => Self::Octal,
            "dec" | "decimal" => Self::Decimal,
            "hex" | "hexadecimal" => Self::Hexadecimal,
            _ => return None,
        })
    }
    pub fn from_radix(radix: u32) -> Option<Self> {
        [Self::Binary, Self::Octal, Self::Decimal, Self::Hexadecimal].into_iter().find(|b| *b as u32 == radix)
    }
    pub fn name(self) -> String {
        match self {
            Self::Binary => tr!("Binary"),
            Self::Octal => tr!("Octal"),
            Self::Decimal => tr!("Decimal"),
            Self::Hexadecimal => tr!("Hexadecimal"),
        }
    }
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Binary => "0b",
            Self::Octal => "0o",
            Self::Decimal => "",
            Self::Hexadecimal => "0x",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Factorial,
    Percent,
    Open,
    Close,
    BitAnd,
    BitOr,
    BitNot,
    BitXor,
    ShiftLeft,
    ShiftRight,
    Equal,
    NotEqual,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
}
impl Op {
    pub fn binding_power(self) -> Option<i32> {
        use self::Op::*;
        Some(match self {
            Equal | NotEqual | Less | Greater | LessEqual | GreaterEqual => 2,
            BitOr => 5,
            BitXor => 6,
            BitAnd => 7,
            ShiftLeft | ShiftRight => 8,
            Add | Subtract => 10,
            Multiply | Divide => 20,
            Power => 30,
            _ => return None,
        })
    }
    pub fn text(self) -> &'static str {
        use self::Op::*;
        match self {
            Add => "+",
            Subtract => "-",
            Multiply => "*",
            Divide => "/",
            Power => "^",
            Factorial => "!",
            Percent => "%",
            Open => "(",
            Close => ")",
            BitAnd => "&",
            BitOr => "|",
            BitNot => "~",
            BitXor => "xor",
            ShiftLeft => "<<",
            ShiftRight => ">>",
            Equal => "==",
            NotEqual => "≠",
            Less => "<",
            Greater => ">",
            LessEqual => "≤",
            GreaterEqual => "≥",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Token {
    Number(f64),
    /// Shorthand (`10k`, `1e5`, `2 million`), kept apart so a lone one still earns a card.
    Compact(f64),
    /// An integer with a radix prefix, kept exact for base conversion.
    Int(u64, Base),
    Ident(String),
    Op(Op),
    Arrow,
    Comma,
}
use Token::*;

impl Token {
    pub fn ident(&self) -> Option<&str> {
        if let Ident(name) = self { Some(name) } else { None }
    }
    pub fn is(&self, word: &str) -> bool {
        self.ident() == Some(word)
    }
    pub fn is_any(&self, words: &[&str]) -> bool {
        self.ident().is_some_and(|w| words.contains(&w))
    }
    pub fn number(&self) -> Option<f64> {
        if let Number(v) | Compact(v) = self { Some(*v) } else { None }
    }
    pub fn is_connector(&self) -> bool {
        *self == Arrow || self.is_any(&["to", "in", "as"])
    }
    fn matches(&self, word: &str) -> bool {
        match self {
            Ident(name) => name == word,
            Op(op) => op.text() == word,
            Arrow => word == "->",
            Comma => word == ",",
            _ => false,
        }
    }
}
pub fn id(word: &str) -> Token {
    Ident(word.to_owned())
}

/// The runs a pattern's `_` leaves open, unless the whole query does not match: `_ is what in _`.
pub fn operands<'a>(tokens: &'a [Token], pattern: &str) -> Option<Vec<&'a [Token]>> {
    let parts: Vec<&str> = pattern.split(' ').collect();
    let (mut open, mut cursor) = (Vec::new(), 0);
    for (i, part) in parts.iter().enumerate() {
        if *part != "_" {
            if !tokens.get(cursor)?.matches(part) {
                return None;
            }
            cursor += 1;
            continue;
        }
        let end = match parts.get(i + 1) {
            Some(next) if *next != "_" => {
                tokens.get(cursor)?;
                cursor + 1 + tokens[cursor + 1..].iter().position(|t| t.matches(next))?
            }
            _ => tokens.len(),
        };
        if end <= cursor {
            return None;
        }
        open.push(&tokens[cursor..end]);
        cursor = end;
    }
    (cursor == tokens.len()).then_some(open)
}
pub fn first_match<'a>(tokens: &'a [Token], patterns: &[&str]) -> Option<Vec<&'a [Token]>> {
    patterns.iter().find_map(|p| operands(tokens, p))
}
pub fn names_unit_or_currency(name: &str) -> bool {
    units::by_name(name).is_some() || super::currency::by_name(name).is_some()
}

/// Tokens from a template: `_` is a part in brackets, `.` a part as it is, the rest words and signs.
pub fn fill(template: &str, parts: &[&[Token]]) -> Vec<Token> {
    let (mut out, mut parts) = (Vec::new(), parts.iter());
    for word in template.split(' ') {
        match word {
            "_" => {
                out.push(Op(self::Op::Open));
                out.extend_from_slice(parts.next().unwrap());
                out.push(Op(self::Op::Close));
            }
            "." => out.extend_from_slice(parts.next().unwrap()),
            "(" => out.push(Op(self::Op::Open)),
            ")" => out.push(Op(self::Op::Close)),
            "+" => out.push(Op(self::Op::Add)),
            "-" => out.push(Op(self::Op::Subtract)),
            "*" => out.push(Op(self::Op::Multiply)),
            "/" => out.push(Op(self::Op::Divide)),
            "," => out.push(Comma),
            word => out.push(id(word)),
        }
    }
    out
}
