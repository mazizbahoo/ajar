//! Global shortcuts at work: which ones Windows holds for us right now, and what each one does.

use crate::Core;
use ajar_core::hotkeys::{vk, HotKeyAction, HotKeyBinding, HotKeySpelling, HotKeys, Hold, HyperKey, HyperSetup, KeyNames, KeyShortcut, ModifierKey, Modifiers, QuickPress, TapMonitor};
use ajar_core::launcher::{Kind, SystemAction, Visibility};
use ajar_core::settings::{Defaults, Key};
use ajar_core::tr;
use ajar_platform::{HotKeyCenter, HotKeyEvent};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

/// Which first shortcut was handed out last, so one that was cleared stays so. `true` is Alt+Space of older versions.
const SEEDED: &str = "hotkeysSeeded";
const SEED: u8 = 2;
/// What opens the launcher until another shortcut is chosen: the Windows key on its own.
pub(crate) const FIRST: HotKeyBinding = HotKeyBinding::Modifier(ModifierKey::LeftWin);
/// The keys that open something of Windows' own when they are tapped: Start, and a window's menu bar.
const OPENERS: [ModifierKey; 4] = [ModifierKey::LeftWin, ModifierKey::RightWin, ModifierKey::LeftAlt, ModifierKey::RightAlt];

/// How the Hyper Key is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HyperStatus {
    #[default]
    Off,
    Active,
    Unavailable,
}

#[derive(Default)]
pub struct Shortcuts {
    pub keys: HotKeys,
    pub names: KeyNames,
    center: Option<Box<dyn HotKeyCenter>>,
    /// What was asked of Windows last, and what it refused because another app was first.
    held: BTreeMap<String, KeyShortcut>,
    refused: BTreeSet<String>,
    /// The lone modifiers Windows was last asked to tell of.
    listened: BTreeSet<HotKeyBinding>,
    taps: TapMonitor,
    hyper: Option<HyperSetup>,
    pub hyper_status: HyperStatus,
    /// A recorder listens, so nothing may run.
    paused: bool,
}
impl Shortcuts {
    pub fn is_paused(&self) -> bool {
        self.paused
    }
    pub fn load(defaults: &mut Defaults, names: KeyNames) -> Self {
        let mut keys = HotKeys::load(defaults);
        let seeded = defaults.raw(SEEDED).cloned();
        if seeded != Some(SEED.into()) {
            defaults.set_raw(SEEDED, SEED.into());
            let older = HotKeyBinding::Combo(KeyShortcut::new(vk::SPACE, Modifiers::ALT));
            let is_first = match keys.get(&HotKeyAction::TogglePalette) {
                None => seeded.is_none(),
                Some(now) => seeded.is_some() && now == older,
            };
            if is_first {
                keys.set(defaults, HotKeyAction::TogglePalette, Some(FIRST));
            }
        }
        Self { keys, names, ..Self::default() }
    }
    /// The next look at what is wanted turns it on again.
    pub(crate) fn restart_hyper(&mut self) {
        if let Some(center) = &self.center {
            center.hyper(None);
        }
        self.hyper = None;
    }
    pub fn caps(&self, action: &HotKeyAction) -> Option<Vec<String>> {
        self.keys.get(action).map(|b| b.caps(&self.names))
    }
}

impl crate::App {
    /// Before we go: a Hyper Key held right now would leave its modifiers down for everyone.
    pub fn let_go_of_keys(&self) {
        self.with(|c| {
            if let Some(center) = c.shortcuts.center.take() {
                center.hyper(None);
            }
        });
    }
}

impl Core {
    /// Starts holding them, once everything they lead to is there.
    pub(crate) fn activate_hotkeys(&mut self) {
        let commands: BTreeSet<_> = self.commands.store.all().iter().map(|c| c.id).collect();
        self.shortcuts.keys.remove_where(&mut self.defaults, |a| matches!(a, HotKeyAction::CustomCommand(id) if !commands.contains(id)));
        let app = self.cx.app.clone();
        self.shortcuts.center = Some(self.cx.platform.hotkeys(Arc::new(move |event| {
            if let Some(app) = app.upgrade() {
                app.with(|c| c.heard_hotkey(event));
            }
        })));
    }

