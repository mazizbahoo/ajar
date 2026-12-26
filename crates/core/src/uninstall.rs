//! Which of the files on disk belong to an app, and which of them may go. Nothing here touches the disk.
//!
//! An app on Windows takes itself away with an uninstaller of its own, and leaves files behind. Those only ever move to
//! the Recycle Bin, which is what makes it tolerable to find some of them by name.

use crate::text::{file_size, fold};
use std::collections::BTreeSet;

fn is_separator(c: char) -> bool {
    matches!(c, '\\' | '/')
}
fn parts(path: &str) -> Vec<String> {
    path.split(is_separator).filter(|p| !p.is_empty()).map(str::to_lowercase).collect()
}
pub fn same_path(a: &str, b: &str) -> bool {
    parts(a) == parts(b)
}
pub fn is_inside(path: &str, folder: &str) -> bool {
    let (path, folder) = (parts(path), parts(folder));
    !folder.is_empty() && path.len() > folder.len() && path.starts_with(&folder)
}
pub fn parent(path: &str) -> &str {
    let path = path.trim_end_matches(is_separator);
    path.rfind(is_separator).map_or("", |at| &path[..at])
}
pub fn last(path: &str) -> &str {
    path.trim_end_matches(is_separator).rsplit(is_separator).next().unwrap_or_default()
}
fn stem(name: &str) -> &str {
    name.rfind('.').filter(|at| *at > 0).map_or(name, |at| &name[..at])
}
/// With `~` for the user's own folder, as the rows show it.
pub fn abbreviate(path: &str, home: &str) -> String {
    if same_path(path, home) {
        return "~".into();
    }
    if !is_inside(path, home) {
        return path.into();
    }
    format!("~{}", &path[home.trim_end_matches(is_separator).len()..])
}
fn folded(value: &str) -> String {
    fold(value.trim())
}

// ---- The app

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Target {
    /// Its folder, or its one file.
    pub path: String,
    pub executable: Option<String>,
    /// Such as `com.example.app`, where the app has one.
    pub id: Option<String>,
    pub name: String,
    pub publisher: Option<String>,
}
/// The other apps on this computer, which own what they answer to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Others {
    pub names: Vec<String>,
    pub ids: Vec<String>,
    pub publishers: Vec<String>,
}
/// The program that is running, which never takes itself away.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Own {
    pub id: String,
    pub executable: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Evidence {
    App,
    Id,
    Name,
    Shortcut,
}
impl Evidence {
    /// Only the weak ones say so on their row.
    pub fn label(self) -> Option<String> {
        match self {
            Self::Name => Some(crate::tr!("matched by name")),
            Self::Shortcut => Some(crate::tr!("shortcut")),
            Self::App | Self::Id => None,
        }
    }
}

const MINIMUM_NAME: usize = 3;
/// Folders Windows and shared programs keep where we look, and names many programs give their files.
const RESERVED: &[&str] = &[
    "microsoft", "windows", "windows nt", "packages", "package cache", "programs", "program files", "temp", "tmp", "local", "locallow",
    "roaming", "appdata", "application data", "programdata", "publishers", "connecteddevicesplatform", "comms", "crashdumps", "crashpad",
    "d3dscache", "elevateddiagnostics", "history", "identitynexusintegration", "placeholdertilelogofolder", "peerdistrepub", "pip", "npm",
    "npm-cache", "nuget", "squirreltemp", "tempstate", "temporary internet files", "virtualstore", "desktop", "documents", "templates",
    "start menu", "ssh", "regid.1991-06.com.microsoft", "softwaredistribution", "usoshared", "usoprivate", "cache", "caches", "config",
    "data", "logs", "preferences", "settings", "common", "shared", "app", "application", "launcher", "main", "setup", "install",
    "installer", "uninstall", "update", "updater", "helper", "service", "client", "electron", "java", "javaw", "python", "pythonw", "node",
    "powershell", "pwsh", "cmd", "explorer", "rundll32", "msedge", "msedgewebview2", "bin", "current",
];

