//! What a file looks like: beside the search results, and in Quick Look's own window.

use crate::{pictures, App, Core};
use ajar_core::files::{name_of, standardize, PreviewKind, PREVIEW_BYTES};
use ajar_core::palette::PaletteMode;
use ajar_core::tr;
use ajar_platform::{FileFacts, Platform};
use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    Folder,
    Picture {
        symbol: &'static str,
    },
    /// The size of every page.
    Pdf(Vec<(f64, f64)>),
    Media {
        audio: bool,
    },
    Text(String),
}

/// One file someone is looking at. The interface knows it by `id` and never asks by path.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub id: u64,
    pub path: String,
    pub title: String,
    pub facts: Option<FileFacts>,
    pub stage: Option<Stage>,
}
impl Shown {
    pub fn key(&self) -> String {
        format!("look:{}", self.id)
    }
    pub fn stage_view(&self) -> Value {
        match &self.stage {
            None => json!({ "t": "none" }),
            Some(Stage::Folder) => json!({ "t": "folder" }),
            Some(Stage::Picture { symbol }) => json!({ "t": "picture", "key": self.key(), "symbol": symbol }),
            Some(Stage::Pdf(pages)) => json!({ "t": "pdf", "key": self.key(), "pages": pages }),
            Some(Stage::Media { audio }) => {
                json!({ "t": "media", "id": format!("look-{}", self.id), "key": self.key(), "audio": audio })
            }
            Some(Stage::Text(text)) => json!({ "t": "text", "text": text }),
        }
    }
}

/// Reads as much of a file as showing it takes.
fn look_at(p: &dyn Platform, path: &str) -> (FileFacts, Stage) {
    let facts = p.file_facts(path);
    if facts.is_directory {
        return (facts, Stage::Folder);
    }
    let spelled = standardize(path);
    let name = name_of(&spelled);
    let kind = ajar_core::clipboard::FileKind::of(name, false);
    let picture = Stage::Picture { symbol: kind.symbol() };
    let head = || {
        let mut bytes = vec![];
        std::fs::File::open(path).ok()?.take(PREVIEW_BYTES as u64).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };
    let stage = match PreviewKind::of(name) {
        Some(PreviewKind::Pdf) => p.pdf_pages(path).map_or(picture, Stage::Pdf),
        Some(PreviewKind::Media) => Stage::Media { audio: kind == ajar_core::clipboard::FileKind::Audio },
        Some(PreviewKind::Picture) => picture,
        // An extension may lie, so what claims to be text is read as text only when it is.
        Some(PreviewKind::Text) | None => match head() {
            Some(bytes) if PreviewKind::inspect(&bytes, bytes.len() < PREVIEW_BYTES) == PreviewKind::Text => {
                Stage::Text(String::from_utf8_lossy(&bytes).into_owned())
            }
            _ => picture,
        },
    };
    (facts, stage)
}

#[derive(Default)]
pub struct Previews {
    ids: u64,
    /// Beside the results.
    pub side: Option<Shown>,
    side_is_loading: bool,
    /// In its own window.
    pub quick: Option<Shown>,
}

impl Core {
    fn new_look(&mut self, path: &str, title: String) -> Shown {
        self.previews.ids += 1;
        Shown { id: self.previews.ids, path: path.into(), title, facts: None, stage: None }
    }

    /// Keeps the preview on the highlighted file. While one is read the highlight may run on: only the
    /// file it comes to rest on is read next.
    pub(crate) fn sync_preview(&mut self) {
        let shown = self.palette.is_visible() && self.palette.mode() == PaletteMode::FileSearch;
        let results = &self.files.session.results;
        let file = results.get(self.palette.clamped_selection(results.len())).filter(|_| shown).cloned();
        let Some(file) = file else {
            self.previews.side = None;
            return;
        };
        let path = file.native();
        if self.previews.side.as_ref().is_none_or(|s| s.path != path) {
            self.previews.side = Some(self.new_look(&path, file.name));
        }
        if self.previews.side_is_loading || self.previews.side.as_ref().is_some_and(|s| s.stage.is_some()) {
            return;
        }
        self.previews.side_is_loading = true;
        self.background(
            move |p| (look_at(p, &path), path),
            |c, ((facts, stage), path)| {
                c.previews.side_is_loading = false;
                if let Some(side) = c.previews.side.as_mut().filter(|s| s.path == path) {
                    (side.facts, side.stage) = (Some(facts), Some(stage));
                }
            },
        );
    }

