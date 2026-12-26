//! The window commands' frames and memory, after the original's WindowCommandTests.
use ajar_core::launcher::WindowCommand as C;
use ajar_core::window_management::memory::*;
use ajar_core::window_management::placement::*;
use ajar_core::window_management::{Rect, WindowCycle as Cycle};
use std::collections::HashSet;

const fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
}
const fn seen_as(id: i64, frame: Rect, visible: Rect) -> Screen {
    Screen { id, frame, visible, scale: 1.0 }
}
const fn screen(id: i64, frame: Rect) -> Screen {
    seen_as(id, frame, frame)
}
const MAIN: Screen = screen(1, r(0., 0., 1440., 900.));
const LARGE: Screen = screen(2, r(1440., 0., 2560., 1440.));
const TWIN: Screen = screen(2, r(1440., 0., 1440., 900.));
const PORTRAIT: Screen = screen(8, r(0., 0., 900., 1440.));
/// Out of order on purpose.
const MIXED: [Screen; 2] = [LARGE, MAIN];
const TWINS: [Screen; 2] = [TWIN, MAIN];
const WINDOW: Rect = r(100., 100., 600., 400.);
const MIDDLE: Rect = r(300., 300., 600., 400.);
const HALF: Rect = r(0., 0., 720., 900.);
const FULL: Rect = MAIN.frame;

fn put(command: C, window: Rect, screens: &[Screen], change: impl FnOnce(&mut Input)) -> Option<Rect> {
    let mut input = Input::new(command, window, screens);
    change(&mut input);
    placement(&input).map(|p| p.frame)
}
fn frame(command: C) -> Rect {
    on(command, MAIN)
}
fn on(command: C, s: Screen) -> Rect {
    put(command, WINDOW, &[s], |_| {}).unwrap()
}
fn gapped(command: C, gap: f64) -> Rect {
    put(command, WINDOW, &[MAIN], |i| i.gap = gap).unwrap()
}
fn of(command: C, window: Rect) -> Rect {
    put(command, window, &[MAIN], |_| {}).unwrap()
}
fn step(command: C, step: i64, cycle: Cycle, screens: &[Screen]) -> Rect {
    put(command, WINDOW, screens, |i| (i.step, i.cycle) = (step, cycle)).unwrap()
}
fn union(all: &[Rect]) -> Rect {
    let least = |f: fn(&Rect) -> f64| all.iter().map(f).fold(f64::INFINITY, f64::min);
    let most = |f: fn(&Rect) -> f64| all.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let (x, y) = (least(|r| r.x), least(|r| r.y));
    r(x, y, most(Rect::right) - x, most(Rect::bottom) - y)
}
const QUARTERS: [C; 4] = [C::TopLeftQuarter, C::TopRightQuarter, C::BottomLeftQuarter, C::BottomRightQuarter];

// ---- Catalog

#[test]
fn the_catalog_holds_each_command_once() {
    assert_eq!(C::ALL.len(), 39);
    assert_eq!(C::ALL.iter().map(|c| c.name().to_lowercase()).collect::<HashSet<_>>().len(), 39);
    for c in C::ALL {
        assert_eq!(C::from_entry_id(&c.entry_id()), Some(*c));
        assert!(c.entry_id().starts_with("window-command:") && !c.name().is_empty());
    }
    assert!(C::from_entry_id("window-command:unknown").is_none() && C::from_entry_id("system-action:sleep").is_none());
}
#[test]
fn groups_come_in_order_and_lose_nothing() {
    use ajar_core::launcher::WindowGroup as G;
    let mut runs: Vec<(G, usize)> = vec![];
    for c in C::ALL {
        match runs.last_mut() {
            Some((g, n)) if *g == c.group() => *n += 1,
            _ => runs.push((c.group(), 1)),
        }
    }
    let expected = [(G::Halves, 4), (G::Quarters, 4), (G::Fourths, 2), (G::Thirds, 5), (G::Sizing, 11), (G::Moving, 10), (G::Fullscreen, 1), (G::Spaces, 2)];
    assert_eq!(runs, expected);
}
#[test]
fn only_nudges_and_edge_moves_leave_the_size_alone() {
    let edges = [C::MoveLeft, C::MoveRight, C::MoveUp, C::MoveDown, C::MoveToLeftEdge, C::MoveToRightEdge, C::MoveToTopEdge, C::MoveToBottomEdge];
    for c in C::ALL {
        let placed = placement(&Input { restore: Some(WINDOW), ..Input::new(*c, WINDOW, &MIXED) });
        if let Some(p) = placed {
            assert_eq!(p.resizes, !edges.contains(c), "{c:?}");
        } else {
            assert!(matches!(c, C::ToggleFullscreen | C::PreviousSpace | C::NextSpace), "{c:?}");
        }
    }
    assert!(is_tile(C::LeftHalf) && is_tile(C::CenterHalf) && !is_tile(C::Maximize) && !is_tile(C::MoveLeft));
}

// ---- Tiles

