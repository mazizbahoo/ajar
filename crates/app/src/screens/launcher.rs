//! Root search: favorites, suggestions, every category, and the fallbacks under a typed query.

use super::{custom_commands, files, quicklinks, Screen};
use crate::custom_commands::{command_entry, command_strip};
use crate::menu::{Menu, MenuItem};
use crate::strip::Strip;
use crate::view::{Body, Row as RowView, Section};
use crate::Core;
use ajar_core::calc::CalcResult;
use ajar_core::calendar::Event;
use ajar_core::color::{ColorFormat, ColorValue};
use ajar_core::custom_commands::CustomCommand;
use ajar_core::files::FileResult;
use ajar_core::launcher::index::Context;
use ajar_core::launcher::stores::favorite_digit;
use ajar_core::launcher::*;
use ajar_core::palette::Shortcut;
use ajar_core::quicklinks::destination::Destination;
use ajar_core::snippets::Stored;
use ajar_core::tr;
use ajar_core::widgets::Navigation;
use ajar_platform::QuitMode;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    /// The row of widgets, one line whatever stands in it.
    Widgets,
    Calc(CalcResult),
    Color(ColorValue),
    /// The meeting to join now.
    Meeting(Event),
    Entry(AppEntry),
    File(FileResult),
    Fallback(Fallback, AppEntry),
}

impl Row {
    fn id(&self) -> String {
        match self {
            Row::Widgets => "launcher-widgets".into(),
            Row::Calc(_) => "calc-card".into(),
            Row::Color(_) => "color-card".into(),
            Row::Meeting(_) => "meeting-card".into(),
            Row::Entry(e) => e.id.clone(),
            // An app can have the same path as a file that was found.
            Row::File(f) => format!("file-{}", f.path),
            Row::Fallback(f, _) => format!("fallback-{}", f.id()),
        }
    }
    /// What Favorites keeps it by, for a row that can be one.
    fn favorite_key(&self) -> Option<String> {
        match self {
            Row::Entry(e) if !e.is_query_driven() && e.kind != Kind::Meeting => Some(e.preference_key().into()),
            Row::File(f) => Some(f.favorite_key()),
            _ => None,
        }
    }
}

/// Root search's rows for one query, kept until something they were made from moves.
#[derive(Default)]
pub struct Rows {
    pub rows: Vec<Row>,
    /// Section titles with the row each starts at, and whether it carries the gear.
    sections: Vec<(String, usize, bool)>,
    /// Favorites start here, after whatever card leads.
    first: usize,
    favorites: usize,
}
impl Rows {
    /// A row's place among the favorites.
    fn favorite(&self, i: usize) -> Option<usize> {
        i.checked_sub(self.first).filter(|i| *i < self.favorites)
    }
}

type CacheKey = (String, [u64; 8]);
#[derive(Default)]
pub struct Cache(std::cell::RefCell<Option<(CacheKey, Arc<Rows>)>>);

fn rows(c: &Core) -> Arc<Rows> {
    // Suggestions and usage move with time, but no faster than anyone could see.
    let minute = (c.now() / 60.0) as u64;
    let moved = [
        c.index.revision,
        c.defaults.revision,
        c.ranking.revision,
        c.calc.rates.revision,
        c.calc.region_revision,
        c.files.revision,
        c.calendar.revision,
        minute,
    ];
    let key = (format!("{}\0{}", c.palette.query(), c.palette.argument_entry.as_deref().unwrap_or("")), moved);
    if let Some((k, rows)) = &*c.launcher_cache.0.borrow() {
        if *k == key {
            return rows.clone();
        }
    }
    let made = Arc::new(build(c));
    *c.launcher_cache.0.borrow_mut() = Some((key, made.clone()));
    made
}

fn ordered(c: &Core) -> Results {
    c.index.ordered(
        c.palette.query(),
        &Context { defaults: &c.defaults, ranking: &c.ranking, now: c.now(), has_hot_key: &|e| c.hotkey_caps(e).is_some() },
    )
}