    /// Brings what Windows holds in line with what is bound and switched on. Cheap when nothing moved.
    fn hyper_setup(&self) -> Option<HyperSetup> {
        Some(HyperSetup {
            key: HyperKey::from_raw(self.defaults.str(Key::HyperKey))?,
            includes_shift: self.defaults.bool(Key::HyperKeyIncludesShift),
            quick_press: QuickPress::from_raw(self.defaults.str(Key::HyperKeyQuickPress)),
        })
    }
    /// Without a Hyper Key its chord means nothing, so what was recorded stays as it is.
    fn sync_hyper(&mut self) {
        let setup = self.hyper_setup();
        self.know_hyper();
        if setup == self.shortcuts.hyper {
            return;
        }
        self.shortcuts.hyper = setup;
        let works = self.shortcuts.center.as_ref().is_some_and(|c| c.hyper(setup));
        self.shortcuts.hyper_status = match setup {
            None => HyperStatus::Off,
            Some(_) if works => HyperStatus::Active,
            Some(_) => HyperStatus::Unavailable,
        };
        if setup.is_some() && !works {
            self.report(&tr!("Windows did not let the Hyper Key be turned on."));
        }
    }
    /// What a spelled-out Hyper stands for.
    pub(crate) fn know_hyper(&mut self) {
        self.shortcuts.names.hyper = self.hyper_setup().map(|s| Modifiers::hyper(s.includes_shift));
    }
    pub(crate) fn hyper_setting_changed(&mut self, key: Key) {
        if key == Key::HyperKeyIncludesShift && self.hyper_setup().is_some() {
            let includes_shift = self.defaults.bool(key);
            self.shortcuts.keys.retarget_hyper(&mut self.defaults, includes_shift);
        }
    }
    pub(crate) fn sync_hotkeys(&mut self) {
        if self.shortcuts.center.is_some() {
            self.sync_hyper();
        }
        let Some(center) = &self.shortcuts.center else { return };
        let (mut combos, taps) = if self.shortcuts.paused {
            Default::default()
        } else {
            let visible = Visibility::load(&self.defaults);
            let allows = |a: &HotKeyAction| self.allows_hotkey(a, &visible);
            (self.shortcuts.keys.combos(allows), self.shortcuts.keys.taps(allows))
        };
        let hold_key = self.shortcuts.keys.hold_key().filter(|k| taps.contains(&HotKeyBinding::Modifier(*k)));
        // A recorder hears of these keys from its own window, and what they would open must not take it away.
        let listened = if self.shortcuts.paused { OPENERS.map(HotKeyBinding::Modifier).into() } else { taps.clone() };
        if listened != self.shortcuts.listened {
            center.listen(listened.clone());
            self.shortcuts.listened = listened;
        }
        self.shortcuts.taps.update(taps, hold_key);
        if !self.shortcuts.paused {
            self.dictation_combos(&mut combos);
        }
        if combos == self.shortcuts.held {
            return;
        }
        let refused = center.hold(&combos);
        self.shortcuts.held = combos;
        let before = std::mem::replace(&mut self.shortcuts.refused, refused);
        // One sentence, for the one that matters most.
        let new = self.shortcuts.refused.difference(&before).filter_map(|k| HotKeyAction::from_key(k)).min();
        if let Some(action) = new.filter(|_| !self.shortcuts.paused) {
            let caps = self.shortcuts.caps(&action).unwrap_or_default().join("+");
            let told = match action {
                HotKeyAction::TogglePalette => tr!("Another app uses %@, so choose a different shortcut in Settings.", caps),
                other => {
                    tr!("Another app uses %@, so it won’t work for “%@”.", caps, self.hotkey_name(&other))
                }
            };
            self.report(&told);
        }
    }

