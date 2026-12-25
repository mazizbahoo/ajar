//! Past calculations, with a live card on top while the query is one itself.

use super::Screen;
use crate::calculator::date_bucket;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, Row as RowView, Section};
use crate::Core;
use ajar_core::calc::history::Entry;
use ajar_core::calc::CalcResult;
use ajar_core::launcher::{CommandId, Icon};
use ajar_core::palette::Shortcut;
use ajar_core::tr;

enum Row {
    Card(CalcResult),
    Entry(Entry),
}

fn rows(c: &Core) -> Vec<Row> {
    let query = c.palette.query();
    // Stored in English separators, so a localized query is searched in the same spelling.
    let canonical = c.number_format().canonical(query);
    let found = c.calc.history.search(canonical.as_deref().unwrap_or(query));
    let card = c.answer(query).map(Row::Card);
    card.into_iter().chain(found.into_iter().cloned().map(Row::Entry)).collect()
}
fn row(c: &Core, i: usize) -> Option<Row> {
    rows(c).into_iter().nth(i)
}

pub struct CalculatorHistory;

impl CalculatorHistory {
    fn delete(&self, c: &mut Core, i: usize) {
        if let Some(Row::Entry(e)) = row(c, i) {
            c.calc.history.remove(&e.id);
        }
    }
}

impl Screen for CalculatorHistory {
    fn rows(&self, c: &Core) -> usize {
        rows(c).len()
    }
    fn body(&self, c: &Core) -> Body {
        let (format, now) = (c.number_format(), c.now());
        let mut sections: Vec<Section> = vec![];
        for row in rows(c) {
            let (title, view) = match row {
                Row::Card(r) => {
                    (tr!("Calculator"), RowView { id: "calc-card".into(), card: Some(c.calc_card(&r)), ..Default::default() })
                }
                Row::Entry(e) => (
                    date_bucket(&c.calc.calendar, e.created_at, now),
                    RowView {
                        id: e.id,
                        icon: Some(Icon::Symbol { symbol: CommandId::CalculatorHistory.symbol().into() }),
                        title: format.localized_expression(&e.expression),
                        trailing: Some(format.localized(&e.result)),
                        style: Some("calculation"),
                        ..Default::default()
                    },
                ),
            };
            match sections.last_mut() {
                Some(s) if s.title.as_ref() == Some(&title) => s.rows.push(view),
                _ => sections.push(Section { title: Some(title), rows: vec![view], ..Default::default() }),
            }
        }
        let empty =
            if c.palette.query().trim().is_empty() { tr!("No calculations yet") } else { tr!("No matching calculations") };
        Body::List { sections, empty, detail: None }
    }
    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        match row(c, i) {
            Some(Row::Card(r)) if !r.is_actionable() => None,
            _ => Some(tr!("Copy Answer")),
        }
    }
    fn click_selects(&self, c: &Core, i: usize) -> bool {
        matches!(row(c, i), Some(Row::Entry(_)))
    }
    fn activate(&self, c: &mut Core, i: usize) {
        match row(c, i) {
            Some(Row::Card(r)) => c.copy_answer(&r),
            Some(Row::Entry(e)) => c.copy_entry(&e),
            None => {}
        }
    }
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        match row(c, i) {
            Some(Row::Card(r)) => c.chain_answer(&r),
            Some(Row::Entry(e)) => {
                c.copy_expression(&e);
                true
            }
            None => false,
        }
    }
    fn perform(&self, c: &mut Core, s: Shortcut, i: usize) -> bool {
        match s {
            Shortcut::CommandDelete | Shortcut::Delete => self.delete(c, i),
            Shortcut::DeleteAll => c.clear_calculations(),
            Shortcut::CopyCalculation => match row(c, i) {
                Some(Row::Card(r)) if r.is_actionable() => c.copy_calculation(&r),
                _ => return false,
            },
            _ => return false,
        }
        true
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        match row(c, i)? {
            Row::Card(r) => r.is_actionable().then(|| c.calc_menu(&r)),
            Row::Entry(e) => {
                let header = c.number_format().localized_expression(&e.expression);
                let (a, b, d) = (e.clone(), e.clone(), e.id);
                Some(Menu::new(
                    header,
                    vec![
                        MenuItem::new(tr!("Copy Answer"), "doc.on.doc", move |c| c.copy_entry(&a)).caps(&["↵"]),
                        MenuItem::new(tr!("Copy Expression"), "doc.on.doc.fill", move |c| c.copy_expression(&b))
                            .caps(&["Ctrl", "↵"]),
                        MenuItem::new(tr!("Delete Entry"), "trash", move |c| c.calc.history.remove(&d))
                            .section()
                            .key(Shortcut::Delete)
                            .destructive(),
                        MenuItem::new(tr!("Delete All Entries"), "trash", Core::clear_calculations)
                            .key(Shortcut::DeleteAll)
                            .destructive(),
                    ],
                ))
            }
        }
    }
    fn live_answer(&self, c: &Core) -> Option<CalcResult> {
        c.answer(c.palette.query())
    }
}
