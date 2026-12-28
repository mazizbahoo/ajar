//! What each feature gives to the shared folder and takes from it.

use crate::{App, Core};
use ajar_core::ai::chat::SyncedChat;
use ajar_core::ai::presets::{self, Preset};
use ajar_core::clipboard::store::ClipboardStore;
use ajar_core::clipboard::{ClipItem, ClipKind};
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding};
use ajar_core::launcher::{Aliases, BuiltinFallback, Fallback, Favorites};
use ajar_core::mcp::{Server, Trust};
use ajar_core::notes;
use ajar_core::quick_actions::{store as actions, Custom};
use ajar_core::quicklinks::{Quicklink, QuicklinkError};
use ajar_core::settings::Key;
use ajar_core::settings_file::{self as file, FileKey};
use ajar_core::snippets::repository::Repository;
use ajar_core::sync::*;
use ajar_platform::Platform;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

pub fn all<'s>(app: &'s Arc<App>, device: DeviceSource) -> Vec<Box<dyn Source + 's>> {
    vec![
        Box::new(device),
        Box::new(Settings(app)),
        Box::new(Shortcuts(app)),
        Box::new(Lists(app)),
        Box::new(Library::new(Snippets(app))),
        Box::new(Library::new(Notes { app, disk: app.platform(), not_text: BTreeSet::new() })),
        Box::new(Quicklinks(app)),
        Box::new(Chats(app)),
        Box::new(Records::<Preset>(app, PhantomData)),
        Box::new(Records::<Custom>(app, PhantomData)),
        Box::new(Records::<Server>(app, PhantomData)),
        Box::new(Clips { app, kind: ClipKind::Text, held: HashMap::new() }),
        Box::new(Clips { app, kind: ClipKind::Image, held: HashMap::new() }),
    ]
}
fn encode(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}
fn versions(all: impl IntoIterator<Item = (String, Vec<u8>)>) -> Option<Versions> {
    Some(all.into_iter().map(|(k, v)| (k, version_of(&v))).collect())
}
impl Core {
    fn entry_keys(&self) -> EntryKeys {
        EntryKeys::new(&self.snippets_folder(), &self.cx.platform.home_folder())
    }
}

// ---- settings.json's keys, one record each

struct Settings<'s>(&'s App);
impl Settings<'_> {
    fn read(&self, wanted: Option<&str>) -> BTreeMap<String, Vec<u8>> {
        self.0.with(|c| {
            let keys = synced_settings().filter(|k| wanted.is_none_or(|w| w == *k));
            let mut one = |k: &str| match FileKey::from_path(k) {
                Some(key) => file::render(&[(key, c.with_stores(|s, held| s.read(key, held)))].into()).into_bytes(),
                None => encode(&c.defaults.bool(Key::LaunchAtLogin)),
            };
            keys.map(|k| (k.to_owned(), one(k))).collect()
        })
    }
}
impl Source for Settings<'_> {
    fn id(&self) -> SourceId {
        SourceId::Settings
    }
    fn snapshot(&mut self, _: &mut State) -> Option<Versions> {
        versions(self.read(None))
    }
    fn payload(&mut self, _: &State, key: &str) -> Option<Vec<u8>> {
        self.read(Some(key)).remove(key)
    }
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        let mut values = BTreeMap::new();
        for (key, payload) in &changes.upserts {
            let Some(name) = FileKey::from_path(key) else { continue };
            let Ok(mut parsed) = file::parse(payload) else { continue };
            values.extend(parsed.values.remove(&name).map(|v| (name, v)));
        }
        let login = changes.upserts.get(LAUNCH_AT_LOGIN).and_then(|p| serde_json::from_slice::<bool>(p).ok());
        self.0.with(|c| {
            if let Some(on) = login.filter(|on| *on != c.defaults.bool(Key::LaunchAtLogin)) {
                c.set_setting(Key::LaunchAtLogin, on.into());
            }
            // What can't be taken, such as a shortcut in use here, leaves this PC's own.
            c.apply_file_values(&values);
        });
        BTreeSet::new()
    }
}

// ---- Shortcuts and aliases of content