/// A target ready to be matched, with every guard already applied.
#[derive(Debug, Clone, PartialEq)]
pub struct Identity {
    id: Option<String>,
    /// Two parts name a vendor and not a product, whose children are not ours.
    allows_children: bool,
    other_ids: BTreeSet<String>,
    names: Vec<String>,
    /// The folder its maker keeps for all its apps, and what this one may be called in there.
    vendor: Option<String>,
    vendor_names: Vec<String>,
    path: String,
}
impl Identity {
    /// None refuses: it is us, or nothing about it could be told from another app.
    pub fn make(t: &Target, others: &Others, own: &Own) -> Option<Self> {
        let is_us = |id: &String| folded(id) == folded(&own.id);
        let holds_us = same_path(&t.path, &own.executable) || is_inside(&own.executable, &t.path);
        if t.id.as_ref().is_some_and(is_us) || t.executable.as_ref().is_some_and(|e| same_path(e, &own.executable)) || holds_us {
            return None;
        }
        let id = t.id.as_deref().map(folded).filter(|id| !id.is_empty());
        let file = t.executable.as_deref().map(|e| stem(last(e)));
        let names = safe_names(&[Some(&t.name), file], others);
        let vendor = t.publisher.as_deref().map(vendor_folder).filter(|v| v.chars().count() >= 2 && v != "microsoft");
        // Inside its maker's folder an app often leaves the maker out of its name.
        let short = vendor.as_deref().and_then(|v| Some(folded(&t.name).strip_prefix(v)?.trim().to_owned()));
        let vendor_names = safe_names(&[Some(&t.name), file, short.as_deref()], others);
        if id.is_none() && names.is_empty() {
            return None;
        }
        let other_ids = others.ids.iter().map(|i| folded(i)).filter(|i| Some(i) != id.as_ref()).collect();
        let allows_children = id.as_ref().is_some_and(|i| i.split('.').count() >= 3);
        Some(Self { id, allows_children, other_ids, names, vendor, vendor_names, path: t.path.clone() })
    }
    pub fn names(&self) -> &[String] {
        &self.names
    }
}
/// Long enough, no folder of Windows' own, and no other app answers to it.
pub fn safe_names(candidates: &[Option<&str>], others: &Others) -> Vec<String> {
    let taken: BTreeSet<String> =
        others.names.iter().map(|n| folded(n)).chain(others.publishers.iter().map(|p| vendor_folder(p))).collect();
    let mut all: Vec<String> = vec![];
    for name in candidates.iter().flatten().map(|n| folded(n)) {
        let is_safe = name.chars().count() >= MINIMUM_NAME && !RESERVED.contains(&&*name) && !taken.contains(&name);
        if is_safe && !all.contains(&name) {
            all.push(name);
        }
    }
    all
}
/// `Google LLC` keeps its things in `Google`.
pub fn vendor_folder(publisher: &str) -> String {
    const FORMS: [&str; 18] = [
        "inc", "llc", "ltd", "limited", "gmbh", "corp", "corporation", "co", "company", "ag", "ab", "sa", "srl", "bv", "oy", "pty", "plc", "kg",
    ];
    let name = folded(publisher);
    let mut words: Vec<&str> = name.split([' ', ',']).filter(|w| !w.is_empty()).collect();
    while words.len() > 1 && FORMS.contains(&words[words.len() - 1].replace('.', "").as_str()) {
        words.pop();
    }
    words.join(" ")
}

// ---- Matching

