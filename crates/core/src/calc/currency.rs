use super::currency_data::{ALIASES, ALL};
use super::parser;
use super::token::Token;
use super::units::{self, Unit};
use super::{CalcResult, Payload};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

/// One currency: its ISO 4217 code and the long name on the card's badge.
#[derive(PartialEq, Debug)]
pub struct CurrencyDef {
    pub code: String,
    pub name: String,
}
pub fn category_name() -> String {
    tr!("Currency")
}

/// Shared nouns, which CLDR gives to nobody; ISO 4217's own names; and one code people take from the sign.
#[rustfmt::skip]
const HAND: &[(&str, &[&str])] = &[
    ("USD", &["dollar", "dollars"]), ("CHF", &["franc", "francs"]), ("GBP", &["pound", "pounds"]),
    ("MXN", &["peso", "pesos"]), ("INR", &["rupee", "rupees"]), ("KES", &["shilling", "shillings"]),
    ("AED", &["dirham", "dirhams"]), ("KRW", &["won"]), ("RON", &["leu", "lei"]), ("RUB", &["ruble", "rubles"]),
    ("SAR", &["riyal", "riyals"]), ("CNY", &["rmb", "renminbi"]), ("TWD", &["ntd"]),
];
#[rustfmt::skip]
pub const CRYPTO: &[(&str, &str, &[&str])] = &[
    ("ADA", "Cardano", &["cardano"]), ("AVAX", "Avalanche", &["avalanche"]), ("BCH", "Bitcoin Cash", &[]),
    ("BNB", "BNB", &["binance"]), ("BSV", "Bitcoin SV", &[]), ("BTC", "Bitcoin", &["bitcoin"]),
    ("DASH", "Dash", &[]), ("DOGE", "Dogecoin", &["dogecoin"]), ("DOT", "Polkadot", &["polkadot"]),
    ("EOS", "EOS", &[]), ("ETC", "Ethereum Classic", &[]), ("ETH", "Ethereum", &["ethereum", "ether"]),
    ("LTC", "Litecoin", &["litecoin"]), ("LUNA", "Terra", &["terra"]), ("NEO", "Neo", &[]),
    ("POL", "Polygon", &["polygon"]), ("SHIB", "Shiba Inu", &["shiba"]), ("SOL", "Solana", &["solana"]),
    ("TRX", "TRON", &["tron"]), ("USDT", "Tether", &["tether"]), ("XLM", "Stellar", &["stellar"]),
    ("XMR", "Monero", &["monero"]), ("XRP", "XRP", &["ripple"]),
];
const SATOSHI: &str = "SATS";

/// Later entries win: a coin's ticker beats a noun (`sol` is Solana), and the hand-written nouns beat all.
static BY_NAME: LazyLock<HashMap<String, CurrencyRef>> = LazyLock::new(|| {
    let mut table: HashMap<String, CurrencyRef> = HashMap::with_capacity(400);
    let define = |code: &str, name: &str, table: &mut HashMap<String, CurrencyRef>| -> CurrencyRef {
        let def: CurrencyRef = Box::leak(Box::new(CurrencyDef { code: code.into(), name: name.into() }));
        table.insert(code.to_lowercase(), def);
        def
    };
    let mut codes: HashMap<&str, CurrencyRef> = HashMap::new();
    for (code, name) in ALL {
        codes.insert(code, define(code, name, &mut table));
    }
    for (word, code) in ALIASES {
        table.insert((*word).into(), codes[code]);
    }
    for (code, name, words) in CRYPTO {
        let def = define(code, name, &mut table);
        codes.insert(code, def);
        for word in *words {
            table.insert((*word).into(), def);
        }
    }
    define(SATOSHI, "Satoshi", &mut table);
    for (code, words) in HAND {
        for word in *words {
            table.insert((*word).into(), codes[code]);
        }
    }
    table
});
pub type CurrencyRef = &'static CurrencyDef;
pub fn by_name(name: &str) -> Option<CurrencyRef> {
    BY_NAME.get(name).copied()
}

