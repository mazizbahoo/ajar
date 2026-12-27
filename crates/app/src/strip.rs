//! The fields a row asks for before it runs, standing in the header beside the search field.
//! What is typed lives in `PaletteState::arguments`; which one has the caret is kept in `Ui::argument`.

use crate::menu::{Menu, MenuItem};
use crate::palette::OpenMenu;
use crate::Core;
use ajar_core::launcher::Icon;
use ajar_core::snippets::template::{declared_arguments, Values};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    /// The row they belong to.
    pub entry: String,
    /// Drawn before them where that row is not plain to see.
    pub icon: Option<Icon>,
    /// Right after the typed text, instead of beside a search field that keeps its full width.
    pub after_query: bool,
    pub fields: Vec<Field>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub id: String,
    pub title: String,
    /// Chosen from these instead of typed, where there are any.
    pub options: Vec<String>,
    /// Never missed: leaving it empty is an answer.
    pub is_optional: bool,
    /// Not to be read over a shoulder.
    pub is_secret: bool,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct StripView {
    entry: String,
    icon: Option<Icon>,
    after_query: bool,
    fields: Vec<FieldView>,
    /// The field with the caret; none leaves it in the search field.
    focus: Option<String>,
}
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct FieldView {
    id: String,
    title: String,
    value: String,
    choice: bool,
    optional: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    secret: bool,
}

impl Strip {
    /// None for a template that asks for nothing.
    pub fn of_template(entry: String, template: &str, icon: Option<Icon>, after_query: bool) -> Option<Self> {
        let field = |d: ajar_core::snippets::template::Declared| Field {
            id: d.name.clone(),
            title: d.name,
            options: d.options,
            is_optional: d.is_optional,
            is_secret: false,
        };
        let fields: Vec<Field> = declared_arguments(template).into_iter().map(field).collect();
        (!fields.is_empty()).then_some(Self { entry, icon, after_query, fields })
    }
    fn field(&self, id: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.id == id)
    }
}

impl Core {
    /// The highlighted row's fields.
    pub fn strip(&self) -> Option<Strip> {
        if self.collapsed() {
            return None;
        }
        let i = self.selection();
        self.screen().strip(self, i)
    }
    /// What was typed for a row, without the fields left empty.
    pub fn typed_arguments(&self, entry: &str) -> Values {
        let filled = |((e, name), value): (&(String, String), &String)| {
            (e == entry && !value.is_empty()).then(|| (name.clone(), value.clone()))
        };
        self.palette.arguments.iter().filter_map(filled).collect()
    }
    fn argument_value(&self, strip: &Strip, field: &str) -> &str {
        self.palette.arguments.get(&(strip.entry.clone(), field.into())).map_or("", String::as_str)
    }
    fn first_unanswered(&self, strip: &Strip) -> Option<String> {
        let unanswered = |f: &&Field| !f.is_optional && self.argument_value(strip, &f.id).is_empty();
        strip.fields.iter().find(unanswered).map(|f| f.id.clone())
    }

    /// Moves the caret into a field, or back to the search field.
    pub(crate) fn focus_argument(&mut self, field: Option<String>) {
        self.palette.editing_field = field.is_some();
        self.ui.argument = field;
    }
    /// Tab, and the arrows at a field's edge: through the fields and back to the search field.
    /// False where there are none.
    pub(crate) fn step_argument(&mut self, back: bool) -> bool {
        let Some(strip) = self.strip() else { return false };
        let at = self.ui.argument.as_ref().and_then(|id| strip.fields.iter().position(|f| &f.id == id));
        let next = match at {
            None if back => Some(strip.fields.len() - 1),
            None => Some(0),
            Some(i) if back => i.checked_sub(1),
            Some(i) => Some(i + 1),
        };
        self.focus_argument(next.and_then(|i| strip.fields.get(i)).map(|f| f.id.clone()));
        true
    }
    /// A required field still empty takes the caret instead of the row running half told.
    pub(crate) fn asks_for_argument(&mut self) -> bool {
        let missing = self.strip().and_then(|s| self.first_unanswered(&s));
        let asks = missing.is_some();
        if asks {
            self.focus_argument(missing);
        }
        asks
    }
    /// The field with the caret, when it is one to choose in, and whether it is still empty.
    pub(crate) fn focused_choice(&self) -> Option<bool> {
        let (strip, id) = (self.strip()?, self.ui.argument.as_ref()?);
        let field = strip.field(id).filter(|f| !f.options.is_empty())?;
        Some(self.argument_value(&strip, &field.id).is_empty())
    }
    pub(crate) fn open_argument_options(&mut self, field: &str) {
        if self.strip().is_some_and(|s| s.field(field).is_some_and(|f| !f.options.is_empty())) {
            self.focus_argument(Some(field.into()));
            self.open_menu(OpenMenu::Argument, 0);
        }
    }
    pub(crate) fn argument_options(&self) -> Option<Menu> {
        let (strip, id) = (self.strip()?, self.ui.argument.as_ref()?);
        let field = strip.field(id)?;
        let value = self.argument_value(&strip, id);
        let item = |option: &String| {
            let (key, text) = ((strip.entry.clone(), id.clone()), option.clone());
            let set = move |c: &mut Core| drop(c.palette.arguments.insert(key.clone(), text.clone()));
            MenuItem::new(option.clone(), "", set).checked(option == value)
        };
        (!field.options.is_empty()).then(|| Menu::new(field.title.clone(), field.options.iter().map(item).collect()))
    }
    pub(crate) fn type_argument(&mut self, field: &str, text: &str) {
        if let Some(strip) = self.strip().filter(|s| s.field(field).is_some()) {
            self.palette.arguments.insert((strip.entry, field.into()), text.into());
        }
    }

    /// The caret leaves with the row its field belonged to, and enters the fields the palette was opened for.
    pub(crate) fn sync_arguments(&mut self) {
        let waiting = self.palette.pending_argument_entry.is_some();
        if !waiting && self.ui.argument.is_none() {
            return;
        }
        let strip = self.strip();
        if self.ui.argument.as_ref().is_some_and(|id| strip.as_ref().is_none_or(|s| s.field(id).is_none())) {
            self.focus_argument(None);
        }
        if let Some(s) = strip.filter(|s| self.palette.pending_argument_entry.as_ref() == Some(&s.entry)) {
            if let Some(first) = self.first_unanswered(&s) {
                self.focus_argument(Some(first));
            }
            self.palette.pending_argument_entry = None;
        }
    }
    pub(crate) fn strip_view(&self) -> Option<StripView> {
        let s = self.strip()?;
        let field = |f: &Field| FieldView {
            id: f.id.clone(),
            title: f.title.clone(),
            value: self.argument_value(&s, &f.id).into(),
            choice: !f.options.is_empty(),
            optional: f.is_optional,
            secret: f.is_secret,
        };
        let fields = s.fields.iter().map(field).collect();
        Some(StripView { fields, focus: self.ui.argument.clone(), entry: s.entry, icon: s.icon, after_query: s.after_query })
    }
}