const STRIPPED: [&str; 7] = ["ini", "cfg", "log", "json", "lock", "lnk", "dat"];
/// The name and what is left as its endings come off. That only ever adds to what is compared.
pub fn matchable_forms(name: &str) -> Vec<&str> {
    let mut forms = vec![name];
    for _ in 0..3 {
        let current = forms[forms.len() - 1];
        let base = stem(current);
        if base == current || !STRIPPED.contains(&&*current[base.len() + 1..].to_lowercase()) {
            break;
        }
        forms.push(base);
    }
    forms
}
fn owns(name: &str, id: &str, allows_children: bool) -> bool {
    // Without the separator an id that merely starts the same would be taken for a child.
    name == id || allows_children && name.strip_prefix(id).is_some_and(|rest| rest.starts_with(['.', '-']))
}
pub fn matches_id(name: &str, identity: &Identity) -> bool {
    let Some(id) = &identity.id else { return false };
    matchable_forms(name).into_iter().map(folded).any(|form| {
        // Another app with a longer id owns what is its own.
        let sibling = identity.other_ids.iter().any(|o| o.len() > id.len() && owns(&form, o, true));
        owns(&form, id, identity.allows_children) && !sibling
    })
}
fn is_one_of(name: &str, names: &[String]) -> bool {
    matchable_forms(name).into_iter().any(|form| names.contains(&folded(form)))
}
pub fn matches_name(name: &str, identity: &Identity) -> bool {
    is_one_of(name, &identity.names)
}
pub fn evidence(name: &str, identity: &Identity) -> Option<Evidence> {
    if matches_id(name, identity) {
        return Some(Evidence::Id);
    }
    matches_name(name, identity).then_some(Evidence::Name)
}
/// Whether the folder is the one its maker keeps for all of its apps, which is looked into and never taken.
pub fn is_vendor_folder(name: &str, identity: &Identity) -> bool {
    evidence(name, identity).is_none() && identity.vendor.as_ref() == Some(&folded(name))
}
pub fn matches_in_vendor_folder(name: &str, identity: &Identity) -> bool {
    is_one_of(name, &identity.vendor_names)
}
/// By where it leads, never by what it is called.
pub fn leads_into(target: &str, identity: &Identity) -> bool {
    same_path(target, &identity.path) || is_inside(target, &identity.path)
}
/// Right inside the folder it was found in, and apart from the app itself, which has a row of its own.
pub fn is_acceptable(path: &str, root: &str, home: &str, app: &str) -> bool {
    let all = parts(path);
    let is_plain = all.len() >= 3 && !all.iter().any(|p| p == "." || p == "..");
    let is_child = !root.is_empty() && same_path(parent(path), root);
    let holds_home = same_path(path, home) || is_inside(home, path);
    let touches_app = same_path(path, app) || is_inside(path, app) || is_inside(app, path);
    is_plain && is_child && !holds_home && !touches_app
}

/// Where Windows keeps what is looked through. The user's own folder is not among them on purpose: a folder there that
/// has the app's name is as likely to be their own work.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folders {
    pub home: String,
    /// What apps keep their files in: for this user, for this computer.
    pub data: Vec<String>,
    /// Where shortcuts stand: the Start menu, the desktop, the taskbar, what starts with Windows.
    pub shortcuts: Vec<String>,
    /// What apps are installed in.
    pub programs: Vec<String>,
    pub windows: String,
}

// ---- The app's own way out