pub enum Conversion {
    Pair { input: f64, from: CurrencyRef, to: CurrencyRef },
    /// One side is money and the other a measurement: `10 usd to kg`.
    Mismatch { from: String, to: String },
}
/// `expr currency [to|in|->] currency`, tried after the units' version.
pub fn parse_conversion(tokens: &[Token]) -> Option<Conversion> {
    let mut tokens = tokens.to_vec();
    // Money is written sign first (`€20`), so put it back into `amount currency` order.
    if tokens.len() >= 2 && tokens[0].ident().and_then(by_name).is_some() && tokens[1].number().is_some() {
        tokens.swap(0, 1);
    }
    let n = tokens.len();
    if n < 3 || !tokens[n - 2].is_connector() {
        // The amount is required here, as codes double as words and `try all` is a search.
        let [value @ .., from, to] = &tokens[..] else { return None };
        if value.is_empty() {
            return None;
        }
        return pair(value, by_name(from.ident()?)?, by_name(to.ident()?)?);
    }
    let (to, from) = (tokens[n - 1].ident()?, tokens[n - 3].ident()?);
    match (by_name(from), by_name(to)) {
        (None, None) => None,
        (Some(_), None) => {
            Some(Conversion::Mismatch { from: category_name(), to: units::by_name(to)?.category.name() })
        }
        (None, Some(_)) => {
            Some(Conversion::Mismatch { from: units::by_name(from)?.category.name(), to: category_name() })
        }
        (Some(from), Some(to)) => pair(&tokens[..n - 3], from, to),
    }
}
pub fn is_pair(tokens: &[Token]) -> bool {
    matches!(parse_conversion(tokens), Some(Conversion::Pair { .. }))
}
fn pair(value: &[Token], from: CurrencyRef, to: CurrencyRef) -> Option<Conversion> {
    let input = if value.is_empty() { 1.0 } else { parser::scalar(value)? };
    Some(Conversion::Pair { input, from, to })
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Feed {
    Fiat,
    Crypto,
}
pub fn crypto_codes() -> impl Iterator<Item = &'static str> {
    CRYPTO.iter().map(|c| c.0)
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub base: String,
    pub rates: HashMap<String, f64>,
    /// Unix seconds.
    pub fetched_at: f64,
}
impl Snapshot {
    pub fn prices_coins(&self) -> bool {
        crypto_codes().any(|c| self.rates.contains_key(c))
    }
    fn rate(&self, code: &str) -> Option<f64> {
        if code == self.base {
            return Some(1.0);
        }
        self.rates.get(code).copied().filter(|r| *r > 0.0 && r.is_finite())
    }
}
impl Feed {
    fn of(code: &str) -> Self {
        if crypto_codes().any(|c| c == code) { Self::Crypto } else { Self::Fiat }
    }
    /// Reads what the feed sent; `None` for anything that is not a usable price list.
    pub fn snapshot(self, data: &[u8], now: f64) -> Option<Snapshot> {
        #[derive(Deserialize)]
        struct Reply {
            success: bool,
            source: Option<String>,
            quotes: Option<HashMap<String, f64>>,
            target: Option<String>,
            rates: Option<HashMap<String, f64>>,
        }
        let reply: Reply = serde_json::from_slice(data).ok().filter(|r: &Reply| r.success)?;
        let good = |r: f64| r > 0.0 && r.is_finite();
        let mut rates = HashMap::new();
        let base = match self {
            Self::Fiat => {
                let base = reply.source?;
                for (pair, rate) in reply.quotes? {
                    if let Some(code) = pair.strip_prefix(&base).filter(|_| pair.chars().count() == 6 && good(rate)) {
                        rates.insert(code.to_owned(), rate);
                    }
                }
                base
            }
            // Coins are quoted the other way round, in base units per coin.
            Self::Crypto => {
                let quoted = reply.rates?;
                for code in crypto_codes() {
                    if let Some(price) = quoted.get(code).filter(|p| good(**p) && good(1.0 / **p)) {
                        rates.insert(code.to_owned(), 1.0 / price);
                    }
                }
                reply.target?
            }
        };
        (base.chars().count() == 3 && !rates.is_empty()).then_some(Snapshot { base, rates, fetched_at: now })
    }
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Rates {
    pub fiat: Option<Snapshot>,
    pub crypto: Option<Snapshot>,
}
impl Rates {
    pub const NONE: &'static Self = &Self { fiat: None, crypto: None };
    pub fn feed(&self, feed: Feed) -> Option<&Snapshot> {
        match feed {
            Feed::Fiat => self.fiat.as_ref(),
            Feed::Crypto => self.crypto.as_ref(),
        }
    }
}

enum Failure {
    Unavailable,
    Unquoted { code: String, target: bool },
}
pub struct Converter<'a> {
    rates: &'a Rates,
    feeds: BTreeSet<Feed>,
    failure: Option<Failure>,
}
impl<'a> Converter<'a> {
    pub fn new(rates: &'a Rates) -> Self {
        Self { rates, feeds: BTreeSet::new(), failure: None }
    }
    pub fn convert(&mut self, amount: f64, from: CurrencyRef, to: CurrencyRef) -> Option<f64> {
        let ((source, source_units), (target, target_units)) = (priced(from), priced(to));
        if source == target {
            return Some(amount * (target_units / source_units)).filter(|v| v.is_finite());
        }
        let (mut source_feed, mut target_feed) = (Feed::of(source), Feed::of(target));
        if source_feed != target_feed {
            // The coin feed quotes its base directly.
            let base = self.rates.crypto.as_ref().map_or("USD", |c| &c.base);
            if source == base {
                source_feed = Feed::Crypto;
            }
            if target == base {
                target_feed = Feed::Crypto;
            }
        }
        self.feeds.extend([source_feed, target_feed]);
        let (first, second) = match (self.rates.feed(source_feed), self.rates.feed(target_feed)) {
            (Some(a), Some(b)) if a.base == b.base => (a, b),
            _ => {
                self.failure = Some(Failure::Unavailable);
                return None;
            }
        };
        let Some(source_rate) = first.rate(source) else {
            self.failure = Some(Failure::Unquoted { code: source.into(), target: false });
            return None;
        };
        let Some(target_rate) = second.rate(target) else {
            self.failure = Some(Failure::Unquoted { code: target.into(), target: true });
            return None;
        };
        let output = amount / (source_rate * source_units) * (target_rate * target_units);
        output.is_finite().then_some(output)
    }
    pub fn result(&self, answer: Option<CalcResult>, query: &str) -> Option<CalcResult> {
        let message = match &self.failure {
            None => return answer.map(|a| CalcResult { rate_feeds: self.feeds.clone(), ..a }),
            Some(Failure::Unavailable) => tr!("Exchange rates unavailable — check your connection."),
            // Only the region's own target can fall back to the amount as typed.
            Some(Failure::Unquoted { target: true, .. }) if answer.is_some() => return answer,
            Some(Failure::Unquoted { code, .. }) => tr!("No exchange rate for %@.", code),
        };
        Some(CalcResult { rate_feeds: self.feeds.clone(), ..CalcResult::new(query, Payload::Error(message)) })
    }
}
/// A satoshi is a fixed share of a bitcoin, so it goes by that price.
fn priced(currency: CurrencyRef) -> (&'static str, f64) {
    if currency.code == SATOSHI { ("BTC", 1e8) } else { (&currency.code, 1.0) }
}
pub fn as_unit(currency: CurrencyRef) -> Option<Unit> {
    units::named(&currency.code.to_lowercase())
}