#[test]
fn a_tile_lands_on_its_exact_frame() {
    for (c, x, y, w, h) in [
        (C::LeftHalf, 0., 0., 720., 900.),
        (C::RightHalf, 720., 0., 720., 900.),
        (C::TopHalf, 0., 0., 1440., 450.),
        (C::BottomHalf, 0., 450., 1440., 450.),
        (C::TopLeftQuarter, 0., 0., 720., 450.),
        (C::TopRightQuarter, 720., 0., 720., 450.),
        (C::BottomLeftQuarter, 0., 450., 720., 450.),
        (C::BottomRightQuarter, 720., 450., 720., 450.),
        (C::FirstThreeFourths, 0., 0., 1080., 900.),
        (C::LastThreeFourths, 360., 0., 1080., 900.),
        (C::FirstThird, 0., 0., 480., 900.),
        (C::CenterThird, 480., 0., 480., 900.),
        (C::LastThird, 960., 0., 480., 900.),
        (C::FirstTwoThirds, 0., 0., 960., 900.),
        (C::LastTwoThirds, 480., 0., 960., 900.),
        (C::CenterHalf, 360., 0., 720., 900.),
        (C::CenterTwoThirds, 240., 0., 960., 900.),
    ] {
        assert_eq!(frame(c), r(x, y, w, h), "{c:?}");
    }
}
#[test]
fn tiles_cover_the_screen_without_overlapping() {
    let quarters = QUARTERS.map(frame);
    assert_eq!(union(&quarters), MAIN.visible);
    for (i, a) in quarters.iter().enumerate() {
        assert!(quarters[i + 1..].iter().all(|b| a.overlap(b).area() == 0.0));
    }
    let (first, last) = (frame(C::FirstThreeFourths), frame(C::LastThreeFourths));
    assert_eq!(union(&[first, last]), MAIN.visible);
    assert_eq!(first.overlap(&last), frame(C::CenterHalf));
    for (a, b) in [(C::FirstThird, C::LastTwoThirds), (C::FirstTwoThirds, C::LastThird)] {
        assert_eq!(union(&[frame(a), frame(b)]), MAIN.visible);
    }
}
#[test]
fn a_size_cycle_lands_on_the_thirds() {
    for (c, n, tile) in [
        (C::LeftHalf, 1, C::FirstThird),
        (C::LeftHalf, 2, C::FirstTwoThirds),
        (C::LeftHalf, 3, C::LeftHalf),
        (C::RightHalf, 1, C::LastThird),
        (C::RightHalf, 2, C::LastTwoThirds),
        (C::CenterHalf, 1, C::CenterThird),
        (C::CenterHalf, 2, C::CenterTwoThirds),
        (C::CenterHalf, 3, C::CenterHalf),
        (C::LeftHalf, -1, C::FirstTwoThirds),
    ] {
        assert_eq!(step(c, n, Cycle::Sizes, &[MAIN]), frame(tile), "{c:?} {n}");
    }
    for (c, n, y, h) in [(C::TopHalf, 1, 0., 300.), (C::TopHalf, 2, 0., 600.), (C::BottomHalf, 1, 600., 300.), (C::BottomHalf, 2, 300., 600.)] {
        assert_eq!(step(c, n, Cycle::Sizes, &[MAIN]), r(0., y, 1440., h));
    }
    let third = put(C::CenterHalf, WINDOW, &[MAIN], |i| (i.gap, i.step, i.cycle) = (10., 1, Cycle::Sizes));
    assert_eq!(third, Some(gapped(C::CenterThird, 10.)));
}
#[test]
fn a_step_is_ignored_where_nothing_cycles() {
    for n in 0..=5 {
        assert_eq!(step(C::FirstThird, n, Cycle::Sizes, &[MAIN]), frame(C::FirstThird));
        assert_eq!(step(C::Maximize, n, Cycle::Sizes, &[MAIN]), frame(C::Maximize));
        assert_eq!(step(C::LeftHalf, n, Cycle::Off, &[MAIN]), frame(C::LeftHalf));
    }
}
#[test]
fn odd_widths_share_exact_edges() {
    for width in [1441., 1000., 1367., 1366.] {
        let s = screen(9, r(0., 0., width, 901.));
        let [first, center, last] = [C::FirstThird, C::CenterThird, C::LastThird].map(|c| on(c, s));
        assert_eq!((first.right(), center.right()), (center.x, last.x));
        assert_eq!(union(&[first, center, last]), s.visible);
        let [left, right, top, bottom] = [C::LeftHalf, C::RightHalf, C::TopHalf, C::BottomHalf].map(|c| on(c, s));
        assert_eq!((left.right(), top.bottom()), (right.x, bottom.y));
        assert_eq!(union(&[left, right]), s.visible);
        assert!((left.width - right.width).abs() <= 1.0);
        let [a, b] = [C::FirstThreeFourths, C::LastThreeFourths].map(|c| on(c, s));
        assert!((a.width - b.width).abs() <= 1.0 && (a.width - width * 0.75).abs() <= 1.0);
        assert_eq!(union(&[a, b]), s.visible);
    }
}
#[test]
fn an_upright_display_stacks_its_thirds_and_fourths() {
    for (c, y, h) in [
        (C::FirstThird, 0., 480.),
        (C::CenterThird, 480., 480.),
        (C::LastThird, 960., 480.),
        (C::FirstTwoThirds, 0., 960.),
        (C::LastTwoThirds, 480., 960.),
        (C::CenterTwoThirds, 240., 960.),
        (C::CenterHalf, 360., 720.),
        (C::FirstThreeFourths, 0., 1080.),
        (C::LastThreeFourths, 360., 1080.),
    ] {
        assert_eq!(on(c, PORTRAIT), r(0., y, 900., h), "{c:?}");
    }
    let last = placement(&Input::new(C::LastThird, WINDOW, &[PORTRAIT])).unwrap();
    assert_eq!(last.anchor, Anchor::new(Align::Min, Align::Max));
    let rows = [C::FirstThird, C::CenterThird].map(|c| put(c, WINDOW, &[PORTRAIT], |i| i.gap = 10.).unwrap());
    assert_eq!(rows[0].bottom() + 10., rows[1].y);
    assert_eq!(on(C::LeftHalf, PORTRAIT), r(0., 0., 450., 1440.));
    for (n, tile) in [(1, C::CenterThird), (2, C::CenterTwoThirds)] {
        assert_eq!(step(C::CenterHalf, n, Cycle::Sizes, &[PORTRAIT]), on(tile, PORTRAIT));
    }
    assert_eq!(on(C::FirstThird, screen(9, r(0., 0., 1200., 1200.))), r(0., 0., 400., 1200.));
}
#[test]
fn a_taskbar_does_not_turn_a_display() {
    let side = seen_as(10, r(0., 0., 1240., 1200.), r(80., 25., 1160., 1175.));
    assert_eq!(on(C::FirstThird, side).height, 1175.);
    let below = seen_as(11, r(0., 0., 1200., 1240.), r(0., 25., 1200., 1145.));
    assert_eq!(on(C::FirstThird, below).width, 1200.);
}
#[test]
fn displays_off_the_origin_tile_from_their_own() {
    let high = screen(2, r(1920., -300., 2560., 1440.));
    let there = r(2000., 0., 400., 300.);
    assert_eq!(put(C::LeftHalf, there, &[high], |_| {}), Some(r(1920., -300., 1280., 1440.)));
    assert_eq!(put(C::TopHalf, there, &[high], |_| {}).unwrap().y, -300.);
    let low = screen(3, r(-1440., 200., 1440., 900.));
    let there = r(-1000., 300., 400., 300.);
    assert_eq!(put(C::RightHalf, there, &[low], |_| {}), Some(r(-720., 200., 720., 900.)));
    assert_eq!(put(C::Maximize, there, &[low], |_| {}), Some(low.visible));
    let reserved = seen_as(4, MAIN.frame, r(0., 25., 1440., 800.));
    assert_eq!(on(C::TopHalf, reserved), r(0., 25., 1440., 400.));
    assert_eq!(on(C::Maximize, reserved), reserved.visible);
}

