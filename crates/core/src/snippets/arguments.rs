//! The form that asks for a template's `{argument}`s.

use super::template::{Missing, Values, DEFAULT_ARGUMENT};

#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub arguments: Vec<Missing>,
    pub texts: Vec<String>,
    /// One for each argument, by place, since a list may hold the same words twice.
    pub choices: Vec<usize>,
    /// None until the dialog has the keyboard.
    pub focused: Option<usize>,
}
impl Form {
    pub fn new(arguments: Vec<Missing>) -> Self {
        let n = arguments.len();
        Self { arguments, texts: vec![String::new(); n], choices: vec![0; n], focused: None }
    }
    pub fn values(&self) -> Values {
        let value = |(i, a): (usize, &Missing)| {
            let value = a.options.get(self.choices[i]).unwrap_or(&self.texts[i]);
            (a.name.clone(), value.clone())
        };
        self.arguments.iter().enumerate().map(value).collect()
    }
    pub fn asks_only_for_choices(&self) -> bool {
        self.arguments.iter().all(|a| !a.options.is_empty())
    }
    pub fn shows_names(&self) -> bool {
        self.arguments.len() > 1 || self.arguments.first().is_none_or(|a| a.name != DEFAULT_ARGUMENT)
    }
    pub fn move_focus(&mut self, backwards: bool) {
        let n = self.arguments.len();
        if n > 0 {
            self.focused = Some(self.focused.map_or(0, |i| (i + if backwards { n - 1 } else { 1 }) % n));
        }
    }
    pub fn move_choice(&mut self, i: usize, by: isize) {
        if let Some(last) = self.arguments[i].options.len().checked_sub(1) {
            self.choices[i] = self.choices[i].saturating_add_signed(by).min(last);
        }
    }
}
