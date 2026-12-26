//! Sizes of the user's own, after the original's WindowLayoutTests+CustomSizes and the size library's tests.
use ajar_core::launcher::WindowCommand as C;
use ajar_core::settings::Defaults;
use ajar_core::window_management::placement::*;
use ajar_core::window_management::sizes::{Unit::*, *};
use ajar_core::window_management::Rect;

const fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
}
const MAIN: Screen = Screen { id: 1, frame: r(0., 0., 1440., 900.), visible: r(0., 0., 1440., 900.), scale: 1.0 };
const RIGHT: Screen = Screen { id: 2, frame: r(1440., -300., 2560., 1440.), visible: r(1440., -275., 2560., 1415.), scale: 1.0 };
const LEFT: Screen = Screen { id: 3, frame: r(-1920., -100., 1920., 1080.), visible: r(-1920., -75., 1920., 1055.), scale: 1.0 };

fn size(name: &str, width: (f64, Unit), height: (f64, Unit), anchor: Position, offset: (i64, i64)) -> CustomWindowSize {
    let d = |(v, u)| Dimension::new(v, u);
    CustomWindowSize { width: d(width), height: d(height), anchor, offset: Offset::new(offset.0, offset.1), ..CustomWindowSize::new(name) }
}
fn wide(name: &str) -> CustomWindowSize {
    size(name, (1200., Points), (800., Points), Position::Center, (0, 0))
}

#[test]
fn a_size_has_its_own_id_and_summary() {
    let s = wide("Wide");
    assert_eq!(CustomWindowSize::id_of(&s.entry_id()), Some(s.id));
    assert_eq!(CustomWindowSize::id_of(&format!("window-layout:{}", s.id)), None);
    for (s, text) in [
        (CustomWindowSize { height: Dimension::new(60., Percent), ..s.clone() }, "1200 pt × 60% · Center"),
        (CustomWindowSize { width: Dimension::new(33.3333, Percent), ..s.clone() }, "33.3333% × 800 pt · Center"),
        (CustomWindowSize { offset: Offset::new(20, -10), ..s.clone() }, "1200 pt × 800 pt · Center · Offset 20, -10 pt"),
    ] {
        assert_eq!(s.summary(), text);
    }
}
#[test]
fn a_size_is_read_back_even_from_before_offsets() {
    let s = CustomWindowSize { offset: Offset::new(12, -34), ..wide("Wide") };
    let mut stored = serde_json::to_value(&s).unwrap();
    assert_eq!(serde_json::from_value::<CustomWindowSize>(stored.clone()).unwrap(), s);
    stored.as_object_mut().unwrap().remove("offset");
    assert_eq!(serde_json::from_value::<CustomWindowSize>(stored).unwrap().offset, Offset::default());
}
#[test]
fn only_percentages_take_decimals() {
    for text in ["33.3333", "33,3333"] {
        assert_eq!((Percent.parse(text), Points.parse(text)), (Some(33.3333), None));
    }
    for text in ["33.3.3", "33,3.3", "NaN", "inf", "1e2", "33%", ""] {
        assert_eq!(Percent.parse(text), None, "{text}");
    }
}
#[test]
fn a_dimension_keeps_to_its_range_and_its_box() {
    for (v, u, expected) in [(0., Percent, 1.), (250., Percent, 100.), (99_999., Points, 16_000.), (-5., Points, 1.), (500.5, Points, 501.), (100.1, Percent, 100.), (0.9, Percent, 1.)] {
        assert_eq!(Dimension::new(v, u).value, expected);
    }
    for (v, u, room, expected) in [(1200., Points, 1000., 1000.), (1., Percent, 50., 1.), (25., Percent, 1440., 360.)] {
        assert_eq!(Dimension::new(v, u).length(room, 1.0), expected);
    }
    for (v, u, to, room, expected) in [
        (50., Percent, Points, 1440., 720.),
        (720., Points, Percent, 1440., 50.),
        (480., Points, Percent, 1440., 33.3333),
        (33.3333, Percent, Points, 1440., 480.),
        (3000., Points, Percent, 1440., 100.),
        (40., Percent, Percent, 1440., 40.),
        (40., Percent, Points, 0., 40.),
    ] {
        assert_eq!(Dimension::new(v, u).converted(to, room), Dimension::new(expected, to));
    }
}
#[test]
fn a_third_of_ones_own_matches_the_built_in_one() {
    for s in [MAIN, RIGHT, LEFT] {
        for (at, c) in [(Position::Left, C::FirstThird), (Position::Center, C::CenterThird), (Position::Right, C::LastThird)] {
            let third = placement(&Input::new(c, s.visible, &[s])).unwrap().frame;
            assert_eq!(size("", (33.3333, Percent), (100., Percent), at, (0, 0)).frame(&s, 0.), Some(third));
        }
    }
}
#[test]
fn a_size_comes_to_its_exact_frame() {
    let half = (50., Percent);
    let (w, h) = ((1200., Points), (800., Points));
    for (s, on, gap, frame) in [
        (wide(""), MAIN, 0., r(120., 50., 1200., 800.)),
        (size("", half, half, Position::TopLeft, (0, 0)), MAIN, 0., r(0., 0., 720., 450.)),
        (size("", (5000., Points), (5000., Points), Position::Center, (0, 0)), MAIN, 0., MAIN.visible),
        (size("", half, half, Position::BottomRight, (0, 0)), MAIN, 10., r(720., 450., 710., 440.)),
        (size("", (1000., Points), (500., Points), Position::Right, (0, 0)), RIGHT, 0., r(3000., 183., 1000., 500.)),
        (size("", w, h, Position::Left, (0, 0)), LEFT, 0., r(-1920., 53., 1200., 800.)),
        (size("", w, h, Position::Center, (30, -20)), MAIN, 0., r(150., 30., 1200., 800.)),
        (size("", w, h, Position::TopLeft, (-50, 4000)), MAIN, 0., r(0., 100., 1200., 800.)),
        // At 200% a point is two pixels.
        (size("", (400., Points), (300., Points), Position::TopLeft, (10, 20)), Screen { scale: 2.0, ..MAIN }, 5., r(30., 50., 800., 600.)),
    ] {
        assert_eq!(s.frame(&on, gap), Some(frame));
    }
    assert_eq!(wide("").frame(&Screen { visible: r(0., 0., 0., 900.), ..MAIN }, 0.), None);
    for at in Position::ALL {
        assert_eq!(Position::of(at.anchor()), at);
        for gap in [0., 8., f64::NAN, 1e6] {
            let f = CustomWindowSize { anchor: at, ..wide("") }.frame(&MAIN, gap).unwrap();
            assert!(MAIN.visible.contains(&f) && f.width >= 1. && f.height >= 1.);
        }
    }
}
#[test]
fn a_size_stays_on_the_windows_own_display() {
    let window = r(2000., 100., 400., 300.);
    let s = CustomWindowSize { anchor: Position::TopRight, ..wide("") };
    let p = s.placement(&window, &[MAIN, RIGHT], 0.).unwrap();
    assert_eq!((p.screen, p.resizes, p.anchor, p.tile), (2, true, Position::TopRight.anchor(), None));
    assert_eq!(p.frame, r(2800., -275., 1200., 800.));
    assert!(s.placement(&window, &[], 0.).is_none());
}