fn build(c: &Core) -> Rows {
    let query = c.palette.query();
    let mut out = Rows::default();
    // Alone, even when it is hidden from search: the shortcut that asked for its values must be answered.
    if let Some(asking) = asking(c) {
        out.sections.push((tr!("Results"), 0, false));
        out.rows.push(Row::Entry(asking));
        add_fallbacks(c, query, &mut out);
        return out;
    }
    if !c.widget_slots().is_empty() {
        out.sections.push((String::new(), 0, false));
        out.rows.push(Row::Widgets);
    }
    let r = ordered(c);
    // The answer to what was typed leads, whatever else matches it.
    if let Some(result) = c.answer(query) {
        out.sections.push((tr!("Calculator"), 0, false));
        out.rows.push(Row::Calc(result));
    } else if let Some(color) = ColorValue::parse(query) {
        out.sections.push((tr!("Color"), 0, false));
        out.rows.push(Row::Color(color));
    } else if let Some(meeting) = c.carded_meeting().filter(|_| query.trim().is_empty()) {
        out.sections.push((tr!("Meeting"), out.rows.len(), false));
        out.rows.push(Row::Meeting(meeting.clone()));
    }
    out.first = out.rows.len();
    let mut r = r;
    // A typed web address leads: nothing the index holds answers it better.
    if let Some(browser) = open_in_browser(query).filter(|b| Visibility::load(&c.defaults).is_visible(b)) {
        r.entries.insert(r.favorites + r.meetings + r.suggestions, browser);
        r.matches += 1;
    }
    let mut entries = r.entries.into_iter();
    let apps: Vec<AppEntry> = entries.by_ref().take(r.favorites).collect();
    out.rows.extend(favorites(c, query, apps));
    out.favorites = out.rows.len() - out.first;
    if out.favorites > 0 {
        out.sections.push((tr!("Favorites"), out.first, false));
    }
    let mut lead = |out: &mut Rows, title: &str, n: usize| {
        if n > 0 {
            out.sections.push((title.into(), out.rows.len(), false));
            out.rows.extend(entries.by_ref().take(n).map(Row::Entry));
        }
    };
    lead(&mut out, &Kind::Meeting.section_title(), r.meetings);
    lead(&mut out, &tr!("Suggestions"), r.suggestions);
    lead(&mut out, &tr!("Results"), r.matches);
    let rest: Vec<AppEntry> = entries.collect();
    for kind in Kind::SECTION_ORDER {
        let start = out.rows.len();
        out.rows.extend(rest.iter().filter(|e| e.kind == kind).cloned().map(Row::Entry));
        if out.rows.len() > start {
            out.sections.push((kind.section_title(), start, false));
        }
    }
    let found = c.launcher_files(query);
    if !found.is_empty() {
        out.sections.push((tr!("Files"), out.rows.len(), false));
        out.rows.extend(found.into_iter().map(Row::File));
    }
    add_fallbacks(c, query, &mut out);
    out
}
/// The row a shortcut opened root search for, while its name is what is typed.
fn asking(c: &Core) -> Option<AppEntry> {
    let entry = c.palette.argument_entry.as_deref()?;
    if let Some(command) = ajar_core::extensions::CommandRef::from_entry_id(entry) {
        return c.extension_entry(&command).filter(|e| e.name == c.palette.query());
    }
    let command = c.custom_command_of(entry)?;
    (command.name == c.palette.query()).then(|| command_entry(command))
}
fn add_fallbacks(c: &Core, query: &str, out: &mut Rows) {
    let fallbacks = c.fallbacks(query);
    if !fallbacks.is_empty() {
        out.sections.push((Fallback::section_title(query, 72), out.rows.len(), true));
        out.rows.extend(fallbacks.into_iter().map(|(f, e)| Row::Fallback(f, e)));
    }
}

fn open_in_browser(query: &str) -> Option<AppEntry> {
    let Some(Destination::Web(url)) = Destination::detect(query, "") else { return None };
    let mut e = AppEntry::command(CommandId::OpenInBrowser);
    (e.target, e.subtitle) = (url, Some(tr!("URL")));
    Some(e)
}

