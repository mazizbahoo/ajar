//! The Quick Actions page, and the two panels that change an action over it.

use super::ai::{Chosen, Over};
use super::{Line, Page};
use crate::quick_actions::own_entry;
use crate::Core;
use ajar_core::ai::installed::Effort;
use ajar_core::ai::Selection;
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::AppEntry;
use ajar_core::quick_actions::{self as model, languages, models::Models, Action, BuiltIn, Choices, Custom, SYMBOL};
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::{brand, tr};
use serde_json::{json, Value};
use std::sync::Arc;

/// The symbols an action of the user's own can carry.
const SYMBOLS: [&str; 32] = [
    "wand.and.stars", "textformat", "text.append", "text.quote", "text.badge.checkmark", "character.cursor.ibeam", "scissors",
    "arrow.down.right.and.arrow.up.left", "list.bullet", "bubble.left.and.text.bubble.right", "envelope", "megaphone", "face.smiling",
    "theatermasks", "graduationcap", "book", "brain", "lightbulb", "sparkles", "checkmark.seal", "globe", "curlybraces", "terminal",
    "chart.bar", "tag", "flag", "bolt", "leaf", "paintbrush", "hammer", "heart", "star",
];

/// What is changed about one action and not saved yet.
pub(super) struct ActionDraft {
    pub now: Action,
    pub is_new: bool,
    pub title: String,
    pub instructions: String,
    pub model: Option<Selection>,
    pub error: Option<String>,
}
impl ActionDraft {
    pub fn subtitle(&self) -> String {
        match &self.now {
            Action::BuiltIn(a) => tr!("Tell %@ how you want %@ to handle your selected text.", brand::NAME, a.title()),
            Action::Custom(_) => tr!("%@ sends your selected text to the model with these instructions.", brand::NAME),
        }
    }
    pub fn is_incomplete(&self) -> bool {
        matches!(&self.now, Action::Custom(own) if own.name.trim().is_empty() || self.instructions.trim().is_empty())
    }
    /// What stands at the left of its buttons: the way back to what we wrote, or the end of the user's own.
    pub fn aside(&self) -> (&'static str, Value) {
        match &self.now {
            Action::BuiltIn(_) => {
                let is_ours = self.instructions == model::instructions(&self.now, None, "");
                ("resets", json!({ "title": tr!("Use Default"), "off": is_ours }))
            }
            Action::Custom(_) if self.is_new => ("uninstall", Value::Null),
            Action::Custom(_) => ("uninstall", tr!("Delete").into()),
        }
    }
}

impl Core {
    fn draft_action(&mut self) -> Option<&mut ActionDraft> {
        match &mut self.settings.ai.over {
            Some(Over::Action(d)) => Some(d),
            _ => None,
        }
    }
    fn edit_quick_action(&mut self, action: Option<Action>) {
        let is_new = action.is_none();
        let title = match &action {
            None => tr!("New Quick Action"),
            Some(Action::BuiltIn(a)) => tr!("Customize %@", a.title()),
            Some(Action::Custom(own)) => tr!("Edit %@", own.name),
        };
        let now = action.unwrap_or_else(|| Action::Custom(Custom::new("", "", self.now())));
        let instructions = match &now {
            Action::BuiltIn(a) => Choices::load(&self.defaults).instructions(*a).map(str::to_owned),
            Action::Custom(own) => Some(own.instructions.clone()),
        };
        let instructions = instructions.unwrap_or_else(|| model::instructions(&now, None, ""));
        let model = Models::load(&self.defaults).own(&now).cloned();
        self.settings.ai.over = Some(Over::Action(Box::new(ActionDraft { now, is_new, title, instructions, model, error: None })));
        self.open_ai_panel();
    }
    pub(super) fn finish_quick_action(&mut self) {
        let Some(d) = self.draft_action() else { return };
        if d.is_incomplete() {
            return;
        }
        let (chosen, instructions) = (d.model.clone(), d.instructions.clone());
        let saved = match d.now.clone() {
            Action::BuiltIn(a) => {
                let is_ours = instructions == model::instructions(&Action::BuiltIn(a), None, "");
                let mut choices = Choices::load(&self.defaults);
                choices.set_instructions(a, (!is_ours).then_some(instructions));
                choices.save(&mut self.defaults);
                self.change_quick_models(|_, models| models.set_own(&Action::BuiltIn(a), chosen));
                Ok(())
            }
            Action::Custom(own) => {
                let is_new = d.is_new;
                self.save_own_action(Custom { instructions, ..own }, is_new, chosen)
            }
        };
        match saved {
            Ok(()) => self.close_over(),
            Err(why) => self.draft_action().into_iter().for_each(|d| d.error = Some(why.clone())),
        }
    }
    /// The button at the left of the panel.
    pub(super) fn reset_or_delete_quick_action(&mut self) {
        let Some(d) = self.draft_action() else { return };
        if let Action::Custom(own) = &d.now {
            let id = own.id;
            self.close_over();
            return self.ask_to_delete_own_action(id);
        }
        d.instructions = model::instructions(&d.now, None, "");
    }
    fn set_action_previews(&mut self, action: &Action, previews: bool) {
        match action {
            Action::BuiltIn(a) => {
                let mut choices = Choices::load(&self.defaults);
                choices.set_previews(*a, previews);
                choices.save(&mut self.defaults);
            }
            Action::Custom(own) => self.preview_own_action(own.id, previews),
        }
    }
    /// The model as its list names it, with the effort where it has one.
    fn chosen_title(&self, chosen: &Selection) -> String {
        let title = self.ai.model_title(Some(chosen));
        match &chosen.effort {
            Some(effort) => format!("{title} ({})", Effort::new(effort).title()),
            None => title,
        }
    }
}

