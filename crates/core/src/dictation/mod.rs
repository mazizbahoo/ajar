//! Speech to text on this PC: what is chosen, how the text is shaped, and what goes to the program that listens.

pub mod chunks;
pub mod format;
mod language;
mod model;
pub mod spectrum;
pub mod volume;
pub mod wire;

pub use language::Language;
pub use model::{Family, Model};


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    PushToTalk,
    Toggle,
}
impl Mode {
    pub const ALL: [Self; 2] = [Self::PushToTalk, Self::Toggle];
    pub fn raw(self) -> &'static str {
        match self {
            Self::PushToTalk => "pushToTalk",
            Self::Toggle => "toggle",
        }
    }
    pub fn from_raw(raw: &str) -> Self {
        Self::ALL.into_iter().find(|m| m.raw() == raw).unwrap_or(Self::Toggle)
    }
    pub fn title(self) -> String {
        match self {
            Self::PushToTalk => tr!("Hold to talk"),
            Self::Toggle => tr!("Press to start or stop"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    Paste,
    Copy,
    Both,
}
impl Destination {
    pub const ALL: [Self; 3] = [Self::Paste, Self::Copy, Self::Both];
    pub fn raw(self) -> &'static str {
        match self {
            Self::Paste => "paste",
            Self::Copy => "copy",
            Self::Both => "both",
        }
    }
    pub fn from_raw(raw: &str) -> Self {
        Self::ALL.into_iter().find(|d| d.raw() == raw).unwrap_or(Self::Paste)
    }
    pub fn title(self) -> String {
        match self {
            Self::Paste => tr!("Paste in active app"),
            Self::Copy => tr!("Copy to clipboard"),
            Self::Both => tr!("Paste and copy"),
        }
    }
    pub fn pastes(self) -> bool {
        self != Self::Copy
    }
    pub fn copies(self) -> bool {
        self != Self::Paste
    }
}

/// After how many idle minutes a model leaves the memory; 0 keeps it.
pub const IDLE_RELEASE: [i64; 9] = [0, 1, 2, 5, 10, 15, 20, 30, 60];
pub fn idle_title(minutes: i64) -> String {
    match minutes {
        0 => tr!("Never"),
        1 => tr!("1 minute"),
        60 => tr!("1 hour"),
        n => tr!("%@ minutes", n.to_string()),
    }
}

/// Why a recording could not become text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    NotInstalled,
    Busy,
    Unavailable,
}
impl Failure {
    pub fn message(self) -> String {
        match self {
            Self::NotInstalled => tr!("Download the selected dictation model first."),
            Self::Busy => tr!("Wait for the current dictation to finish."),
            Self::Unavailable => tr!("The dictation model couldn't process the recording."),
        }
    }
}
