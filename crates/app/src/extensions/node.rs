//! Node.js: the user's own where it is new enough, or else one of ours, fetched once from nodejs.org.

use crate::Core;
use ajar_core::extensions::package::{self, MOST_DOWNLOAD};
use ajar_core::extensions::tools::{major, Download, NODE_VERSION, OLDEST_NODE};
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::{process, NetError, Platform};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

type Waiting = Box<dyn FnOnce(&mut Core, Option<PathBuf>) + Send>;
#[derive(Default)]
pub(super) struct Node {
    path: Option<PathBuf>,
    is_looking: bool,
    waiting: Vec<Waiting>,
    /// The one there was too old, or none was.
    is_missing: bool,
    /// Someone among those who wait wants one fetched.
    may_fetch: bool,
}

/// Folders the user named, separated like the PATH.
pub(super) fn search_folders(c: &Core) -> Vec<String> {
    c.defaults.str(Key::ExtensionSearchPaths).split(';').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect()
}
pub(super) fn offline(e: NetError) -> String {
    match e {
        NetError::Offline => tr!("There is no internet connection."),
        _ => tr!("The download failed. Try again."),
    }
}
fn own_node(tools: &Path) -> PathBuf {
    let folder = tools.join(format!("node-{NODE_VERSION}"));
    folder.join(if cfg!(windows) { "node.exe" } else { "node" })
}
fn is_new_enough(node: &Path) -> bool {
    let told = process::run(node, &["--version".as_ref()], &std::env::temp_dir(), &AtomicBool::new(false));
    told.is_ok_and(|(went, said)| went && major(&said).is_some_and(|v| v >= OLDEST_NODE))
}
fn find(p: &dyn Platform, tools: &Path, folders: &[String]) -> Option<PathBuf> {
    p.tool("node", folders).filter(|n| is_new_enough(n)).or_else(|| Some(own_node(tools)).filter(|n| n.is_file()))
}
fn fetch(p: &dyn Platform, tools: &Path) -> Result<PathBuf, String> {
    let from = Download::node();
    let bytes = p.fetch_file(&from.url, MOST_DOWNLOAD, &AtomicBool::new(false)).map_err(offline)?;
    if !from.is(&bytes) {
        return Err(tr!("The download is damaged."));
    }
    let node = own_node(tools);
    let (place, part) = (node.parent().unwrap_or(tools), tools.join(".making-node"));
    let _ = std::fs::remove_dir_all(&part);
    package::unpack(&bytes, &part).map_err(|e| e.0)?;
    // The archive holds one folder, named after its version.
    let inside = std::fs::read_dir(&part).ok().and_then(|mut d| d.next()?.ok()).map(|e| e.path()).ok_or_else(|| tr!("The download is damaged."))?;
    let _ = std::fs::remove_dir_all(place);
    std::fs::rename(inside, place).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(part);
    Some(node).filter(|n| n.is_file()).ok_or_else(|| tr!("The download is damaged."))
}

impl Core {
    pub(super) fn tools_folder(&self) -> PathBuf {
        self.extensions.data.join("tools")
    }
    /// Hands over the Node to run with. `may_fetch` gets one where there is none, and tells the user how that goes.
    pub(super) fn with_node(&mut self, may_fetch: bool, then: impl FnOnce(&mut Core, Option<PathBuf>) + Send + 'static) {
        if let Some(path) = self.extensions.node.path.clone().filter(|p| p.is_file()) {
            return then(self, Some(path));
        }
        self.extensions.node.waiting.push(Box::new(then));
        self.extensions.node.is_missing &= !may_fetch;
        self.extensions.node.may_fetch |= may_fetch;
        if std::mem::replace(&mut self.extensions.node.is_looking, true) {
            return;
        }
        let (tools, folders) = (self.tools_folder(), search_folders(self));
        let place = tools.clone();
        self.background(
            move |p| find(p, &tools, &folders),
            move |c, found| match found {
                None if c.extensions.node.may_fetch => {
                    c.hud("progress", &tr!("Getting Node.js, which extensions run in…"));
                    c.background(
                        move |p| fetch(p, &place),
                        |c, got| match got {
                            Ok(node) => {
                                c.hud("success", &tr!("Extensions are ready"));
                                c.found_node(Some(node));
                            }
                            Err(e) => {
                                c.report(&tr!("Node.js couldn’t be installed: %@", e));
                                c.found_node(None);
                            }
                        },
                    );
                }
                found => c.found_node(found),
            },
        );
    }
    fn found_node(&mut self, node: Option<PathBuf>) {
        let n = &mut self.extensions.node;
        (n.path, n.is_looking, n.is_missing, n.may_fetch) = (node.clone(), false, node.is_none(), false);
        for then in std::mem::take(&mut n.waiting) {
            then(self, node.clone());
        }
    }
    /// The user named other folders, or may have installed one meanwhile.
    pub(super) fn forget_node(&mut self) {
        self.extensions.node.path = None;
    }
}
