//! Search Files: what was found on the left, the highlighted file on the right.

use super::Screen;
use crate::files::Status;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, Empty, HeaderButton, Row as RowView, Section};
use crate::Core;
use ajar_core::files::session::Phase;
use ajar_core::files::{quick_looks, FileResult, Filter};
use ajar_core::launcher::stores::Favorites;
use ajar_core::launcher::Icon;
use ajar_core::palette::Shortcut;
use ajar_core::text::file_size;
use ajar_core::tr;
use serde_json::{json, Value};

const FILTER: &str = "fileFilter";

pub struct Files;

fn item(c: &Core, i: usize) -> Option<FileResult> {
    c.files.session.results.get(i).cloned()
}
fn open_title(f: &FileResult) -> String {
    if f.is_directory {
        tr!("Open Folder")
    } else {
        tr!("Open File")
    }
}
/// `in_launcher` rows say where they are; in the screen itself the preview does.
pub fn row(f: &FileResult, in_launcher: bool) -> RowView {
    // A folder is named by where it sits: half the hits are some `src`.
    let named = !in_launcher && f.is_directory && !f.parent_name.is_empty();
    RowView {
        id: format!("file-{}", f.path),
        icon: Some(Icon::file(f.native())),
        title: f.name.clone(),
        prefix: named.then(|| format!("{}/", f.parent_name)),
        subtitle: in_launcher.then(|| f.shown_parent()),
        trailing: in_launcher.then(|| if f.is_directory { tr!("Folder") } else { tr!("File") }),
        drags: true,
        ..Default::default()
    }
}

pub fn perform(c: &mut Core, s: Shortcut, f: &FileResult) -> bool {
    match s {
        Shortcut::ToggleFavorite => Favorites::toggle(&mut c.defaults, &f.favorite_key()),
        Shortcut::QuickLook if quick_looks(&f.name, f.is_directory) => c.toggle_quick_look(&f.native(), None),
        Shortcut::CopyFile => c.copy_file(f),
        Shortcut::CopyName => c.copy_file_name(f),
        Shortcut::CopyPath => c.copy_file_path(f),
        Shortcut::PasteFile => c.paste_file(f),
        // The Recycle Bin gives it back, so nothing is asked first.
        Shortcut::Delete => c.recycle_file(f),
        _ => return false,
    }
    true
}

/// `favorites` stands where the launcher has more to offer than adding and removing.
pub fn menu(c: &Core, f: &FileResult, favorites: Option<Vec<MenuItem>>) -> Menu {
    let run = |title: String, symbol: &str, act: fn(&mut Core, &FileResult)| {
        let f = f.clone();
        MenuItem::new(title, symbol, move |c| act(c, &f))
    };
    let mut items = vec![
        run(open_title(f), if f.is_directory { "folder" } else { "doc" }, Core::open_file).caps(&["↵"]),
        run(tr!("Show in Explorer"), "folder", |c, f| c.reveal(&f.native())).caps(&["Ctrl", "↵"]),
    ];
    if quick_looks(&f.name, f.is_directory) {
        items.push(run(tr!("Quick Look"), "eye", |c, f| c.toggle_quick_look(&f.native(), None)).key(Shortcut::QuickLook));
    }
    items.push(run(tr!("Share…"), "square.and.arrow.up", Core::share_file));
    items.extend(favorites.unwrap_or_else(|| {
        let is_favorite = Favorites::contains(&c.defaults, &f.favorite_key());
        let (title, symbol) =
            if is_favorite { (tr!("Remove from Favorites"), "star.slash") } else { (tr!("Add to Favorites"), "star") };
        let toggle = |c: &mut Core, f: &FileResult| Favorites::toggle(&mut c.defaults, &f.favorite_key());
        vec![run(title, symbol, toggle).section().key(Shortcut::ToggleFavorite)]
    }));
    let paste = c.target_name().map_or_else(|| tr!("Paste File"), |app| tr!("Paste File to %@", app));
    items.extend([
        run(tr!("Copy File"), "doc.on.clipboard", Core::copy_file).section().key(Shortcut::CopyFile),
        run(paste, "doc.on.clipboard", Core::paste_file).icon(c.target_icon()).key(Shortcut::PasteFile),
        run(tr!("Copy Name"), "doc.on.clipboard", Core::copy_file_name).key(Shortcut::CopyName),
        run(tr!("Copy Path"), "doc.on.clipboard", Core::copy_file_path).key(Shortcut::CopyPath),
        run(tr!("Move to Recycle Bin"), "trash", Core::recycle_file).section().key(Shortcut::Delete).destructive(),
    ]);
    Menu::new(f.name.clone(), items)
}

