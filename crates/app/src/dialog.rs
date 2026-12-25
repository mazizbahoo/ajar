//! One question at a time, in a window of its own above the palette.

use crate::Core;
use ajar_core::tr;
use serde::Serialize;
use serde_json::{json, Value};

/// Colours a button's label; how grave the question is lives apart, in `Tone`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Standard,
    Destructive,
    Cancel,
}
/// Colours the glyph and nothing else.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    Neutral,
    Success,
    Danger,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Button {
    pub title: String,
    pub role: Role,
}
impl Button {
    pub fn new(title: impl Into<String>, role: Role) -> Self {
        Self { title: title.into(), role }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub name: String,
    pub value: String,
    /// The answers it takes, when it takes no others.
    pub options: Vec<String>,
}

/// The one control a dialog may carry. Its state is what the caller reads back.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Accessory {
    Volume {
        level: f64,
    },
    #[serde(rename_all = "camelCase")]
    Choices {
        names: Vec<String>,
        default_index: Option<usize>,
        selection: usize,
    },
    /// `named` writes each name over its field; a lone one may not need it.
    Fields {
        fields: Vec<Field>,
        focus: usize,
        named: bool,
    },
    /// Several lines, so Enter breaks the line and Ctrl Enter confirms.
    Text {
        text: String,
    },
}

type Answer = Box<dyn FnOnce(&mut Core, usize, Option<Accessory>) + Send>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dialog {
    pub title: String,
    pub message: Option<String>,
    pub symbol: Option<String>,
    pub tone: Tone,
    pub actions: Vec<Button>,
    /// Enter's button.
    pub default_index: usize,
    /// Escape's, and what a click elsewhere counts as.
    pub cancel_index: usize,
    pub accessory: Option<Accessory>,
    #[serde(skip)]
    pub answer: Option<Answer>,
}

impl Dialog {
    pub fn new(title: impl Into<String>, actions: Vec<Button>) -> Self {
        let cancel_index = actions.len() - 1;
        Self {
            title: title.into(),
            message: None,
            symbol: None,
            tone: Tone::Neutral,
            actions,
            default_index: 0,
            cancel_index,
            accessory: None,
            answer: None,
        }
    }
    /// Something that destroys or runs, against Cancel.
    pub fn confirm(title: impl Into<String>, verb: impl Into<String>, role: Role) -> Self {
        Self::new(title, vec![Button::new(verb, role), Button::new(tr!("Cancel"), Role::Cancel)])
    }
    pub fn notice(title: impl Into<String>, message: impl Into<String>, symbol: &str, tone: Tone) -> Self {
        Self::new(title, vec![Button::new(tr!("OK"), Role::Cancel)]).message(message).symbol(symbol, tone)
    }
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
    pub fn symbol(mut self, symbol: &str, tone: Tone) -> Self {
        (self.symbol, self.tone) = (Some(symbol.into()), tone);
        self
    }
    pub fn accessory(mut self, accessory: Accessory) -> Self {
        self.accessory = Some(accessory);
        self
    }
    /// A pair stands Cancel first; three or more keep the order they were given in.
    fn wide(&self) -> bool {
        match &self.accessory {
            None | Some(Accessory::Volume { .. }) => false,
            Some(Accessory::Fields { fields, .. }) => fields.iter().any(|f| f.options.is_empty()),
            _ => true,
        }
    }
    fn view(&self, percent: u8) -> Value {
        let mut view = json!(self);
        view["wide"] = self.wide().into();
        if let Some(Accessory::Volume { level }) = self.accessory {
            view["accessory"]["symbol"] = ajar_core::volume::symbol(level, false).into();
            view["accessory"]["text"] = ajar_core::volume::percentage(level, percent).into();
        }
        view
    }
}

impl Core {
    /// Asks. `answer` hears which button it was, by its place in `actions`, and the control's final state.
    /// While one question stands, another counts as cancelled.
    pub fn ask(&mut self, mut dialog: Dialog, answer: impl FnOnce(&mut Core, usize, Option<Accessory>) + Send + 'static) {
        if self.dialog.is_some() {
            return answer(self, dialog.cancel_index, dialog.accessory);
        }
        dialog.answer = Some(Box::new(answer));
        self.dialog_id += 1;
        self.dialog = Some(dialog);
        self.publish_dialog();
    }
    /// Asks something with one way forward, and goes that way only when told to.
    pub fn confirm(&mut self, dialog: Dialog, go: impl FnOnce(&mut Core) + Send + 'static) {
        self.ask(dialog, |c, i, _| {
            if i == 0 {
                go(c);
            }
        });
    }
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    fn publish_dialog(&self) {
        let view = self.dialog.as_ref().map(|d| {
            let mut v = d.view(self.calc.region.percent);
            v["id"] = self.dialog_id.into();
            v
        });
        self.cx.host.emit("dialog", "dialog", json!(view));
    }
    pub fn choose(&mut self, i: usize) {
        let Some(mut dialog) = self.dialog.take_if(|d| i < d.actions.len()) else { return };
        self.publish_dialog();
        // The palette under it takes the keys back, if it is still there.
        self.palette.tokens.focus += 1;
        if let Some(answer) = dialog.answer.take() {
            answer(self, i, dialog.accessory);
        }
    }

    /// The user turned to something else, which counts as a no.
    pub fn dismiss_dialog(&mut self) {
        if let Some(i) = self.dialog.as_ref().map(|d| d.cancel_index) {
            self.choose(i);
        }
    }

    pub(crate) fn dialog_intent(&mut self, command: &str, args: Value) -> Option<Value> {
        let id = self.dialog_id;
        // A late word about a dialog that has gone means nothing.
        if command != "ready" && args["id"].as_u64() != Some(id) {
            return Some(Value::Null);
        }
        match command {
            "ready" => self.publish_dialog(),
            "choose" => self.choose(args["i"].as_u64()? as usize),
            "cancel" => self.dismiss_dialog(),
            "confirm" => {
                if let Some(i) = self.dialog.as_ref().map(|d| d.default_index) {
                    self.choose(i);
                }
            }
            "step" => {
                let up = args["up"].as_bool()?;
                match self.dialog.as_mut()?.accessory.as_mut()? {
                    Accessory::Volume { level } => *level = ajar_core::volume::stepped(*level, up),
                    Accessory::Choices { names, selection, .. } => {
                        *selection = if up { selection.saturating_sub(1) } else { (*selection + 1).min(names.len() - 1) };
                    }
                    _ => {}
                }
                self.publish_dialog();
            }
            "set" => {
                match self.dialog.as_mut()?.accessory.as_mut()? {
                    Accessory::Volume { level } => *level = args["level"].as_f64()?.clamp(0.0, 1.0),
                    Accessory::Choices { names, selection, .. } => {
                        *selection = (args["selection"].as_u64()? as usize).min(names.len() - 1);
                    }
                    Accessory::Fields { fields, .. } => {
                        fields.get_mut(args["field"].as_u64()? as usize)?.value = args["value"].as_str()?.into();
                    }
                    Accessory::Text { text } => *text = args["text"].as_str()?.into(),
                }
                // The window already shows what was typed into it.
                if args["text"].is_null() && args["value"].is_null() {
                    self.publish_dialog();
                }
            }
            _ => return None,
        }
        Some(Value::Null)
    }
}