#[derive(Default, PartialEq, Serialize, Deserialize)]
struct Shortcut {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    binding: Option<HotKeyBinding>,
}
impl Shortcut {
    fn of(c: &Core, entry: &str) -> Option<Self> {
        let binding = HotKeyAction::from_entry_id(entry).and_then(|a| c.shortcuts.keys.get(&a));
        let found = Self { alias: Aliases::get(&c.defaults, entry).map(str::to_owned), binding };
        (found != Self::default()).then_some(found)
    }
}
struct Shortcuts<'s>(&'s App);
impl Source for Shortcuts<'_> {
    fn id(&self) -> SourceId {
        SourceId::LauncherShortcuts
    }
    fn snapshot(&mut self, _: &mut State) -> Option<Versions> {
        self.0.with(|c| {
            let keys = c.entry_keys();
            let mut rows: BTreeSet<String> = Aliases::all(&c.defaults).into_keys().filter(|k| is_content_shortcut(k)).collect();
            rows.extend(c.shortcuts.keys.all().filter_map(|(action, _)| match action {
                HotKeyAction::Quicklink(id) => Some(format!("{}{id}", ajar_core::quicklinks::ENTRY_PREFIX)),
                HotKeyAction::QuickAction(id) => Some(Custom::entry_of(*id)),
                HotKeyAction::Snippet(path) => Some(format!("{}{path}", ajar_core::snippets::Stored::PREFIX)),
                _ => None,
            }));
            versions(rows.iter().filter_map(|row| Some((keys.portable(row), encode(&Shortcut::of(c, row)?)))))
        })
    }
    fn payload(&mut self, _: &State, key: &str) -> Option<Vec<u8>> {
        self.0.with(|c| Shortcut::of(c, &c.entry_keys().local(key)).map(|s| encode(&s)))
    }
    /// One whose row isn't here yet waits for it, and keys that are taken stay as they are here.
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        self.0.with(|c| {
            let keys = c.entry_keys();
            c.quicklink_store();
            let quicklinks = c.all_quicklinks().iter().map(Quicklink::entry_id);
            let actions = c.quick.own.all.iter().map(Custom::entry_id);
            let rows: HashSet<String> = quicklinks.chain(actions).chain(c.all_snippets().iter().map(|s| s.entry_id())).collect();
            let mut waiting = BTreeSet::new();
            for (key, payload) in changes.upserts.iter().filter(|(k, _)| is_content_shortcut(k)) {
                let row = keys.local(key);
                if !rows.contains(&row) {
                    waiting.insert(key.clone());
                    continue;
                }
                let Ok(shortcut) = serde_json::from_slice::<Shortcut>(payload) else { continue };
                Aliases::set(&mut c.defaults, &row, shortcut.alias.as_deref().unwrap_or(""));
                let Some(action) = HotKeyAction::from_entry_id(&row) else { continue };
                let is_taken = shortcut.binding.is_some_and(|b| c.shortcuts.keys.owner(b, &action).is_some());
                if !is_taken && c.shortcuts.keys.get(&action) != shortcut.binding {
                    c.set_hotkey(action, shortcut.binding);
                }
            }
            for key in changes.deletions.iter().filter(|k| is_content_shortcut(k)) {
                let row = keys.local(key);
                Aliases::set(&mut c.defaults, &row, "");
                if let Some(action) = HotKeyAction::from_entry_id(&row).filter(|a| c.shortcuts.keys.get(a).is_some()) {
                    c.set_hotkey(action, None);
                }
            }
            waiting
        })
    }
}

// ---- Favorites and fallbacks, a list each

#[derive(Serialize, Deserialize)]
struct Fallbacks {
    order: Vec<String>,
    disabled: BTreeSet<String>,
}
const FAVORITES: &str = "favorites";
const FALLBACKS: &str = "fallbacks";

