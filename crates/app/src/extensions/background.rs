//! What runs without being asked each time: commands with an interval, and the menus of the notification area.

use super::Role;
use crate::Core;
use ajar_core::extensions::source::Given;
use ajar_core::extensions::screen::Keys;
use ajar_core::extensions::{CommandRef, Mode};
use ajar_core::tr;
use serde_json::{json, Value};
use std::time::Duration;

/// More at once would be felt.
const MOST_AT_ONCE: usize = 2;
/// A clock that was changed is noticed after this long.
const LONGEST_WAIT: f64 = 3600.0;

/// One icon in the notification area.
#[derive(Debug, Clone, PartialEq)]
pub struct TrayItem {
    /// Names it to `Core::tray_opened` and `Core::tray_chosen`.
    pub id: String,
    pub tip: String,
    /// The picture's file, where there is one.
    pub icon: Option<std::path::PathBuf>,
    pub menu: Vec<TrayMenu>,
}
#[derive(Debug, Clone, PartialEq)]
pub enum TrayMenu {
    Heading(String),
    Separator,
    Item { title: String, caps: String, enabled: bool, path: Vec<usize> },
    Submenu { title: String, items: Vec<TrayMenu> },
}

fn entries(sections: &Value, at: &[usize]) -> Vec<TrayMenu> {
    let (mut all, mut n) = (vec![], 0);
    for section in sections.as_array().into_iter().flatten() {
        let mut items = vec![];
        for item in section["items"].as_array().into_iter().flatten() {
            let path: Vec<usize> = at.iter().copied().chain([n]).collect();
            n += 1;
            if item["separator"] == true {
                items.push(TrayMenu::Separator);
                continue;
            }
            let words = [item["title"].as_str(), item["subtitle"].as_str()];
            let title = words.into_iter().flatten().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ");
            items.push(match item["items"].is_array() {
                true => TrayMenu::Submenu { title, items: entries(&item["items"], &path) },
                false => {
                    let caps = Keys::read(&item["shortcut"]).map(|k| k.caps().join("+")).unwrap_or_default();
                    TrayMenu::Item { title, caps, enabled: item["enabled"] != false, path }
                }
            });
        }
        if items.is_empty() {
            continue;
        }
        if !all.is_empty() {
            all.push(TrayMenu::Separator);
        }
        all.extend(section["title"].as_str().filter(|t| !t.is_empty()).map(|t| TrayMenu::Heading(t.into())));
        all.extend(items);
    }
    all
}
fn title_at<'a>(sections: &'a Value, path: &[usize]) -> Option<&'a str> {
    let (first, rest) = path.split_first()?;
    let item = sections.as_array()?.iter().flat_map(|s| s["items"].as_array().into_iter().flatten()).nth(*first)?;
    if rest.is_empty() { item["title"].as_str() } else { title_at(&item["items"], rest) }
}

impl Core {
    // ---- By the clock

    /// Looks for the next run and sleeps until then.
    pub(crate) fn schedule_extensions(&mut self) {
        let now = self.now();
        let next = self.due_extensions().into_iter().map(|(_, at)| at).fold(f64::INFINITY, f64::min);
        if next.is_infinite() || !self.extensions_are_on() {
            self.extensions.wake = None;
            return;
        }
        let at = next.max(now + 1.0).min(now + LONGEST_WAIT);
        // The one that sleeps already is early enough.
        if self.extensions.wake.is_some_and(|w| w <= at && w > now) {
            return;
        }
        self.extensions.wake = Some(at);
        self.later(Duration::from_secs_f64(at - now), move |c| {
            if c.extensions.wake == Some(at) {
                c.extensions.wake = None;
                c.run_due_extensions();
            }
        });
    }
    /// Everything that may run by itself, but what runs right now, with the moment of its next run.
    fn due_extensions(&self) -> Vec<(CommandRef, f64)> {
        let now = self.now();
        let all = self.extensions.installed.values().flat_map(|i| {
            i.manifest.commands.iter().filter_map(move |c| {
                let due = i.record.commands.get(&c.name).cloned().unwrap_or_default().refresh.due(i.interval(&c.name)?, now);
                Some((CommandRef::new(i.id(), &*c.name), due))
            })
        });
        let is_running = |r: &CommandRef| self.extensions.quiet.iter().chain(&self.extensions.front).any(|s| s.command == *r);
        let is_near = |r: &CommandRef| self.extensions.starting.contains(r) || self.extensions.install.is_busy(&r.extension);
        all.filter(|(r, _)| !is_running(r) && !is_near(r)).collect()
    }
    /// Runs what is due by now.
    pub fn run_due_extensions(&mut self) {
        let now = self.now();
        let mut due = self.due_extensions();
        due.retain(|(_, at)| *at <= now);
        due.sort_by(|a, b| a.1.total_cmp(&b.1));
        let room = MOST_AT_ONCE.saturating_sub(self.extensions.quiet.len() + self.extensions.starting.len());
        for (command, _) in due.into_iter().take(room) {
            self.refresh_extension(&command);
        }
        self.schedule_extensions();
    }
    pub(crate) fn refresh_extension(&mut self, command: &CommandRef) {
        self.start_extension(command, Given { in_background: true, ..Given::default() }, Role::Quiet, None);
    }
    pub(crate) fn set_extension_refresh(&mut self, command: &CommandRef, on: bool) {
        if let Some(i) = self.extensions.installed.get_mut(&command.extension) {
            i.command_record(&command.command).refresh.is_on = Some(on);
        }
        self.keep_record(&command.extension);
        self.publish_extensions();
        self.schedule_extensions();
    }