    // ---- Quick Look

    /// The same file again closes it.
    pub fn toggle_quick_look(&mut self, path: &str, title: Option<String>) {
        if self.previews.quick.as_ref().is_some_and(|q| q.path == path) {
            return self.close_quick_look();
        }
        let title = title.unwrap_or_else(|| name_of(&standardize(path)).to_owned());
        let look = self.new_look(path, title);
        let (id, path) = (look.id, path.to_owned());
        self.previews.quick = Some(look);
        self.background(
            move |p| look_at(p, &path),
            move |c, (facts, stage)| {
                let Some(quick) = c.previews.quick.as_mut().filter(|q| q.id == id) else { return };
                if !facts.exists {
                    // The window may still show what was looked at before.
                    c.close_quick_look();
                    return c.report(&tr!("That file has moved or been deleted."));
                }
                (quick.facts, quick.stage) = (Some(facts), Some(stage));
                c.publish_quick_look();
            },
        );
    }
    pub fn close_quick_look(&mut self) {
        if self.previews.quick.take().is_some() {
            self.publish_quick_look();
        }
    }
    fn publish_quick_look(&self) {
        let quick = self.previews.quick.as_ref().filter(|q| q.stage.is_some());
        let view = quick.map_or(Value::Null, |q| json!({ "id": q.id, "title": q.title, "stage": q.stage_view() }));
        self.cx.host.emit("quicklook", "quicklook", view);
    }
    pub(crate) fn quick_look_intent(&mut self, command: &str) -> Option<Value> {
        match command {
            "ready" => self.publish_quick_look(),
            "close" => self.close_quick_look(),
            "blur" => self.focus_moved(),
            _ => return None,
        }
        Some(Value::Null)
    }
    /// The focus passes between the palette and Quick Look, so only its leaving both is a click away.
    pub(crate) fn focus_moved(&self) {
        self.later(Duration::from_millis(80), |c| {
            if c.previews.quick.is_some() && c.dialog().is_none() && c.cx.platform.front_app().is_some() {
                c.hide_palette(false);
            }
        });
    }
}

impl App {
    fn look(&self, id: &str) -> Option<Shown> {
        let id: u64 = id.parse().ok()?;
        self.with_state(|c| [&c.previews.side, &c.previews.quick].into_iter().flatten().find(|s| s.id == id).cloned())
    }
    /// `<id>` is the file's picture and `<id>:<page>` one page of a PDF.
    pub(crate) fn look_picture(&self, key: &str, pixels: u32) -> Option<Vec<u8>> {
        let (id, page) = key.split_once(':').map_or((key, None), |(id, page)| (id, Some(page)));
        let (shown, platform) = (self.look(id)?, self.platform());
        match page {
            Some(page) => platform.pdf_page(&shown.path, page.parse().ok()?, pixels),
            None => platform.thumbnail(&shown.path, pixels).or_else(|| {
                // Windows has no thumbnail for it: the icon stands in, except for a picture, whose place is kept.
                let is_picture = pictures::dimensions(std::path::Path::new(&shown.path)).is_some();
                (!is_picture).then(|| platform.icon(&shown.path, 256)).flatten()
            }),
        }
    }
    pub(crate) fn look_media(&self, id: &str) -> Option<String> {
        self.look(id).filter(|s| matches!(s.stage, Some(Stage::Media { .. }))).map(|s| s.path)
    }
}