struct Lists<'s>(&'s App);
impl Source for Lists<'_> {
    fn id(&self) -> SourceId {
        SourceId::LauncherLists
    }
    fn snapshot(&mut self, state: &mut State) -> Option<Versions> {
        versions([FAVORITES, FALLBACKS].into_iter().filter_map(|k| Some((k.to_owned(), self.payload(state, k)?))))
    }
    fn payload(&mut self, _: &State, key: &str) -> Option<Vec<u8>> {
        self.0.with(|c| match key {
            FAVORITES => {
                let keys = c.entry_keys();
                Some(encode(&Favorites::keys(&c.defaults).iter().map(|k| keys.portable(k)).collect::<Vec<_>>()))
            }
            FALLBACKS => Some(encode(&Fallbacks { order: Fallback::stored_order(&c.defaults), disabled: Fallback::disabled(&c.defaults) })),
            _ => None,
        })
    }
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        self.0.with(|c| {
            if let Some(all) = changes.upserts.get(FAVORITES).and_then(|p| serde_json::from_slice::<Vec<String>>(p).ok()) {
                let keys = c.entry_keys();
                Favorites::replace(&mut c.defaults, all.iter().map(|k| keys.local(k)).collect());
            }
            if let Some(mut all) = changes.upserts.get(FALLBACKS).and_then(|p| serde_json::from_slice::<Fallbacks>(p).ok()) {
                // It runs what the query says, so another PC may turn it off but never on.
                let shell = Fallback::Builtin(BuiltinFallback::RunShellCommand).id();
                all.disabled.extend(Fallback::disabled(&c.defaults).take(&shell));
                let was = Fallback::disabled(&c.defaults);
                for id in was.union(&all.disabled) {
                    Fallback::set_enabled(&mut c.defaults, id, !all.disabled.contains(id));
                }
                Fallback::set_order(&mut c.defaults, all.order);
            }
        });
        BTreeSet::new()
    }
}

// ---- Files

struct Snippets<'s>(&'s App);
impl Snippets<'_> {
    fn repository(&self) -> Repository {
        Repository::new(&self.folder())
    }
}
impl FileStore for Snippets<'_> {
    fn id(&self) -> SourceId {
        SourceId::Snippets
    }
    fn folder(&self) -> PathBuf {
        self.0.with(|c| c.snippets_folder())
    }
    fn identity(&self, folder: &Path) -> Option<String> {
        self.0.platform().folder_id(folder)
    }
    fn files(&mut self, _: &State) -> Option<BTreeMap<String, Vec<u8>>> {
        self.repository().files().ok()
    }
    fn file(&mut self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.folder().join(name)).ok()
    }
    fn write(&mut self, files: &BTreeMap<String, Vec<u8>>, recycle: &BTreeSet<String>) -> bool {
        let (repository, platform) = (self.repository(), self.0.platform());
        let bin = |path: &Path| platform.recycle(&path.to_string_lossy()).map_err(|e| e.0);
        let done = files.iter().all(|(name, data)| repository.write(name, data).is_ok())
            && recycle.iter().all(|name| repository.recycle(name, bin).is_ok());
        self.0.with(Core::reload_snippets);
        done
    }
    fn set_aside(&mut self, name: &str) -> bool {
        self.repository().set_aside(name).is_ok()
    }
}

struct Notes<'s> {
    app: &'s App,
    disk: Arc<dyn Platform>,
    not_text: BTreeSet<String>,
}
impl Notes<'_> {
    fn repository(&self) -> notes::Repository<'_> {
        notes::Repository::new(self.folder(), |path: &Path| self.disk.recycle(&path.to_string_lossy()).map_err(|e| e.0))
    }
}
impl FileStore for Notes<'_> {
    fn id(&self) -> SourceId {
        SourceId::Notes
    }
    fn folder(&self) -> PathBuf {
        self.app.with(|c| c.notes_folder())
    }
    fn identity(&self, folder: &Path) -> Option<String> {
        self.disk.folder_id(folder)
    }
    fn files(&mut self, state: &State) -> Option<BTreeMap<String, Vec<u8>>> {
        // Only our own folder, and only before anything was in it: one that went missing must not look emptied.
        let is_new = self.app.with(|c| c.defaults.bool(Key::NotesEnabled) && c.defaults.opt_str(Key::NotesFolder).is_none());
        if is_new && !state.ledger.has_local(SourceId::Notes) {
            std::fs::create_dir_all(self.folder()).ok()?;
        }
        let (notes, not_text) = self.repository().readable().ok()?;
        self.not_text = not_text;
        Some(notes.into_iter().map(|(name, text)| (name, text.into_bytes())).collect())
    }
    fn unreadable(&mut self) -> BTreeSet<String> {
        self.not_text.clone()
    }
    fn file(&mut self, name: &str) -> Option<Vec<u8>> {
        Some(self.repository().load(name).ok()?.source.into_bytes())
    }
    fn write(&mut self, files: &BTreeMap<String, Vec<u8>>, recycle: &BTreeSet<String>) -> bool {
        // The open note's draft is newer than anything that comes, and wins.
        let held = self.app.with(|c| c.unsaved_note());
        let is_free = |name: &&String| held.as_ref() != Some(*name);
        let texts = files.iter().filter(|(name, _)| is_free(name)).filter_map(|(n, d)| Some((n.clone(), String::from_utf8(d.clone()).ok()?)));
        let gone: Vec<String> = recycle.iter().filter(is_free).cloned().collect();
        let done = self.repository().apply(&texts.collect::<Vec<_>>(), &gone).is_ok();
        self.app.with(Core::notes_were_imported);
        done
    }
    fn set_aside(&mut self, name: &str) -> bool {
        let Ok(new) = self.repository().set_aside(name) else { return false };
        self.app.with(|c| c.note_was_renamed(name, &new));
        true
    }
}

