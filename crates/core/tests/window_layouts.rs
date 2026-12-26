//! After the original's WindowLayoutTests, with its Plan and Stores parts.
use ajar_core::settings::Defaults;
use ajar_core::window_management::layouts::*;
use ajar_core::window_management::placement::{Align, Screen};
use ajar_core::window_management::sizes::Position;
use ajar_core::window_management::Rect;
use std::collections::HashSet;
use uuid::Uuid;

const fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
}
const MAIN: Screen = Screen { id: 1, frame: r(0., 0., 1440., 900.), visible: r(0., 0., 1440., 900.), scale: 1.0 };
const RIGHT: Screen = Screen { id: 2, frame: r(1440., -300., 2560., 1440.), visible: r(1440., -275., 2560., 1415.), scale: 1.0 };
const LEFT: Screen = Screen { id: 3, frame: r(-1920., -100., 1920., 1080.), visible: r(-1920., -75., 1920., 1055.), scale: 1.0 };
/// The same again at 150%: the original has points only, but here an offset is not in pixels.
const FINE: Screen = Screen { id: 4, scale: 1.5, ..RIGHT };
const SCREENS: [Screen; 4] = [MAIN, RIGHT, LEFT, FINE];
const APP: &str = "com.example.app";

fn display(i: i64) -> Display {
    Display { uuid: format!("UUID-{i}"), name: format!("Display {i}") }
}
fn entry() -> Entry {
    Entry::new(APP, display(1))
}
fn part(width: f64, height: f64, anchor: Position, x: f64, y: f64) -> Entry {
    Entry { width, height, anchor, offset: Nudge { x, y }, ..entry() }
}
fn layout(name: &str, entries: Vec<Entry>) -> WindowLayout {
    WindowLayout { uses_preferred_gap: false, ..WindowLayout::new(name, entries) }
}
fn on_main() -> Vec<LiveDisplay> {
    vec![LiveDisplay { display: display(1), screen: MAIN }]
}
fn plan(l: &WindowLayout, windows: &[Found]) -> Plan {
    Plan::new(l, &on_main(), windows, 0., &HashSet::new())
}
fn found(window: isize, frame: Rect) -> Found {
    Found { window, app: APP.into(), frame, title: String::new() }
}

// ---- The record

#[test]
fn a_layout_has_its_own_id_symbol_and_summary() {
    let mut l = layout("Office", vec![entry()]);
    assert_eq!(WindowLayout::id_of(&l.entry_id()), Some(l.id));
    assert_eq!(WindowLayout::id_of(&format!("quicklink:{}", l.id)), None);
    assert_eq!(WindowLayout::id_of("window-layout:not-a-uuid"), None);
    assert_eq!((l.symbol(), &*l.summary()), (SYMBOL, "1 window"));
    l.icon_symbol = Some("star".into());
    assert_eq!(l.symbol(), "star");
    assert_eq!(layout("", vec![entry(), entry()]).summary(), "2 windows");
    assert_eq!(layout("", vec![entry(), Entry::new(APP, display(2))]).summary(), "2 windows · 2 displays");
}
#[test]
fn a_layout_is_read_back_and_a_bare_one_gets_its_defaults() {
    let marked = Entry { argument: Some("https://example.com".into()), ..Entry::new("other", display(2)) };
    let mut l = layout("Office", vec![part(0.25, 0.75, Position::BottomLeft, -8., 12.), marked.clone()]);
    (l.icon_symbol, l.frontmost) = (Some("star".into()), Some(marked.id));
    assert_eq!(serde_json::from_value::<WindowLayout>(serde_json::to_value(&l).unwrap()).unwrap(), l);
    let bare = r#"[{"name": "Bare", "entries": [{"bundleID": "com.example.app", "display": {"uuid": "UUID-1"}}]}]"#;
    let bare = serde_json::from_str::<Vec<WindowLayout>>(bare).unwrap().remove(0);
    let e = &bare.entries[0];
    assert!(bare.uses_preferred_gap && bare.frontmost.is_none());
    assert_eq!((e.width, e.height, e.anchor, e.offset, &*e.display.name), (1., 1., Position::Center, Nudge::default(), "Display"));
}

// ---- Where an entry goes

