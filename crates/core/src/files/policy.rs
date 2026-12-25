//! What is listed, what is left out, and how likely a folder is to hold the person's own files.

use super::{contains, drive_length, expand, roots};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub scopes: Vec<String>,
    pub ignore_patterns: Vec<String>,
    pub includes_hidden_files: bool,
    pub home_directory: String,
}

#[derive(Debug, Clone)]
pub struct Policy {
    pub request: Request,
    pub home: String,
    pub roots: Vec<String>,
    pub ignore: IgnoreList,
    /// The same in every process, so a stored index can be matched to its settings.
    pub fingerprint: u64,
}
impl PartialEq for Policy {
    fn eq(&self, other: &Self) -> bool {
        self.request == other.request
    }
}
/// At the top of a drive, these belong to the system and its programs.
const SYSTEM: &[&str] = &[
    "Windows", "Program Files", "Program Files (x86)", "ProgramData", "$Recycle.Bin", "System Volume Information", "Recovery",
    "PerfLogs", "MSOCache", "Windows.old", "$WinREAgent", "Config.Msi",
];
impl Policy {
    pub fn new(request: Request) -> Self {
        let home = expand("~", &request.home_directory);
        let roots = roots(&request.scopes, &home);
        let ignore = IgnoreList::new(&request.ignore_patterns, &home);
        let mut parts = vec![if request.includes_hidden_files { "hidden" } else { "visible" }.to_owned()];
        parts.extend(roots.iter().cloned());
        parts.push("\0".into());
        parts.extend(request.ignore_patterns.iter().cloned());
        let fingerprint =
            parts.join("\n").bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        Self { request, home, roots, ignore, fingerprint }
    }
    pub fn includes_hidden(&self) -> bool {
        self.request.includes_hidden_files
    }
    /// 2 for the person's own files, 1 for places next to them, 0 for the system's. A folder's files
    /// take its value, so it is worked out once per folder.
    pub fn prior(&self, path: &str) -> i8 {
        if contains(&self.home, path) {
            let rest = &path[self.home.len()..];
            if contains("/AppData", rest) {
                return 0;
            }
            return hidden(rest, 2);
        }
        let rest = &path[drive_length(path)..];
        let top = rest.split('/').find(|p| !p.is_empty()).unwrap_or_default();
        if SYSTEM.iter().any(|s| s.eq_ignore_ascii_case(top)) {
            return 0;
        }
        hidden(rest, 1)
    }
}
/// What is in a hidden folder is still the person's own, only wanted less often.
fn hidden(path: &str, plain: i8) -> i8 {
    if path.split('/').any(|p| p.starts_with('.')) {
        plain.min(1)
    } else {
        plain
    }
}

/// Like a `.gitignore`: a bare pattern matches a name anywhere, one with `/` the whole path.
#[derive(Debug, Clone, Default)]
pub struct IgnoreList {
    literals: Vec<String>,
    names: Vec<Glob>,
    paths: Vec<Glob>,
}
/// Compiled in and not stored, so changing the shipped rules reaches everyone.
pub const DEFAULTS: [&str; 29] = [
    "node_modules",
    ".git",
    ".build",
    "build",
    "dist",
    "target",
    "DerivedData",
    "Pods",
    ".next",
    ".venv",
    "*.photoslibrary",
    "$RECYCLE.BIN",
    "System Volume Information",
    "~/.cache",
    "~/.npm",
    "~/AppData/Local",
    "~/AppData/LocalLow",
    "~/AppData/Roaming",
    "?:/ProgramData/Package Cache",
    "?:/Windows/Temp",
    "?:/Windows/WinSxS",
    "?:/Windows/Installer",
    "**/.claude/worktrees",
    "**/.codex/worktrees",
    "**/.cursor/worktrees",
    "**/.gemini/worktrees",
    "**/.windsurf/worktrees",
    "**/.local/share/opencode/worktree",
    "**/conductor/workspaces",
];
impl IgnoreList {
    /// A shipped rule obeys `removed` alone, even when `added` repeats it.
    pub fn patterns(added: &[String], removed: &[String]) -> Vec<String> {
        let mut out: Vec<String> =
            DEFAULTS.iter().filter(|d| !removed.iter().any(|r| r == *d)).map(|d| d.to_string()).collect();
        for a in added {
            if !DEFAULTS.contains(&a.as_str()) && !out.contains(a) {
                out.push(a.clone());
            }
        }
        out
    }
    /// A pattern as someone on Windows types it; a backslash only stays where it quotes a bracket.
    pub fn typed(pattern: &str) -> String {
        let chars: Vec<char> = pattern.trim().chars().collect();
        let quotes = |i: usize| matches!(chars.get(i + 1), Some('[' | ']'));
        chars.iter().enumerate().map(|(i, c)| if *c == '\\' && !quotes(i) { '/' } else { *c }).collect()
    }
    pub fn new(patterns: &[String], home: &str) -> Self {
        let mut out = Self::default();
        for pattern in patterns {
            let p = pattern.trim();
            if p.is_empty() || p.contains('\0') {
                continue;
            }
            if let Some(rest) = p.strip_prefix("~/") {
                out.paths.push(Glob::new(&format!("{home}/{rest}")));
            } else if p.contains('/') {
                out.paths.push(Glob::new(p));
            } else if p.contains(['*', '?', '[']) {
                out.names.push(Glob::new(p));
            } else {
                out.literals.push(p.into());
            }
        }
        out
    }
    /// Asks for the whole path only when a rule about paths could match.
    pub fn excludes(&self, name: &str, path: impl FnOnce() -> String) -> bool {
        if self.literals.iter().any(|l| l.eq_ignore_ascii_case(name)) || self.names.iter().any(|g| g.matches(name)) {
            return true;
        }
        if !self.paths.iter().any(|g| g.last.as_ref().is_none_or(|l| l.eq_ignore_ascii_case(name))) {
            return false;
        }
        let path = path();
        self.paths.iter().any(|g| g.matches(&path))
    }
}

