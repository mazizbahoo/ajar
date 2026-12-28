//! `ajar://` links at work: who may run what, the question first, and each target's own way in.

use crate::dialog::{Button, Dialog, Role, Tone};
use crate::{App, Core};
use ajar_core::brand;
use ajar_core::custom_commands::{Argument, MAX_ARGUMENTS};
use ajar_core::deeplink::{asks, Arguments, consent_key, consent_parts, has_scheme, Context, DeepLink, Input, Source, SEARCH_HOST, WINDOW_SIZE_HOST};
use ajar_core::extensions::source::{Given, RaycastLink, RAYCAST_SCHEMES};
use ajar_core::extensions::CommandRef;
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::{AppEntry, CommandId, SystemAction, Visibility};
use ajar_core::palette::PaletteMode;
use ajar_core::quicklinks::Quicklink;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::snippets::template::{declared_arguments, Values};
use ajar_core::snippets::Snippet;
use ajar_core::{tr, volume};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Links {
    /// Some until everything they lead to is there.
    is_started: bool,
    waiting: Vec<String>,
    is_asking: bool,
}

impl App {
    /// One that started us waits until we are up.
    pub fn open_link(&self, link: &str) {
        self.with(|c| match c.links.is_started {
            true => c.open_link(link, Source::Outside),
            false => c.links.waiting.push(link.into()),
        });
    }
}
/// The link among the words a program was started with.
pub fn link_in(args: &[String]) -> Option<&String> {
    args.iter().find(|a| has_scheme(a, brand::SCHEME) || RAYCAST_SCHEMES.iter().any(|s| has_scheme(a, s)))
}

impl Core {
    pub(crate) fn start_links(&mut self) {
        self.links.is_started = true;
        self.act(|p| p.register_links(brand::SCHEME, brand::NAME));
        for link in std::mem::take(&mut self.links.waiting) {
            self.open_link(&link, Source::Outside);
        }
    }
    pub(crate) fn open_link(&mut self, link: &str, source: Source) {
        if RaycastLink::parse(link).is_some_and(|l| self.open_raycast_link(l, source == Source::Own)) {
            return;
        }
        match DeepLink::parse(link, brand::SCHEME) {
            None => self.unknown_link(),
            Some(DeepLink::Launcher(None)) => self.show_launcher(),
            Some(DeepLink::Launcher(Some(text))) => {
                // Typed text is one Enter from a fallback row, so it asks like any other input.
                let input = Input::text(&text);
                let name = self.hotkey_name(&HotKeyAction::TogglePalette);
                self.after_consent(name, &input, consent_key(SEARCH_HOST, &input), true, source, move |c| {
                    c.show_palette(PaletteMode::Launcher, false, Some(&text))
                });
            }
            Some(DeepLink::Settings(slug)) => match SettingsTab::from_slug(&slug) {
                Some(_) => self.open_settings(Some(&slug)),
                None => self.unknown_link(),
            },
            Some(DeepLink::Note(name)) => {
                if self.link_may_run(&HotKeyAction::Command(CommandId::ShowNotes)) {
                    self.open_note(&name);
                }
            }
            Some(DeepLink::Chat(id)) => {
                if self.link_may_run(&HotKeyAction::Command(CommandId::AiChat)) {
                    self.show_chat_window(false);
                    self.open_chat(id);
                }
            }
            Some(DeepLink::WindowSize(size)) => {
                let name = tr!("Custom Size");
                if !self.defaults.bool(Key::WindowManagementEnabled) {
                    return self.report(&tr!("“%@” is turned off", name));
                }
                self.after_consent(name, &Input::default(), WINDOW_SIZE_HOST.into(), true, source, move |c| c.run_spelled_size(size));
            }
            Some(DeepLink::Entry(action, input)) => self.run_link(action, input, source),
        }
    }
    fn unknown_link(&mut self) {
        self.report(&tr!("%@ can’t open this link", brand::NAME));
    }
    /// The gate shortcuts pass too. A link has no other way to say no, so it says it aloud.
    fn link_may_run(&mut self, action: &HotKeyAction) -> bool {
        let may = self.allows_hotkey(action, &Visibility::load(&self.defaults));
        if !may {
            let name = self.hotkey_name(action);
            self.report(&tr!("“%@” is turned off", name));
        }
        may
    }
    fn run_link(&mut self, action: HotKeyAction, input: Input, source: Source) {
        if !source.may_run(&action) {
            return self.report(&tr!("A quicklink can’t open another quicklink"));
        }
        let Some(entry) = action.entry_id() else { return };
        // Before any question: asking about a row that isn't there would teach a page what is.
        if !self.link_target_exists(&action) || !self.takes(&input, &action) {
            return self.unknown_link();
        }
        if !self.link_may_run(&action) {
            return;
        }
        let name = self.hotkey_name(&action);
        self.after_consent(name, &input.clone(), consent_key(&entry, &input), asks(&action, &input), source, move |c| {
            // The question was a wait, and a feature switched off meanwhile still wins.
            if c.allows_hotkey(&action, &Visibility::load(&c.defaults)) && (input.is_empty() || !c.run_with_input(&action, &input)) {
                c.perform(action);
            }
        });
    }
    fn link_target_exists(&self, action: &HotKeyAction) -> bool {
        match action {
            HotKeyAction::CustomCommand(id) => self.custom_command(*id).is_some(),
            HotKeyAction::Quicklink(id) => self.quicklink(*id).is_some(),
            HotKeyAction::QuickAction(id) => self.quick.own.get(*id).is_some(),
            HotKeyAction::Snippet(id) => self.snippet(id).is_some(),
            HotKeyAction::CustomWindowSize(id) => self.windows.sizes.get(*id).is_some(),
            HotKeyAction::WindowLayout(id) => self.windows.layouts.get(*id).is_some(),
            HotKeyAction::WindowRoom(id) => self.rooms.store.get(*id).is_some(),
            HotKeyAction::ExtensionCommand(id) => self.extensions.get(id).is_some(),
            _ => true,
        }
    }
    /// The same, from a `raycast://` link, whose input is written another way.
    pub(crate) fn run_linked_extension(&mut self, command: CommandRef, given: Given) {
        let input = Input {
            fallback_text: given.fallback_text.clone(),
            arguments: (!given.arguments.is_empty()).then(|| Arguments::Named(given.arguments.clone())),
            // Its words are only for the question, which shows as much of them as it does of any other link's.
            context: given.context.as_ref().map(|c| Context::Fields([("context".to_string(), c.to_string())].into())),
        };
        let action = HotKeyAction::ExtensionCommand(command.clone());
        if !self.link_may_run(&action) {
            return;
        }
        let name = self.hotkey_name(&action);
        let key = consent_key(&command.entry_id(), &input);
        self.after_consent(name, &input, key, true, Source::Outside, move |c| c.run_extension_from_outside(&command, given));
    }