// ---- Gaps

#[test]
fn an_outer_edge_takes_the_gap_and_an_inner_one_half() {
    for (c, gap, f) in [
        (C::LeftHalf, 10., r(10., 10., 705., 880.)),
        (C::RightHalf, 10., r(725., 10., 705., 880.)),
        (C::FirstThreeFourths, 10., r(10., 10., 1065., 880.)),
        (C::LastThreeFourths, 10., r(365., 10., 1065., 880.)),
        (C::Maximize, 12., r(12., 12., 1416., 876.)),
    ] {
        assert_eq!(gapped(c, gap), f);
    }
    for (a, b, gap) in [(C::LeftHalf, C::RightHalf, 10.), (C::FirstThird, C::CenterThird, 10.), (C::CenterThird, C::LastThird, 10.), (C::LeftHalf, C::RightHalf, 9.)] {
        assert_eq!(gapped(a, gap).right() + gap, gapped(b, gap).x);
    }
    assert_eq!(gapped(C::TopHalf, 10.).bottom() + 10., gapped(C::BottomHalf, 10.).y);
    let q = QUARTERS.map(|c| gapped(c, 10.));
    assert_eq!((q[0].right() + 10., q[0].bottom() + 10.), (q[1].x, q[2].y));
    assert!(q.iter().all(|q| r(10., 10., 1420., 880.).contains(q)));
}
#[test]
fn any_gap_leaves_a_tile() {
    for gap in [-5., 0., 10_000.] {
        let tile = gapped(C::LeftHalf, gap);
        assert!(!tile.is_empty() && MAIN.visible.contains(&tile));
    }
    for gap in [-5., f64::NAN, f64::INFINITY] {
        assert_eq!(gapped(C::LeftHalf, gap), frame(C::LeftHalf));
    }
    assert_eq!(gapped(C::LeftHalf, 10_000.), gapped(C::LeftHalf, 90.));
}

// ---- Sizing