    /// Whether its category, its feature and the item itself are switched on. Hiding a row changes nothing.
    pub fn allows_hotkey(&self, action: &HotKeyAction, visible: &Visibility) -> bool {
        match action {
            HotKeyAction::TogglePalette => true,
            HotKeyAction::Dictation => self.allows_dictation_key(),
            HotKeyAction::App(_) => visible.is_kind_enabled(Kind::Application),
            HotKeyAction::SettingsPane(_) => visible.is_kind_enabled(Kind::SystemSettings),
            HotKeyAction::SystemAction(_) => visible.is_kind_enabled(Kind::SystemAction),
            HotKeyAction::Command(id) => {
                (id.owner().is_some() || visible.is_kind_enabled(Kind::Command)) && self.offers(*id)
            }
            HotKeyAction::CustomCommand(id) => {
                self.defaults.bool(Key::CustomCommandsEnabled) && self.custom_command(*id).is_some_and(|c| c.is_enabled)
            }
            HotKeyAction::Quicklink(id) => {
                self.defaults.bool(Key::QuicklinksEnabled) && self.quicklink(*id).is_some_and(|q| q.is_enabled)
            }
            HotKeyAction::QuickAction(id) => {
                self.defaults.bool(Key::QuickActionsEnabled) && self.quick.own.get(*id).is_some()
            }
            HotKeyAction::Snippet(id) => {
                self.defaults.bool(Key::SnippetsEnabled) && self.snippet(id).is_some_and(|s| s.snippet.is_enabled)
            }
            HotKeyAction::WindowLayout(id) => {
                visible.is_kind_enabled(Kind::WindowLayout)
                    && self.defaults.bool(Key::WindowManagementEnabled)
                    && self.windows.layouts.get(*id).is_some()
            }
            HotKeyAction::WindowRoom(id) => {
                visible.is_kind_enabled(Kind::WindowRoom)
                    && self.defaults.bool(Key::WindowManagementEnabled)
                    && self.rooms.store.get(*id).is_some()
            }
            HotKeyAction::ExtensionCommand(id) => self.allows_extension(id, visible),
            HotKeyAction::WindowCommand(_) | HotKeyAction::CustomWindowSize(_) => {
                visible.is_kind_enabled(Kind::WindowCommand) && self.defaults.bool(Key::WindowManagementEnabled)
            }
        }
    }

    fn heard_hotkey(&mut self, event: HotKeyEvent) {
        if self.shortcuts.paused {
            return;
        }
        let now = self.now();
        let tapped = match event {
            HotKeyEvent::Pressed(id) => {
                if self.shortcuts.held.contains_key(&id) && self.dictation_key(&id) {
                    return;
                }
                // Between the press and here it may have been taken away.
                let action = HotKeyAction::from_key(&id).filter(|_| self.shortcuts.held.contains_key(&id));
                return action.into_iter().for_each(|a| self.perform(a));
            }
            HotKeyEvent::OtherInput => {
                self.shortcuts.taps.other_input();
                None
            }
            HotKeyEvent::EndKey => {
                self.shortcuts.taps.end_key();
                None
            }
            HotKeyEvent::Modifiers(held) => self.shortcuts.taps.modifiers(held, now),
        };
        if let Some(due) = self.shortcuts.taps.deadline() {
            self.later(Duration::from_secs_f64((due - now).max(0.0)), |c| {
                let now = c.now();
                let tapped = c.shortcuts.taps.tick(now);
                c.perform_tap(tapped);
            });
        }
        self.perform_tap(tapped);
    }
    fn perform_tap(&mut self, tapped: Option<HotKeyBinding>) {
        match self.shortcuts.taps.take_hold() {
            Some(Hold::Pressed) => self.perform(HotKeyAction::Dictation),
            Some(Hold::Released) => self.release_dictation(),
            Some(Hold::Cancelled) => self.cancel_dictation(),
            None => {}
        }
        if let Some(action) = tapped.and_then(|b| self.shortcuts.keys.action_of(b)).cloned() {
            self.perform(action);
        }
    }

