//! Where an extension comes from: the store, a folder on GitHub, Raycast's own folder, or any folder.

use super::{is_name, CommandRef};
use crate::deeplink::{decoded, has_scheme, MOST_BYTES};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Source {
    /// `version` is the store's own mark of what was built.
    Store { version: String },
    /// Copied from Raycast; newer ones come from the store. Until one did, `version` is `@` and when Raycast got it.
    Raycast {
        #[serde(default)]
        version: String,
    },
    GitHub { link: String },
    Folder,
}
impl Source {
    /// Whether one from here may take over all that belongs to the one from `old`. The store and Raycast vouch for a name.
    pub fn may_replace(&self, old: &Self) -> bool {
        let place = |link: &str| Repository::parse(link).map(|r| (r.owner.to_lowercase(), r.name.to_lowercase(), r.folder));
        match (self, old) {
            (Self::Store { .. } | Self::Raycast { .. }, _) | (Self::Folder, Self::Folder) => true,
            (Self::GitHub { link }, Self::GitHub { link: old }) => place(link).is_some_and(|p| Some(p) == place(old)),
            _ => false,
        }
    }
    /// The mark an update is told by. None for what never updates by itself.
    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Store { version } | Self::Raycast { version } => Some(version),
            _ => None,
        }
    }
}

/// One folder of a repository on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    pub owner: String,
    pub name: String,
    /// None is the default branch.
    pub branch: Option<String>,
    /// Without slashes around it. Empty is the whole repository.
    pub folder: String,
}
impl Repository {
    /// `owner/repo`, or the address of a repository or of a folder in it.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.split(['?', '#']).next()?.trim().trim_end_matches('/');
        let path = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://")).unwrap_or(text);
        let is_link = path != text;
        let path = match path.strip_prefix("www.").unwrap_or(path).strip_prefix("github.com/") {
            Some(p) => p,
            None if is_link => return None,
            None => path,
        };
        let parts = path.split('/').map(decoded).collect::<Option<Vec<_>>>()?;
        let (owner, name) = (parts.first()?.clone(), parts.get(1)?.trim_end_matches(".git").to_owned());
        if !is_name(&owner) || !is_name(&name) {
            return None;
        }
        let (branch, folder) = match parts.get(2).map(String::as_str) {
            None => (None, String::new()),
            // A branch with a slash in its name can't be told from a folder.
            Some("tree" | "blob") => (Some(parts.get(3)?.clone()), parts[4..].join("/")),
            Some(_) if !is_link => (None, parts[2..].join("/")),
            Some(_) => return None,
        };
        let is_clean = |p: &str| p.split('/').all(|s| !s.is_empty() && s != "." && s != ".." && !s.contains(['\\', ':']));
        (folder.is_empty() || is_clean(&folder)).then_some(Self { owner, name, branch, folder })
    }
}

/// What a command is started with.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Given {
    pub arguments: BTreeMap<String, String>,
    pub context: Option<Value>,
    pub fallback_text: Option<String>,
    pub in_background: bool,
}
impl Given {
    pub fn is_empty(&self) -> bool {
        self.arguments.is_empty() && self.context.is_none() && self.fallback_text.is_none()
    }
    fn from_link(of: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let json = |name: &str| match of(name).filter(|t| !t.is_empty()) {
            // A link that is malformed or too long fails rather than run without its input.
            Some(t) if t.len() > MOST_BYTES => None,
            Some(t) => serde_json::from_str::<Value>(&t).ok().map(Some),
            None => Some(None),
        };
        let mut arguments = BTreeMap::new();
        for (k, v) in json("arguments")?.as_ref().and_then(Value::as_object).into_iter().flatten() {
            arguments.insert(k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_owned));
        }
        Some(Self {
            arguments,
            context: json("context")?,
            fallback_text: of("fallbackText").filter(|t| !t.is_empty() && t.len() <= MOST_BYTES),
            in_background: of("launchType").is_some_and(|t| t == "background"),
        })
    }
}