#[test]
fn free_sizes_are_centred_and_stay_when_repeated() {
    assert_eq!(frame(C::Maximize), MAIN.visible);
    for (c, f) in [(C::AlmostMaximize, r(72., 45., 1296., 810.)), (C::ReasonableSize, r(288., 180., 864., 540.))] {
        assert_eq!(frame(c), f);
        assert_eq!(of(c, f), f);
    }
    assert_eq!(on(C::ReasonableSize, screen(7, r(0., 0., 1280., 800.))), r(256., 160., 768., 480.));
    let large = screen(8, r(0., 0., 3840., 2160.));
    let capped = on(C::ReasonableSize, large);
    assert_eq!((capped.width, capped.height), (1025., 900.));
    assert!((capped.mid_x() - 1920.).abs() <= 0.5 && (capped.mid_y() - 1080.).abs() <= 0.5);
    // The same display at 200% shows the same window, in twice the pixels.
    let sharp = Screen { scale: 2.0, ..large };
    assert_eq!((on(C::ReasonableSize, sharp).width, on(C::ReasonableSize, sharp).height), (2050., 1296.));
    assert_eq!(put(C::Maximize, WINDOW, &[sharp], |i| i.gap = 10.), Some(r(20., 20., 3800., 2120.)));
}
#[test]
fn maximizing_one_way_keeps_the_other_but_brings_strays_back() {
    let w = r(100., 200., 300., 400.);
    assert_eq!(of(C::MaximizeHeight, w), r(100., 0., 300., 900.));
    assert_eq!(of(C::MaximizeWidth, w), r(0., 200., 1440., 400.));
    let stray = r(-900., -900., 200., 150.);
    assert_eq!(of(C::MaximizeHeight, stray), r(0., 0., 200., 900.));
    assert_eq!(of(C::MaximizeWidth, stray), r(0., 0., 1440., 150.));
}
#[test]
fn center_keeps_the_size_unless_it_does_not_fit() {
    let centred = r(570., 250., 300., 400.);
    assert_eq!(of(C::Center, r(100., 200., 300., 400.)), centred);
    assert_eq!(of(C::Center, centred), centred);
    assert!(MAIN.visible.contains(&of(C::Center, r(-500., -500., 3000., 2000.))));
}
#[test]
fn growing_undoes_shrinking_exactly_and_both_come_to_rest() {
    let larger = of(C::MakeLarger, WINDOW);
    assert!(larger.width > WINDOW.width && larger.height > WINDOW.height);
    for c in [C::MakeLarger, C::MakeSmaller] {
        let f = of(c, WINDOW);
        assert_eq!((f.mid_x(), f.mid_y()), (WINDOW.mid_x(), WINDOW.mid_y()));
    }
    assert_eq!(of(C::MakeSmaller, larger), WINDOW);
    assert_eq!(of(C::MakeLarger, of(C::MakeSmaller, WINDOW)), WINDOW);
    let rest = |c, gap: f64| (0..41).fold(WINDOW, |w, _| put(c, w, &[MAIN], |i| i.gap = gap).unwrap());
    let small = rest(C::MakeSmaller, 0.);
    assert!(!small.is_empty() && of(C::MakeSmaller, small) == small);
    assert_eq!(rest(C::MakeLarger, 0.), MAIN.visible);
    assert_eq!(of(C::MakeLarger, MAIN.visible), MAIN.visible);
    assert_eq!(rest(C::MakeLarger, 12.), gapped(C::Maximize, 12.));
}

// ---- Nudges and edges

#[test]
fn a_nudge_moves_by_a_twentieth_of_the_screen() {
    assert_eq!(of(C::MoveLeft, MIDDLE), r(228., 300., 600., 400.));
    assert_eq!(of(C::MoveUp, MIDDLE), r(300., 255., 600., 400.));
    for (a, b) in [(C::MoveLeft, C::MoveRight), (C::MoveUp, C::MoveDown)] {
        assert_eq!(of(b, of(a, MIDDLE)), MIDDLE);
    }
    let slid = (0..30).fold(MIDDLE, |w, _| of(C::MoveLeft, w));
    assert_eq!(slid, r(0., 300., 600., 400.));
    assert_eq!(of(C::MoveLeft, slid), slid);
    assert_eq!(of(C::MoveLeft, r(100., 100., 2000., 400.)), r(0., 100., 2000., 400.));
}
#[test]
fn an_edge_move_keeps_the_size_and_the_other_axis() {
    for (c, gap, x, y) in [
        (C::MoveToLeftEdge, 0., 0., 300.),
        (C::MoveToRightEdge, 0., 840., 300.),
        (C::MoveToTopEdge, 0., 300., 0.),
        (C::MoveToBottomEdge, 0., 300., 500.),
        (C::MoveToLeftEdge, 12., 12., 300.),
        (C::MoveToRightEdge, 12., 828., 300.),
        (C::MoveToTopEdge, 12., 300., 12.),
        (C::MoveToBottomEdge, 12., 300., 488.),
    ] {
        assert_eq!(put(c, MIDDLE, &[MAIN], |i| i.gap = gap), Some(r(x, y, 600., 400.)));
    }
    assert_eq!(of(C::MoveToLeftEdge, r(300., -500., 600., 400.)), r(0., 0., 600., 400.));
    assert_eq!(of(C::MoveToRightEdge, r(100., 100., 2000., 400.)), r(0., 100., 2000., 400.));
    assert_eq!(put(C::MoveToRightEdge, Rect::default(), &[MAIN], |_| {}), None);
    let there = r(2000., 300., 600., 400.);
    let left = placement(&Input::new(C::MoveToLeftEdge, there, &[MAIN, LARGE])).unwrap();
    assert_eq!((left.screen, left.frame), (2, r(1440., 300., 600., 400.)));
    assert_eq!(put(C::MoveToRightEdge, there, &[MAIN, LARGE], |_| {}), Some(r(3400., 300., 600., 400.)));
}
#[test]
fn restore_goes_back_and_recovers_what_was_lost() {
    assert_eq!(put(C::Restore, WINDOW, &[MAIN], |_| {}), None);
    let back = |f| put(C::Restore, WINDOW, &[MAIN], |i| i.restore = Some(f)).unwrap();
    assert_eq!(back(r(123., 234., 456., 321.)), r(123., 234., 456., 321.));
    assert_eq!(back(r(9000., 9000., 400., 300.)), r(520., 300., 400., 300.));
}