// ---- Quicklinks

struct Quicklinks<'s>(&'s App);
fn key_of(q: &Quicklink) -> String {
    q.id.to_string()
}
fn same_name(a: &Quicklink, b: &Quicklink) -> bool {
    a.name.trim().to_lowercase() == b.name.trim().to_lowercase()
}
impl Source for Quicklinks<'_> {
    fn id(&self) -> SourceId {
        SourceId::Quicklinks
    }
    fn snapshot(&mut self, _: &mut State) -> Option<Versions> {
        self.0.with(|c| {
            let store = c.quicklink_store();
            if store.is_available() { versions(store.all().iter().map(|q| (key_of(q), encode(q)))) } else { None }
        })
    }
    fn payload(&mut self, _: &State, key: &str) -> Option<Vec<u8>> {
        let id = Uuid::parse_str(key).ok()?;
        self.0.with(|c| c.quicklink_store().get(id).map(|q| encode(&q)))
    }
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        let mut gone = HashSet::new();
        let mut waiting = BTreeSet::new();
        self.0.with(|c| {
            c.change_quicklinks(|store| {
                for key in &changes.deletions {
                    let Some(q) = Uuid::parse_str(key).ok().and_then(|id| store.get(id)).cloned() else { continue };
                    match store.remove(q.id) {
                        Ok(()) => drop(gone.insert(q.entry_id())),
                        Err(_) => drop(waiting.insert(key.clone())),
                    }
                }
                for (key, payload) in &changes.upserts {
                    let Some(q) = serde_json::from_slice::<Quicklink>(payload).ok().filter(|q| key_of(q) == *key) else { continue };
                    match store.take_in(&q) {
                        Ok(made_way) => gone.extend(made_way.iter().map(Quicklink::entry_id)),
                        Err(QuicklinkError::StorageUnavailable) => drop(waiting.insert(key.clone())),
                        Err(_) => {}
                    }
                }
            });
            c.forget_entries(gone);
        });
        waiting
    }
    /// By name or destination, as an import judges them.
    fn duplicates(&mut self, incoming: &BTreeMap<String, Vec<u8>>, candidates: &BTreeSet<String>) -> BTreeSet<String> {
        let arriving: Vec<Quicklink> = incoming.values().filter_map(|p| serde_json::from_slice(p).ok()).collect();
        let is_one = |q: &&Quicklink| arriving.iter().any(|a| same_name(a, q) || a.link.trim() == q.link.trim());
        self.0.with(|c| {
            let all = c.quicklink_store().all().iter().filter(|q| candidates.contains(&key_of(q)));
            all.filter(is_one).map(key_of).collect()
        })
    }
}

// ---- Lists of records, each known by its id

