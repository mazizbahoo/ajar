//! The interface's language. Source text is English and is its own key, as in the original's catalogs.

use std::collections::HashMap;
use std::sync::RwLock;

static CATALOG: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

/// `None` shows the English source text.
pub fn set_catalog(catalog: Option<HashMap<String, String>>) {
    *CATALOG.write().unwrap() = catalog;
}

pub fn tr(source: &str) -> String {
    let catalog = CATALOG.read().unwrap();
    catalog.as_ref().and_then(|c| c.get(source)).map_or(source, String::as_str).to_owned()
}

/// Fills `%@` in order, and `%1$@` by number where a language needs another order.
pub fn fill(source: &str, values: &[&str]) -> String {
    let text = tr(source);
    let (mut out, mut rest, mut next) = (String::with_capacity(text.len()), text.as_str(), 0);
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let spec = &rest[at + 1..];
        let digits = spec.bytes().take_while(u8::is_ascii_digit).count();
        let (index, used) = if spec.starts_with('@') {
            next += 1;
            (next - 1, 1)
        } else if digits > 0 && spec[digits..].starts_with("$@") {
            (spec[..digits].parse::<usize>().unwrap_or(1).saturating_sub(1), digits + 2)
        } else {
            out.push('%');
            rest = spec;
            continue;
        };
        out.push_str(values.get(index).copied().unwrap_or(""));
        rest = &spec[used..];
    }
    out.push_str(rest);
    out
}

#[macro_export]
macro_rules! tr {
    ($source:literal) => { $crate::l10n::tr($source) };
    ($source:literal, $($value:expr),+ $(,)?) => { $crate::l10n::fill($source, &[$(::std::convert::AsRef::<str>::as_ref(&$value)),+]) };
}

/// A number with its noun: `counted!(n, "%@ window", "%@ windows")`.
#[macro_export]
macro_rules! counted {
    ($count:expr, $one:literal, $many:literal $(, $more:expr)*) => {{
        let count = $count;
        let source = if count == 1 { $one } else { $many };
        $crate::l10n::fill(source, &[count.to_string().as_str() $(, AsRef::<str>::as_ref(&$more))*])
    }};
}

#[cfg(test)]
mod tests {
    use super::fill;
    #[test]
    fn values_fill_in_order_or_by_number() {
        assert_eq!(fill("Cannot add %@ and %@.", &["a", "b"]), "Cannot add a and b.");
        assert_eq!(fill("%2$@ 100% %1$@", &["a", "b"]), "b 100% a");
    }
}