// ---- Displays

fn moved(c: C, window: Rect, wraps: bool, keeps: bool, last: Option<C>) -> Option<Rect> {
    put(c, window, &MIXED, |i| (i.gap, i.wraps_displays, i.keeps_proportions, i.last_tile) = (16., wraps, keeps, last))
}
#[test]
fn a_window_moves_to_the_next_display_in_proportion_and_comes_back() {
    for c in [C::NextDisplay, C::PreviousDisplay] {
        assert_eq!(put(c, WINDOW, &[MAIN], |_| {}), None);
    }
    assert_eq!(ordered(&MIXED).iter().map(|s| s.id).collect::<Vec<_>>(), [1, 2]);
    let large = r(1440., 0., 1280., 1440.);
    assert_eq!(put(C::NextDisplay, HALF, &MIXED, |_| {}), Some(large));
    assert_eq!(put(C::PreviousDisplay, large, &MIXED, |_| {}), Some(HALF));
    for (c, w, id) in [(C::PreviousDisplay, HALF, 2), (C::NextDisplay, large, 1)] {
        assert_eq!(placement(&Input::new(c, w, &MIXED)).unwrap().screen, id);
    }
    let gap = |i: &mut Input| i.gap = 16.;
    let (small, big) = (gapped(C::Maximize, 16.), put(C::Maximize, WINDOW, &[LARGE], gap).unwrap());
    assert_eq!(put(C::NextDisplay, small, &MIXED, gap), Some(big));
    assert_eq!(put(C::PreviousDisplay, big, &MIXED, gap), Some(small));
}
const QUARTER: Rect = r(368., 233., 704., 434.);
const QUARTER_ON_LARGE: Rect = r(2088., 368., 1264., 704.);
#[test]
fn a_part_of_the_canvas_stays_that_part() {
    assert_eq!(moved(C::NextDisplay, QUARTER, true, true, None), Some(QUARTER_ON_LARGE));
    assert_eq!(moved(C::PreviousDisplay, QUARTER_ON_LARGE, true, true, None), Some(QUARTER));
    assert_eq!(moved(C::NextDisplay, QUARTER_ON_LARGE, false, true, None), None);
    assert_eq!(moved(C::PreviousDisplay, QUARTER, false, true, None), None);
    assert_eq!(moved(C::NextDisplay, QUARTER, false, true, None), Some(QUARTER_ON_LARGE));
}
#[test]
fn without_proportions_the_size_stays() {
    assert_eq!(moved(C::NextDisplay, QUARTER, true, false, None), Some(r(1808., 233., 704., 434.)));
    let big = r(1456., 16., 2000., 1200.);
    assert_eq!(moved(C::PreviousDisplay, big, true, false, None), Some(FULL));
    let half = gapped(C::LeftHalf, 16.);
    let there = moved(C::NextDisplay, half, true, false, Some(C::LeftHalf)).unwrap();
    assert_eq!((there.width, there.height), (half.width, half.height));
    // A display at 200% needs twice the pixels for what looks the same.
    let sharp = Screen { scale: 2.0, ..LARGE };
    let there = put(C::NextDisplay, WINDOW, &[MAIN, sharp], |i| i.keeps_proportions = false);
    assert_eq!(there, Some(r(1640., 200., 1200., 800.)));
}
#[test]
fn a_remembered_tile_is_that_tile_again() {
    for (tile, gap) in [(C::LeftHalf, 10.), (C::FirstThird, 0.)] {
        let there = put(C::NextDisplay, frame(tile), &MIXED, |i| (i.gap, i.last_tile) = (gap, Some(tile)));
        assert_eq!(there, put(tile, WINDOW, &[LARGE], |i| i.gap = gap));
    }
    let steps = [(C::LeftHalf, true), (C::NextDisplay, false), (C::NextDisplay, true)];
    assert_eq!(sequence(&steps, &MIXED)[2], r(0., 0., 405., 563.));
    let rotated = screen(2, r(1440., 0., 900., 1440.));
    let trip = sequence(&[(C::FirstThird, true), (C::NextDisplay, true), (C::PreviousDisplay, true)], &[MAIN, rotated]);
    assert_eq!(trip[1], r(1440., 0., 900., 480.));
    assert_eq!(trip[2], trip[0]);
}
#[test]
fn a_window_belongs_to_the_display_that_shows_most_of_it() {
    for (x, id) in [(1150., 1), (1300., 2)] {
        assert_eq!(screen_of(&r(x, 0., 500., 100.), &MIXED).unwrap().id, id);
    }
    assert!(screen_of(&r(-5000., -5000., 100., 100.), &MIXED).is_some());
}