#[test]
fn an_entry_comes_to_its_exact_frame() {
    use Position::*;
    for (e, frame) in [
        (part(0.5, 1., TopLeft, 0., 0.), r(0., 0., 720., 900.)),
        (part(0.5, 1., TopRight, 0., 0.), r(720., 0., 720., 900.)),
        (entry(), MAIN.visible),
        (part(0.5, 0.5, Center, 0., 0.), r(360., 225., 720., 450.)),
        (part(0.5, 0.5, BottomRight, 0., 0.), r(720., 450., 720., 450.)),
        (part(0.5, 0.5, TopLeft, 40., 40.), r(40., 40., 720., 450.)),
        (part(0.5, 0.5, BottomRight, 999., 999.), r(720., 450., 720., 450.)),
        (part(0.5, 0.5, BottomRight, -20., -20.), r(700., 430., 720., 450.)),
        (part(0.5, 0.5, Center, f64::NAN, f64::INFINITY), r(360., 225., 720., 450.)),
    ] {
        assert_eq!(resolve(&e, &MAIN, 0.), Some(frame));
    }
    assert_eq!(resolve(&entry(), &MAIN, 8.), Some(r(8., 8., 1424., 884.)));
    assert_eq!(resolve(&entry(), &Screen { visible: r(0., 0., 0., 0.), ..MAIN }, 0.), None);
    for gap in [0., -1., f64::NAN] {
        assert_eq!(area(&MAIN, gap), MAIN.visible);
    }
    assert!(!area(&MAIN, 100_000.).is_empty());
    assert_eq!(resolve(&part(0.5, 0.5, TopLeft, 40., 40.), &FINE, 0.).map(|f| (f.x, f.y)), Some((1500., -215.)));
}

fn whole_frames(s: &Screen, gap: f64) -> Vec<Rect> {
    let a = area(s, gap);
    let mut all = vec![a, r(a.x, a.y, 1., 1.)];
    all.extend(Position::ALL.iter().map(|p| p.anchor().place(400., 300., &a)));
    for i in 0..5 {
        for j in 0..5 {
            let (dx, dy) = (i as f64 / 4., j as f64 / 4.);
            all.push(r((a.x + (a.width - 517.) * dx).round(), (a.y + (a.height - 331.) * dy).round(), 517., 331.));
        }
    }
    all.iter().map(Rect::rounded).filter(|f| a.contains(f)).collect()
}
fn there_and_back(f: &Rect, s: &Screen, gap: f64) -> Option<Rect> {
    let d = describe(f, s, gap);
    resolve(&part(d.width, d.height, d.anchor, d.offset.x, d.offset.y), s, gap)
}
#[test]
fn a_described_window_comes_back_to_the_pixel() {
    let mut n = 0;
    for s in SCREENS {
        for gap in [0., 8., 64.] {
            for f in whole_frames(&s, gap) {
                assert_eq!(there_and_back(&f, &s, gap), Some(f), "on {} with {gap}", s.id);
                n += 1;
            }
        }
    }
    assert!(n > 200);
    let half = r(100.5, 200.5, 400., 300.);
    assert_eq!(there_and_back(&half, &MAIN, 0.), Some(half.rounded()));
}
#[test]
fn a_window_is_described_by_its_nearest_edges() {
    for p in Position::ALL {
        let d = describe(&p.anchor().place(400., 300., &MAIN.visible), &MAIN, 0.);
        assert_eq!((d.anchor, d.offset, d.width), (p, Nudge::default(), 400. / 1440.));
    }
    let d = describe(&r(1., 0., 400., 300.), &MAIN, 0.);
    assert_eq!((d.anchor, d.offset), (Position::TopLeft, Nudge { x: 1., y: 0. }));
    for dy in 0..=12 {
        let d = describe(&r(0., dy as f64 * 50., 400., 300.), &MAIN, 0.);
        assert_eq!(d.anchor.anchor().horizontal, Align::Min);
    }
}
#[test]
fn whatever_is_stored_the_window_is_usable_and_on_its_display() {
    let mut n = 0;
    for s in SCREENS {
        for gap in [0., 2., 64., -1., f64::NAN, 1e6] {
            for p in Position::ALL {
                for size in [0., 0.05, 0.5, 1., 2., -1., f64::NAN, f64::INFINITY] {
                    for o in [0., 40., -40., 1e9, f64::NAN] {
                        let f = resolve(&part(size, size, p, o, o), &s, gap).unwrap();
                        assert!(f.width >= 1. && f.height >= 1. && area(&s, gap).inset(-0.5).contains(&f), "{f:?}");
                        assert_eq!(there_and_back(&f, &s, gap), Some(f), "{p:?} {size} {o} {gap}");
                        let d = describe(&f, &s, gap);
                        assert!((0. ..=1.).contains(&d.width) && d.offset.x.is_finite());
                        n += 1;
                    }
                }
            }
        }
    }
    assert!(n > 1000);
}