trait Record: Serialize + serde::de::DeserializeOwned + Clone {
    const SOURCE: SourceId;
    fn id(&self) -> Uuid;
    /// As it travels. None while the list isn't there, which is not the same as empty.
    fn all(c: &Core) -> Option<Vec<Self>>;
    /// False where it has to wait.
    fn save(self, c: &mut Core) -> bool;
    fn remove(c: &mut Core, id: Uuid) -> bool;
    fn is_one(&self, other: &Self) -> bool;
}
struct Records<'s, R>(&'s App, PhantomData<R>);
impl<R: Record> Source for Records<'_, R> {
    fn id(&self) -> SourceId {
        R::SOURCE
    }
    fn snapshot(&mut self, _: &mut State) -> Option<Versions> {
        self.0.with(|c| versions(R::all(c)?.iter().map(|r| (r.id().to_string(), encode(r)))))
    }
    fn payload(&mut self, _: &State, key: &str) -> Option<Vec<u8>> {
        self.0.with(|c| R::all(c)?.iter().find(|r| r.id().to_string() == key).map(encode))
    }
    /// Saves first, so an arriving twin can take over what a duplicate held before that goes.
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        let mut waiting = BTreeSet::new();
        self.0.with(|c| {
            for (key, payload) in &changes.upserts {
                let Some(r) = serde_json::from_slice::<R>(payload).ok().filter(|r| r.id().to_string() == *key) else { continue };
                if !r.save(c) {
                    waiting.insert(key.clone());
                }
            }
            for key in &changes.deletions {
                let Ok(id) = Uuid::parse_str(key) else { continue };
                if R::all(c).is_some_and(|all| all.iter().any(|r| r.id() == id)) && !R::remove(c, id) {
                    waiting.insert(key.clone());
                }
            }
        });
        waiting
    }
    fn duplicates(&mut self, incoming: &BTreeMap<String, Vec<u8>>, candidates: &BTreeSet<String>) -> BTreeSet<String> {
        let arriving: Vec<R> = incoming.values().filter_map(|p| serde_json::from_slice(p).ok()).collect();
        let all = self.0.with(|c| R::all(c)).unwrap_or_default();
        let found = all.iter().filter(|r| arriving.iter().any(|a| a.is_one(r)));
        found.map(|r| r.id().to_string()).filter(|key| candidates.contains(key)).collect()
    }
}
/// Presets live only while AI is on, so they wait for it rather than read as deleted.
impl Record for Preset {
    const SOURCE: SourceId = SourceId::ChatPresets;
    fn id(&self) -> Uuid {
        self.id
    }
    fn all(c: &Core) -> Option<Vec<Self>> {
        (c.defaults.bool(Key::AiEnabled) && c.ai.presets.is_available).then(|| c.ai.presets.all.clone())
    }
    fn save(self, c: &mut Core) -> bool {
        if !c.defaults.bool(Key::AiEnabled) || !c.ai.presets.is_available {
            return false;
        }
        let is_new = c.ai.presets.get(self.id).is_none();
        c.save_preset(self, is_new).err().is_none_or(|why| why != presets::Problem::Storage.to_string())
    }
    fn remove(c: &mut Core, id: Uuid) -> bool {
        let is_gone = c.ai.presets.remove(id).is_ok();
        if is_gone {
            c.ai.chats.follow_preset(id, None);
        }
        is_gone
    }
    fn is_one(&self, other: &Self) -> bool {
        self.name == other.name && self.instructions == other.instructions
    }
}
/// The action travels; which model runs it stays with each PC.
impl Record for Custom {
    const SOURCE: SourceId = SourceId::QuickActions;
    fn id(&self) -> Uuid {
        self.id
    }
    fn all(c: &Core) -> Option<Vec<Self>> {
        c.quick.own.is_available.then(|| c.quick.own.all.clone())
    }
    fn save(self, c: &mut Core) -> bool {
        let own = &mut c.quick.own;
        let saved = if own.get(self.id).is_none() { own.add(self).map(drop) } else { own.update(self) };
        c.publish_builtin();
        saved != Err(actions::Problem::Storage)
    }
    fn remove(c: &mut Core, id: Uuid) -> bool {
        let Ok(gone) = c.quick.own.remove(id) else { return false };
        c.forget_own_actions(gone.into_iter().collect());
        true
    }
    fn is_one(&self, other: &Self) -> bool {
        self.name == other.name && self.instructions == other.instructions
    }
}
/// Credentials stay in each PC's Credential Manager, and trust is each PC's own: it never travels.
impl Record for Server {
    const SOURCE: SourceId = SourceId::McpServers;
    fn id(&self) -> Uuid {
        self.id
    }
    fn all(c: &Core) -> Option<Vec<Self>> {
        Some(c.mcp.servers.iter().map(|s| Self { trust: Trust::Ask, ..s.clone() }).collect())
    }
    fn save(self, c: &mut Core) -> bool {
        c.apply_synced_mcp(self);
        true
    }
    fn remove(c: &mut Core, id: Uuid) -> bool {
        c.remove_mcp(id).is_ok()
    }
    fn is_one(&self, other: &Self) -> bool {
        self.is_twin(other)
    }
}

// ---- Chats. Off, the history isn't open, so arrivals wait for it

