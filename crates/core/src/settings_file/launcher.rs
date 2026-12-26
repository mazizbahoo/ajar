//! A row of the launcher as the file spells it: its shortcut, its alias and whether search shows it.

use super::text_or_null;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub shortcut: Option<String>,
    pub alias: Option<String>,
    pub show_in_launcher: bool,
}
impl Default for Record {
    fn default() -> Self {
        Self { shortcut: None, alias: None, show_in_launcher: true }
    }
}
impl Record {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

pub(super) fn to_json(records: impl IntoIterator<Item = (String, Record)>) -> Value {
    let one = |r: Record| {
        json!({
            "shortcut": text_or_null(r.shortcut.as_deref()),
            "alias": text_or_null(r.alias.as_deref()),
            "showInLauncher": r.show_in_launcher,
        })
    };
    Value::Object(records.into_iter().map(|(name, r)| (name, one(r))).collect::<Map<_, _>>())
}

/// What a record leaves out or gets wrong stays as `current` has it.
pub(super) fn from_json(value: &Value, current: impl Fn(&str) -> Record) -> Option<(BTreeMap<String, Record>, Vec<String>)> {
    let (mut records, mut problems) = (BTreeMap::new(), vec![]);
    for (name, fields) in value.as_object()? {
        let mut record = current(name);
        if let Some(fields) = fields.as_object() {
            for (field, into) in [("shortcut", &mut record.shortcut), ("alias", &mut record.alias)] {
                match fields.get(field) {
                    None => {}
                    Some(Value::Null) => *into = None,
                    Some(Value::String(text)) => *into = Some(text.clone()),
                    Some(_) => problems.push(tr!("“%@”: “%@” needs quotes, or null", name, field)),
                }
            }
            match fields.get("showInLauncher") {
                None => {}
                Some(Value::Bool(shown)) => record.show_in_launcher = *shown,
                Some(_) => problems.push(tr!("“%@”: “showInLauncher” needs true or false", name)),
            }
        } else {
            problems.push(tr!("“%@” needs an object", name));
        }
        records.insert(name.clone(), record);
    }
    Some((records, problems))
}
