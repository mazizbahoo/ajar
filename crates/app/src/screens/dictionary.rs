//! The search field is the word; its page fills the palette instead of a list.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, HeaderButton};
use crate::Core;
use ajar_core::dictionary::{look_up, Entry, Scope};
use ajar_core::launcher::Icon;
use ajar_core::tr;
use url::Url;

const SCOPE: &str = "dictionaryScope";
/// The interface's languages that have a Wiktionary, by its name.
const WIKTIONARIES: [&str; 9] = ["en", "de", "es", "fr", "ja", "ko", "pt", "ru", "zh"];

#[derive(Default)]
pub struct Dictionary {
    /// Kept until the app quits, never on disk.
    scope: Scope,
    entry: Option<Entry>,
}

impl Core {
    fn look_up(&mut self) {
        let term = self.palette.query().trim().to_owned();
        self.dictionary.entry = Some(term).filter(|t| !t.is_empty()).and_then(|t| look_up(&t, self.dictionary.scope));
    }
    fn copy_definition(&mut self) {
        let Some(text) = self.dictionary.entry.as_ref().map(Entry::text) else { return };
        self.copy(&text);
    }
    /// A fuller dictionary, which knows more languages than ours.
    fn open_in_wiktionary(&mut self) {
        let Some(entry) = &self.dictionary.entry else { return };
        let tag = ajar_core::l10n::language();
        let short = tag.split('-').next().unwrap_or("en");
        let host = if WIKTIONARIES.contains(&short) { short } else { "en" };
        let Ok(mut url) = Url::parse(&format!("https://{host}.wiktionary.org/wiki/")) else { return };
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().push(&entry.term);
        }
        self.hide_palette(false);
        self.act(move |p| p.open(url.as_str()));
    }
}

pub struct Page;

impl Screen for Page {
    fn rows(&self, c: &Core) -> usize {
        c.dictionary.entry.is_some().into()
    }
    fn body(&self, c: &Core) -> Body {
        if let Some(entry) = &c.dictionary.entry {
            return Body::Page { page: "dictionary".into(), data: serde_json::json!(entry) };
        }
        let empty = if c.palette.query().trim().is_empty() { tr!("Type a word to define") } else { tr!("No definition found") };
        Body::List { sections: vec![], empty: empty.into() }
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Copy Definition"))
    }
    fn query_changed(&self, c: &mut Core) {
        c.look_up();
    }
    fn activate(&self, c: &mut Core, _: usize) {
        c.copy_definition();
    }
    fn secondary(&self, c: &mut Core, _: usize) -> bool {
        let is_on = c.dictionary.entry.is_some();
        c.open_in_wiktionary();
        is_on
    }
    fn actions(&self, c: &Core, _: usize) -> Option<Menu> {
        let entry = c.dictionary.entry.as_ref()?;
        let items = vec![
            MenuItem::new(tr!("Copy Definition"), "doc.on.doc", Core::copy_definition).caps(&["↵"]),
            MenuItem::new(tr!("Open in Wiktionary"), "book", Core::open_in_wiktionary).caps(&["Ctrl", "↵"]),
        ];
        Some(Menu::new(entry.term.clone(), items))
    }
    fn header_buttons(&self, c: &Core) -> Vec<HeaderButton> {
        let scope = c.dictionary.scope;
        vec![HeaderButton {
            id: SCOPE,
            title: scope.title(),
            icon: Some(Icon::symbol(scope.symbol())),
            help: tr!("Dictionary or thesaurus  Ctrl P"),
            open: c.header_is_open(SCOPE),
        }]
    }
    fn header_menu(&self, c: &Core, _: &str) -> Option<(Menu, usize)> {
        let light = Scope::ALL.iter().position(|s| *s == c.dictionary.scope).unwrap_or(0);
        let item = |scope: Scope| {
            MenuItem::new(scope.title(), scope.symbol(), move |c: &mut Core| {
                c.dictionary.scope = scope;
                c.look_up();
            })
        };
        Some((Menu { header: None, items: Scope::ALL.map(item).into() }, light))
    }
}