/// Apps and files in the one order the user gave them.
fn favorites(c: &Core, query: &str, apps: Vec<AppEntry>) -> Vec<Row> {
    let files = if query.trim().is_empty() { c.favorite_files() } else { vec![] };
    if files.is_empty() {
        return apps.into_iter().map(Row::Entry).collect();
    }
    let mut rows: Vec<Row> = apps.into_iter().map(Row::Entry).chain(files.into_iter().map(Row::File)).collect();
    let keys = Favorites::keys(&c.defaults);
    rows.sort_by_key(|r| r.favorite_key().and_then(|k| keys.iter().position(|x| *x == k)));
    rows
}

/// More than anyone scrolls through; the rest is a keystroke away.
const SENT: usize = 600;

pub struct Launcher;

impl Launcher {
    fn entry(&self, c: &Core, i: usize) -> Option<AppEntry> {
        match rows(c).rows.get(i) {
            Some(Row::Entry(e)) => Some(e.clone()),
            _ => None,
        }
    }
    fn calc(&self, c: &Core, i: usize) -> Option<CalcResult> {
        match rows(c).rows.get(i) {
            Some(Row::Calc(r)) => Some(r.clone()),
            _ => None,
        }
    }
    fn file(&self, c: &Core, i: usize) -> Option<FileResult> {
        match rows(c).rows.get(i) {
            Some(Row::File(f)) => Some(f.clone()),
            _ => None,
        }
    }
    /// The card's meeting, or a row's.
    fn meeting(&self, c: &Core, i: usize) -> Option<Event> {
        match rows(c).rows.get(i) {
            Some(Row::Meeting(e)) => Some(e.clone()),
            Some(Row::Entry(e)) if e.kind == Kind::Meeting => c.meeting_of_entry(&e.id).cloned(),
            _ => None,
        }
    }
    fn select(&self, c: &mut Core, i: usize) {
        c.palette.selection = i;
        c.palette.preserve_selection();
        c.palette.tokens.follow += 1;
    }
    fn toggle_favorite(&self, c: &mut Core, i: usize) -> bool {
        let Some(key) = rows(c).rows.get(i).and_then(Row::favorite_key) else {
            return false;
        };
        let at_rest = c.palette.query().trim().is_empty();
        let removed = rows(c).favorite(i);
        Favorites::toggle(&mut c.defaults, &key);
        // A typed query pins no favorites, so nothing moved and the highlight stays.
        if at_rest {
            let last = rows(c).favorites.saturating_sub(1);
            let first = rows(c).first;
            self.select(c, first + removed.map_or(0, |i| i.saturating_sub(1)).min(last));
        }
        true
    }
    fn hide(&self, c: &mut Core, i: usize) -> bool {
        let Some(e) = self.entry(c, i).filter(|e| !e.is_query_driven()) else {
            return false;
        };
        // Its editor puts it back.
        if let Some(id) = quicklinks::of_entry(c, &e) {
            c.show_quicklink_in_root(id, false);
        } else if let Some(id) = CustomCommand::id_of(&e.id) {
            c.show_custom_command_in_root(id, false);
        } else if e.kind.descriptor().can_hide {
            Visibility::set_item_visible(&mut c.defaults, e.preference_key(), false);
        } else {
            return false;
        }
        let last = rows(c).rows.len().saturating_sub(1);
        self.select(c, i.min(last));
        true
    }
    fn running(&self, c: &Core, i: usize) -> Option<AppEntry> {
        self.entry(c, i).filter(|e| e.kind == Kind::Application && c.is_running(e))
    }
    /// Opens the editor of a row that has one.
    fn edit(&self, c: &mut Core, i: usize) -> bool {
        let Some(e) = self.entry(c, i) else { return false };
        if let Some(q) = c.quicklink_of(&e).cloned() {
            c.edit_quicklink(Some(q));
        } else if let Some(command) = c.custom_command_of(&e.id).cloned() {
            c.edit_custom_command(Some(command));
        } else if let Some(s) = snippet(c, &e) {
            c.edit_snippet(Some(s));
        } else {
            return false;
        }
        true
    }
    fn quit(&self, c: &mut Core, i: usize, mode: QuitMode) -> bool {
        let Some(e) = self.running(c, i) else {
            return false;
        };
        c.quit_app(&e, mode, false);
        true
    }
}