/// A `raycast://` link.
#[derive(Debug, Clone, PartialEq)]
pub enum RaycastLink {
    /// Whose, which extension, which of its commands, and whether out of sight.
    Command { command: CommandRef, given: Given },
    /// The store's Install button.
    Install { owner: String, extension: String },
    /// Back from signing in: the state and the code, or what went wrong.
    SignedIn { state: String, code: Result<String, String> },
    /// Anything else only brings the palette up.
    Other,
}
pub const RAYCAST_SCHEMES: [&str; 2] = ["raycast", "com.raycast"];
impl RaycastLink {
    /// None when it isn't one at all.
    pub fn parse(link: &str) -> Option<Self> {
        if !RAYCAST_SCHEMES.iter().any(|s| has_scheme(link, s)) {
            return None;
        }
        Some(Self::read(link.trim().split_once(':')?.1).unwrap_or(Self::Other))
    }
    fn read(rest: &str) -> Option<Self> {
        let rest = rest.trim_start_matches('/').split('#').next()?;
        let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
        let parts = place.trim_matches('/').split('/').map(decoded).collect::<Option<Vec<_>>>()?;
        let parts: Vec<_> = parts.iter().map(String::as_str).collect();
        let of = |name: &str| {
            let mut all = query.split('&').filter_map(|i| i.split_once('='));
            all.find(|(k, _)| k.eq_ignore_ascii_case(name)).and_then(|(_, v)| decoded(&v.replace('+', " ")))
        };
        match parts[..] {
            ["oauth" | "redirect", ..] => {
                let failed = of("error_description").or_else(|| of("error"));
                Some(Self::SignedIn { state: of("state")?, code: of("code").ok_or(failed.unwrap_or_default()) })
            }
            ["extensions", owner, extension] if is_name(owner) && is_name(extension) => {
                Some(Self::Install { owner: owner.into(), extension: extension.into() })
            }
            ["extensions", owner, extension, command] if [owner, extension, command].iter().all(|n| is_name(n)) => Some(Self::Command {
                command: CommandRef::new(super::id_of(owner, extension), command),
                given: Given::from_link(of)?,
            }),
            _ => None,
        }
    }
}

/// What installs an extension's dependencies, the quickest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    Pnpm,
    Bun,
    Yarn,
    Npm,
}
impl PackageManager {
    pub const ALL: [Self; 4] = [Self::Pnpm, Self::Bun, Self::Yarn, Self::Npm];
    pub fn raw(self) -> &'static str {
        match self {
            Self::Pnpm => "pnpm",
            Self::Bun => "bun",
            Self::Yarn => "yarn",
            Self::Npm => "npm",
        }
    }
    pub fn from_raw(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.raw() == raw)
    }
    /// Never with the packages' own scripts, which are code nobody chose to run.
    pub fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::Npm => &["install", "--ignore-scripts", "--no-audit", "--no-fund"],
            // Its hooks are the repository's own code too.
            Self::Pnpm => &["install", "--ignore-scripts", "--ignore-pnpmfile"],
            _ => &["install", "--ignore-scripts"],
        }
    }
    /// The same for a Yarn of `version`, which has other words for it since its second.
    pub fn arguments_of(self, version: &str) -> &'static [&'static str] {
        let first = version.trim().split('.').next().and_then(|n| n.parse::<u32>().ok());
        if self == Self::Yarn && first.is_some_and(|n| n > 1) { &["install", "--mode=skip-build"] } else { self.arguments() }
    }
    /// A file that tells a package manager what to do, up to running code of the repository's. It is left where it is.
    pub fn reads(file: &str) -> bool {
        file.split('/').any(|part| {
            part == ".yarn" || part.starts_with(".pnpmfile") || part.starts_with(".yarnrc") || part.starts_with(".pnp.") || [".npmrc", "bunfig.toml", "pnpm-workspace.yaml"].contains(&part)
        })
    }
}