/// An entry of Installed apps in Settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Registration {
    /// Where the entry stands, to see whether it is gone.
    pub key: String,
    pub name: String,
    pub publisher: Option<String>,
    pub folder: Option<String>,
    pub icon: Option<String>,
    pub uninstall: Option<String>,
    pub quiet_uninstall: Option<String>,
    pub is_msi: bool,
    /// Windows needs it, or it says that it can't be removed.
    pub is_locked: bool,
}
/// The program at the start of a command line.
pub fn program_of(command: &str) -> &str {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        return rest.split('"').next().unwrap_or_default();
    }
    // Some leave the quotes out in spite of spaces.
    let small = command.to_ascii_lowercase();
    let end = [".exe", ".bat", ".cmd", ".com"].iter().filter_map(|kind| {
        let mut all = small.match_indices(kind).map(|(at, _)| at + kind.len());
        all.find(|end| small[*end..].chars().next().is_none_or(|c| c == ' ' || c == ','))
    });
    end.min().map_or_else(|| command.split(' ').next().unwrap_or_default(), |end| &command[..end])
}
/// The program and what it is told. Without quotes the longest beginning that is a file counts, and none refuses:
/// `C:\Program Files\…` cut at its first space could be another program altogether.
pub fn split_command<'a>(command: &'a str, is_file: &dyn Fn(&str) -> bool) -> Option<(&'a str, &'a str)> {
    let command = command.trim();
    if let Some((program, rest)) = command.strip_prefix('"').and_then(|c| c.split_once('"')) {
        return (!program.is_empty()).then(|| (program, rest.trim()));
    }
    let first = command.split(' ').next().filter(|f| !f.is_empty())?;
    if !first.contains(is_separator) {
        // Windows' own, which it finds by its name.
        return Some((first, command[first.len()..].trim()));
    }
    let ends = command.match_indices(' ').map(|(at, _)| at).chain([command.len()]);
    let end = ends.filter(|end| is_file(&command[..*end])).max()?;
    Some((&command[..end], command[end..].trim()))
}
impl Registration {
    /// `Example 1.2 (x64)` is Example, and `Example Tools` is not.
    pub fn is_called(&self, name: &str) -> bool {
        let (own, name) = (folded(&self.name), folded(name));
        let is_version = |rest: &str| rest.trim_start_matches([' ', '-', '(', 'v']).starts_with(|c: char| c.is_ascii_digit());
        !name.is_empty() && (own == name || own.strip_prefix(&*name).is_some_and(|rest| rest.starts_with([' ', '-']) && is_version(rest)))
    }
    fn icon_file(&self) -> Option<&str> {
        let icon = self.icon.as_deref()?.trim_matches('"');
        Some(icon.rsplit_once(',').map_or(icon, |i| i.0).trim_matches('"'))
    }
    /// Whether anything it says puts the app somewhere else than `executable`.
    fn stands_elsewhere(&self, executable: &str, folders: &Folders) -> bool {
        const CACHES: [&str; 2] = ["package cache", "installshield installation information"];
        let icon = self.icon_file().map(parent).filter(|f| parts(f).len() >= 2);
        let mut said = self.own_folders(folders).chain(icon).filter(|f| {
            !is_inside(f, &folders.windows) && !same_path(f, &folders.windows) && !parts(f).iter().any(|p| CACHES.contains(&&**p))
        });
        let own = parent(executable);
        // `bin` and the like stand inside the app's folder.
        let is_inner = ["bin", "bin64", "app", "program", "x64", "win64", "64bit", "current"].contains(&&*last(own).to_lowercase());
        let home = if is_inner { parent(own) } else { own };
        said.any(|f| !same_path(f, home) && !is_inside(f, home) && !is_inside(own, f) && !same_path(own, f))
    }
    /// What removes the app, asking as little as it can: we have asked already.
    pub fn command(&self) -> Option<String> {
        let code = self.key.rsplit('\\').next().filter(|k| k.starts_with('{') && k.ends_with('}'));
        if let Some(code) = code.filter(|_| self.is_msi) {
            return Some(format!("msiexec.exe /x {code} /qb"));
        }
        self.quiet_uninstall.clone().or_else(|| self.uninstall.clone()).filter(|c| !c.trim().is_empty())
    }
    /// Its own folders, for a shared one would claim every app in it.
    fn own_folders<'a>(&'a self, folders: &'a Folders) -> impl Iterator<Item = &'a str> {
        let shared = folders.programs.iter().chain(&folders.data).chain([&folders.windows, &folders.home]);
        let is_shared = move |f: &str| {
            parts(f).len() < 2 || is_inside(f, &folders.windows) || shared.clone().any(|s| same_path(f, s) || is_inside(s, f))
        };
        let uninstaller = self.uninstall.as_deref().map(program_of).map(parent);
        self.folder.as_deref().map(|f| f.trim_matches('"')).into_iter().chain(uninstaller).filter(move |f| !is_shared(f))
    }
}
/// The entry that stands for an app, by where it is and only then by its name.
pub fn registration_of<'a>(all: &'a [Registration], name: &str, executable: &str, folders: &Folders) -> Option<&'a Registration> {
    let by_folder = |r: &Registration| {
        r.own_folders(folders).filter(|f| is_inside(executable, f)).map(|f| parts(f).len()).max().unwrap_or(0)
    };
    if let Some(r) = all.iter().find(|r| r.icon_file().is_some_and(|i| same_path(i, executable))) {
        return Some(r);
    }
    let deepest = all.iter().map(by_folder).max().filter(|d| *d > 0);
    if let Some(depth) = deepest {
        let here: Vec<&Registration> = all.iter().filter(|r| by_folder(r) == depth).collect();
        // Several share the folder of a store or a suite, and a guess could take away another app.
        return here.iter().copied().find(|r| r.is_called(name)).or(if here.len() == 1 { Some(here[0]) } else { None });
    }
    // A name alone may be that of another copy, which must stay.
    all.iter().find(|r| r.is_called(name) && !r.stands_elsewhere(executable, folders))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Removal {
    /// Its own uninstaller, or Windows Installer.
    Uninstaller(Registration),
    /// An app from the Store, which Windows takes away.
    Package(Registration),
    /// It was only ever put there, so it goes to the Recycle Bin like the rest.
    Recycle,
}
/// What stands for the app: the folder it has to itself, or its one file.
pub fn app_path(executable: &str, registration: Option<&Registration>, name: &str, folders: &Folders) -> String {
    let inside = |f: &&str| is_inside(executable, f);
    if let Some(f) = registration.and_then(|r| r.own_folders(folders).find(inside)) {
        return f.trim_end_matches(is_separator).into();
    }
    let folder = parent(executable);
    // Without an entry only a folder that has its very name is its own.
    let names = safe_names(&[Some(name), Some(stem(last(executable)))], &Others::default());
    let is_program = folders.programs.iter().any(|p| same_path(parent(folder), p));
    if is_program && names.contains(&folded(last(folder))) { folder.into() } else { executable.into() }
}