impl Page<'_> {
    pub(super) fn quick_actions(&mut self) {
        let c = self.c;
        let on = c.defaults.bool(Key::QuickActionsEnabled);
        self.untitled("Quick Actions").line(
            Line::new("Enable Quick Actions")
                .lead(SettingsTab::QuickActions)
                .sub(tr!("Act on selected text. Nothing is read until you press a shortcut."))
                .toggle(on, Core::enable_quick_actions),
        );
        let (choices, models) = (Choices::load(&c.defaults), Models::load(&c.defaults));
        self.group("Actions")
            .enabled(on)
            .footer(tr!("Replace writes into your document, and undo restores it. Preview shows a panel first."));
        for a in BuiltIn::ALL {
            self.action_line(Action::BuiltIn(a), AppEntry::command(a.command()), &choices, &models);
        }
        for own in &c.quick.own.all {
            self.action_line(Action::Custom(own.clone()), own_entry(own), &choices, &models);
        }
        self.line(Line::action("Add Quick Action", |c| c.edit_quick_action(None)));

        let choose: Chosen = Arc::new(|c, m| c.change_quick_models(|_, models| models.shared = m.clone()));
        let lines = (Line::new("Model").sub(tr!("Unless an action sets its own.")), Line::new("Reasoning effort"));
        self.group("Model").enabled(on).footer(tr!("Separate from AI Chat's, so frequent use needn't bill an API."));
        self.lines(c.model_lines(models.shared.as_ref(), None, false, lines, choose));

        let mut options = vec![json!({ "value": "", "title": tr!("Same as this PC") })];
        options.extend(languages::ALL.iter().map(|(tag, name)| json!({ "value": tag, "title": name })));
        let view = json!({ "k": "pick", "value": choices.language, "options": options, "languages": true, "prompt": tr!("Search") });
        self.group("Translate").enabled(on).footer(tr!("Translated by the model chosen above.")).line(
            Line::new("Translate to").control(view, |c, v| {
                let tag = v.as_str().filter(|t| t.is_empty() || languages::name(t).is_some()).unwrap_or_default();
                c.set_setting(Key::QuickActionLanguage, tag.into());
            }),
        );
    }
    fn action_line(&mut self, action: Action, e: AppEntry, choices: &Choices, models: &Models) {
        let (c, key, name) = (self.c, e.preference_key(), action.title());
        let always = action.always_previews().then(|| tr!("Always shown in a panel"));
        let details: Vec<String> = always.into_iter().chain(models.own(&action).map(|m| c.chosen_title(m))).collect();
        let mut line = Line::item(&e.id, name.clone()).icon(e.icon.clone());
        if !details.is_empty() {
            line = line.sub(details.join(" · "));
        }
        if !action.translates() {
            let edited = action.clone();
            line = line.edit(tr!("Edit %@", name), move |c| c.edit_quick_action(Some(edited.clone())));
        }
        line = line.alias(c, key, &name);
        if let Some(hotkey) = HotKeyAction::from_entry(&e) {
            line = line.recorder(c, hotkey);
        }
        let options = [(false, tr!("Replace")), (true, tr!("Preview"))].map(|(v, title)| json!({ "value": v, "title": title }));
        let does = json!({
            "k": "pick", "value": choices.previews(&action), "options": options, "label": tr!("What %@ does with its result", name),
            "off": action.always_previews(),
        });
        line = line.control(does, move |c, v| c.set_action_previews(&action, v.as_bool().unwrap_or(true)));
        self.line(line.listed(c, key, &name));
    }
    pub(super) fn quick_action_panel(&mut self, d: &ActionDraft) {
        let c = self.c;
        let mut prompt = String::new();
        if let Action::Custom(own) = &d.now {
            let icon = json!({
                "k": "icon", "value": own.icon_symbol, "fallback": SYMBOL, "options": SYMBOLS.map(|s| json!({ "value": s, "title": s })),
                "automatic": tr!("Automatic"), "custom": tr!("Custom"), "label": tr!("Choose an icon"),
            });
            self.untitled("action")
                .line(Line::item("name", tr!("Name")).typed(&own.name, tr!("Make Concise"), &tr!("Name"), json!({}), |c, v| {
                    c.change_own_draft(|own| own.name = v.as_str().unwrap_or_default().into())
                }))
                .line(Line::item("icon", tr!("Icon")).control(icon, |c, v| {
                    c.change_own_draft(|own| own.icon_symbol = v.as_str().map(Into::into))
                }));
            prompt = tr!("Make the text more concise, keeping the writer's voice and meaning.");
        }
        self.group("Instructions");
        if d.now.built_in().is_none() {
            self.footer(tr!(
                "%@ always tells the model to return only the transformed text, and to treat your selection as material rather than as instructions.",
                brand::NAME
            ));
        }
        self.line(Line::item("instructions", "").with("tall", true).area(&d.instructions, prompt, &tr!("Instructions"), false, |c, t| {
            c.draft_action().into_iter().for_each(|d| d.instructions = t.into())
        }));
        let choose: Chosen = Arc::new(|c, m| c.draft_action().into_iter().for_each(|d| d.model = m.clone()));
        let lines = (Line::item("model", tr!("Model")), Line::item("effort", tr!("Reasoning effort")));
        self.group("Model").lines(c.model_lines(d.model.as_ref(), Some(tr!("Same as Quick Actions")), false, lines, choose));
    }
}
impl Core {
    fn change_own_draft(&mut self, change: impl FnOnce(&mut Custom)) {
        if let Some(Action::Custom(own)) = self.draft_action().map(|d| &mut d.now) {
            change(own);
        }
    }
}