// ---- The walk over the displays

fn walk(c: C, n: i64) -> Rect {
    step(c, n, Cycle::Displays, &TWINS)
}
#[test]
fn a_cycle_has_its_length() {
    for (c, cycle, n) in [
        (C::LeftHalf, Cycle::Off, 1),
        (C::LeftHalf, Cycle::Sizes, 3),
        (C::LeftHalf, Cycle::Displays, 4),
        (C::Maximize, Cycle::Displays, 1),
        (C::CenterHalf, Cycle::Sizes, 3),
        (C::CenterHalf, Cycle::Displays, 1),
    ] {
        assert_eq!(cycle_length(c, &TWINS, cycle), n);
    }
    assert_eq!(cycle_length(C::LeftHalf, &[MAIN], Cycle::Displays), 1);
    let halves = [C::LeftHalf, C::RightHalf, C::TopHalf, C::BottomHalf, C::CenterHalf];
    for c in C::ALL.iter().filter(|c| !halves.contains(c)) {
        assert!(Cycle::ALL.iter().all(|cycle| cycle_length(*c, &TWINS, *cycle) == 1));
    }
}
#[test]
fn a_half_walks_the_strip_and_wraps() {
    use C::{LeftHalf as L, RightHalf as R};
    for (c, slots) in [(L, [(L, MAIN), (R, TWIN), (L, TWIN), (R, MAIN)]), (R, [(R, MAIN), (L, TWIN), (R, TWIN), (L, MAIN)])] {
        let expected = slots.map(|(tile, s)| on(tile, s));
        for (n, slot) in expected.iter().enumerate() {
            assert_eq!(walk(c, n as i64), *slot, "{c:?} {n}");
        }
        assert_eq!((walk(c, 4), walk(c, -1)), (expected[0], expected[3]));
    }
    for (c, tile) in [(C::TopHalf, C::BottomHalf), (C::BottomHalf, C::TopHalf)] {
        assert_eq!(walk(c, 1), on(tile, TWIN));
    }
    for n in 0..4 {
        assert_eq!(walk(C::CenterHalf, n), frame(C::CenterHalf));
        assert_eq!(step(L, n, Cycle::Sizes, &TWINS), step(L, n, Cycle::Sizes, &[MAIN]));
    }
    let unplugged = put(L, WINDOW, &TWINS, |i| (i.step, i.cycle, i.origin_screen) = (1, Cycle::Displays, Some(99)));
    assert_eq!(unplugged, Some(on(R, TWIN)));
    let narrow = screen(3, r(1440., 0., 200., 900.));
    let there = put(L, WINDOW, &[MAIN, narrow], |i| (i.gap, i.step, i.cycle) = (100., 2, Cycle::Displays));
    assert_eq!(there, put(L, WINDOW, &[narrow], |i| i.gap = 100.));
}
fn presses(c: C, count: usize, mut now: Rect) -> Vec<Placement> {
    let mut memory = WindowActionMemory::default();
    let mut landed = vec![];
    for _ in 0..count {
        let host = screen_of(&now, &TWINS).unwrap().id;
        let d = memory.decide(&1, Some(c), seen(now, host), cycle_length(c, &TWINS, Cycle::Displays), 0.);
        let input = Input { step: d.step as i64, cycle: Cycle::Displays, origin_screen: Some(d.origin_screen), ..Input::new(c, now, &TWINS) };
        let p = placement(&input).unwrap();
        memory.commit(1, Some(c), None, d, seen(p.frame, p.screen), 0.);
        now = p.frame;
        landed.push(p);
    }
    landed
}
#[test]
fn real_presses_visit_every_half_once() {
    let there = r(1540., 100., 600., 400.);
    let (l, rh) = (C::LeftHalf, C::RightHalf);
    let expected = [(l, TWIN), (rh, MAIN), (l, MAIN), (rh, TWIN), (l, TWIN)].map(|(t, s)| on(t, s));
    assert_eq!(presses(l, 5, there).iter().map(|p| p.frame).collect::<Vec<_>>(), expected);
    for start in [WINDOW, there] {
        for c in [l, rh] {
            let lap = presses(c, 4, start);
            let distinct: HashSet<_> = lap.iter().map(|p| (p.frame.x as i64, p.screen)).collect();
            assert_eq!(distinct.len(), 4);
        }
    }
}
fn sequence(steps: &[(C, bool)], screens: &[Screen]) -> Vec<Rect> {
    let mut memory = WindowActionMemory::default();
    let mut now = WINDOW;
    let mut landed = vec![];
    for (c, keeps) in steps {
        let host = screen_of(&now, screens).unwrap().id;
        let d = memory.decide(&1, Some(*c), seen(now, host), 1, 0.);
        let p = placement(&Input { last_tile: d.last_tile, keeps_proportions: *keeps, ..Input::new(*c, now, screens) }).unwrap();
        memory.commit(1, Some(*c), p.tile, d, seen(p.frame, p.screen), 0.);
        now = p.frame;
        landed.push(now);
    }
    landed
}