    /// The same way a row of the launcher takes, so there is one behaviour for each.
    pub fn perform(&mut self, action: HotKeyAction) {
        if !self.allows_hotkey(&action, &Visibility::load(&self.defaults)) {
            return;
        }
        match action {
            HotKeyAction::TogglePalette => self.toggle_palette(None),
            HotKeyAction::Dictation => self.press_dictation(),
            HotKeyAction::Command(id) => self.run_command(id),
            HotKeyAction::App(id) => self.toggle_app(id),
            HotKeyAction::SettingsPane(id) => self.act(move |p| p.open(&id)),
            HotKeyAction::CustomCommand(id) => self.run_custom_command(id, Default::default()),
            HotKeyAction::SystemAction(id) => self.run_system_action(id),
            HotKeyAction::Quicklink(id) => self.open_quicklink_from_hotkey(id),
            HotKeyAction::QuickAction(id) => self.run_own_action(id),
            HotKeyAction::Snippet(id) => self.expand_from_hotkey(&id),
            HotKeyAction::WindowCommand(id) => self.run_window_command(id),
            HotKeyAction::CustomWindowSize(id) => self.run_window_size(id),
            HotKeyAction::WindowLayout(id) => self.run_window_layout(id),
            HotKeyAction::WindowRoom(id) => self.enter_room(id),
            HotKeyAction::ExtensionCommand(id) => self.run_extension_from_outside(&id, Default::default()),
        }
    }
    /// Brings the app forward, puts it away when it is in front already, or starts it.
    fn toggle_app(&mut self, identity: String) {
        let entry = self.index.entries().iter().find(|e| e.kind == Kind::Application && e.bundle_id.as_ref() == Some(&identity));
        let target = entry.map(|e| e.target.clone()).unwrap_or_else(|| identity.clone());
        self.act(move |p| {
            if p.front_app().is_some_and(|f| f.identity == identity) {
                return p.hide_app(&identity);
            }
            p.show_app(&identity, &target)
        });
    }

    // ---- Changing them

