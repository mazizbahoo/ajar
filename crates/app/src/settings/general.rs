//! Settings › General.

use super::{Line, Page};
use crate::dialog::{Dialog, Role, Tone};
use crate::hotkeys::HyperStatus;
use crate::Core;
use ajar_core::hotkeys::{HotKeyAction, HyperKey, Modifiers, QuickPress};
use ajar_core::l10n::tr;
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use ajar_core::tr;
use serde_json::{json, Value};

/// Each language names itself, so someone who picked the wrong one can still find their own.
pub(crate) const LANGUAGES: [(&str, &str); 9] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("zh-Hans", "简体中文"),
];

fn named<const N: usize>(all: [(&str, String); N]) -> Vec<(Value, String)> {
    all.into_iter().map(|(raw, title)| (raw.into(), title)).collect()
}
pub(crate) fn hyper_title(key: HyperKey) -> String {
    match key {
        HyperKey::CapsLock => "Caps Lock".into(),
        HyperKey::Modifier(key) => {
            let cap = key.modifier().cap();
            if key.is_left() { tr!("Left %@", cap) } else { tr!("Right %@", cap) }
        }
    }
}

impl Page<'_> {
    pub(super) fn general(&mut self) {
        let c = self.c;
        self.group("Global Shortcuts").line(Line::new("Show Launcher").recorder(c, HotKeyAction::TogglePalette));

        let languages = LANGUAGES.iter().map(|(raw, title)| json!({ "value": raw, "title": title })).collect();
        self.group("General")
            .line(Line::new("Language").pick(c.look().language.into(), languages, |c, v| c.set_setting(Key::Language, v.clone())))
            .line(
                Line::new("Welcome guide")
                    .sub(tr!("The steps %@ showed on first launch.", ajar_core::brand::NAME))
                    .button(tr!("Show Again"), Core::show_onboarding),
            )
            .line(Line::new("Launch at login").switch(c, Key::LaunchAtLogin))
            .line(Line::new("Show in system tray").sub(tr!("Shortcuts still work when the tray icon is hidden.")).switch(c, Key::ShowInMenuBar))
            .line(
                Line::new("Automatically check for updates")
                    .sub(tr!("You can still check for updates manually."))
                    .switch(c, Key::AutomaticallyCheckForUpdates),
            )
            .line(Line::new("Pop to Root Search").sub(tr!("After the launcher closes.")).choice(
                c,
                Key::PopToRootTimeout,
                [0, 5, 15, 30, 60, 90]
                    .map(|s| (s.into(), if s == 0 { tr!("Immediately") } else { tr!("After %@ seconds", s.to_string()) }))
                    .into(),
            ))
            .line(Line::new("Escape Key Behavior").sub(tr!("When the search field is empty.")).choice(
                c,
                Key::EscapeKeyBehavior,
                named([
                    ("navigateBackOrClose", tr!("Navigate back or close window")),
                    ("closeAndPopToRoot", tr!("Close window and pop to root")),
                ]),
            ));
        if c.can_switch_layouts() {
            let mut options = vec![(Value::Null, tr!("None"))];
            options.extend(c.settings.layouts.iter().map(|l| (l.0.as_str().into(), l.1.clone())));
            // One that was removed stays listed, so it is plain what was chosen.
            let chosen = c.defaults.get(Key::AutoSwitchInputSource);
            if !options.iter().any(|o| o.0 == *chosen) {
                options.push((chosen.clone(), chosen.as_str().unwrap_or_default().into()));
            }
            self.line(
                Line::new("Auto-switch input source").sub(tr!("While the launcher is open.")).choice(c, Key::AutoSwitchInputSource, options),
            );
        }

        self.group("Appearance").line(Line::new("Appearance").choice(
            c,
            Key::Appearance,
            named([("system", tr!("System")), ("light", tr!("Light")), ("dark", tr!("Dark"))]),
        ));
        self.background()
            .line(Line::new("Icon style").choice(c, Key::IconStyle, named([("system", tr!("System")), ("colorful", tr!("Colorful"))])))
            .line(Line::new("Show animations").switch(c, Key::AnimationsEnabled));
        let sizes = [("standard", tr!("Default"), 11), ("large", tr!("Large"), 14), ("larger", tr!("Larger"), 17)]
            .map(|(value, title, points)| json!({ "value": value, "title": title, "text": "Aa", "points": points }));
        self.line(
            Line::new("Interface size").sub(tr!("Resizes the launcher and its panels, but not Settings.")).control(
                json!({ "k": "segments", "value": c.defaults.get(Key::InterfaceSize), "options": sizes }),
                |c, v| c.set_setting(Key::InterfaceSize, v.clone()),
            ),
        );
        let modes = [(true, tr!("Compact")), (false, tr!("Expanded"))].map(|(value, title)| json!({ "value": value, "title": title }));
        self.line(Line::new("Window mode").sub(tr!("Choose how the launcher opens.")).with("top", true).control(
            json!({ "k": "modes", "value": c.defaults.bool(Key::CompactMode), "options": modes }),
            |c, v| c.set_setting(Key::CompactMode, v.clone()),
        ))
        .line(Line::new("Follow the cursor across displays").switch(c, Key::OpenOnCursorScreen))
        .line(
            Line::new("Drag to move the launcher")
                .sub(tr!("Move the launcher by dragging the search bar."))
                .switch(c, Key::PaletteDraggable),
        );

        if c.defaults.bool(Key::CompactMode) {
            self.compact_shortcuts();
        }
        self.hyper_key();

        let styles = [("system", tr!("System"), c.calc.system), ("english", tr!("English"), ajar_core::calc::NumberFormat::ENGLISH)]
            .map(|(raw, title, format)| (raw, format!("{title} ({})", format.localized("1,234,567.89"))));
        self.group("Calculator").line(
            Line::new("Number format").sub(tr!("With a decimal comma, use ; to separate arguments.")).choice(c, Key::CalcNumberStyle, named(styles)),
        );

        self.group("Search")
            .line(
                Line::new("Show suggestions")
                    .sub(tr!("Shows your most-used items when the search field is empty."))
                    .switch(c, Key::LauncherShowsSuggestions),
            )
            .line(Line::new("Search sensitivity").sub(tr!("A lower value allows less exact matches.")).choice(
                c,
                Key::RootSearchSensitivity,
                named([("low", tr!("Low")), ("medium", tr!("Medium")), ("high", tr!("High"))]),
            ))
            .line(
                Line::new("Learned ranking")
                    .sub(tr!("Learned privately from the results you pick."))
                    .button(tr!("Reset…"), Core::reset_ranking)
                    .dangerous()
                    .off(c.ranking.is_empty()),
            );

        let links = c.defaults.list(Key::AllowedDeepLinks);
        self.group("Deeplinks").footer(tr!("Commands you chose Always Allow for when a link asked to run them."));
        if links.is_empty() {
            self.line(Line::note(tr!("None. A link from another app or a web page asks before it runs a command.")));
        }
        self.lines(links.into_iter().map(|link| {
            let name = c.name_of_link(&link);
            let key = link.clone();
            Line::item(&key, name.clone()).remove(tr!("Ask before a link runs %@", name), move |c| {
                let mut all = c.defaults.list(Key::AllowedDeepLinks);
                all.retain(|l| *l != link);
                c.set_setting(Key::AllowedDeepLinks, all.into());
            })
        }));
    }

    /// Ours: what the launcher and its panels stand on.
    fn background(&mut self) -> &mut Self {
        let c = self.c;
        let options = named([
            ("followWindows", tr!("Follow Windows")),
            ("translucent", tr!("Translucent")),
            ("solid", tr!("Solid")),
        ]);
        let wants = c.defaults.str(Key::Background);
        let line = Line::new("Background").choice(c, Key::Background, options);
        let a = &c.appearance;
        self.line(if a.high_contrast && wants != "solid" {
            line.sub(tr!("Solid while a contrast theme is on."))
        } else if !a.transparency && wants == "translucent" {
            line.sub(tr!("Solid for now: transparency effects are off in Windows, under Personalization › Colors."))
        } else if !a.transparency && wants == "followWindows" {
            line.sub(tr!("Solid, as transparency effects are off in Windows."))
        } else {
            line
        })
    }

    fn compact_shortcuts(&mut self) {
        let c = self.c;
        let all: Vec<CommandId> = c.chosen_bar_commands();
        let option = |id: CommandId| {
            json!({ "value": id.raw(), "title": tr(id.name()), "icon": Icon::symbol(id.symbol()),
                    "section": (!c.offers(id)).then(|| tr!("Off")) })
        };
        // One that is off stays on offer, so its place is ready the moment it is turned on.
        let sorted = |mut ids: Vec<CommandId>| {
            ids.sort_by_key(|id| !c.offers(*id));
            ids.into_iter().map(option).collect::<Vec<_>>()
        };
        self.group("Compact Shortcuts");
        if c.compact_shows_widgets() {
            self.footer(tr!("Turn off “Show Widgets in Compact Mode” in Widgets to see these shortcuts."));
        }
        for (i, id) in all.iter().copied().enumerate() {
            let others = CommandId::COMPACT_BAR.into_iter().filter(|o| *o == id || !all.contains(o)).collect();
            let swap = |to: isize| {
                move |c: &mut Core| {
                    c.change_bar(|all| {
                        let Some(at) = all.iter().position(|a| *a == id) else { return };
                        if let Some(to) = at.checked_add_signed(to).filter(|to| *to < all.len()) {
                            all.swap(at, to);
                        }
                    })
                }
            };
            let menu = json!({ "k": "pick", "value": id.raw(), "options": sorted(others), "plain": true });
            let mut line = Line::bar(id.raw()).control(menu, move |c, v| {
                let Some(new) = v.as_str().and_then(CommandId::from_raw) else { return };
                c.change_bar(|all| {
                    if let Some(at) = all.iter().position(|a| *a == id).filter(|_| !all.contains(&new)) {
                        all[at] = new;
                    }
                });
            });
            if !c.offers(id) {
                line = line.text(tr!("Off"));
            }
            self.line(
                line.gap()
                    .glyph("chevron.up", tr!("Move Up"), swap(-1))
                    .off(i == 0)
                    .glyph("chevron.down", tr!("Move Down"), swap(1))
                    .off(i + 1 == all.len())
                    .glyph("minus.circle.fill", tr!("Remove"), move |c| c.change_bar(|all| all.retain(|a| *a != id)))
                    .dangerous(),
            );
        }
        let rest = CommandId::COMPACT_BAR.into_iter().filter(|o| !all.contains(o)).collect();
        let add = json!({ "k": "pick", "title": tr!("Add Shortcut"), "symbol": "plus", "options": sorted(rest), "plain": true });
        self.line(
            Line::bar("add")
                .control(add, |c, v| {
                    let Some(new) = v.as_str().and_then(CommandId::from_raw) else { return };
                    c.change_bar(|all| {
                        if all.len() < CommandId::COMPACT_BAR_LIMIT && !all.contains(&new) {
                            all.push(new);
                        }
                    });
                })
                .off(all.len() >= CommandId::COMPACT_BAR_LIMIT),
        );
    }

    fn hyper_key(&mut self) {
        let c = self.c;
        let key = HyperKey::from_raw(c.defaults.str(Key::HyperKey));
        let caps = Modifiers::hyper(c.defaults.bool(Key::HyperKeyIncludesShift)).caps(None).join("+");
        let mut options = vec![json!({ "value": "none", "title": tr!("None") })];
        options.extend(HyperKey::all().map(|k| json!({ "value": k.raw(), "title": hyper_title(k) })));
        let told = match key {
            None => tr!("Use one key to hold %@ together.", caps),
            Some(key) => tr!("%@ sends %@, shown as ✦ in shortcuts.", hyper_title(key), caps),
        };
        self.group("Hyper Key").line(Line::new("Hyper Key").sub(told).pick(key.map_or("none", HyperKey::raw).into(), options, |c, v| {
            if *v != *c.defaults.get(Key::HyperKey) {
                c.set_setting(Key::HyperKey, v.clone());
                // What a quick press does was chosen for the other key.
                c.set_setting(Key::HyperKeyQuickPress, QuickPress::Nothing.raw().into());
            }
        }));
        if key.is_some() {
            let (title, tone, detail) = match c.shortcuts.hyper_status {
                HyperStatus::Off => (tr!("Off"), "danger", None),
                HyperStatus::Active => (tr!("Active"), "success", None),
                HyperStatus::Unavailable => {
                    (tr!("Unavailable"), "danger", Some(tr!("Windows did not let the Hyper Key be turned on.")))
                }
            };
            let line = detail.into_iter().fold(Line::new("Status").status(title, tone), Line::sub);
            let shown = c.settings.diagnostics.is_some();
            self.line(line.button(if shown { tr!("Hide Diagnostics") } else { tr!("Diagnostics…") }, move |c| {
                if shown { c.settings.diagnostics = None } else { c.look_for_conflicts() }
            }));
        }
        if let Some(key) = key.filter(|k| k.has_original_function()) {
            let title = hyper_title(key);
            self.line(Line::new("Quick Press").sub(tr!("When you press and release %@ on its own.", title)).choice(
                c,
                Key::HyperKeyQuickPress,
                named([
                    (QuickPress::Nothing.raw(), tr!("Does Nothing")),
                    (QuickPress::OriginalKey.raw(), tr!("Toggle %@", title)),
                    (QuickPress::Escape.raw(), tr!("Trigger Escape")),
                ]),
            ));
        }
        // Another choice moves the shortcuts recorded with it, so there has to be a key first.
        self.line(Line::new("Include Shift").dim(key.is_none()).switch(c, Key::HyperKeyIncludesShift));
        if let (Some(key), Some(found)) = (key, &c.settings.diagnostics) {
            self.diagnostics(key, found);
        }
    }
    fn diagnostics(&mut self, key: HyperKey, found: &ajar_platform::HyperConflicts) {
        let active = self.c.shortcuts.hyper_status == HyperStatus::Active;
        let (yes, no) = ((tr!("Yes"), "success"), (tr!("No"), "danger"));
        let list = |line: Line, all: &[String], tone: &'static str| {
            if all.is_empty() { line.status(tr!("None"), "success") } else { all.iter().fold(line, |l, a| l.status(a.clone(), tone)) }
        };
        let (told, tone) = if active { yes } else { no };
        self.group("Hyper Key Diagnostics")
            .line(Line::item("active", tr!("Active")).status(told, tone))
            .line(Line::item("key", tr!("Active Key")).status(if active { hyper_title(key) } else { tr!("None") }, if active { "success" } else { "danger" }))
            .line(list(Line::item("apps", tr!("Conflicting Apps")).sub(tr!("Apps running now that also remap keys.")), &found.apps, "warning"));
        if !found.remapped_by.is_empty() {
            let line = Line::item("remapped", tr!("Remapped by Another App"));
            self.line(list(line.sub(tr!("%@ is turned into another key before the Hyper Key sees it.", hyper_title(key))).with("wrap", true), &found.remapped_by, "danger"));
        }
        self.line(Line::bar("again").button(tr!("Restart Hyper Key"), Core::restart_hyper).button(tr!("Refresh"), Core::look_for_conflicts));
    }
}