// ---- What a run will do

#[test]
fn an_absent_display_skips_its_entry_and_is_named_as_the_reason() {
    let l = layout("Office", vec![entry(), Entry::new(APP, display(2))]);
    let p = plan(&l, &[]);
    assert_eq!((p.steps.len(), p.skipped.len()), (1, 1));
    assert_eq!(p.skipped[0].1, Skip::DisplayAway("Display 2".into()));
    assert_eq!(skipped_summary(&p.skipped).unwrap(), "1 display not connected");
    let p = Plan::new(&l, &[], &[], 0., &HashSet::new());
    assert!(p.steps.is_empty());
    assert_eq!(skipped_summary(&p.skipped).unwrap(), "2 displays not connected");
    assert_eq!(skipped_summary(&[(Uuid::new_v4(), Skip::NoRoom)]).unwrap(), "1 entry skipped");
    assert_eq!(skipped_summary(&[]), None);
    let mut l = layout("Office", vec![entry()]);
    l.entries[0].display.uuid = "uuid-1".into();
    assert_eq!(plan(&l, &[]).steps.len(), 1);
}
fn halves() -> WindowLayout {
    layout("Halves", vec![part(0.5, 1., Position::TopLeft, 0., 0.), part(0.5, 1., Position::TopRight, 0., 0.)])
}
fn sources(p: &Plan) -> Vec<Source> {
    p.steps.iter().map(|s| s.source).collect()
}
#[test]
fn each_entry_takes_the_nearest_window_and_the_rest_are_opened_once() {
    let (left, right) = (found(1, r(0., 0., 720., 900.)), found(2, r(720., 0., 720., 900.)));
    let p = plan(&halves(), &[left.clone(), right.clone()]);
    assert_eq!(sources(&p), [Source::Existing(1), Source::Existing(2)]);
    let l = halves();
    assert_eq!(plan(&l, &[left.clone(), right.clone()]), plan(&l, &[right, left.clone()]));
    let p = plan(&l, &[]);
    assert_eq!((p.opens().count(), &p.skipped[0].1), (1, &Skip::Duplicate));
    assert_eq!(sources(&plan(&l, std::slice::from_ref(&left))), [Source::Existing(1), Source::Launch]);
    let with = |a: &str| Entry { argument: Some(a.into()), ..entry() };
    let p = plan(&layout("", vec![with("~/Documents"), with("~/Downloads"), with("~/Documents")]), &[left]);
    assert_eq!((p.opens().count(), p.skipped.len()), (2, 1));
}
#[test]
fn an_app_out_of_reach_is_neither_opened_nor_brought_forward() {
    let blocked = Entry { argument: Some("https://example.org/".into()), ..Entry::new("blocked", display(1)) };
    let slow = Entry::new("slow", display(1));
    let mut l = layout("", vec![blocked.clone(), slow.clone(), entry()]);
    l.frontmost = Some(blocked.id);
    let p = Plan::new(&l, &on_main(), &[found(1, MAIN.visible)], 0., &["blocked".to_owned(), "slow".into()].into());
    assert_eq!((p.opens().count(), sources(&p), p.frontmost), (0, vec![Source::Existing(1)], None));
    assert_eq!(p.skipped.iter().map(|s| s.0).collect::<Vec<_>>(), [blocked.id, slow.id]);
}
#[test]
fn the_gap_counts_only_where_the_layout_wants_it() {
    let mut l = layout("", vec![entry()]);
    let run = |l: &WindowLayout| Plan::new(l, &on_main(), &[], 16., &HashSet::new()).steps.remove(0);
    assert_eq!(run(&l).frame, MAIN.visible);
    l.uses_preferred_gap = true;
    assert_eq!((run(&l).screen, run(&l).area), (1, area(&MAIN, 16.)));
}
#[test]
fn only_an_entry_that_was_placed_comes_to_the_front() {
    let all = [entry(), Entry::new("other", display(2)), entry()];
    let front = |mark| {
        let l = WindowLayout { frontmost: mark, ..layout("", all.to_vec()) };
        plan(&l, &[]).frontmost
    };
    assert_eq!(front(Some(all[0].id)), Some(all[0].id));
    for mark in [None, Some(all[1].id), Some(all[2].id), Some(Uuid::new_v4())] {
        assert_eq!(front(mark), None);
    }
}

