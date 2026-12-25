//! A custom command being written. Nothing is kept before it is saved.

use super::{Argument, CustomCommand, MAX_ARGUMENTS};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct ArgumentDraft {
    /// Stays its own when one before it is removed.
    pub id: u64,
    pub name: String,
    pub is_optional: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub original: Option<CustomCommand>,
    /// Everything but the arguments, as the fields hold it.
    pub value: CustomCommand,
    pub arguments: Vec<ArgumentDraft>,
    ids: u64,
    /// The field with the caret.
    pub focused: String,
    pub error: Option<String>,
}

impl Draft {
    pub fn new(original: Option<CustomCommand>) -> Self {
        let value = original.clone().unwrap_or_else(|| CustomCommand::new("", ""));
        let mut out = Self { original, arguments: vec![], ids: 0, focused: "name".into(), error: None, value };
        for a in out.value.arguments.clone() {
            out.push(a);
        }
        out
    }
    fn push(&mut self, a: Argument) -> u64 {
        self.ids += 1;
        self.arguments.push(ArgumentDraft { id: self.ids, name: a.name, is_optional: a.is_optional });
        self.ids
    }
    pub fn id(&self) -> Uuid {
        self.value.id
    }
    pub fn can_save(&self) -> bool {
        !self.value.name.trim().is_empty() && !self.value.command.trim().is_empty()
    }
    pub fn command(&self) -> CustomCommand {
        let arguments = self.arguments.iter().map(|a| Argument::new(&a.name, a.is_optional)).collect();
        CustomCommand { arguments, ..self.value.clone() }
    }

    pub fn name_field(id: u64) -> String {
        format!("argument-{id}")
    }
    /// The controls Tab walks, in order.
    pub fn focus_order(&self) -> Vec<String> {
        let own = |a: &ArgumentDraft| {
            let name = Self::name_field(a.id);
            [name.clone(), format!("{name}-optional"), format!("{name}-remove")]
        };
        let mut out: Vec<String> = ["name", "icon", "command", "folder", "choose"].map(Into::into).into();
        out.extend(self.arguments.iter().flat_map(own));
        if self.arguments.len() < MAX_ARGUMENTS {
            out.push("add".into());
        }
        out.extend(["root", "profile", "confirm", "told", "output"].map(Into::into));
        out
    }
    pub fn step(&mut self, back: bool) {
        let all = self.focus_order();
        let at = all.iter().position(|f| *f == self.focused).unwrap_or(0);
        self.focused = all[(at + if back { all.len() - 1 } else { 1 }) % all.len()].clone();
    }
    pub fn add_argument(&mut self) {
        if self.arguments.len() < MAX_ARGUMENTS {
            let id = self.push(Argument::new("", false));
            self.focused = Self::name_field(id);
        }
    }
    pub fn remove_argument(&mut self, id: u64) {
        let Some(at) = self.arguments.iter().position(|a| a.id == id) else { return };
        let name = Self::name_field(id);
        self.arguments.remove(at);
        if self.focused == name || self.focused.starts_with(&format!("{name}-")) {
            let next = self.arguments.get(at).or(self.arguments.last());
            self.focused = next.map_or("add".into(), |a| Self::name_field(a.id));
        }
    }
}

/// What a command can wear instead of the shared glyph.
pub const ICONS: [&str; 64] = [
    "terminal", "hammer", "wrench", "gearshape", "bolt", "arrow.clockwise", "trash",
    "shippingbox", "cube", "server.rack", "externaldrive", "internaldrive", "cloud",
    "arrow.up.circle", "arrow.down.circle", "doc.text", "folder", "magnifyingglass",
    "ladybug", "chevron.left.forwardslash.chevron.right", "network", "lock", "key",
    "display", "speaker.wave.2", "moon", "sun.max", "power", "clock", "calendar",
    "chart.bar", "flame",
    "play.fill", "pause.fill", "stop.fill", "repeat", "timer", "bell.fill",
    "checkmark.circle.fill", "xmark.octagon.fill",
    "curlybraces", "arrow.branch", "arrow.merge", "testtube.2",
    "cpu.fill", "memorychip.fill", "waveform.path.ecg", "cylinder.fill",
    "doc.on.doc.fill", "clipboard.fill", "scissors", "pencil", "printer.fill",
    "archivebox.fill", "arrow.2.circlepath", "arrow.uturn.left",
    "wifi", "lock.shield.fill", "keyboard.fill", "mic.fill", "speaker.slash.fill",
    "battery.100", "eject.fill", "slider.horizontal.3",
];
