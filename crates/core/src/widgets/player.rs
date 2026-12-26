//! What plays on this PC, as Windows' own media controls tell it.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Player {
    /// What Windows knows the app by.
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Command {
    Previous,
    Toggle,
    Next,
}

/// What Windows says of the session in use, before anything is made of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub artist: String,
    /// Tells one recording from another of the same name, where the player says so.
    pub identifier: Option<String>,
    pub artwork_id: Option<String>,
    pub playing: bool,
    pub rate: Option<f64>,
    pub duration: Option<f64>,
    pub position: Option<f64>,
    pub can_play: bool,
    pub can_pause: bool,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_previous: bool,
}
impl Session {
    pub fn track(&self, now: f64) -> Option<Track> {
        if self.app.is_empty() || self.title.trim().is_empty() {
            return None;
        }
        let duration = self.duration.unwrap_or(0.0).max(0.0);
        let mut commands = BTreeSet::new();
        // Playing, pausing and switching between them are separate abilities.
        let toggles = self.can_toggle || if self.playing { self.can_pause } else { self.can_play };
        for (can, command) in [(toggles, Command::Toggle), (self.can_next, Command::Next), (self.can_previous, Command::Previous)]
        {
            if can {
                commands.insert(command);
            }
        }
        Some(Track {
            player: Player { id: self.app.clone(), name: self.app_name.clone() },
            title: self.title.clone(),
            artist: if self.artist.is_empty() { self.app_name.clone() } else { self.artist.clone() },
            identifier: self.identifier.clone(),
            artwork_id: self.artwork_id.clone(),
            playing: self.playing,
            position: self.position.unwrap_or(0.0).clamp(0.0, duration),
            duration,
            rate: self.rate.filter(|r| *r > 0.0).unwrap_or(1.0),
            observed: now,
            commands,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub player: Player,
    pub title: String,
    pub artist: String,
    pub identifier: Option<String>,
    pub artwork_id: Option<String>,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub rate: f64,
    /// When the position was read, in Unix seconds.
    pub observed: f64,
    pub commands: BTreeSet<Command>,
}
impl Track {
    pub fn is_same_recording(&self, other: &Self) -> bool {
        (&self.player, &self.title, &self.artist, &self.identifier)
            == (&other.player, &other.title, &other.artist, &other.identifier)
    }
    pub fn matches(&self, other: &Self) -> bool {
        self.is_same_recording(other) && self.playing == other.playing
    }
    pub fn elapsed(&self, now: f64) -> f64 {
        let since = if self.playing { (now - self.observed) * self.rate } else { 0.0 };
        (self.position + since).max(0.0).min(self.duration)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Playback {
    #[default]
    Loading,
    Idle,
    Track(Track),
}
impl Playback {
    pub fn track(&self) -> Option<&Track> {
        match self {
            Self::Track(track) => Some(track),
            _ => None,
        }
    }
}

/// The track with its cover, which always change together.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot<Art> {
    pub state: Playback,
    pub artwork: Option<Art>,
    artwork_id: Option<String>,
}
impl<Art> Default for Snapshot<Art> {
    fn default() -> Self {
        Self { state: Playback::Loading, artwork: None, artwork_id: None }
    }
}
impl<Art: Clone> Snapshot<Art> {
    /// Nobody looks at the card now. What it showed is kept for when it is back, unless the card itself has gone.
    pub fn suspend(&mut self, keeping_artwork: bool) {
        if !keeping_artwork || self.artwork.is_none() {
            *self = Self::default();
        }
    }
    pub fn updating(&self, state: Playback, load: impl FnOnce(&Track) -> Option<Art>) -> Self {
        let Playback::Track(track) = &state else { return Self { state, ..Self::default() } };
        let before = self.state.track();
        let is_same = before.is_some_and(|t| t.is_same_recording(track));
        let mut next = if is_same { self.clone() } else { Self::default() };
        next.state = state.clone();
        if is_same && (self.artwork_id == track.artwork_id || self.artwork.is_some() && track.artwork_id.is_none()) {
            return next;
        }
        // The previous cover stays until this recording's own is there.
        if let Some(art) = load(track) {
            (next.artwork, next.artwork_id) = (Some(art), track.artwork_id.clone());
        } else if next.artwork.is_none() {
            // It is taken for missing only when a second look finds none either.
            let retried = is_same && before.is_some_and(|t| t.artwork_id == track.artwork_id);
            next.artwork_id = track.artwork_id.clone().filter(|_| retried);
        }
        next
    }
}

/// A key press can come back before the player tells of its new state, so that is read until it does.
pub fn refresh(after: Option<&Track>, mut read: impl FnMut() -> Playback, mut wait: impl FnMut(u64)) -> Playback {
    let mut value = read();
    let Some(previous) = after else { return value };
    for delay in [80, 180, 350] {
        if value.track().is_some_and(|t| !t.matches(previous)) {
            break;
        }
        wait(delay);
        value = read();
    }
    value
}
