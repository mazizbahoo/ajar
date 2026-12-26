//! What a card says when it has nothing to show.

use super::Widget;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusIcon {
    Corner,
    Play,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub title: String,
    pub detail: String,
    pub icon: StatusIcon,
}
impl Status {
    pub fn new(title: String, detail: String) -> Self {
        Self { title, detail, icon: StatusIcon::Corner }
    }
    pub fn loading(title: String, detail: Option<String>) -> Self {
        Self { title, detail: detail.unwrap_or_else(|| tr!("Loading…")), icon: StatusIcon::None }
    }
    pub fn retry(title: String) -> Self {
        Self::new(title, tr!("Refresh to try again"))
    }
    pub fn choose_city() -> Self {
        Self::new(tr!("Weather unavailable"), tr!("Choose City"))
    }
    pub fn calendar_off() -> Self {
        Self::disabled(tr!("Calendar is off"))
    }
    pub fn no_events() -> Self {
        Self::new(tr!("Nothing on your calendar"), tr!("Enjoy the free time"))
    }
    pub fn notes_off() -> Self {
        Self::disabled(tr!("Notes is off"))
    }
    pub fn ai_off() -> Self {
        Self::disabled(tr!("%@ AI is off", crate::brand::NAME))
    }
    fn disabled(title: String) -> Self {
        Self::new(title, tr!("Turn it on in Settings"))
    }
    pub fn idle() -> Self {
        Self { title: tr!("Nothing playing"), detail: tr!("Play something in any app"), icon: StatusIcon::Play }
    }
    pub fn no_notes() -> Self {
        Self::new(tr!("No notes yet"), tr!("Create your first %@ Note", crate::brand::NAME))
    }
    pub fn no_chats() -> Self {
        Self::new(tr!("No chats yet"), tr!("Open AI Chat to get started"))
    }
    pub fn no_usage() -> Self {
        Self::new(tr!("No usage to show"), tr!("Connect an account in AI Settings"))
    }
    /// What stands in for a list of notes or chats, or none when the list itself does.
    pub fn recent(kind: &Widget, count: usize, hide_titles: bool) -> Option<Self> {
        if count == 0 {
            return Some(if *kind == Widget::Notes { Self::no_notes() } else { Self::no_chats() });
        }
        hide_titles.then(|| Self::new(kind.title(), count.to_string()))
    }
}