struct Chats<'s>(&'s App);
impl Source for Chats<'_> {
    fn id(&self) -> SourceId {
        SourceId::Chats
    }
    /// Cheap to read for thousands of them: the summary moves whenever the chat does.
    fn snapshot(&mut self, _: &mut State) -> Option<Versions> {
        self.0.with(|c| {
            let all = chats(c)?.conversations.iter().map(|chat| {
                let fields = (chat.updated_at.to_bits(), chat.count, &chat.custom_title, &chat.generated_title, chat.is_pinned);
                (chat.id.to_string(), encode(&fields))
            });
            versions(all)
        })
    }
    fn payload(&mut self, _: &State, key: &str) -> Option<Vec<u8>> {
        let id = Uuid::parse_str(key).ok()?;
        self.0.with(|c| {
            // A reply still arriving reads back as interrupted, so its chat travels once it has finished.
            let is_answering = c.ai.chats.answering().contains(&id);
            let history = chats(c).filter(|_| !is_answering)?;
            let conversation = history.get(id)?.clone();
            Some(encode(&SyncedChat::new(&history.session(id)?, &conversation)))
        })
    }
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        self.0.with(|c| {
            // A reply that is arriving belongs to the chat as it is here, so the change waits for its end.
            let (answering, now) = (c.ai.chats.answering(), c.now());
            let is_busy = |key: &str| Uuid::parse_str(key).is_ok_and(|id| answering.contains(&id));
            let Some(history) = chats(c) else { return changes.upserts.keys().chain(&changes.deletions).cloned().collect() };
            let (mut waits, mut changed) = (BTreeSet::new(), vec![]);
            for key in &changes.deletions {
                if is_busy(key) {
                    waits.insert(key.clone());
                } else if let Ok(id) = Uuid::parse_str(key) {
                    history.remove(id);
                    changed.push(id);
                }
            }
            for (key, payload) in &changes.upserts {
                let chat = serde_json::from_slice::<SyncedChat>(payload).ok().filter(|chat| chat.id.to_string() == *key);
                let Some(chat) = chat else { continue };
                if is_busy(key) || !history.apply_synced(&chat) {
                    waits.insert(key.clone());
                } else {
                    changed.push(chat.id);
                }
            }
            for id in changed {
                c.ai.chats.reload(id, &mut c.ai.history, now);
            }
            waits
        })
    }
}
fn chats(c: &mut Core) -> Option<&mut ajar_core::ai::history::History> {
    Some(&mut c.ai.history).filter(|h| c.defaults.bool(Key::AiEnabled) && h.is_available)
}

// ---- The clipboard's history. A copied file only names a place on one PC