// ---- The library

#[test]
fn the_library_adds_changes_copies_and_removes() {
    let mut d = Defaults::default();
    let mut s = LayoutStore::load(&mut d);
    let mut office = s.add(&mut d, &layout("Office", vec![entry()])).unwrap();
    assert_eq!(s.get(WindowLayout::id_of(&office.entry_id()).unwrap()), Some(&office));
    office.name = "Desk".into();
    office.entries.push(Entry::new("other", display(1)));
    office.frontmost = Some(office.entries[1].id);
    s.update(&mut d, &office).unwrap();
    let copy = s.duplicate(&mut d, office.id).unwrap().unwrap();
    assert_eq!((&*copy.name, copy.frontmost), ("Desk Copy", Some(copy.entries[1].id)));
    assert!(copy.id != office.id && copy.entries[0].id != office.entries[0].id);
    assert_eq!(s.duplicate(&mut d, office.id).unwrap().unwrap().name, "Desk Copy 2");
    assert_eq!(LayoutStore::load(&mut d), s);
    assert_eq!(s.remove(&mut d, copy.id).unwrap().id, copy.id);
    assert_eq!((s.all().len(), s.remove(&mut d, copy.id)), (2, None));
    s.update(&mut d, &copy).unwrap();
    assert_eq!(s.all().len(), 2, "a deleted one does not come back");
    let revision = d.revision;
    s.update(&mut d, &office).unwrap();
    assert_eq!(d.revision, revision, "nothing changed, nothing is written");
}
#[test]
fn what_cannot_be_shown_or_run_is_refused() {
    let mut d = Defaults::default();
    let mut s = LayoutStore::load(&mut d);
    for (name, e) in [("", LayoutError::EmptyName), ("   ", LayoutError::EmptyName), ("Bad\0Name", LayoutError::InvalidCharacter)] {
        assert_eq!(s.add(&mut d, &layout(name, vec![entry()])), Err(e));
    }
    assert_eq!(s.add(&mut d, &layout("Empty", vec![])), Err(LayoutError::NoEntries));
    s.add(&mut d, &layout("Office", vec![entry()])).unwrap();
    assert_eq!(s.add(&mut d, &layout("OFFICE", vec![entry()])), Err(LayoutError::DuplicateName));
}
#[test]
fn a_hostile_import_keeps_what_is_sound() {
    let mut d = Defaults::default();
    let mut s = LayoutStore::load(&mut d);
    let office = layout("Office", vec![entry()]);
    let nameless = Entry { app: "  ".into(), ..entry() };
    let mut clamped = layout("Clamped", vec![part(9., -3., Position::Center, f64::NAN, 1e12), nameless.clone()]);
    clamped.frontmost = Some(nameless.id);
    let second = WindowLayout { id: office.id, ..layout("Second", vec![entry()]) };
    let all = [office, second, layout("office", vec![entry()]), layout("  ", vec![entry()]), layout("Empty", vec![]), clamped];
    assert_eq!(s.replace(&mut d, &all), 2);
    assert_eq!(s.all().iter().map(|l| &*l.name).collect::<Vec<_>>(), ["Clamped", "Office"]);
    let c = &s.all()[0];
    let e = &c.entries[0];
    assert_eq!((c.entries.len(), c.frontmost), (1, None));
    assert_eq!((e.width, e.height, e.offset.x, e.offset.y), (1., 0., 0., OFFSET_LIMIT));
}