    // ---- Asking

    fn after_consent(&mut self, name: String, input: &Input, key: String, asks: bool, source: Source, go: impl FnOnce(&mut Core) + Send + 'static) {
        let is_allowed = |c: &Core| c.defaults.list(Key::AllowedDeepLinks).contains(&key);
        if !asks || source == Source::Own || is_allowed(self) {
            return go(self);
        }
        // One question at a time. A second link that needs one is dropped.
        if self.links.is_asking {
            return;
        }
        self.links.is_asking = true;
        let mut message = match input.is_empty() {
            true => tr!("An app or web page asked %@ to run this. Allow only links you trust.", brand::NAME),
            false => tr!("An app or web page asked %@ to run this with “%@”. Allow only links you trust.", brand::NAME, input.summary()),
        };
        if input.unshown() > 0 {
            message += &format!(" {}", tr!("%@ more characters aren't shown.", input.unshown().to_string()));
        }
        let actions = vec![
            Button::new(tr!("Always Allow"), Role::Standard),
            Button::new(tr!("Run Once"), Role::Standard),
            Button::new(tr!("Cancel"), Role::Cancel),
        ];
        let mut dialog = Dialog::new(tr!("Run “%@” from a link?", name), actions).message(message).symbol("link", Tone::Neutral);
        // It takes the keyboard, and a stray Enter must not run anything.
        dialog.default_index = dialog.cancel_index;
        self.ask(dialog, move |c, answer, _| {
            c.links.is_asking = false;
            if answer > 1 {
                return;
            }
            let mut all = c.defaults.list(Key::AllowedDeepLinks);
            if answer == 0 && !all.contains(&key) {
                all.push(key);
                c.set_setting(Key::AllowedDeepLinks, all.into());
            }
            go(c);
        });
    }
    /// For Settings. A row deleted since keeps its id as its name, so it can still go.
    pub(crate) fn name_of_link(&self, key: &str) -> String {
        if key == WINDOW_SIZE_HOST {
            return tr!("Custom Size");
        }
        let Some((entry, input)) = consent_parts(key) else { return key.into() };
        let action = if entry == SEARCH_HOST { Some(HotKeyAction::TogglePalette) } else { HotKeyAction::from_entry_id(&entry) };
        match action.map(|a| self.hotkey_name(&a)) {
            None => key.into(),
            Some(name) if input.is_empty() => name,
            Some(name) => format!("{name} · {}", input.summary()),
        }
    }