impl Core {
    pub(super) fn look_for_conflicts(&mut self) {
        let Some(key) = HyperKey::from_raw(self.defaults.str(Key::HyperKey)) else { return };
        self.background(move |p| p.hyper_conflicts(key.vk()), |c, found| c.settings.diagnostics = Some(found));
    }
    /// Lets the key go and takes it again.
    fn restart_hyper(&mut self) {
        self.shortcuts.restart_hyper();
        self.look_for_conflicts();
    }
    /// What the compact bar was given, whether it is switched on or not.
    pub(crate) fn chosen_bar_commands(&self) -> Vec<CommandId> {
        let stored = self.defaults.list(Key::CompactBarCommands);
        CommandId::compact_bar_commands(&stored).unwrap_or_else(|| {
            use CommandId::*;
            vec![ClipboardHistory, SearchEmoji, SearchFiles, SearchQuicklinks]
        })
    }
    fn change_bar(&mut self, change: impl FnOnce(&mut Vec<CommandId>)) {
        let mut all = self.chosen_bar_commands();
        change(&mut all);
        let all: Vec<&str> = all.into_iter().map(CommandId::raw).collect();
        self.set_setting(Key::CompactBarCommands, all.into());
    }
    pub(crate) fn name_of_link(&self, link: &str) -> String {
        CommandId::from_raw(link).map_or_else(|| link.to_owned(), |id| tr(id.name()))
    }
    /// With one layout there is nothing to change to.
    pub(super) fn can_switch_layouts(&self) -> bool {
        self.settings.layouts.len() > 1 || self.defaults.get(Key::AutoSwitchInputSource).is_string()
    }
    fn reset_ranking(&mut self) {
        let dialog = Dialog::confirm(tr!("Reset learned launcher ranking?"), tr!("Reset Ranking"), Role::Destructive)
            .message(tr!("%@ will relearn your preferred results as you use the launcher.", ajar_core::brand::NAME))
            .symbol("arrow.counterclockwise", Tone::Danger);
        self.confirm(dialog, |c| c.ranking.reset_all());
    }
}
