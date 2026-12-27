//! Reads a Raycast 2 export. `docs/raycast-import.md` has the format.
//!
//! The file is `RAYCFG3\n`, the header's length, the header as gzipped JSON, and then the content: gzipped JSON again,
//! locked with a key made from the user's password.

use super::settings::{HotkeyBackup, SettingsBackup};
use crate::clipboard::ClipItem;
use crate::hotkeys::{vk, HotKeyBinding, KeyShortcut, Modifiers};
use crate::launcher::{CommandId, WindowCommand};
use crate::quicklinks::{archive::moment, raycast as quicklinks, Quicklink};
use crate::settings::Key;
use crate::snippets::Snippet;
use aes_gcm::aead::consts::U16;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{aes::Aes256, AesGcm, Nonce};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::Read;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaycastError {
    NotRaycast,
    /// Or the file was changed: the two can't be told apart.
    WrongPassphrase,
    Corrupt,
    TooLarge,
}
impl fmt::Display for RaycastError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&match self {
            Self::NotRaycast => tr!("This doesn’t look like a Raycast export (.rayconfig)."),
            Self::WrongPassphrase => tr!("Incorrect passphrase, or the file is corrupted."),
            Self::Corrupt => tr!("The Raycast export could not be read."),
            Self::TooLarge => {
                tr!("This export is too large to import. Clear some Raycast clipboard history and export again.")
            }
        })
    }
}
type Result<T> = std::result::Result<T, RaycastError>;

// ---- The container

const MAGIC: &[u8] = b"RAYCFG3\n";
const FIXED: usize = 12;
const MAX_HEADER: usize = 1024 * 1024;
/// By then the content is known to be Raycast's own, so this only bounds the memory.
const MAX_CONTENT: usize = 512 * 1024 * 1024;
const SCHEMA: i64 = 3;