    // ---- What takes input

    /// False for a target that has no use for it, which then runs as its shortcut would.
    fn run_with_input(&mut self, action: &HotKeyAction, input: &Input) -> bool {
        match action {
            HotKeyAction::Command(id) => self.run_command_with(*id, input),
            HotKeyAction::Quicklink(id) => {
                let Some(link) = self.quicklink(*id).map(|q| q.link.clone()) else { return false };
                match (&input.arguments, &input.fallback_text) {
                    (Some(_), _) => {
                        let names: Vec<String> = declared_arguments(&link).into_iter().map(|a| a.name).collect();
                        let names: Vec<&str> = names.iter().map(String::as_str).collect();
                        self.open_quicklink(*id, false, input.field_values(&names, |i| names[i].into()));
                    }
                    (None, Some(text)) => self.open_quicklink_with(*id, text),
                    _ => return false,
                }
                true
            }
            HotKeyAction::CustomCommand(id) => {
                let Some(command) = self.custom_command(*id) else { return false };
                let names: Vec<&str> = command.arguments.iter().map(|a| a.name.as_str()).collect();
                let values = input.field_values(&names, Argument::field_id);
                self.run_custom_command(*id, values);
                true
            }
            HotKeyAction::ExtensionCommand(id) => {
                let Some(arguments) = self.extensions.get(id).and_then(|(_, command)| command.arguments_of(input)) else { return false };
                self.run_extension_from_outside(id, Given { arguments, fallback_text: input.fallback_text.clone(), ..Given::default() });
                true
            }
            HotKeyAction::SystemAction(SystemAction::SetVolume) => match typed_volume(input).and_then(|v| volume::from_percent(&v)) {
                Some(level) => {
                    self.set_volume(level);
                    true
                }
                None => false,
            },
            _ => false,
        }
    }
    fn run_command_with(&mut self, id: CommandId, input: &Input) -> bool {
        let text = input.fallback_text.as_deref();
        let field = |name: &str| input.context_fields().and_then(|f| f.get(name)).map(String::as_str);
        let mode = match id {
            CommandId::CreateQuicklink => return self.create_quicklinks_from(input),
            CommandId::CreateSnippet => return self.create_snippets_from(input),
            CommandId::CreateNote => {
                let Some(text) = field("text").or(text) else { return false };
                self.hide_palette(false);
                self.create_note(text);
                return true;
            }
            CommandId::AiChat => {
                let Some(text) = text else { return false };
                self.show_chat_with(text);
                return true;
            }
            CommandId::QuickAI => {
                let Some(text) = text else { return false };
                self.open_quick_ai(Some(text));
                return true;
            }
            CommandId::ClipboardHistory => PaletteMode::Clipboard,
            CommandId::SearchEmoji => PaletteMode::Emoji,
            CommandId::CalculatorHistory => PaletteMode::CalculatorHistory,
            CommandId::SearchQuicklinks => PaletteMode::Quicklinks,
            CommandId::SearchFiles => PaletteMode::FileSearch,
            CommandId::SearchSnippets => PaletteMode::Snippets,
            CommandId::Define => PaletteMode::Dictionary,
            CommandId::SearchCustomCommands => PaletteMode::CustomCommands,
            CommandId::SearchMenuItems => PaletteMode::MenuSearch,
            CommandId::SwitchWindows => PaletteMode::SwitchWindows,
            _ => return false,
        };
        // Typed, never run. With text to show, the screen doesn't toggle shut.
        text.map(|t| self.show_palette(mode, false, Some(t))).is_some()
    }
    /// One object fills the editor, a list is a batch that asks first.
    fn create_quicklinks_from(&mut self, input: &Input) -> bool {
        let made = |f: &BTreeMap<String, String>| {
            let text = |name: &str| f.get(name).cloned().unwrap_or_default();
            Quicklink { open_with: f.get("openWith").cloned(), ..Quicklink::new(&text("name"), &text("link")) }
        };
        let (mut all, is_batch) = match &input.context {
            Some(Context::List(list)) => (list.iter().map(made).collect::<Vec<_>>(), true),
            context => {
                let mut one = match context {
                    Some(Context::Fields(fields)) => made(fields),
                    _ => Quicklink::new("", ""),
                };
                if input.context_fields().is_none_or(|f| !f.contains_key("link")) {
                    let Some(text) = &input.fallback_text else { return false };
                    one.link = text.clone();
                }
                (vec![one], false)
            }
        };
        // Only an app that is installed, so that a link can't leave a quicklink pointing at nothing.
        self.background(
            move |p| {
                all.iter_mut().for_each(|q| q.open_with = q.open_with.take().filter(|a| p.is_installed(a)));
                all
            },
            move |c, mut all| match is_batch {
                true => c.offer_quicklinks(all),
                false => all.pop().into_iter().for_each(|q| c.create_quicklink(&q.name, &q.link, q.open_with)),
            },
        );
        true
    }
    fn create_snippets_from(&mut self, input: &Input) -> bool {
        if let Some(Context::List(list)) = &input.context {
            let filled = |f: &BTreeMap<String, String>, name: &str| f.get(name).filter(|v| !v.is_empty()).cloned();
            let made = |f: &BTreeMap<String, String>| Some(Snippet { keyword: filled(f, "keyword"), ..Snippet::new(&filled(f, "name")?, &filled(f, "text")?) });
            self.import_snippets(list.iter().filter_map(made).collect());
            return true;
        }
        let field = |name: &str| input.context_fields().and_then(|f| f.get(name)).cloned();
        let Some(text) = field("text").or(input.fallback_text.clone()) else { return false };
        self.create_snippet(&field("name").unwrap_or_default(), &text, &field("keyword").unwrap_or_default());
        true
    }