#[derive(Debug, Clone)]
enum Token {
    One(char),
    Any,
    Many,
    Set { not: bool, ranges: Vec<(char, char)> },
}
#[derive(Debug, Clone)]
struct Glob {
    tokens: Vec<Token>,
    /// The file name it must end in, where the pattern spells one out.
    last: Option<String>,
}
fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}
impl Glob {
    /// `*` spans `/`, as in the original's `fnmatch`.
    fn new(pattern: &str) -> Self {
        let chars: Vec<char> = pattern.chars().collect();
        let mut tokens = vec![];
        let mut i = 0;
        while i < chars.len() {
            tokens.push(match chars[i] {
                '*' => Token::Many,
                '?' => Token::Any,
                '\\' if i + 1 < chars.len() => {
                    i += 1;
                    Token::One(lower(chars[i]))
                }
                '[' => match set(&chars[i + 1..]) {
                    Some((token, length)) => {
                        i += length;
                        token
                    }
                    None => Token::One('['),
                },
                c => Token::One(lower(c)),
            });
            i += 1;
        }
        let last = pattern.rsplit_once('/').map(|(_, t)| t).filter(|t| !t.is_empty() && !t.contains(['*', '?']));
        Self { tokens, last: last.filter(|_| !pattern.contains(['[', '\\'])).map(str::to_owned) }
    }
    fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().map(lower).collect();
        let (mut t, mut i) = (0, 0);
        let mut retry: Option<(usize, usize)> = None;
        while i < text.len() {
            let hit = match self.tokens.get(t) {
                Some(Token::Many) => {
                    retry = Some((t, i));
                    t += 1;
                    continue;
                }
                Some(Token::Any) => true,
                Some(Token::One(c)) => *c == text[i],
                Some(Token::Set { not, ranges }) => {
                    let upper = text[i].to_uppercase().next().unwrap_or(text[i]);
                    let within = |c: char| ranges.iter().any(|(a, b)| (*a..=*b).contains(&c));
                    (within(text[i]) || within(upper)) != *not
                }
                None => false,
            };
            if hit {
                t += 1;
                i += 1;
            } else if let Some((star, from)) = retry {
                (t, i) = (star + 1, from + 1);
                retry = Some((star, from + 1));
            } else {
                return false;
            }
        }
        self.tokens[t..].iter().all(|t| matches!(t, Token::Many))
    }
}
/// A bracket's members and how many characters it took, or nothing when it never closes.
fn set(chars: &[char]) -> Option<(Token, usize)> {
    let not = matches!(chars.first(), Some('!' | '^'));
    let mut i = not as usize;
    let mut ranges = vec![];
    let start = i;
    loop {
        let mut c = *chars.get(i)?;
        if c == ']' && i > start {
            return Some((Token::Set { not, ranges }, i + 1));
        }
        if c == '\\' {
            i += 1;
            c = *chars.get(i)?;
        }
        if chars.get(i + 1) == Some(&'-') && chars.get(i + 2).is_some_and(|e| *e != ']') {
            ranges.push((c, chars[i + 2]));
            i += 3;
        } else {
            ranges.push((c, c));
            i += 1;
        }
    }
}