fn snippet(c: &Core, e: &AppEntry) -> Option<Stored> {
    let id = Stored::from_entry_id(&e.id)?;
    c.snippets.library.snippets.iter().find(|s| s.id() == id).cloned()
}

impl Screen for Launcher {
    fn strip(&self, c: &Core, i: usize) -> Option<Strip> {
        let e = self.entry(c, i)?;
        if let Some(command) = c.custom_command_of(&e.id) {
            return command_strip(command, e.icon.clone(), true);
        }
        if e.kind == Kind::ExtensionCommand {
            return c.extension_strip(&e);
        }
        let q = c.quicklink_of(&e)?;
        Strip::of_template(e.id.clone(), &q.link, Some(e.icon.clone()), true)
    }
    fn placeholder(&self, c: &Core) -> String {
        // The strip stands right where the prompt would.
        if self.strip(c, c.selection()).is_some() {
            return String::new();
        }
        c.palette.mode().placeholder()
    }
    fn reorder(&self, c: &mut Core, delta: isize, i: usize) -> Option<bool> {
        Some(move_favorite(c, delta, i))
    }
    fn rows(&self, c: &Core) -> usize {
        rows(c).rows.len()
    }
    /// The row of widgets is one step up from here.
    fn landing(&self, c: &Core) -> usize {
        Navigation::landing(!c.widget_slots().is_empty(), rows(c).rows.len())
    }

