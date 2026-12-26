//! One edit of a window layout, as the original's `WindowLayoutDraft` has it.
use ajar_core::window_management::draft::LayoutDraft;
use ajar_core::window_management::layouts::{Display, Entry, WindowLayout};
use ajar_core::window_management::sizes::Position;

fn display(n: &str) -> Display {
    Display { uuid: n.into(), name: format!("Display {n}") }
}
fn two() -> LayoutDraft {
    let entries = vec![Entry::new("a", display("1")), Entry::new("b", display("2")), Entry::new("c", display("1"))];
    LayoutDraft::new(Some(WindowLayout::new("Work", entries)), &[display("1"), display("3")])
}

#[test]
fn a_new_one_starts_empty_on_the_first_display_and_cannot_be_saved_yet() {
    let mut d = LayoutDraft::new(None, &[display("1"), display("2")]);
    assert_eq!((d.selected_display(), d.selected().is_none(), d.layout.uses_preferred_gap), (Some("1"), true, true));
    assert!(!d.can_save());
    d.layout.name = "  ".into();
    d.add("a", display("2"));
    assert!(!d.can_save(), "a name of spaces is none");
    d.layout.name = " Office ".into();
    assert!(d.can_save());
    assert_eq!(d.finished().name, "Office");
    assert_eq!(d.selected_display(), Some("2"));
}

#[test]
fn an_edit_keeps_its_identity() {
    let layout = WindowLayout::new("Work", vec![Entry::new("a", display("1"))]);
    let d = LayoutDraft::new(Some(layout.clone()), &[]);
    assert_eq!(d.finished(), layout);
}

#[test]
fn displays_that_are_away_keep_their_tab() {
    let tabs = two().tabs(&[display("1"), display("3")]);
    assert_eq!(tabs.iter().map(|t| t.uuid.as_str()).collect::<Vec<_>>(), ["1", "3", "2"]);
}

#[test]
fn the_display_and_the_entry_never_disagree() {
    let mut d = two();
    let ids: Vec<_> = d.layout.entries.iter().map(|e| e.id).collect();
    d.select(ids[1]);
    assert_eq!(d.selected_display(), Some("2"));
    d.select_display("1");
    assert_eq!(d.selected().unwrap().id, ids[0]);
    d.select(ids[2]);
    d.select_display("1");
    assert_eq!(d.selected().unwrap().id, ids[2], "already on it");
    d.select_display("3");
    assert!(d.selected().is_none());
}

#[test]
fn only_one_window_comes_to_the_front_and_goes_with_its_entry() {
    let mut d = two();
    let ids: Vec<_> = d.layout.entries.iter().map(|e| e.id).collect();
    d.set_front(true);
    d.select(ids[2]);
    d.set_front(false);
    assert_eq!(d.layout.frontmost, Some(ids[0]), "not this one's mark to take away");
    d.set_front(true);
    assert_eq!(d.layout.frontmost, Some(ids[2]));
    d.remove_selected();
    assert_eq!(d.layout.frontmost, None);
    assert_eq!(d.selected().unwrap().id, ids[0], "the next one on the same display");
    d.remove_selected();
    assert_eq!(d.selected().unwrap().id, ids[1], "or else the first there is");
}

#[test]
fn numbers_are_corrected_and_not_refused() {
    let mut d = two();
    let now = |d: &LayoutDraft| {
        let e = d.selected().unwrap();
        (e.width, e.height, e.offset.x, e.offset.y)
    };
    d.set_width(50);
    d.set_height(2);
    d.set_x(9000);
    d.set_y(-12);
    assert_eq!(now(&d), (0.5, 0.05, 4000.0, -12.0));
    d.set_width(400);
    assert_eq!(now(&d).0, 1.0);
    assert_eq!([0.333, 0.001, f64::NAN, 7.0].map(LayoutDraft::percent), [33, 5, 100, 100]);
}

#[test]
fn an_empty_argument_is_none() {
    let mut d = two();
    d.set_argument(Some("https://example.com"));
    assert_eq!(d.selected().unwrap().argument.as_deref(), Some("https://example.com"));
    d.set_argument(Some(""));
    assert_eq!(d.selected().unwrap().argument, None);
    d.set_anchor(Position::TopLeft);
    assert_eq!(d.selected().unwrap().anchor, Position::TopLeft);
}
