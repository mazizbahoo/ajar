use super::{HotKeyAction, HotKeyBinding, KeyShortcut, ModifierKey};
use crate::settings::Defaults;
use std::collections::{BTreeMap, BTreeSet};

/// Every binding. What is kept is one setting per action, so nothing else can drift from it.
#[derive(Debug, Default)]
pub struct HotKeys {
    bindings: BTreeMap<HotKeyAction, HotKeyBinding>,
    /// Dictation is held to talk, so its key belongs to it alone.
    holds: Option<HotKeyAction>,
}
impl HotKeys {
    pub fn load(defaults: &Defaults) -> Self {
        let read = |key: &String| {
            let action = HotKeyAction::from_key(key)?;
            let binding = serde_json::from_str(defaults.raw(key)?.as_str()?).ok()?;
            Some((action, binding))
        };
        Self { bindings: defaults.keys().filter_map(read).collect(), holds: None }
    }
    pub fn set_hold(&mut self, action: Option<HotKeyAction>) {
        self.holds = action;
    }
    /// The modifier that is held and not tapped.
    pub fn hold_key(&self) -> Option<ModifierKey> {
        self.get(self.holds.as_ref()?)?.hold_key()
    }
    pub fn get(&self, action: &HotKeyAction) -> Option<HotKeyBinding> {
        self.bindings.get(action).copied()
    }
    pub fn all(&self) -> impl Iterator<Item = (&HotKeyAction, HotKeyBinding)> {
        self.bindings.iter().map(|(a, b)| (a, *b))
    }
    pub fn set(&mut self, defaults: &mut Defaults, action: HotKeyAction, binding: Option<HotKeyBinding>) {
        let key = action.key();
        match binding {
            Some(b) => {
                defaults.set_raw(&key, serde_json::to_string(&b).expect("a binding is plain data").into());
                self.bindings.insert(action, b);
            }
            None => {
                defaults.remove_raw(&key);
                self.bindings.remove(&action);
            }
        }
    }
    /// Drops what is bound to things that are gone for good.
    pub fn remove_where(&mut self, defaults: &mut Defaults, gone: impl Fn(&HotKeyAction) -> bool) {
        let all: Vec<HotKeyAction> = self.bindings.keys().filter(|a| gone(a)).cloned().collect();
        all.into_iter().for_each(|a| self.set(defaults, a, None));
    }
    /// The other action that has this shortcut, or one too close to it.
    pub fn owner(&self, binding: HotKeyBinding, excluding: &HotKeyAction) -> Option<&HotKeyAction> {
        let holds = |a: &HotKeyAction, b: HotKeyBinding| self.holds.as_ref() == Some(a) && b.hold_key().is_some();
        let clashes = |(a, b): &(&HotKeyAction, HotKeyBinding)| {
            *a != excluding && binding.conflicts(*b, holds(excluding, binding) || holds(a, *b))
        };
        self.all().find(clashes).map(|(a, _)| a)
    }
    /// Include Shift changes the Hyper chord, and a recorded shortcut has the old one in it.
    pub fn retarget_hyper(&mut self, defaults: &mut Defaults, includes_shift: bool) {
        for action in self.bindings.keys().cloned().collect::<Vec<_>>() {
            let Some(shortcut) = self.get(&action).and_then(HotKeyBinding::shortcut) else { continue };
            let moved = HotKeyBinding::Combo(shortcut.retargeting_hyper(includes_shift));
            // One that would collide stays, for the second of two could never be pressed.
            if moved != HotKeyBinding::Combo(shortcut) && self.owner(moved, &action).is_none() {
                self.set(defaults, action, Some(moved));
            }
        }
    }
    /// What Windows should hold for us. One that isn't allowed is left to the other apps instead of swallowed.
    pub fn combos(&self, allows: impl Fn(&HotKeyAction) -> bool) -> BTreeMap<String, KeyShortcut> {
        self.all().filter(|(a, _)| allows(a)).filter_map(|(a, b)| Some((a.key(), b.shortcut()?))).collect()
    }
    /// The modifiers alone to listen for.
    pub fn taps(&self, allows: impl Fn(&HotKeyAction) -> bool) -> BTreeSet<HotKeyBinding> {
        self.all().filter(|(a, b)| b.is_tap() && allows(a)).map(|(_, b)| b).collect()
    }
    pub fn action_of(&self, binding: HotKeyBinding) -> Option<&HotKeyAction> {
        self.all().find(|(_, b)| *b == binding).map(|(a, _)| a)
    }
}