/// From the first bytes alone, so a file can be named before a password is typed.
pub fn is_export(raw: &[u8]) -> bool {
    raw.starts_with(MAGIC)
}
pub fn decrypt(raw: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    decrypt_with(raw, |salt| derive_key(passphrase, salt))
}
fn derive_key(passphrase: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut key = [0; 32];
    let how = scrypt::Params::new(14, 8, 1, 32).expect("the numbers are allowed");
    scrypt::scrypt(passphrase.as_bytes(), salt, &how, &mut key).expect("the length is allowed");
    key
}
pub fn decrypt_with(raw: &[u8], key_for: impl FnOnce(&[u8; 16]) -> [u8; 32]) -> Result<Vec<u8>> {
    if !is_export(raw) {
        return Err(RaycastError::NotRaycast);
    }
    let length = raw.get(8..FIXED).ok_or(RaycastError::Corrupt)?;
    let length = u32::from_le_bytes(length.try_into().map_err(|_| RaycastError::Corrupt)?) as usize;
    if length == 0 || length > MAX_HEADER {
        return Err(RaycastError::Corrupt);
    }
    let header = raw.get(FIXED..FIXED + length).ok_or(RaycastError::Corrupt)?;
    let locked = &raw[FIXED + length..];
    let header: Value = gunzip(header, MAX_HEADER).ok().and_then(|h| serde_json::from_slice(&h).ok()).ok_or(RaycastError::Corrupt)?;
    let sixteen = |name: &str| header["encryption"][name].as_str().and_then(unhex);
    let (Some(iv), Some(salt), Some(SCHEMA)) = (sixteen("iv"), sixteen("salt"), header["schemaVersion"].as_i64()) else {
        return Err(RaycastError::Corrupt);
    };
    // The seal alone takes sixteen bytes.
    if locked.len() <= 16 {
        return Err(RaycastError::Corrupt);
    }
    let cipher = AesGcm::<Aes256, U16>::new(&key_for(&salt).into());
    let content = cipher.decrypt(Nonce::<U16>::from_slice(&iv), locked).map_err(|_| RaycastError::WrongPassphrase)?;
    gunzip(&content, MAX_CONTENT)
}
pub fn gunzip(raw: &[u8], most: usize) -> Result<Vec<u8>> {
    let mut out = vec![];
    let read = flate2::read::GzDecoder::new(raw).take(most as u64 + 1).read_to_end(&mut out);
    match read {
        Err(_) => Err(RaycastError::Corrupt),
        Ok(n) if n > most => Err(RaycastError::TooLarge),
        Ok(_) => Ok(out),
    }
}
fn unhex(text: &str) -> Option<[u8; 16]> {
    if text.len() != 32 || !text.is_ascii() {
        return None;
    }
    let mut out = [0; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

// ---- What can be brought along

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Choice {
    Shortcuts,
    Favorites,
    Aliases,
    EmojiSkinTone,
    LaunchAtLogin,
    TrayIcon,
    ClipboardHistory,
    Snippets,
    Quicklinks,
    PopToRoot,
    CompactMode,
}
impl Choice {
    pub const ALL: [Self; 11] = {
        use Choice::*;
        [
            Shortcuts, Favorites, Aliases, EmojiSkinTone, LaunchAtLogin, TrayIcon, ClipboardHistory, Snippets, Quicklinks,
            PopToRoot, CompactMode,
        ]
    };
    pub fn all() -> BTreeSet<Self> {
        Self::ALL.into()
    }
    pub fn label(self) -> String {
        match self {
            Self::Shortcuts => tr!("Shortcuts"),
            Self::Favorites => tr!("Favorites"),
            Self::Aliases => tr!("Aliases"),
            Self::EmojiSkinTone => tr!("Emoji skin tone"),
            Self::LaunchAtLogin => tr!("Launch at login"),
            Self::TrayIcon => tr!("System tray icon"),
            Self::ClipboardHistory => tr!("Clipboard history"),
            Self::Snippets => tr!("Snippets"),
            Self::Quicklinks => tr!("Quicklinks"),
            Self::PopToRoot => tr!("Pop to root"),
            Self::CompactMode => tr!("Compact mode"),
        }
    }
    pub fn tile(self) -> (&'static str, crate::launcher::tint::IconTint) {
        use crate::launcher::tint::IconTint::Gray;
        use crate::settings::SettingsTab as Tab;
        let of = |tab: Tab| (tab.symbol(), tab.tint());
        match self {
            Self::Shortcuts => ("command", Tab::Commands.tint()),
            Self::Favorites => ("star.fill", Gray),
            Self::Aliases => ("character.cursor.ibeam", Tab::Commands.tint()),
            Self::EmojiSkinTone => of(Tab::Emoji),
            Self::LaunchAtLogin => ("power", Gray),
            Self::TrayIcon => ("menubar.rectangle", Gray),
            Self::ClipboardHistory => of(Tab::Clipboard),
            Self::Snippets => of(Tab::Snippets),
            Self::Quicklinks => of(Tab::Quicklinks),
            Self::PopToRoot => ("arrow.uturn.backward", Gray),
            Self::CompactMode => ("macwindow", Gray),
        }
    }
}

/// Shortcuts that could not be brought along.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skipped {
    pub unsupported: usize,
    pub windows: usize,
    pub unavailable_apps: usize,
    pub duplicates: usize,
    pub hyper_key: bool,
}
impl Skipped {
    fn unsupported(&mut self, is_window: bool) {
        *(if is_window { &mut self.windows } else { &mut self.unsupported }) += 1;
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Import {
    pub backup: SettingsBackup,
    pub clipboard: Vec<ClipItem>,
    pub snippets: Vec<Snippet>,
    pub quicklinks: Vec<Quicklink>,
    /// Pictures whose file has gone.
    pub missing_images: usize,
    pub skipped: Skipped,
}
impl Import {
    /// Only what was chosen.
    pub fn selecting(mut self, chosen: &BTreeSet<Choice>) -> Self {
        let has = |c: Choice| chosen.contains(&c);
        let b = &mut self.backup;
        let owner = |key: &str| {
            Some(match Key::from_raw(key)? {
                Key::EmojiSkinTone => Choice::EmojiSkinTone,
                Key::LaunchAtLogin => Choice::LaunchAtLogin,
                Key::ShowInMenuBar => Choice::TrayIcon,
                Key::PopToRootTimeout => Choice::PopToRoot,
                Key::CompactMode => Choice::CompactMode,
                Key::HyperKey | Key::HyperKeyIncludesShift => Choice::Shortcuts,
                _ => return None,
            })
        };
        if let Some(settings) = &mut b.settings {
            settings.retain(|key, _| owner(key).is_some_and(has));
        }
        b.settings.take_if(|s| s.is_empty());
        if !has(Choice::Shortcuts) {
            (b.hotkeys, self.skipped) = (None, Skipped::default());
        }
        b.favorite_apps.take_if(|_| !has(Choice::Favorites));
        b.launcher_aliases.take_if(|_| !has(Choice::Aliases));
        if !has(Choice::ClipboardHistory) {
            (self.clipboard, self.missing_images) = (vec![], 0);
        }
        if !has(Choice::Snippets) {
            self.snippets.clear();
        }
        if !has(Choice::Quicklinks) {
            self.quicklinks.clear();
        }
        self
    }
}

/// What reading it needs from this PC.
pub struct Here<'a> {
    pub now: f64,
    pub file_exists: &'a dyn Fn(&str) -> bool,
    /// The app Raycast knew by this path.
    pub app_at: &'a dyn Fn(&str) -> Option<String>,
}

pub fn map(content: &[u8], here: &Here) -> Result<Import> {
    let json: Value = serde_json::from_slice(content).map_err(|_| RaycastError::Corrupt)?;
    if !json.is_object() {
        return Err(RaycastError::Corrupt);
    }
    let mut skipped = Skipped::default();
    let commands = json["settings"]["commands"].as_array().map(Vec::as_slice).unwrap_or_default();
    let backup = SettingsBackup {
        settings: settings(&json, &mut skipped),
        hotkeys: hotkeys(&json, commands, here, &mut skipped),
        favorite_apps: favorites(commands, here),
        launcher_aliases: aliases(commands, here),
        ..SettingsBackup::default()
    };
    let (clipboard, missing_images) = clipboard(&json["clipboardHistory"], here.now, here.file_exists);
    let snippets = snippets(&json["snippets"]["snippets"]);
    let quicklinks = quicklinks::parse(&json["quicklinks"], here.app_at);
    Ok(Import { backup, clipboard, snippets, quicklinks, missing_images, skipped })
}

/// By the place of the key: ⌘ stands for Ctrl here as everywhere.
const HYPER_KEYS: [(&str, &str); 9] = [
    ("caps_lock", "capsLock"),
    ("left_control", "leftControl"),
    ("left_shift", "leftShift"),
    ("left_option", "leftAlt"),
    ("left_command", "leftControl"),
    ("right_control", "rightControl"),
    ("right_shift", "rightShift"),
    ("right_option", "rightAlt"),
    ("right_command", "rightControl"),
];

fn settings(json: &Value, skipped: &mut Skipped) -> Option<Map<String, Value>> {
    let general = &json["settings"]["general"];
    let mut out = Map::new();
    let mut set = |key: Key, value: Value| drop(out.insert(key.raw().into(), value));
    if let Some(on) = general["openAtLogin"].as_bool() {
        set(Key::LaunchAtLogin, on.into());
    }
    if let Some(code) = general["hyperKeyCode"].as_str().filter(|c| !c.is_empty() && *c != "none") {
        match HYPER_KEYS.iter().find(|k| k.0 == code) {
            Some((_, key)) => {
                // First, for the chords below it are recorded with it.
                if let Some(shift) = general["hyperKeyIncludeShift"].as_bool() {
                    set(Key::HyperKeyIncludesShift, shift.into());
                }
                set(Key::HyperKey, (*key).into());
            }
            None => skipped.hyper_key = true,
        }
    }
    if let Some(shown) = general["showInMenuBar"].as_bool() {
        set(Key::ShowInMenuBar, shown.into());
    }
    if let Some(tone) = first(json, "skinTone").and_then(Value::as_str) {
        set(Key::EmojiSkinTone, if tone == "default" { "none" } else { tone }.into());
    }
    if let Some(seconds) = general["popToRootTimeout"].as_i64() {
        set(Key::PopToRootTimeout, seconds.into());
    }
    if let Some(mode) = general["windowMode"].as_str() {
        set(Key::CompactMode, (mode == "compact").into());
    }
    (!out.is_empty()).then_some(out)
}
/// Wherever it is, as the place has moved before.
fn first<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|v| first(v, key))),
        Value::Array(all) => all.iter().find_map(|v| first(v, key)),
        _ => None,
    }
}

