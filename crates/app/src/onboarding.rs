//! The guide of the first run. It shows until it was closed once; quitting partway shows it again from the start.

use crate::backup::{file_name, Raycast};
use crate::settings::backup::raycast_choices;
use crate::settings::{Act, Line};
use crate::{Core, Intro, Window};
use ajar_core::backup::report::Report;
use ajar_core::brand;
use ajar_core::hotkeys::{vk, Capture, HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::settings::{Key, SettingsTab, SETTINGS_SECTIONS};
use ajar_core::tr;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

/// A file and no setting, so an imported or restored set of settings does not bring it back.
const MARKER: &str = "onboarded";
/// How long the keys stay down before the launcher takes over.
/// Longer than the opening and the making of its two windows.
const PATIENCE: Duration = Duration::from_secs(12);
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
    Import,
    Ready,
}
const STEPS: [Step; 3] = [Step::Welcome, Step::Import, Step::Ready];
impl Step {
    fn at(self) -> usize {
        STEPS.iter().position(|s| *s == self).unwrap_or(0)
    }
    fn name(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Import => "import",
            Self::Ready => "ready",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Opening {
    /// The guide waits for its page, to know where the logo lands.
    Waits,
    Plays,
    /// The cover opens over the guide.
    Opens,
    #[default]
    Over,
}
#[derive(Default)]
pub(crate) struct Onboarding {
    opening: Opening,
    is_open: bool,
    step: Step,
    /// Another program holds the shortcut.
    is_taken: bool,
    is_confirmed: bool,
    raycast: Raycast,
    /// What the import brought, once it is done.
    report: Option<Report>,
    /// Files are held over the window.
    is_over: bool,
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
        self.apply_update_checks(crate::updates::STARTUP);
        self.report_update();
    }
    pub(crate) fn show_onboarding(&mut self) {
        if self.onboarding.opening != Opening::Over {
            return;
        }
        let is_new = !self.onboarding.is_open;
        if is_new {
            self.onboarding = Onboarding { is_open: true, ..Onboarding::default() };
            self.read_login();
        }
        self.hide_palette(false);
        let window = Window {
            name: "onboarding",
            title: tr!("Welcome to %@", brand::NAME),
            arg: None,
            size: (750.0, 475.0),
            is_resizable: false,
            frame: None,
        };
        if is_new && self.look().animations && self.cx.host.introduce(Intro::Prepare(window.clone())) {
            self.onboarding.opening = Opening::Waits;
            // Whatever goes wrong with the show, the guide comes.
            return self.later(PATIENCE, Core::end_opening);
        }
        self.open_window(window);
    }
    /// Its page is drawn, and its logo is here.
    fn play_opening(&mut self, x: f64, y: f64) {
        if self.onboarding.opening == Opening::Waits {
            self.onboarding.opening = Opening::Plays;
            self.cx.host.introduce(Intro::Play { x, y });
        }
    }
    fn end_opening(&mut self) {
        let was = std::mem::take(&mut self.onboarding.opening);
        if matches!(was, Opening::Waits | Opening::Plays) {
            self.cx.host.introduce(Intro::Reveal);
        }
        if was != Opening::Over {
            self.cx.host.introduce(Intro::End);
        }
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
            "drawn" => self.play_opening(args["x"].as_f64()?, args["y"].as_f64()?),
            // The logo is where it belongs.
            "landed" => {
                if self.onboarding.opening == Opening::Plays {
                    self.onboarding.opening = Opening::Opens;
                    self.cx.host.introduce(Intro::Reveal);
                }
            }
            "introduced" => self.end_opening(),
            "focused" => self.try_shortcut(),
            "blurred" => self.stop_listening(),
            "next" | "back" => {
                let at = self.onboarding.step.at();
                let to = if command == "next" { at + 1 } else { at.wrapping_sub(1) };
                if let Some(step) = STEPS.get(to).filter(|_| !self.onboarding.is_confirmed && !self.onboarding.raycast.importing) {
                    self.stop_listening();
                    self.onboarding.step = *step;
                    self.try_shortcut();
                }
            }
            "key" | "held" => return self.settings_intent(command, args),
            "choose" => self.choose_guide_file(None),
            "forget" => {
                if !self.onboarding.raycast.importing {
                    (self.onboarding.raycast, self.onboarding.report) = Default::default();
                }
            }
            "import" => self.import_in_guide(),
            "act" => {
                // What it was pressed on may be gone.
                if let Some(act) = self.import_lines().1.remove(args["id"].as_str()?) {
                    act(self, &args["value"]);
                }
            }
            "use" => {
                if !self.onboarding.is_taken {
                    self.set_hotkey(HotKeyAction::TogglePalette, Some(suggested()));
                }
            }
            "login" => self.set_setting(Key::LaunchAtLogin, args["on"].as_bool()?.into()),
            "finish" => self.cx.host.close_window("onboarding"),
            "closed" => {
                self.end_opening();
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
    pub(crate) fn guide_raycast(&mut self) -> &mut Raycast {
        &mut self.onboarding.raycast
    }
    /// The file, or none to ask for one.
    fn choose_guide_file(&mut self, file: Option<String>) {
        if self.onboarding.step != Step::Import || self.onboarding.raycast.importing {
            return;
        }
        match file {
            Some(file) => self.take_raycast_file(Core::guide_raycast, file.into()),
            None => self.choose_raycast_file(Core::guide_raycast),
        }
        self.onboarding.report = None;
    }
    /// Files dropped on the guide's window, or held over it.
    pub fn guide_files(&mut self, files: Vec<String>, is_dropped: bool) {
        let one = files.len() == 1 && self.onboarding.step == Step::Import && !self.onboarding.raycast.importing;
        self.onboarding.is_over = one && !is_dropped;
        if let (true, true, Some(file)) = (one, is_dropped, files.into_iter().next()) {
            self.choose_guide_file(Some(file));
        }
    }
    fn import_in_guide(&mut self) {
        self.import_raycast(Core::guide_raycast, |c, report| {
            if c.onboarding.is_open {
                c.onboarding.report = Some(report);
            }
        });
    }
    /// The passphrase and the choices before, the summary after.
    fn import_lines(&self) -> (Value, HashMap<String, Act>) {
        let o = &self.onboarding;
        self.lines_of(SettingsTab::Backup, |p| match (&o.report, &o.raycast) {
            (Some(report), _) => p.untitled("report").report(report),
            (None, r) if r.file.as_ref().is_some_and(|f| f.1) => {
                let line = Line::item("passphrase", tr!("Passphrase")).sub(tr!("Set during export."));
                p.untitled("form").line(line.passphrase(!r.passphrase.is_empty(), Core::guide_raycast, Core::import_in_guide));
                p.untitled("items").line(raycast_choices(&r.choices, Core::guide_raycast));
            }
            _ => {}
        })
    }
    fn import_view(&self) -> Value {
        let (o, r) = (&self.onboarding, &self.onboarding.raycast);
        let groups = self.import_lines().0["groups"].take();
        let line = |name: &str| {
            let group = groups.as_array().into_iter().flatten().find(|g| g["name"] == name);
            group.map_or(Value::Null, |g| g["lines"].clone())
        };
        let file = r.file.as_ref().map(|(file, is_export)| {
            let more = if *is_export { tr!("Choose Another File…") } else { tr!("This doesn't look like a Raycast export (.rayconfig).") };
            json!({ "name": file_name(file), "more": more, "isExport": is_export })
        });
        json!({
            "title": tr!("Import from Raycast"), "text": tr!("Bring your shortcuts, favorites, and clipboard history along."),
            "file": file, "choose": tr!("Choose File…"), "drop": tr!("Or drop a .rayconfig file here."), "over": o.is_over,
            "hint": tr!("Choose a .rayconfig file exported from Raycast v2.0 or newer."), "remove": tr!("Remove File"),
            "form": line("form"), "items": line("items"), "report": line("report"), "importing": r.importing,
            "itemsTitle": tr!("Items to import"), "count": r.choices.len(),
            "failure": match &r.told { Some(Err(e)) => Some(e), _ => None },
            "later": tr!("Optional — you can import later in Settings › Backup."),
        })
    }
    /// The buttons at the end: what each says and sends.
    fn ways_on(&self) -> (Value, Value) {
        let (o, r) = (&self.onboarding, &self.onboarding.raycast);
        let button = |title: String, sends: &str, off: bool| json!({ "title": title, "sends": sends, "off": off });
        if o.step != Step::Import {
            let last = o.step == Step::Ready;
            return (Value::Null, if last { button(tr!("Get Started"), "finish", false) } else { button(tr!("Next"), "next", false) });
        }
        if o.report.is_some() {
            return (Value::Null, button(tr!("Next"), "next", false));
        }
        let title = if r.importing { tr!("Importing…") } else { tr!("Import") };
        let is_export = r.file.as_ref().is_some_and(|f| f.1);
        let primary = if is_export { button(title, "import", !r.can_import()) } else { Value::Null };
        (button(tr!("Skip"), "next", false), primary)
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
        let (skip, primary) = self.ways_on();
        let view = json!({
            "skip": skip, "primary": primary, "busy": self.onboarding.raycast.importing,
            "import": if step == Step::Import { self.import_view() } else { Value::Null },
            "step": step.name(), "at": step.at(), "steps": STEPS.len(), "back": step.at() > 0,
            "shortcut": if step == Step::Ready { self.shortcut_view() } else { Value::Null },
            "login": self.defaults.bool(Key::LaunchAtLogin), "symbols": symbols,
            "words": {
                "title": tr!("Welcome to %@", brand::NAME), "text": tr!("Everything on your PC, one keystroke away."),
                "back": tr!("Back"), "login": tr!("Launch at login"),
            },
        });
        if self.onboarding.told != view {
            self.cx.host.emit("onboarding", "step", view.clone());
            self.onboarding.told = view;
        }
    }
}