    fn takes(&self, input: &Input, action: &HotKeyAction) -> bool {
        match action {
            HotKeyAction::SystemAction(SystemAction::SetVolume) => typed_volume(input).is_none_or(|v| volume::from_percent(&v).is_some()),
            HotKeyAction::ExtensionCommand(id) => self.extensions.get(id).is_some_and(|(_, c)| c.arguments_of(input).is_some()),
            _ => true,
        }
    }

    // ---- Copying them

    /// With what is typed in the row's fields, so that the link fills them as they were.
    pub fn deep_link(&self, e: &AppEntry) -> Option<String> {
        let mut typed = self.typed_arguments(&e.id);
        if let Some(id) = CommandRef::from_entry_id(&e.id) {
            typed = self.extensions.get(&id)?.1.link_arguments(&typed);
        }
        DeepLink::of_entry(&e.id, brand::SCHEME, &typed_input(&e.id, typed))
    }
    pub(crate) fn link_of_action(&self, action: &HotKeyAction) -> Option<String> {
        DeepLink::of_entry(&action.entry_id()?, brand::SCHEME, &Input::default())
    }
    pub(crate) fn copy_link(&mut self, link: String) {
        self.background(
            move |p| p.copy_text(&link),
            |c, done| match done {
                Ok(()) => c.hud("success", &tr!("Deeplink copied")),
                Err(_) => c.report(&tr!("Couldn’t copy link")),
            },
        );
    }
    pub(crate) fn copy_link_to_note(&mut self, name: &str) {
        self.copy_link(DeepLink::of_note(name, brand::SCHEME));
    }
}

/// A custom command's fields are `$1` and on, so they travel in order; everything else by name.
fn typed_input(entry: &str, values: Values) -> Input {
    let typed: Values = values.into_iter().filter(|(_, v)| !v.is_empty()).collect();
    if typed.is_empty() {
        return Input::default();
    }
    if !matches!(HotKeyAction::from_entry_id(entry), Some(HotKeyAction::CustomCommand(_))) {
        return Input::named(typed);
    }
    let mut ordered: Vec<String> = (0..MAX_ARGUMENTS).map(|i| typed.get(&Argument::field_id(i)).cloned().unwrap_or_default()).collect();
    ordered.truncate(ordered.iter().rposition(|v| !v.is_empty()).map_or(0, |i| i + 1));
    Input::positional(ordered)
}
/// By name, in order or as the plain text.
fn typed_volume(input: &Input) -> Option<String> {
    input.field_values(&["volume"], |_| String::new()).remove("")
}