    fn body(&self, c: &Core) -> Body {
        let made = rows(c);
        let view = |i: usize, row: &Row| {
            if let Row::File(f) = row {
                return RowView { slot: made.favorite(i).and_then(favorite_digit), ..files::row(f, true) };
            }
            let card = match row {
                Row::Widgets => Some(serde_json::json!({ "kind": "widgets" })),
                Row::Calc(r) => Some(c.calc_card(r)),
                Row::Color(v) => Some(color_card(v)),
                Row::Meeting(e) => Some(c.meeting_card(e)),
                _ => None,
            };
            let (Row::Entry(e) | Row::Fallback(_, e)) = row else {
                return RowView { id: row.id(), card, ..Default::default() };
            };
            let is_entry = matches!(row, Row::Entry(_));
            RowView {
                id: row.id(),
                icon: Some(e.icon.clone()),
                title: e.name.clone(),
                subtitle: e.subtitle.clone(),
                alias: Aliases::get(&c.defaults, e.preference_key()).map(|a| a.trim().to_owned()),
                caps: c.hotkey_caps(e).unwrap_or_default(),
                trailing: Some(e.kind.label()).filter(|_| e.kind != Kind::Meeting),
                meeting: c.meeting_of_entry(&e.id).map(|m| c.meeting_view(m)),
                slot: made.favorite(i).and_then(favorite_digit),
                running: is_entry && c.is_running(e),
                drags: is_entry && dragged(e).is_some(),
                badge: c.extension_badge(e),
                ..Default::default()
            }
        };
        let sections = made
            .sections
            .iter()
            .enumerate()
            .filter(|(_, s)| s.1 < SENT)
            .map(|(n, (title, start, configure))| {
                let end = made.sections.get(n + 1).map_or(made.rows.len(), |s| s.1).min(SENT);
                Section {
                    title: Some(title.clone()).filter(|t| !t.is_empty()),
                    subtitle: None,
                    configure: configure.then(|| tr!("Configure Fallbacks…")),
                    rows: made.rows[*start..end].iter().enumerate().map(|(i, r)| view(start + i, r)).collect(),
                }
            })
            .collect();
        Body::List { sections, empty: tr!("No apps found").into() }
    }

    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        Some(match rows(c).rows.get(i) {
            Some(Row::Widgets) => c.widget_title(&c.selected_widget()?),
            Some(Row::Calc(r)) if !r.is_actionable() => return None,
            Some(Row::Calc(_)) => tr!("Copy Answer"),
            Some(Row::Color(_)) => tr!("Copy Color"),
            Some(Row::Meeting(e)) => Core::meeting_verb(e),
            Some(Row::Entry(e)) if e.kind == Kind::Meeting => c.meeting_of_entry(&e.id).map_or_else(|| e.kind.open_verb(), Core::meeting_verb),
            Some(Row::Entry(e)) => e.kind.open_verb(),
            Some(Row::File(f)) if f.is_directory => tr!("Open Folder"),
            Some(Row::File(_)) => tr!("Open File"),
            Some(Row::Fallback(f, _)) => f.open_verb(),
            None => tr!("Open Application"),
        })
    }

    fn activate(&self, c: &mut Core, i: usize) {
        match rows(c).rows.get(i).cloned() {
            Some(Row::Widgets) => {
                if let Some(kind) = c.selected_widget() {
                    c.activate_widget(&kind);
                }
            }
            Some(Row::Calc(r)) => c.copy_answer(&r),
            Some(Row::Color(v)) => c.copy(&ColorFormat::primary(&v).write(&v)),
            Some(Row::Meeting(e)) => c.join(&e, false),
            Some(Row::Entry(e)) => c.launch(&e),
            Some(Row::File(f)) => c.open_file(&f),
            Some(Row::Fallback(f, _)) => c.run_fallback(&f),
            None => {}
        }
    }

    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        if let Some(r) = self.calc(c, i) {
            return c.chain_answer(&r);
        }
        if let Some(e) = self.meeting(c, i) {
            return c.meeting_secondary(&e);
        }
        if let Some(f) = self.file(c, i) {
            c.reveal(&f.native());
            return true;
        }
        let Some(e) = self.entry(c, i).filter(|e| e.kind.descriptor().can_reveal) else {
            return false;
        };
        c.reveal(&e.target);
        true
    }

    fn restored(&self, c: &Core) -> Option<usize> {
        let made = rows(c);
        let ids: Vec<String> = made.rows.iter().map(Row::id).collect();
        c.palette.restored_launcher_selection(ids.iter().map(String::as_str))
    }

    fn drag(&self, c: &Core, i: usize) -> Option<crate::Drag> {
        match rows(c).rows.get(i)? {
            Row::Entry(e) => dragged(e),
            Row::File(f) => Some(crate::Drag::File(f.native())),
            _ => None,
        }
    }
    fn query_changed(&self, c: &mut Core) {
        c.search_files_from_launcher();
    }

    fn perform(&self, c: &mut Core, s: Shortcut, i: usize) -> bool {
        if let Some(e) = self.meeting(c, i).filter(|_| !matches!(s, Shortcut::FavoriteSlot(_))) {
            return c.meeting_shortcut(s, &e, true);
        }
        // Favorites are the launcher's own to toggle: it keeps the highlight among them.
        if let Some(f) = self.file(c, i).filter(|_| s != Shortcut::ToggleFavorite) {
            if files::perform(c, s, &f) {
                return true;
            }
        }
        match s {
            Shortcut::FavoriteSlot(n) => {
                let made = rows(c);
                if n >= made.favorites {
                    return false;
                }
                self.activate(c, made.first + n);
                true
            }
            Shortcut::ToggleFavorite => self.toggle_favorite(c, i),
            Shortcut::HideFromSearch => self.hide(c, i),
            Shortcut::Quit => self.quit(c, i, QuitMode::Polite),
            Shortcut::ForceQuit => self.quit(c, i, QuitMode::Force),
            Shortcut::Restart => {
                let Some(e) = self.running(c, i) else {
                    return false;
                };
                c.quit_app(&e, QuitMode::Polite, true);
                true
            }
            Shortcut::Edit => self.edit(c, i),
            Shortcut::CopyPath => {
                let id = self.entry(c, i).and_then(|e| quicklinks::of_entry(c, &e));
                id.map(|id| c.copy_quicklink(id)).is_some()
            }
            Shortcut::CopyFile => {
                let Some(link) = self.entry(c, i).and_then(|e| c.deep_link(&e)) else {
                    return false;
                };
                c.hide_palette(false);
                c.copy_link(link);
                true
            }
            Shortcut::CopyCalculation => {
                let Some(r) = self.calc(c, i).filter(CalcResult::is_actionable) else {
                    return false;
                };
                c.copy_calculation(&r);
                true
            }
            _ => false,
        }
    }
    fn live_answer(&self, c: &Core) -> Option<CalcResult> {
        self.calc(c, 0)
    }

    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let made = rows(c);
        if let Some(e) = self.meeting(c, i) {
            return Some(Core::meeting_menu(&e, true));
        }
        let e = match made.rows.get(i)? {
            Row::Widgets => return c.widget_menu(),
            Row::Calc(r) => return r.is_actionable().then(|| c.calc_menu(r)),
            Row::Color(v) => return Some(color_menu(v)),
            Row::Meeting(_) => return None,
            Row::Entry(e) => e.clone(),
            Row::File(f) => return Some(files::menu(c, f, Some(favorite_items(c, &made, i)))),
            Row::Fallback(f, e) => {
                let run = f.clone();
                return Some(Menu::new(
                    e.name.clone(),
                    vec![
                        MenuItem::new(f.open_verb(), "list.bullet.rectangle", move |c| c.run_fallback(&run)).caps(&["↵"]),
                        MenuItem::new(tr!("Configure Fallbacks…"), "slider.horizontal.3", |c| c.open_settings(Some("fallbacks")))
                            .section(),
                    ],
                ));
            }
        };
        let d = e.kind.descriptor();
        let symbol = match e.kind {
            Kind::Application | Kind::Command => "list.dash.header.rectangle",
            _ => "list.bullet.rectangle",
        };
        let act = move |s: Shortcut| {
            move |c: &mut Core| {
                Launcher.perform(c, s, i);
            }
        };
        let launched = e.clone();
        let mut items = match c.custom_command_of(&e.id) {
            Some(command) => custom_commands::leading_items(command, move |c| c.launch(&launched)),
            None => vec![MenuItem::new(d.open_verb, symbol, move |c| c.launch(&launched)).caps(&["↵"])],
        };
        if e.kind == Kind::Snippet {
            items.push(MenuItem::new(tr!("Edit Snippet"), "pencil", act(Shortcut::Edit)).key(Shortcut::Edit));
        }
        if d.can_reveal {
            items.push(
                MenuItem::new(tr!("Show in Explorer"), "folder", move |c| {
                    Launcher.secondary(c, i);
                })
                .caps(&["Ctrl", "↵"]),
            );
        }
        let persistent = !e.is_query_driven();
        if persistent {
            items.extend(favorite_items(c, &made, i));
        }
        if c.deep_link(&e).is_some() {
            items.push(MenuItem::new(tr!("Copy Deeplink"), "link", act(Shortcut::CopyFile)).key(Shortcut::CopyFile));
        }
        if c.ranking.has_ranking(e.preference_key()) {
            let key = e.preference_key().to_owned();
            let id = e.id.clone();
            items.push(MenuItem::new(tr!("Reset Ranking"), "arrow.counterclockwise", move |c| {
                c.ranking.reset(&key);
                // Reset can move the item; keep the highlight on the item whose action ran.
                if let Some(at) = rows(c).rows.iter().position(|r| r.id() == id) {
                    Launcher.select(c, at);
                }
            }));
        }
        let is_quicklink = e.kind == Kind::Quicklink;
        // These have a switch of their own in their editor.
        let hides_from_root = is_quicklink || e.kind == Kind::CustomCommand;
        if persistent && (d.can_hide || hides_from_root) {
            let title = if hides_from_root { tr!("Hide from Root Search") } else { tr!("Hide from Search") };
            items.push(
                MenuItem::new(title, "eye.slash", act(Shortcut::HideFromSearch)).key(Shortcut::HideFromSearch),
            );
        }
        if e.kind == Kind::Application && c.is_running(&e) {
            items.push(
                MenuItem::new(tr!("Restart Application"), "arrow.clockwise", act(Shortcut::Restart)).section().key(Shortcut::Restart),
            );
            items.push(MenuItem::new(tr!("Quit Application"), "power", act(Shortcut::Quit)).key(Shortcut::Quit));
            items
                .push(MenuItem::new(tr!("Force Quit Application"), "xmark.circle", act(Shortcut::ForceQuit)).key(Shortcut::ForceQuit));
        }
        if e.kind == Kind::Application && e.bundle_id.is_some() {
            let app = e.clone();
            items.push(MenuItem::new(tr!("Uninstall Application"), "trash", move |c| c.begin_uninstall(&app)).section().destructive());
        }
        if is_quicklink {
            items.push(
                MenuItem::new(tr!("Copy Link"), "doc.on.clipboard", act(Shortcut::CopyPath)).section().key(Shortcut::CopyPath),
            );
            items.push(MenuItem::new(tr!("Edit Quicklink"), "pencil", act(Shortcut::Edit)).key(Shortcut::Edit));
        }
        items.extend(c.extension_menu_items(&e));
        Some(Menu::new(e.name.clone(), items))
    }
}