// ---- Memory

type Memory = WindowActionMemory<i32>;
fn seen(frame: Rect, screen: i64) -> Seen {
    Seen { frame, screen, is_fullscreen: false }
}
fn full(frame: Rect, screen: i64) -> Seen {
    Seen { frame, screen, is_fullscreen: true }
}
fn decide(m: &Memory, c: C, s: Seen) -> Decision {
    m.decide(&1, Some(c), s, 3, 0.)
}
fn seeded(tile: Option<C>) -> Memory {
    let mut m = Memory::default();
    let d = decide(&m, C::LeftHalf, seen(WINDOW, 1));
    m.commit(1, Some(C::LeftHalf), tile, d, seen(HALF, 1), 0.);
    m
}
#[test]
fn a_first_press_starts_a_chain() {
    let d = decide(&Memory::default(), C::LeftHalf, seen(WINDOW, 1));
    assert_eq!((d.step, d.can_restore, d.restore, d.origin_screen), (0, false, WINDOW, 1));
    let other = seeded(None).decide(&99, Some(C::LeftHalf), seen(WINDOW, 1), 3, 0.);
    assert!(other.step == 0 && !other.can_restore);
}
#[test]
fn repeats_advance_and_keep_the_way_back() {
    let mut m = seeded(None);
    for n in [1, 2, 0, 1] {
        let d = decide(&m, C::LeftHalf, seen(HALF, 1));
        assert_eq!((d.step, d.restore, d.can_restore), (n, WINDOW, true));
        m.commit(1, Some(C::LeftHalf), None, d, seen(HALF, 1), 0.);
    }
    let other = decide(&seeded(None), C::RightHalf, seen(HALF, 1));
    assert_eq!((other.step, other.restore), (0, WINDOW));
    let elsewhere = decide(&seeded(None), C::LeftHalf, seen(HALF, 2));
    assert_eq!((elsewhere.step, elsewhere.origin_screen), (0, 2));
}
#[test]
fn a_chain_goes_on_where_it_landed() {
    let mut m = Memory::default();
    let d = m.decide(&1, Some(C::LeftHalf), seen(WINDOW, 1), 4, 0.);
    m.commit(1, Some(C::LeftHalf), None, d, seen(HALF, 2), 0.);
    let d = m.decide(&1, Some(C::LeftHalf), seen(HALF, 2), 4, 0.);
    assert_eq!((d.step, d.origin_screen), (1, 1));
}
#[test]
fn a_drag_starts_over_but_rounding_does_not() {
    let m = seeded(Some(C::LeftHalf));
    let dragged = r(400., 400., 500., 300.);
    let d = decide(&m, C::LeftHalf, seen(dragged, 1));
    assert_eq!((d.step, d.restore, d.last_tile), (0, dragged, None));
    let d = decide(&m, C::LeftHalf, seen(r(1., 0., 719., 900.), 1));
    assert_eq!((d.step, d.last_tile), (1, Some(C::LeftHalf)));
}
#[test]
fn nothing_advances_without_a_cycle_or_after_its_time() {
    for (c, landed) in [(C::LeftHalf, HALF), (C::Maximize, FULL)] {
        let mut m = Memory::default();
        let mut d = m.decide(&1, Some(c), seen(WINDOW, 1), 1, 0.);
        for _ in 0..5 {
            m.commit(1, Some(c), None, d, seen(landed, 1), 0.);
            d = m.decide(&1, Some(c), seen(landed, 1), 1, 0.);
            assert_eq!(d.step, 0);
        }
    }
    for (elapsed, n) in [(30., 1), (120., 0)] {
        let mut m = seeded(None);
        m.cycle_timeout = Some(60.);
        assert_eq!(m.decide(&1, Some(C::LeftHalf), seen(HALF, 1), 3, elapsed).step, n);
    }
}
fn after_a_run() -> (Memory, Rect) {
    let mut m = seeded(None);
    let mut now = HALF;
    for c in [C::Maximize, C::TopRightQuarter, C::CenterThird] {
        let d = decide(&m, c, seen(now, 1));
        now = frame(c);
        m.commit(1, Some(c), None, d, seen(now, 1), 0.);
    }
    (m, now)
}
#[test]
fn the_way_back_survives_a_run_of_commands() {
    let (mut m, now) = after_a_run();
    let d = decide(&m, C::Restore, seen(now, 1));
    assert_eq!((d.restore, d.can_restore), (WINDOW, true));
    m.commit(1, Some(C::Restore), None, d, seen(WINDOW, 1), 0.);
    assert_eq!(decide(&m, C::Restore, seen(WINDOW, 1)).restore, WINDOW);
    m.forget_cycle(&1, true);
    let record = m.record(&1).unwrap();
    assert_eq!((record.step, record.origin_screen, record.restore), (0, record.screen, WINDOW));
    let d = decide(&m, C::Restore, full(FULL, 1));
    assert_eq!((d.can_restore, d.restores_fullscreen, d.restore), (true, false, WINDOW));
}
#[test]
fn a_chain_that_began_fullscreen_goes_back_to_it() {
    let mut m = Memory::default();
    let d = decide(&m, C::LeftHalf, full(FULL, 1));
    assert!(d.step == 0 && d.restores_fullscreen);
    m.commit(1, Some(C::LeftHalf), None, d, seen(HALF, 1), 0.);
    let back = decide(&m, C::Restore, seen(HALF, 1));
    assert!(back.can_restore && back.restores_fullscreen);
    m.commit(1, Some(C::Restore), None, back, full(HALF, 1), 0.);
    let again = decide(&m, C::Restore, full(FULL, 1));
    assert!(again.can_restore && again.restores_fullscreen);

    let mut m = Memory::default();
    let d = decide(&m, C::NextDisplay, full(FULL, 1));
    m.commit(1, Some(C::NextDisplay), None, d, full(WINDOW, 2), 0.);
    assert!(decide(&m, C::Restore, full(LARGE.frame, 2)).restores_fullscreen);
    assert!(decide(&m, C::Restore, seen(WINDOW, 2)).restores_fullscreen);

    // Fullscreen that someone else switched on begins a chain of its own.
    let d = decide(&seeded(None), C::Restore, full(FULL, 1));
    assert_eq!((d.restores_fullscreen, d.last_tile, d.restore), (true, None, FULL));
}
#[test]
fn only_the_latest_windows_are_remembered() {
    let mut m = Memory::default();
    for key in 0..100 {
        let d = m.decide(&key, Some(C::LeftHalf), seen(WINDOW, 1), 3, 0.);
        m.commit(key, Some(C::LeftHalf), None, d, seen(HALF, 1), 0.);
    }
    assert!(m.len() == 64 && m.record(&99).is_some() && m.record(&36).is_some() && m.record(&0).is_none());
    m.forget_where(|k| k % 2 == 0);
    assert!(m.record(&99).is_some() && m.record(&98).is_none());
}