// ---- What may go

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub exists: bool,
    pub is_link: bool,
    pub is_directory: bool,
    pub is_system: bool,
    pub is_read_only_drive: bool,
    /// Windows was asked, and lets this user take it away.
    pub may_delete: bool,
    pub bytes: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Protection {
    Removable,
    SystemProtected,
    NotDeletable,
    Missing,
}
impl Protection {
    pub const ALL: [Self; 4] = [Self::Removable, Self::SystemProtected, Self::NotDeletable, Self::Missing];
    /// The most telling reason comes first.
    pub fn of(f: &Facts) -> Self {
        match f {
            _ if !f.exists => Self::Missing,
            _ if f.is_system || f.is_read_only_drive => Self::SystemProtected,
            _ if !f.may_delete => Self::NotDeletable,
            _ => Self::Removable,
        }
    }
    pub fn reason(self) -> Option<String> {
        Some(match self {
            Self::Removable => return None,
            Self::SystemProtected => crate::tr!("Part of Windows and protected by the system."),
            Self::NotDeletable => crate::tr!("Only an administrator can move it. Delete it in Explorer instead."),
            Self::Missing => crate::tr!("No longer on disk."),
        })
    }
}

/// Bytes, and whether counting stopped early, so there are at least so many.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    pub bytes: u64,
    pub is_lower_bound: bool,
}
impl Size {
    pub fn text(self) -> String {
        let size = file_size(self.bytes);
        if self.is_lower_bound { format!("≥ {size}") } else { size }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub path: String,
    pub name: String,
    pub location: String,
    pub evidence: Evidence,
    /// None until a folder has been counted.
    pub size: Option<Size>,
    pub protection: Protection,
}
impl Candidate {
    pub fn is_locked(&self) -> bool {
        self.protection != Protection::Removable
    }
}

/// All that belongs to one app, the app itself first, and what is checked of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub candidates: Vec<Candidate>,
    checked: BTreeSet<String>,
}
impl Plan {
    /// Everything that can go is checked.
    pub fn new(candidates: Vec<Candidate>) -> Self {
        let all = candidates.iter().map(|c| c.path.clone()).collect();
        Self::with_checked(candidates, all)
    }
    pub fn with_checked(candidates: Vec<Candidate>, checked: BTreeSet<String>) -> Self {
        let mut plan = Self { candidates, checked: BTreeSet::new() };
        plan.checked = checked.into_iter().filter(|p| plan.can_go(p)).collect();
        plan
    }
    fn can_go(&self, path: &str) -> bool {
        self.candidates.iter().any(|c| c.path == path && !c.is_locked())
    }
    pub fn removable(&self) -> usize {
        self.candidates.iter().filter(|c| !c.is_locked()).count()
    }
    pub fn toggle(&mut self, path: &str) {
        if !self.checked.remove(path) && self.can_go(path) {
            self.checked.insert(path.into());
        }
    }
    pub fn is_checked(&self, path: &str) -> bool {
        self.checked.contains(path)
    }
    pub fn checked(&self) -> Vec<Candidate> {
        self.candidates.iter().filter(|c| self.is_checked(&c.path)).cloned().collect()
    }
    pub fn bytes(&self) -> u64 {
        total(&self.checked())
    }
    pub fn set_size(&mut self, path: &str, size: Size) {
        if let Some(c) = self.candidates.iter_mut().find(|c| c.path == path) {
            c.size = Some(size);
        }
    }
}
pub fn total(all: &[Candidate]) -> u64 {
    all.iter().filter_map(|c| c.size).map(|s| s.bytes).sum()
}