    pub fn set_hotkey(&mut self, action: HotKeyAction, binding: Option<HotKeyBinding>) {
        if action == HotKeyAction::Dictation && binding != self.shortcuts.keys.get(&action) {
            self.cancel_dictation();
        }
        self.shortcuts.keys.set(&mut self.defaults, action, binding);
    }
    /// Every shortcut by its action, spelled and as caps.
    pub(crate) fn hotkeys_view(&self) -> Value {
        let spelling = HotKeySpelling::new(&self.shortcuts.names);
        let one = |(a, b): (&HotKeyAction, HotKeyBinding)| {
            let view = json!({
                "text": spelling.text(b), "caps": b.recorder_caps(&self.shortcuts.names), "prefix": b.recorder_prefix(),
                "refused": self.shortcuts.refused.contains(&a.key()),
            });
            (a.key(), view)
        };
        Value::Object(self.shortcuts.keys.all().map(one).collect())
    }
    /// Binds an action, or clears it with no text. Another owner is named instead of overruled.
    pub(crate) fn change_hotkey(&mut self, args: &Value) -> Option<Value> {
        let action = HotKeyAction::from_key(args["action"].as_str()?)?;
        let binding = match args["text"].as_str() {
            Some(text) => Some(HotKeySpelling::new(&self.shortcuts.names).binding(text)?),
            None => None,
        };
        let owner = binding.and_then(|b| self.hotkey_owner(b, &action));
        if owner.is_none() {
            self.set_hotkey(action, binding);
        }
        Some(json!({ "owner": owner }))
    }
    /// Another program was first.
    pub(crate) fn is_hotkey_refused(&self, action: &HotKeyAction) -> bool {
        self.shortcuts.refused.contains(&action.key())
    }
    /// Nothing runs while a recorder listens.
    pub fn pause_hotkeys(&mut self, paused: bool) {
        if paused && self.shortcuts.keys.hold_key().is_some() {
            self.cancel_dictation();
        }
        self.shortcuts.paused = paused;
        self.cx.host.records_keys(paused);
    }
    /// Who has this shortcut already: something of ours by its name, or another program.
    pub fn hotkey_owner(&self, binding: HotKeyBinding, action: &HotKeyAction) -> Option<String> {
        if let Some(owner) = self.shortcuts.keys.owner(binding, action) {
            return Some(self.hotkey_name(owner));
        }
        let taken = binding.shortcut().is_some_and(|s| self.shortcuts.center.as_ref().is_some_and(|c| !c.is_free(s)));
        taken.then(|| tr!("Windows or another app"))
    }
    pub fn hotkey_name(&self, action: &HotKeyAction) -> String {
        let row = |kind: Kind, id: &String| {
            let mut all = self.index.entries().iter();
            all.find(|e| e.kind == kind && e.bundle_id.as_ref() == Some(id)).map(|e| e.name.clone()).unwrap_or_else(|| id.clone())
        };
        match action {
            HotKeyAction::TogglePalette => tr!("App Launcher"),
            HotKeyAction::Dictation => tr!("Dictation"),
            HotKeyAction::Command(id) => ajar_core::l10n::name(id.name()),
            HotKeyAction::App(id) => row(Kind::Application, id),
            HotKeyAction::SettingsPane(id) => row(Kind::SystemSettings, id),
            HotKeyAction::SystemAction(id) => ajar_core::l10n::tr(SystemAction::name(*id)),
            HotKeyAction::WindowCommand(id) => ajar_core::l10n::name(id.name()),
            HotKeyAction::CustomWindowSize(id) => self.windows.sizes.get(*id).map_or_else(|| tr!("Custom Size"), |s| s.name.clone()),
            HotKeyAction::WindowLayout(id) => self.window_layout_name(*id),
            HotKeyAction::WindowRoom(id) => self.room_name(*id),
            HotKeyAction::ExtensionCommand(id) => self.extension_command_name(id),
            HotKeyAction::CustomCommand(id) => self.custom_command(*id).map_or_else(|| tr!("Custom Command"), |c| c.name.clone()),
            HotKeyAction::Quicklink(id) => self.quicklink(*id).map_or_else(|| tr!("Quicklink"), |q| q.name.clone()),
            HotKeyAction::QuickAction(id) => self.quick.own.get(*id).map_or_else(|| tr!("Quick Action"), |a| a.name.clone()),
            HotKeyAction::Snippet(id) => self.snippet(id).map_or_else(|| tr!("Snippet"), |s| s.snippet.name.clone()),
        }
    }
    /// A deleted app takes its row in Settings with it, so nothing else could ever clear its shortcut.
    pub(crate) fn forget_removed_apps(&mut self) {
        let listed: BTreeSet<&String> =
            self.index.entries().iter().filter(|e| e.kind == Kind::Application).filter_map(|e| e.bundle_id.as_ref()).collect();
        let missing: Vec<String> = self
            .shortcuts
            .keys
            .all()
            .filter_map(|(a, _)| if let HotKeyAction::App(id) = a { Some(id) } else { None })
            .filter(|id| !listed.contains(id))
            .cloned()
            .collect();
        if missing.is_empty() {
            return;
        }
        // A scope that was dropped leaves the app where it is, and its shortcut working.
        self.background(
            move |p| missing.into_iter().filter(|id| !p.is_installed(id)).collect::<BTreeSet<_>>(),
            |c, gone| c.shortcuts.keys.remove_where(&mut c.defaults, |a| matches!(a, HotKeyAction::App(id) if gone.contains(id))),
        );
    }
}