#[test]
fn the_library_keeps_names_apart_and_in_order() {
    let mut d = Defaults::default();
    let mut store = SizeStore::load(&mut d);
    let mut first = store.save(&mut d, &wide("  Wide  ")).unwrap();
    assert_eq!((first.name.as_str(), store.get(first.id)), ("Wide", Some(&first)));
    for (name, e) in [("wide", SizeError::DuplicateName), ("   ", SizeError::EmptyName), ("Bad\0Name", SizeError::InvalidCharacter)] {
        assert_eq!(store.save(&mut d, &wide(name)), Err(e));
    }
    first.name = "Narrow".into();
    first.width = Dimension::new(40., Percent);
    store.save(&mut d, &first).unwrap();
    store.save(&mut d, &first).unwrap();
    assert_eq!(store.all(), [first.clone()]);
    let alpha = store.save(&mut d, &wide("Alpha")).unwrap();
    assert_eq!(store.all(), [alpha, first.clone()]);
    assert_eq!(SizeStore::load(&mut d), store);
    assert_eq!(store.remove(&mut d, first.id), Some(first.clone()));
    assert_eq!(store.remove(&mut d, first.id), None);
}
#[test]
fn an_import_drops_what_is_broken_and_mends_the_rest() {
    let mut d = Defaults::default();
    let mut store = SizeStore::load(&mut d);
    let mut odd = wide("Imported");
    odd.width.value = 0.;
    odd.height = Dimension { value: 400., unit: Percent };
    odd.offset.x = -99_999;
    let twin = CustomWindowSize { id: odd.id, ..CustomWindowSize::new("Twin") };
    assert_eq!(store.replace(&mut d, &[odd, twin, wide(""), wide("imported")]), 1);
    let s = &store.all()[0];
    assert_eq!((s.width.value, s.height.value, s.offset.x), (1., 100., -4000));
}