fn dragged(e: &AppEntry) -> Option<crate::Drag> {
    e.kind.descriptor().can_drag_out.then(|| crate::Drag::App(e.target.clone()))
}
fn favorite_items(c: &Core, made: &Rows, i: usize) -> Vec<MenuItem> {
    let is_favorite = made.rows[i].favorite_key().is_some_and(|k| Favorites::contains(&c.defaults, &k));
    let (title, symbol) =
        if is_favorite { (tr!("Remove from Favorites"), "star.slash") } else { (tr!("Add to Favorites"), "star") };
    let toggle = move |c: &mut Core| {
        Launcher.toggle_favorite(c, i);
    };
    let mut items = vec![MenuItem::new(title, symbol, toggle).section().key(Shortcut::ToggleFavorite)];
    let place = made.favorite(i);
    let go = move |delta: isize| {
        move |c: &mut Core| {
            move_favorite(c, delta, i);
        }
    };
    if place.is_some_and(|p| p > 0) {
        items.push(MenuItem::new(tr!("Move Favorite Up"), "arrow.up", go(-1)).caps(&["Ctrl", "Alt", "↑"]));
    }
    if place.is_some_and(|p| p + 1 < made.favorites) {
        items.push(MenuItem::new(tr!("Move Favorite Down"), "arrow.down", go(1)).caps(&["Ctrl", "Alt", "↓"]));
    }
    items
}

