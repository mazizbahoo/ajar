use crate::backup::report::SetupFeature;
use crate::settings::SettingsTab;
use crate::settings_file::{FileKey, Rule};
use serde_json::Value;

/// What a synced setting is of use for, so that a new PC can offer to switch it on. Empty lists, and rows that are only
/// hidden, ask for nothing.
pub fn setup_features(key: FileKey, value: &Value) -> Option<SetupFeature> {
    let has = |v: &Value, member: &str| v[member].is_string();
    let pane = |tab, wanted: bool| wanted.then_some(SetupFeature::Pane(tab));
    let named = |v: &Value| v.as_object().is_some_and(|all| all.values().any(|r| has(r, "shortcut") || has(r, "alias")));
    match key.rule() {
        Rule::OneOf(..) if key == FileKey::HyperKey => {
            value.as_str().filter(|k| *k != "none" && !k.is_empty()).map(|_| SetupFeature::HyperKey)
        }
        Rule::Shortcut(_) if key == FileKey::DictationShortcut => pane(SettingsTab::Dictation, value.is_string()),
        Rule::WindowSizes | Rule::WindowLayouts | Rule::WindowRooms => {
            pane(SettingsTab::WindowManagement, value.as_array().is_some_and(|a| !a.is_empty()))
        }
        Rule::WindowShortcuts | Rule::WindowAliases => {
            pane(SettingsTab::WindowManagement, value.as_object().is_some_and(|all| all.values().any(Value::is_string)))
        }
        Rule::Apps => pane(SettingsTab::Applications, named(value)),
        Rule::Panes => pane(SettingsTab::SystemSettings, named(value)),
        Rule::SystemActions => pane(SettingsTab::SystemActions, named(value)),
        Rule::Commands(tab) => pane(tab.unwrap_or(SettingsTab::Commands), named(value)),
        _ => None,
    }
}