fn built_in(group: &str, name: &str) -> Option<CommandId> {
    use CommandId::*;
    Some(match (group, name) {
        ("clipboard-history", "history") => ClipboardHistory,
        ("emoji-picker", "search" | "emojiPicker" | "searchEmoji" | "searchEmojiAndSymbols") => SearchEmoji,
        ("file-search", "search" | "searchFiles" | "fileSearch") => SearchFiles,
        ("notes", "notes" | "showNotes" | "toggleNotes") => ShowNotes,
        ("notes", "createNote") => CreateNote,
        ("notes", "searchNotes") => SearchNotes,
        ("snippets", "searchSnippets") => SearchSnippets,
        ("snippets", "createSnippet") => CreateSnippet,
        _ => return None,
    })
}
/// `leftHalf` for our `left-half`.
fn window_command(name: &str) -> Option<WindowCommand> {
    let dashed = name.chars().fold(String::new(), |mut out, c| {
        if c.is_ascii_uppercase() {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
        out
    });
    WindowCommand::from_raw(&dashed)
}

fn hotkeys(json: &Value, commands: &[Value], here: &Here, skipped: &mut Skipped) -> Option<HotkeyBackup> {
    type Group = BTreeMap<String, HotKeyBinding>;
    let mut out = HotkeyBackup::default();
    let (mut apps, mut built, mut windows) = (Group::new(), Group::new(), Group::new());
    let raw = &json["settings"]["general"]["globalHotkey"];
    if !raw.is_null() {
        out.toggle_palette = binding(raw);
        skipped.unsupported += out.toggle_palette.is_none() as usize;
    }
    for command in commands {
        let is_window = command["extensionId"] == "e:r:window-management";
        let raw = &command["macosHotkey"];
        if raw.is_null() {
            // Raycast's own Windows app counts its keys in a way we don't know. It is said, not guessed.
            if command.get("windowsHotkey").is_some_and(|k| !k.is_null()) {
                skipped.unsupported(is_window);
            }
            continue;
        }
        let (binding, id) = (binding(raw), command["id"].as_str());
        let group = command["extensionId"].as_str().and_then(|o| o.strip_prefix("e:r:"));
        let (Some(binding), Some(id), Some(group)) = (binding, id, group) else {
            skipped.unsupported(is_window);
            continue;
        };
        let name = id.strip_prefix("c:r:").and_then(|i| i.strip_prefix(group)).and_then(|i| i.strip_prefix("::-::"));
        let (target, key) = if group == "applications" {
            let Some(app) = app_path(id).and_then(here.app_at) else {
                skipped.unavailable_apps += 1;
                continue;
            };
            (&mut apps, app)
        } else if let Some(window) = name.filter(|_| is_window).and_then(window_command) {
            (&mut windows, window.raw().to_owned())
        } else if let Some(command) = name.and_then(|n| built_in(group, n)) {
            (&mut built, command.raw().to_owned())
        } else {
            skipped.unsupported(is_window);
            continue;
        };
        match target.entry(key) {
            std::collections::btree_map::Entry::Occupied(_) => skipped.duplicates += 1,
            std::collections::btree_map::Entry::Vacant(free) => drop(free.insert(binding)),
        }
    }
    let some = |g: Group| (!g.is_empty()).then_some(g);
    (out.apps, out.commands, out.window_commands) = (some(apps), some(built), some(windows));
    (out != HotkeyBackup::default()).then_some(out)
}
/// All of it or nothing: with one key left out it would take another chord from every other program.
fn binding(raw: &Value) -> Option<HotKeyBinding> {
    let is = |value: &Value, wanted: &str| value.is_null() || value == wanted;
    let kind = &raw["kind"];
    if !is(&raw["locality"], "Global") || !is(&kind["type"], "SingleStep") {
        return None;
    }
    let (key, held) = (&kind["shortcut"]["key"], kind["shortcut"]["modifiers"].as_array()?);
    if key["type"] != "LayoutIndependent" {
        return None;
    }
    let mut modifiers = Modifiers::NONE;
    let mut has_control = false;
    for one in held {
        if !one["directionality"].is_null() {
            return None;
        }
        modifiers = modifiers
            | match one["modifier"].as_str()? {
                "Meta" => Modifiers::CTRL,
                "Ctrl" => {
                    has_control = true;
                    continue;
                }
                "Alt" => Modifiers::ALT,
                "Shift" => Modifiers::SHIFT,
                _ => return None,
            };
    }
    // ⌘ is Ctrl. Beside it, ⌃ is the Windows key, which makes all four of them the Hyper Key's.
    if has_control {
        modifiers = modifiers | if modifiers.has(Modifiers::CTRL) { Modifiers::WIN } else { Modifiers::CTRL };
    }
    KeyShortcut::capture(windows_key(key["code"].as_u64()?)?, modifiers).map(HotKeyBinding::Combo)
}
/// The same key on the keyboard, from the Mac's number of it.
fn windows_key(mac: u64) -> Option<u16> {
    const LETTERS: [(u64, &str); 3] = [(0, "ASDFHGZXCV"), (11, "BQWERYT"), (37, "LJ")];
    for (start, letters) in LETTERS {
        if let Some(letter) = mac.checked_sub(start).and_then(|i| letters.as_bytes().get(i as usize)) {
            return Some(*letter as u16);
        }
    }
    Some(match mac {
        10 => 0xE2,
        18 => b'1' as u16,
        19 => b'2' as u16,
        20 => b'3' as u16,
        21 => b'4' as u16,
        22 => b'6' as u16,
        23 => b'5' as u16,
        25 => b'9' as u16,
        26 => b'7' as u16,
        28 => b'8' as u16,
        29 => b'0' as u16,
        24 => 0xBB,
        27 => 0xBD,
        30 => 0xDD,
        31 => b'O' as u16,
        32 => b'U' as u16,
        33 => 0xDB,
        34 => b'I' as u16,
        35 => b'P' as u16,
        36 | 76 => vk::RETURN,
        39 => 0xDE,
        40 => b'K' as u16,
        41 => 0xBA,
        42 => 0xDC,
        43 => 0xBC,
        44 => 0xBF,
        45 => b'N' as u16,
        46 => b'M' as u16,
        47 => 0xBE,
        48 => vk::TAB,
        49 => vk::SPACE,
        50 => 0xC0,
        51 => vk::BACKSPACE,
        53 => vk::ESCAPE,
        65 => 0x6E,
        67 => 0x6A,
        69 => 0x6B,
        75 => 0x6F,
        78 => 0x6D,
        82..=89 => vk::KEYPAD_0 + (mac - 82) as u16,
        91 => vk::KEYPAD_0 + 8,
        92 => vk::KEYPAD_0 + 9,
        96 => vk::F1 + 4,
        97 => vk::F1 + 5,
        98 => vk::F1 + 6,
        99 => vk::F1 + 2,
        100 => vk::F1 + 7,
        101 => vk::F1 + 8,
        103 => vk::F1 + 10,
        105 => vk::F1 + 12,
        106 => vk::F1 + 15,
        107 => vk::F1 + 13,
        109 => vk::F1 + 9,
        111 => vk::F1 + 11,
        113 => vk::F1 + 14,
        64 => vk::F1 + 16,
        79 => vk::F1 + 17,
        80 => vk::F1 + 18,
        90 => vk::F1 + 19,
        114 => vk::INSERT,
        115 => vk::HOME,
        116 => vk::PAGE_UP,
        117 => vk::DELETE,
        118 => vk::F1 + 3,
        119 => vk::END,
        120 => vk::F1 + 1,
        121 => vk::PAGE_DOWN,
        122 => vk::F1,
        123 => vk::LEFT,
        124 => vk::RIGHT,
        125 => vk::DOWN,
        126 => vk::UP,
        _ => return None,
    })
}

/// An app's command ends in the place it was opened from.
fn app_path(id: &str) -> Option<&str> {
    id.split_once("::=::").map(|p| p.1).filter(|p| !p.is_empty())
}
/// The app a command opens, when it is one here.
fn app_of(command: &Value, here: &Here) -> Option<String> {
    let id = command["id"].as_str().filter(|_| command["extensionId"] == "e:r:applications")?;
    app_path(id).and_then(here.app_at)
}
/// Only the apps, in Raycast's order.
fn favorites(commands: &[Value], here: &Here) -> Option<Vec<String>> {
    let mut all: Vec<_> = commands.iter().filter_map(|c| Some((c["favoriteOrder"].as_i64()?, app_of(c, here)?))).collect();
    all.sort_by_key(|f| f.0);
    (!all.is_empty()).then(|| all.into_iter().map(|f| f.1).collect())
}
fn aliases(commands: &[Value], here: &Here) -> Option<BTreeMap<String, String>> {
    let one = |c: &Value| {
        let alias = c["alias"].as_str().map(str::trim).filter(|a| !a.is_empty())?;
        Some((app_of(c, here)?, alias.to_owned()))
    };
    let all: BTreeMap<_, _> = commands.iter().filter_map(one).collect();
    (!all.is_empty()).then_some(all)
}

pub fn snippets(entries: &Value) -> Vec<Snippet> {
    let one = |entry: &Value| {
        let name = entry["title"].as_str().filter(|n| !n.trim().is_empty())?;
        let keyword = entry["keyword"].as_str().map(str::trim).filter(|k| !k.is_empty());
        Some(Snippet { keyword: keyword.map(str::to_owned), ..Snippet::new(name, entry["text"].as_str()?) })
    };
    entries.as_array().into_iter().flatten().filter_map(one).collect()
}

/// The clips, and how many pictures were gone.
pub fn clipboard(value: &Value, now: f64, file_exists: &dyn Fn(&str) -> bool) -> (Vec<ClipItem>, usize) {
    let (mut items, mut missing) = (vec![], 0);
    for entry in value["clipboardEntries"].as_array().into_iter().flatten() {
        let created_at = entry["createdAt"].as_str().and_then(moment::parse).unwrap_or(now);
        let all = entry["items"].as_array().into_iter().flatten();
        let forms: Vec<&Value> = all.flat_map(|i| i["representations"].as_array().into_iter().flatten()).collect();
        let is = |form: &Value, start: &str| form["mimeType"].as_str().is_some_and(|m| m.starts_with(start));
        let text = forms.iter().find(|f| is(f, "text/plain")).and_then(|f| f["content"].as_str()).filter(|t| !t.is_empty());
        let picture = forms.iter().find(|f| is(f, "image/") && f["contentType"] == "url").and_then(|f| f["content"].as_str());
        let mut item = match (text, picture) {
            (Some(text), _) => ClipItem::text(text, created_at, None),
            (None, Some(path)) if file_exists(path) => ClipItem::image(path, created_at, None),
            (None, Some(_)) => {
                missing += 1;
                continue;
            }
            (None, None) => continue,
        };
        // When it was pinned isn't said.
        item.pinned_at = (entry["pinned"] == true).then_some(created_at);
        items.push(item);
    }
    (items, missing)
}
