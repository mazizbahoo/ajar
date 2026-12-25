//! Root search: favorites, suggestions, every category, and the fallbacks under a typed query.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, Row as RowView, Section};
use crate::Core;
use ajar_core::calc::CalcResult;
use ajar_core::color::{ColorFormat, ColorValue};
use ajar_core::launcher::index::Context;
use ajar_core::launcher::stores::favorite_digit;
use ajar_core::launcher::*;
use ajar_core::palette::Shortcut;
use ajar_core::tr;
use ajar_platform::QuitMode;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Calc(CalcResult),
    Color(ColorValue),
    Entry(AppEntry),
    Fallback(Fallback, AppEntry),
}

impl Row {
    fn id(&self) -> String {
        match self {
            Row::Calc(_) => "calc-card".into(),
            Row::Color(_) => "color-card".into(),
            Row::Entry(e) => e.id.clone(),
            Row::Fallback(f, _) => format!("fallback-{}", f.id()),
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

type CacheKey = (String, [u64; 6]);
#[derive(Default)]
pub struct Cache(std::cell::RefCell<Option<(CacheKey, Arc<Rows>)>>);

fn rows(c: &Core) -> Arc<Rows> {
    // Suggestions and usage move with time, but no faster than anyone could see.
    let minute = (c.now() / 60.0) as u64;
    let moved =
        [c.index.revision, c.defaults.revision, c.ranking.revision, c.calc.rates.revision, c.calc.region_revision, minute];
    let key = (c.palette.query().to_owned(), moved);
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
    let r = ordered(c);
    let mut out = Rows { favorites: r.favorites, ..Default::default() };
    // The answer to what was typed leads, whatever else matches it.
    if let Some(result) = c.answer(query) {
        out.sections.push((tr!("Calculator"), 0, false));
        out.rows.push(Row::Calc(result));
    } else if let Some(color) = ColorValue::parse(query) {
        out.sections.push((tr!("Color"), 0, false));
        out.rows.push(Row::Color(color));
    }
    out.first = out.rows.len();
    let mut entries = r.entries.into_iter();
    let mut lead = |out: &mut Rows, title: &str, n: usize| {
        if n > 0 {
            out.sections.push((title.into(), out.rows.len(), false));
            out.rows.extend(entries.by_ref().take(n).map(Row::Entry));
        }
    };
    lead(&mut out, "Favorites", r.favorites);
    lead(&mut out, Kind::Meeting.descriptor().section_title, r.meetings);
    lead(&mut out, "Suggestions", r.suggestions);
    lead(&mut out, "Results", r.matches);
    let rest: Vec<AppEntry> = entries.collect();
    for kind in Kind::SECTION_ORDER {
        let start = out.rows.len();
        out.rows.extend(rest.iter().filter(|e| e.kind == kind).cloned().map(Row::Entry));
        if out.rows.len() > start {
            out.sections.push((kind.descriptor().section_title.into(), start, false));
        }
    }
    let fallbacks = c.fallbacks(query);
    if !fallbacks.is_empty() {
        out.sections.push((Fallback::section_title(query, 72), out.rows.len(), true));
        out.rows.extend(fallbacks.into_iter().map(|(f, e)| Row::Fallback(f, e)));
    }
    out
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
    fn select(&self, c: &mut Core, i: usize) {
        c.palette.selection = i;
        c.palette.preserve_selection();
        c.palette.tokens.follow += 1;
    }
    fn toggle_favorite(&self, c: &mut Core, i: usize) -> bool {
        let Some(e) = self.entry(c, i).filter(|e| !e.is_query_driven()) else {
            return false;
        };
        let at_rest = c.palette.query().trim().is_empty();
        let removed = rows(c).favorite(i);
        Favorites::toggle(&mut c.defaults, e.preference_key());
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
        if !e.kind.descriptor().can_hide {
            return false;
        }
        Visibility::set_item_visible(&mut c.defaults, e.preference_key(), false);
        let last = rows(c).rows.len().saturating_sub(1);
        self.select(c, i.min(last));
        true
    }
    fn running(&self, c: &Core, i: usize) -> Option<AppEntry> {
        self.entry(c, i).filter(|e| e.kind == Kind::Application && c.is_running(e))
    }
    fn quit(&self, c: &mut Core, i: usize, mode: QuitMode) -> bool {
        let Some(e) = self.running(c, i) else {
            return false;
        };
        c.quit_app(&e, mode, false);
        true
    }
}

impl Screen for Launcher {
    fn reorder(&self, c: &mut Core, delta: isize, i: usize) -> Option<bool> {
        Some(move_favorite(c, delta, i))
    }
    fn rows(&self, c: &Core) -> usize {
        rows(c).rows.len()
    }

    fn body(&self, c: &Core) -> Body {
        let made = rows(c);
        let view = |i: usize, row: &Row| {
            let card = match row {
                Row::Calc(r) => Some(c.calc_card(r)),
                Row::Color(v) => Some(color_card(v)),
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
                trailing: Some(e.kind.descriptor().label.into()),
                slot: made.favorite(i).and_then(favorite_digit),
                running: is_entry && c.is_running(e),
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
                    title: Some(title.clone()),
                    subtitle: None,
                    configure: configure.then(|| "Configure Fallbacks…".into()),
                    rows: made.rows[*start..end].iter().enumerate().map(|(i, r)| view(start + i, r)).collect(),
                }
            })
            .collect();
        Body::List { sections, empty: "No apps found".into() }
    }

    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        Some(match rows(c).rows.get(i) {
            Some(Row::Calc(r)) if !r.is_actionable() => return None,
            Some(Row::Calc(_)) => tr!("Copy Answer"),
            Some(Row::Color(_)) => tr!("Copy Color"),
            Some(Row::Entry(e)) => e.kind.descriptor().open_verb.into(),
            Some(Row::Fallback(f, _)) => f.open_verb().into(),
            None => "Open Application".into(),
        })
    }

    fn activate(&self, c: &mut Core, i: usize) {
        match rows(c).rows.get(i).cloned() {
            Some(Row::Calc(r)) => c.copy_answer(&r),
            Some(Row::Color(v)) => c.copy(&ColorFormat::primary(&v).write(&v)),
            Some(Row::Entry(e)) => c.launch(&e),
            Some(Row::Fallback(f, _)) => c.run_fallback(&f),
            None => {}
        }
    }

    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        if let Some(r) = self.calc(c, i) {
            return c.chain_answer(&r);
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

    fn perform(&self, c: &mut Core, s: Shortcut, i: usize) -> bool {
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
            Shortcut::CopyFile => {
                let Some(link) = self.entry(c, i).and_then(|e| c.deep_link(&e)) else {
                    return false;
                };
                c.copy(&link);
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
        let e = match made.rows.get(i)? {
            Row::Calc(r) => return r.is_actionable().then(|| c.calc_menu(r)),
            Row::Color(v) => return Some(color_menu(v)),
            Row::Entry(e) => e.clone(),
            Row::Fallback(f, e) => {
                let run = f.clone();
                return Some(Menu::new(
                    e.name.clone(),
                    vec![
                        MenuItem::new(f.open_verb(), "list.bullet.rectangle", move |c| c.run_fallback(&run)).caps(&["↵"]),
                        MenuItem::new("Configure Fallbacks…", "slider.horizontal.3", |c| c.open_settings(Some("fallbacks")))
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
        let mut items = vec![MenuItem::new(d.open_verb, symbol, move |c| c.launch(&launched)).caps(&["↵"])];
        if d.can_reveal {
            items.push(
                MenuItem::new("Show in Explorer", "folder", move |c| {
                    Launcher.secondary(c, i);
                })
                .caps(&["Ctrl", "↵"]),
            );
        }
        let persistent = !e.is_query_driven();
        if persistent {
            let favorite = Favorites::contains(&c.defaults, e.preference_key());
            let (title, symbol) = if favorite { ("Remove from Favorites", "star.slash") } else { ("Add to Favorites", "star") };
            items.push(MenuItem::new(title, symbol, act(Shortcut::ToggleFavorite)).section().key(Shortcut::ToggleFavorite));
            let place = made.favorite(i);
            if place.is_some_and(|p| p > 0) {
                items.push(
                    MenuItem::new("Move Favorite Up", "arrow.up", move |c| {
                        move_favorite(c, -1, i);
                    })
                    .caps(&["Ctrl", "Alt", "↑"]),
                );
            }
            if place.is_some_and(|p| p + 1 < made.favorites) {
                items.push(
                    MenuItem::new("Move Favorite Down", "arrow.down", move |c| {
                        move_favorite(c, 1, i);
                    })
                    .caps(&["Ctrl", "Alt", "↓"]),
                );
            }
        }
        if c.deep_link(&e).is_some() {
            items.push(MenuItem::new("Copy Deeplink", "link", act(Shortcut::CopyFile)).key(Shortcut::CopyFile));
        }
        if c.ranking.has_ranking(e.preference_key()) {
            let key = e.preference_key().to_owned();
            let id = e.id.clone();
            items.push(MenuItem::new("Reset Ranking", "arrow.counterclockwise", move |c| {
                c.ranking.reset(&key);
                // Reset can move the item; keep the highlight on the item whose action ran.
                if let Some(at) = rows(c).rows.iter().position(|r| r.id() == id) {
                    Launcher.select(c, at);
                }
            }));
        }
        if persistent && d.can_hide {
            items.push(
                MenuItem::new("Hide from Search", "eye.slash", act(Shortcut::HideFromSearch)).key(Shortcut::HideFromSearch),
            );
        }
        if e.kind == Kind::Application && c.is_running(&e) {
            items.push(
                MenuItem::new("Restart Application", "arrow.clockwise", act(Shortcut::Restart)).section().key(Shortcut::Restart),
            );
            items.push(MenuItem::new("Quit Application", "power", act(Shortcut::Quit)).key(Shortcut::Quit));
            items
                .push(MenuItem::new("Force Quit Application", "xmark.circle", act(Shortcut::ForceQuit)).key(Shortcut::ForceQuit));
        }
        Some(Menu::new(e.name.clone(), items))
    }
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
    let key = |n: usize| match &made.rows[n] {
        Row::Entry(e) | Row::Fallback(_, e) => e.preference_key().to_owned(),
        Row::Calc(_) | Row::Color(_) => String::new(),
    };
    Favorites::exchange(&mut c.defaults, &key(i), &key(target));
    Launcher.select(c, target);
    true
}