impl Screen for Files {
    fn rows(&self, c: &Core) -> usize {
        c.files.session.results.len()
    }
    fn body(&self, c: &Core) -> Body {
        let is_recent = c.palette.query().trim().is_empty();
        let rows: Vec<RowView> = c.files.session.results.iter().map(|f| row(f, false)).collect();
        let empty = match &c.files.status {
            Status::Building { items } if !c.files.has_index => {
                let count = ajar_core::calc::format::grouped(&items.to_string());
                Empty::told(
                    tr!("Indexing your disk…"),
                    tr!("%@ items so far. Results appear when it finishes.", c.number_format().localized(&count)),
                    "externaldrive",
                )
            }
            Status::Failed if !c.files.has_index => Empty::told(
                tr!("Couldn’t build the file index"),
                tr!("Try Rebuild Index in Settings ▸ File Search."),
                "exclamationmark.triangle",
            ),
            // Nothing is said while a search runs: the rows it replaces would only flash a message.
            _ if c.files.session.phase != Phase::Ready => String::new().into(),
            _ if is_recent => tr!("Type to search files and folders").into(),
            _ => c.file_filter().empty_message().into(),
        };
        let title = if is_recent { tr!("Recent") } else { tr!("Results") };
        let sections = if rows.is_empty() { vec![] } else { vec![Section { title: Some(title), rows, ..Default::default() }] };
        Body::List { sections, empty }
    }
    fn detail(&self, c: &Core, i: usize) -> Option<Value> {
        let f = item(c, i)?;
        let shown = c.previews.side.as_ref().filter(|s| s.path == f.native())?;
        let facts = shown.facts.clone().unwrap_or_default();
        let kind = if f.is_directory { tr!("Folder") } else { tr!("File") };
        let mut info =
            vec![(tr!("Name"), f.name.clone()), (tr!("Where"), f.shown_parent()), (tr!("Type"), facts.type_name.unwrap_or(kind))];
        info.extend(facts.size.map(|s| (tr!("Size"), file_size(s))));
        info.extend(facts.created.map(|at| (tr!("Created"), c.stamp(at, false))));
        info.extend(facts.modified.map(|at| (tr!("Modified"), c.stamp(at, false))));
        let info: Vec<Value> = info.into_iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        let stage = if f.is_directory { json!({ "t": "folder" }) } else { shown.stage_view() };
        Some(json!({ "kind": "file", "id": shown.key(), "stage": stage, "title": tr!("Information"), "info": info }))
    }
    fn drag(&self, c: &Core, i: usize) -> Option<crate::Drag> {
        Some(crate::Drag::File(item(c, i)?.native()))
    }
    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        Some(item(c, i).map_or_else(|| tr!("Open File"), |f| open_title(&f)))
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, i: usize) {
        if let Some(f) = item(c, i) {
            c.open_file(&f);
        }
    }
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        let Some(f) = item(c, i) else { return false };
        c.reveal(&f.native());
        true
    }
    fn perform(&self, c: &mut Core, s: Shortcut, i: usize) -> bool {
        item(c, i).is_some_and(|f| perform(c, s, &f))
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        Some(menu(c, &item(c, i)?, None))
    }
    fn query_changed(&self, c: &mut Core) {
        c.search_files();
    }
    fn header_buttons(&self, c: &Core) -> Vec<HeaderButton> {
        let filter = c.file_filter();
        vec![HeaderButton {
            id: FILTER,
            title: filter.title(),
            icon: Some(Icon::symbol(filter.symbol())),
            help: tr!("Filter by type  Ctrl P"),
            open: c.header_is_open(FILTER),
        }]
    }
    fn header_menu(&self, c: &Core, _: &str) -> Option<(Menu, usize)> {
        let items = Filter::ALL.into_iter().enumerate().map(|(i, filter)| {
            let item = MenuItem::new(filter.title(), filter.symbol(), move |c| c.palette.set_filter(filter.raw()));
            if i == 1 {
                item.section()
            } else {
                item
            }
        });
        let light = Filter::ALL.iter().position(|f| *f == c.file_filter()).unwrap_or(0);
        Some((Menu { header: None, items: items.collect() }, light))
    }
}