/// The first line of what is stored; a picture's bytes follow it as they are.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Clip {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    copied_at: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pinned_at: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
}
/// Without its text or picture, so that a whole history costs little to hold.
struct Row {
    id: String,
    created_at: f64,
    pinned_at: Option<f64>,
}
struct Clips<'s> {
    app: &'s App,
    kind: ClipKind,
    /// The last reading's rows by key, oldest first.
    held: HashMap<String, Vec<Row>>,
}
/// Where the history lies, while it may be read.
struct Place {
    database: PathBuf,
    images: PathBuf,
    keys: EntryKeys,
}
fn representative(rows: &[Row]) -> Option<&Row> {
    // A pin counts for more than a later copy.
    rows.iter().rev().find(|r| r.pinned_at.is_some()).or(rows.last())
}
/// The name the store gives a picture, checked before an arriving key may name a file here.
fn is_blob_name(name: &str) -> bool {
    name.strip_suffix(".png").is_some_and(|stem| stem.len() == 36 && Uuid::parse_str(stem).is_ok())
}
fn clip_key(item: &ClipItem, images: &Path) -> Option<String> {
    match item.kind {
        ClipKind::Text => item.text.as_ref().map(|t| version_of(t.as_bytes())),
        ClipKind::Image => {
            let path = Path::new(item.image_path.as_ref()?);
            let name = path.file_name()?.to_str()?;
            (path.parent() == Some(images) && is_blob_name(name)).then(|| name.to_lowercase())
        }
        ClipKind::File => None,
    }
}
impl Clips<'_> {
    fn place(&self) -> Option<Place> {
        let category = self.id().category("")?;
        self.app.with(|c| {
            let store = &c.clip.store;
            let is_active = c.defaults.bool(Key::ClipboardEnabled) && c.includes(category) && store.is_open();
            is_active.then(|| Place { database: store.path().into(), images: store.images_dir().into(), keys: c.entry_keys() })
        })
    }
    /// None if it couldn't be read to the end, which must pause rather than delete.
    fn rows(&self, place: &Place) -> Option<HashMap<String, Vec<Row>>> {
        let mut rows: HashMap<String, Vec<Row>> = HashMap::new();
        let is_whole = ClipboardStore::for_each_stored(&place.database, |item| {
            if let Some(key) = clip_key(&item, &place.images).filter(|_| item.kind == self.kind) {
                rows.entry(key).or_default().push(Row { id: item.id, created_at: item.created_at, pinned_at: item.pinned_at });
            }
        });
        is_whole.then_some(rows)
    }
}
impl Source for Clips<'_> {
    fn id(&self) -> SourceId {
        if self.kind == ClipKind::Image { SourceId::ClipboardImages } else { SourceId::ClipboardText }
    }
    fn snapshot(&mut self, _: &mut State) -> Option<Versions> {
        self.held = self.rows(&self.place()?)?;
        let version = |r: &Row| version_of(format!("{}\0{}", r.created_at, r.pinned_at.unwrap_or(0.0)).as_bytes());
        Some(self.held.iter().filter_map(|(key, rows)| Some((key.clone(), version(representative(rows)?)))).collect())
    }
    fn payload(&mut self, _: &State, key: &str) -> Option<Vec<u8>> {
        let place = self.place()?;
        if self.held.is_empty() {
            self.held = self.rows(&place)?;
        }
        let row = representative(self.held.get(key)?)?;
        let item = self.app.with(|c| c.clip.store.item(&row.id))?;
        let is_same = (item.created_at, item.pinned_at) == (row.created_at, row.pinned_at);
        if !is_same || clip_key(&item, &place.images).as_deref() != Some(key) {
            return None;
        }
        let clip = Clip {
            text: item.text.clone(),
            copied_at: item.created_at,
            pinned_at: item.pinned_at,
            source: item.source.as_ref().map(|s| place.keys.portable(s)),
        };
        let mut data = encode(&clip);
        if let Some(path) = &item.image_path {
            data.push(b'\n');
            data.extend(std::fs::read(path).ok()?);
        }
        Some(data)
    }
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        let Some((place, local)) = self.place().and_then(|p| self.rows(&p).map(|r| (p, r))) else { return changes.keys() };
        let mut keys: HashMap<String, &String> = HashMap::new();
        let (mut arrivals, mut pictures) = (vec![], HashMap::new());
        for (key, payload) in &changes.upserts {
            // A picture may hold anything, text in its line no line break.
            let end = payload.iter().position(|b| *b == b'\n');
            let Ok(clip) = serde_json::from_slice::<Clip>(&payload[..end.unwrap_or(payload.len())]) else { continue };
            let existing = local.get(key).and_then(|rows| representative(rows)).map(|r| r.id.clone());
            let image_path = match self.kind {
                ClipKind::Image if is_blob_name(key) && (existing.is_some() || end.is_some()) => {
                    Some(place.images.join(key).to_string_lossy().into_owned())
                }
                ClipKind::Text if clip.text.as_ref().is_some_and(|t| version_of(t.as_bytes()) == *key) => None,
                _ => continue,
            };
            if let (None, Some(path), Some(end)) = (&existing, &image_path, end) {
                pictures.insert(path.clone(), payload[end + 1..].to_vec());
            }
            let item = ClipItem {
                id: existing.unwrap_or_else(|| Uuid::new_v4().to_string()),
                kind: self.kind,
                text: clip.text.filter(|_| self.kind == ClipKind::Text),
                image_path,
                created_at: clip.copied_at,
                source: clip.source.map(|s| place.keys.local(&s)),
                pinned_at: clip.pinned_at,
            };
            keys.insert(item.id.clone(), key);
            arrivals.push(item);
        }
        let mut removed = HashSet::new();
        for key in &changes.deletions {
            for row in local.get(key).into_iter().flatten() {
                removed.insert(row.id.clone());
                keys.insert(row.id.clone(), key);
            }
        }
        if arrivals.is_empty() && removed.is_empty() {
            return BTreeSet::new();
        }
        let failed = ClipboardStore::apply_synced(&place.database, &place.images, arrivals, &pictures, &removed);
        self.app.with(Core::clipboard_was_imported);
        failed.iter().filter_map(|id| keys.get(id).map(|k| (*k).clone())).collect()
    }
}