fn color_card(color: &ColorValue) -> serde_json::Value {
    let primary = ColorFormat::primary(color);
    serde_json::json!({ "kind": "color", "left": [[primary.write(color), false]], "leftBadge": primary.title(),
                        "css": ColorFormat::Rgba.write(color) })
}
/// The header carries the verb, so each row is only its notation.
fn color_menu(color: &ColorValue) -> Menu {
    let (color, primary) = (*color, ColorFormat::primary(color));
    let items = ColorFormat::offered(&color).into_iter().map(|format| {
        let text = format.write(&color);
        let item = MenuItem::new(format.title(), "", {
            let text = text.clone();
            move |c| c.copy(&text)
        });
        let item = item.detail(text);
        if format == primary {
            item.caps(&["↵"])
        } else {
            item
        }
    });
    Menu::new(tr!("Copy Color as…"), items.collect())
}

pub fn move_favorite(c: &mut Core, delta: isize, i: usize) -> bool {
    let made = rows(c);
    let target = made.favorite(i).and_then(|p| p.checked_add_signed(delta)).filter(|t| *t < made.favorites);
    let Some(target) = target.map(|t| made.first + t) else {
        return false;
    };
    let key = |n: usize| made.rows[n].favorite_key().unwrap_or_default();
    Favorites::exchange(&mut c.defaults, &key(i), &key(target));
    Launcher.select(c, target);
    true
}