// ---- The sweep

#[test]
fn every_placement_is_sound_and_stays_when_repeated() {
    let displays: [&[Screen]; 4] = [
        &[MAIN],
        &[MAIN, seen_as(2, r(1440., -200., 2560., 1440.), r(1440., -175., 2560., 1390.))],
        &[seen_as(5, r(0., 0., 1024., 640.), r(0., 25., 1024., 590.)), seen_as(6, r(-3840., 0., 3840., 2160.), r(-3840., 25., 3840., 2060.))],
        &[MAIN, Screen { scale: 1.75, ..LARGE }],
    ];
    let windows = [WINDOW, Rect::default(), r(-900., -900., 200., 150.), r(200., 200., 5000., 4000.), r(1439., 899., 1., 1.)];
    let moves = [C::MakeLarger, C::MakeSmaller, C::MoveLeft, C::MoveRight, C::MoveUp, C::MoveDown, C::NextDisplay, C::PreviousDisplay];
    let mut placed = 0;
    for screens in displays {
        for c in C::ALL {
            for w in windows {
                for gap in [0., 1., 8., 25., 200.] {
                    for cycle in Cycle::ALL {
                        for step in [0, 1, 5, -3] {
                            let input = Input { gap, step, cycle, restore: Some(w), ..Input::new(*c, w, screens) };
                            let Some(p) = placement(&input) else { continue };
                            placed += 1;
                            let f = p.frame;
                            let host = screens.iter().find(|s| s.id == p.screen).unwrap().visible;
                            assert!([f.x, f.y, f.width, f.height].iter().all(|n| n.is_finite()), "{input:?}");
                            assert!(f.width >= 0. && f.height >= 0., "{input:?}");
                            let touches = f.x <= host.right() && f.right() >= host.x && f.y <= host.bottom() && f.bottom() >= host.y;
                            assert!(touches, "{input:?} {f:?}");
                            if step == 0 && !moves.contains(c) {
                                let again = placement(&Input { window: f, ..input.clone() });
                                assert!(again.is_none_or(|a| a.frame == f), "{input:?} {f:?}");
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(placed > 1000);
}