    // ---- The notification area

    pub(crate) fn show_extension_in_tray(&mut self, command: &CommandRef, on: bool) {
        if let Some(i) = self.extensions.installed.get_mut(&command.extension) {
            i.command_record(&command.command).is_in_tray = on;
        }
        self.keep_record(&command.extension);
        self.sync_trays();
        if on {
            self.refresh_extension(command);
        }
        self.schedule_extensions();
    }
    /// What its menu holds is kept, so that it is there after a restart without anything running.
    pub(super) fn extension_menu_drew(&mut self, run: u64) {
        let Some(s) = self.session(run) else { return };
        let (command, told) = (s.command.clone(), &s.screen.told);
        if told["loading"] == true && told["menu"].as_array().is_none_or(Vec::is_empty) {
            return;
        }
        // A command that draws nothing wants its icon gone for now.
        let menu = (told["kind"] == "menu-bar").then(|| json!({ "title": told["title"], "tip": told["tip"], "icon": told["icon"], "menu": told["menu"] }));
        if let Some(i) = self.extensions.installed.get_mut(&command.extension) {
            i.command_record(&command.command).menu = Some(menu.unwrap_or_default());
        }
        self.keep_record(&command.extension);
        self.sync_trays();
    }
    pub(crate) fn sync_trays(&mut self) {
        let dark = self.appearance.taskbar_dark;
        let on = self.extensions_are_on();
        let all = self.extensions.installed.values().filter(|_| on).flat_map(|i| {
            i.manifest.commands.iter().filter(|c| c.mode == Mode::MenuBar).filter_map(move |c| {
                let record = i.record.commands.get(&c.name).filter(|r| r.is_in_tray)?;
                let menu = match &record.menu {
                    Some(Value::Null) => return None,
                    menu => menu.clone().unwrap_or_default(),
                };
                let text = |name: &str| menu[name].as_str().filter(|t| !t.is_empty());
                // Windows has no room for words beside an icon, so they are its tip.
                let tip = [text("title"), text("tip")].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                let picture = |v: &Value| {
                    let own = if dark { v["dark"]["file"].as_str() } else { None };
                    own.or(v["file"].as_str()).map(Into::into)
                };
                let mut items = entries(&menu["menu"], &[]);
                if items.is_empty() {
                    items.push(TrayMenu::Heading(tr!("No items")));
                }
                let command = CommandRef::new(i.id(), &*c.name);
                Some(TrayItem {
                    id: command.path(),
                    tip: if tip.is_empty() { c.title.clone() } else { format!("{} · {tip}", c.title) },
                    icon: picture(&menu["icon"]).or_else(|| i.icon_file(Some(&c.name), dark)),
                    menu: items,
                })
            })
        });
        let all: Vec<TrayItem> = all.collect();
        if all != self.extensions.trays {
            self.extensions.trays = all.clone();
            self.cx.host.show_command_trays(all);
        }
    }
    /// Its menu opens from what it showed last, and the command makes it anew meanwhile.
    pub fn tray_opened(&mut self, id: &str) {
        if let Some(command) = CommandRef::from_path(id) {
            self.start_extension(&command, Given::default(), Role::Tray, None);
        }
    }
    pub fn tray_chosen(&mut self, id: &str, path: &[usize]) {
        let Some(command) = CommandRef::from_path(id) else { return };
        let menu = self.extensions.get(&command).and_then(|(i, c)| i.record.commands.get(&c.name)?.menu.clone()).unwrap_or_default();
        let Some(title) = title_at(&menu["menu"], path).map(str::to_owned) else { return };
        self.start_extension(&command, Given::default(), Role::Tray, Some(json!({ "path": path, "title": title })));
    }
}
