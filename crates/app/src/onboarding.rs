//! The guide of the first run. It shows until it was closed once; quitting partway shows it again from the start.

use crate::{Core, Window};
use ajar_core::brand;
use ajar_core::hotkeys::{vk, Capture, HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::settings::{Key, SETTINGS_SECTIONS};
use ajar_core::tr;
use serde_json::{json, Value};
use std::time::Duration;

/// A file and no setting, so an imported or restored set of settings does not bring it back.
const MARKER: &str = "onboarded";
/// How long the keys stay down before the launcher takes over.
const CONFIRMATION: Duration = Duration::from_millis(440);
/// Where the shortcut's keys stand in a sentence, which the window sets apart.
const KEYS: &str = "\u{1}";

fn suggested() -> HotKeyBinding {
    HotKeyBinding::Combo(KeyShortcut::new(vk::SPACE, Modifiers::ALT))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Step {
    #[default]
    Welcome,
    Ready,
}
const STEPS: [Step; 2] = [Step::Welcome, Step::Ready];
impl Step {
    fn at(self) -> usize {
        STEPS.iter().position(|s| *s == self).unwrap_or(0)
    }
    fn name(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Ready => "ready",
        }
    }
}

#[derive(Default)]
pub(crate) struct Onboarding {
    is_open: bool,
    step: Step,
    /// Another program holds the shortcut.
    is_taken: bool,
    is_confirmed: bool,
    told: Value,
}

impl Core {
    /// What a start shows: the guide until it was seen, else the launcher unless we start with Windows.
    pub(crate) fn start(&mut self, in_background: bool) {
        if !self.data.join(MARKER).exists() {
            self.show_onboarding();
        } else if !in_background {
            self.show_launcher();
        }
        self.start_links();
    }
    pub(crate) fn show_onboarding(&mut self) {
        if !self.onboarding.is_open {
            self.onboarding = Onboarding { is_open: true, ..Onboarding::default() };
            self.read_login();
        }
        self.hide_palette(false);
        self.open_window(Window {
            name: "onboarding",
            title: tr!("Welcome to %@", brand::NAME),
            arg: None,
            size: (750.0, 475.0),
            is_resizable: false,
            frame: None,
        });
    }
    /// Brings the guide forward, if it is open.
    pub(crate) fn focus_onboarding(&mut self) -> bool {
        if self.onboarding.is_open {
            self.show_onboarding();
        }
        self.onboarding.is_open
    }
    pub(crate) fn quit(&mut self) {
        // Its window goes too then, which is not the same as closing it.
        self.onboarding.is_open = false;
        self.cx.host.quit();
    }

    pub(crate) fn onboarding_intent(&mut self, command: &str, args: &Value) -> Option<Value> {
        if !self.onboarding.is_open {
            return Some(Value::Null);
        }
        match command {
            "ready" => self.onboarding.told = Value::Null,
            "focused" => self.try_shortcut(),
            "blurred" => self.stop_listening(),
            "next" | "back" => {
                let at = self.onboarding.step.at();
                let to = if command == "next" { at + 1 } else { at.wrapping_sub(1) };
                if let Some(step) = STEPS.get(to).filter(|_| !self.onboarding.is_confirmed) {
                    self.stop_listening();
                    self.onboarding.step = *step;
                    self.try_shortcut();
                }
            }
            "key" | "held" => return self.settings_intent(command, args),
            "use" => {
                if !self.onboarding.is_taken {
                    self.set_hotkey(HotKeyAction::TogglePalette, Some(suggested()));
                }
            }
            "login" => self.set_setting(Key::LaunchAtLogin, args["on"].as_bool()?.into()),
            "finish" => self.cx.host.close_window("onboarding"),
            "closed" => {
                self.stop_listening();
                self.onboarding = Onboarding::default();
                // A guide that comes back is no reason to stop.
                if let Err(e) = std::fs::write(self.data.join(MARKER), "") {
                    eprintln!("onboarding: {e}");
                }
                self.show_launcher();
            }
            _ => return None,
        }
        Some(Value::Null)
    }
    /// The last step listens from the start, without a click.
    fn try_shortcut(&mut self) {
        if self.onboarding.step != Step::Ready || self.onboarding.is_confirmed {
            return;
        }
        self.listen_for(HotKeyAction::TogglePalette);
        self.look_for_owner();
    }
    /// Ours are let go of while it listens, so whoever holds it now is someone else.
    pub(crate) fn look_for_owner(&mut self) {
        self.sync_hotkeys();
        let binding = self.shortcuts.keys.get(&HotKeyAction::TogglePalette).unwrap_or_else(suggested);
        self.onboarding.is_taken = self.hotkey_owner(binding, &HotKeyAction::TogglePalette).is_some();
    }
    /// The shortcut itself was pressed while it was tried.
    pub(crate) fn confirm_shortcut(&mut self) {
        if self.onboarding.is_taken {
            return;
        }
        self.onboarding.is_confirmed = true;
        self.stop_listening();
        let wait = if self.look().animations { CONFIRMATION } else { Duration::ZERO };
        self.later(wait, |c| {
            if c.onboarding.is_confirmed {
                c.cx.host.close_window("onboarding");
            }
        });
    }

    fn shortcut_view(&self) -> Value {
        let (o, names) = (&self.onboarding, &self.shortcuts.names);
        let assigned = self.shortcuts.keys.get(&HotKeyAction::TogglePalette);
        let binding = assigned.unwrap_or_else(suggested);
        let caps = binding.recorder_caps(names);
        let modifiers = caps.len() - binding.shortcut().is_some() as usize;
        let capture = self.listening();
        let held = capture.map(|c| c.held_caps(names)).unwrap_or_default();
        let is_part = held.iter().all(|h| caps[..modifiers].contains(h));
        // Held modifiers take the shortcut's place as soon as they are no part of it.
        let (shown, pressed, joins, prefix) = if is_part {
            let down = caps.iter().enumerate().map(|(n, c)| o.is_confirmed || (n < modifiers && held.contains(c)));
            (caps.clone(), down.collect(), binding.shortcut().is_some(), binding.recorder_prefix())
        } else {
            (held.clone(), vec![true; held.len()], false, None)
        };
        let text = |b: HotKeyBinding| b.caps(names).join(" ");
        let notice = if let Some((binding, owner)) = capture.and_then(Capture::conflict) {
            json!({ "keys": text(binding), "title": tr!("%@ is used by %@", KEYS, owner), "detail": tr!("Press a different shortcut."), "warns": true })
        } else if o.is_taken {
            json!({ "keys": text(binding), "title": tr!("%@ is already in use", KEYS), "warns": true,
                    "detail": tr!("Disable or change it where it’s assigned to use it in %@.", brand::NAME) })
        } else if assigned.is_none() {
            json!({ "keys": text(binding), "title": tr!("Open %@ with %@?", brand::NAME, KEYS), "warns": false,
                    "detail": tr!("It’s free on this PC, and you can change it anytime."), "use": tr!("Use %@", KEYS) })
        } else {
            Value::Null
        };
        let ready = assigned.is_some() && !o.is_taken;
        json!({
            "caps": shown, "prefix": prefix, "pressed": pressed, "joins": joins, "space": tr!("Space"),
            "bound": assigned.is_some() || !held.is_empty(), "confirmed": o.is_confirmed, "ready": ready, "notice": notice,
            "title": if ready { tr!("Try Your Shortcut") } else { tr!("Set Up Your Launcher") },
            "text": if ready {
                tr!("Press %@ to open %@, or type a new shortcut.", KEYS, brand::NAME)
            } else {
                tr!("Type the shortcut you want to open %@ with.", brand::NAME)
            },
            "keys": text(binding), "label": tr!("Launcher shortcut"),
        })
    }
    pub(crate) fn sync_onboarding(&mut self) {
        if !self.onboarding.is_open {
            return;
        }
        let step = self.onboarding.step;
        let tabs = SETTINGS_SECTIONS.iter().filter(|s| matches!(s.0, "Launcher" | "Features")).rev().flat_map(|s| s.1);
        let symbols: Vec<&str> = tabs.filter(|t| self.has_page(**t)).map(|t| t.symbol()).chain(["keyboard"]).collect();
        let view = json!({
            "step": step.name(), "at": step.at(), "steps": STEPS.len(), "back": step.at() > 0,
            "shortcut": if step == Step::Ready { self.shortcut_view() } else { Value::Null },
            "login": self.defaults.bool(Key::LaunchAtLogin), "symbols": symbols,
            "words": {
                "title": tr!("Welcome to %@", brand::NAME), "text": tr!("Everything on your PC, one keystroke away."),
                "back": tr!("Back"), "next": tr!("Next"), "start": tr!("Get Started"), "login": tr!("Launch at login"),
            },
        });
        if self.onboarding.told != view {
            self.cx.host.emit("onboarding", "step", view.clone());
            self.onboarding.told = view;
        }
    }
}
