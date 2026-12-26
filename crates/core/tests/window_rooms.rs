// Adapted from Rooms (MIT) by Sara Gordić: https://github.com/saragordic/rooms/blob/main/LICENSE
//! After the original's WindowRoomTests, with its Plan and Stores parts.
use ajar_core::settings::Defaults;
use ajar_core::window_management::layouts::{Display, LiveDisplay};
use ajar_core::window_management::placement::Screen;
use ajar_core::window_management::rooms::layout::{self, auto, distribute, filling_holes, fits, grid_frames, Area, Cell, RoomLayout, Size, PEEK, USABLE};
use ajar_core::window_management::rooms::plan::{self, *};
use ajar_core::window_management::rooms::*;
use ajar_core::window_management::Rect;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use RoomLayout::*;

const fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
}
const GAP: f64 = 16.;
const AREA: Rect = r(0., 37., 1728., 1080.);
const LAPTOP: Rect = r(0., 33., 1728., 1000.);
const MONITOR: Rect = r(0., 25., 2560., 1390.);
const TIDY: [RoomLayout; 3] = [Focus, Columns, Grid];
const TYPICAL: [Size; 4] = [(0., 0.), (360., 360.), (606., 454.), (600., 400.)];
const BIG: Size = (900., 600.);

fn screen(visible: Rect) -> Screen {
    Screen { id: 1, frame: visible, visible, scale: 1. }
}
fn area(visible: Rect) -> Area {
    with_gap(visible, GAP)
}
fn with_gap(visible: Rect, gap: f64) -> Area {
    Area::new(&screen(visible), gap)
}
fn frames(count: usize, kind: RoomLayout, on: Rect) -> Vec<Rect> {
    layout::frames(count, kind, &area(on), &[])
}
fn frames_of(minimums: &[Size], kind: RoomLayout, on: Rect) -> Vec<Rect> {
    layout::frames(minimums.len(), kind, &area(on), minimums)
}
fn is_apart(all: &[Rect]) -> bool {
    all.iter().enumerate().all(|(i, a)| all[i + 1..].iter().all(|b| a.overlap(b).area() == 0.))
}
fn is_inside(all: &[Rect], on: Rect) -> bool {
    all.iter().all(|f| area(on).canvas.inset(-1.).contains(f))
}

// ---- Tiling

#[test]
fn one_window_fills_the_canvas() {
    assert_eq!(frames(1, Auto, AREA), [area(AREA).canvas]);
}
#[test]
fn focus_gives_the_main_window_the_full_height_and_the_rest_one_column() {
    let room = area(AREA).canvas;
    let f = frames(3, Focus, AREA);
    assert_eq!((f.len(), f[0].x, f[0].height), (3, room.x, room.height));
    assert!(f[0].width > f[1].width, "the main one is the largest");
    assert_eq!(f[1].x, f[2].x);
    assert_eq!((f[2].y - f[1].bottom(), f[1].x - f[0].right()), (GAP, GAP));
    assert!(is_apart(&f) && is_inside(&f, AREA));
}
#[test]
fn a_tidy_layout_places_every_window_inside_without_overlap() {
    for kind in TIDY {
        for count in 1..=8 {
            let f = frames(count, kind, AREA);
            assert!(f.len() == count && is_apart(&f) && is_inside(&f, AREA), "{kind:?} {count}");
        }
    }
}
#[test]
fn a_grids_short_last_row_stretches() {
    let f = frames(3, Grid, AREA);
    assert!(f[2].width > f[0].width && f[2].x == f[0].x);
}
#[test]
fn no_layout_fits_or_places_zero_windows() {
    for kind in RoomLayout::ALL {
        assert!(!fits(0, kind, &area(AREA), &[]) && frames(0, kind, AREA).is_empty());
    }
}
#[test]
fn lengths_are_split_into_whole_points_by_weight_and_keep_their_minimums() {
    assert_eq!(distribute(1000., 16., &[0.; 3], &[1.; 3]).iter().sum::<f64>(), 968.);
    assert_eq!(distribute(1016., 16., &[0., 0.], &[0.6, 0.4]), [600., 400.]);
    assert_eq!(distribute(1000., 16., &[0., 600.], &[0.6, 0.4]), [384., 600.]);
}

// ---- Minimum sizes

#[test]
fn focus_widens_its_column_for_a_wide_app_and_the_main_window_gives_way() {
    let f = frames_of(&[(0., 0.), (0., 0.), BIG], Focus, AREA);
    assert!(f[2].width >= 900. && f[1].width >= 900.);
    assert_eq!(f[0].right() + GAP, f[1].x);
    assert!(is_apart(&f) && is_inside(&f, AREA));
}
#[test]
fn a_tall_app_gets_its_height_in_the_column() {
    let f = frames_of(&[(0., 0.), (0., 684.), (0., 0.)], Focus, AREA);
    assert!(f[1].height >= 684.);
    assert_eq!(f[2].y - f[1].bottom(), GAP);
}
#[test]
fn columns_share_what_a_wide_app_leaves() {
    let f = frames_of(&[(900., 0.), (0., 0.), (0., 0.)], Columns, AREA);
    assert!(f[0].width >= 900. && (f[1].width - f[2].width).abs() <= 1.);
}
#[test]
fn zero_minimums_change_nothing() {
    for kind in TIDY {
        assert_eq!(frames(5, kind, AREA), frames_of(&[(0., 0.); 5], kind, AREA));
    }
}
#[test]
fn tall_minimums_find_a_tidy_arrangement_on_a_laptop() {
    let f = frames_of(&TYPICAL.map(|m| (0., m.1)), Focus, LAPTOP);
    assert!(is_inside(&f, LAPTOP) && is_apart(&f));
}
#[test]
fn impossible_minimums_may_overlap_but_never_leave_the_screen() {
    let small = r(0., 0., 1000., 600.);
    for kind in TIDY {
        assert!(frames_of(&[(800., 500.); 4], kind, small).iter().all(|f| small.contains(f)), "{kind:?}");
    }
}
#[test]
fn known_widths_and_heights_both_fit_and_the_main_window_keeps_most_of_the_width() {
    let f = frames_of(&[(0., 0.), (360., 360.), (606., 454.), (0., 400.)], Focus, LAPTOP);
    assert!(is_inside(&f, LAPTOP) && is_apart(&f));
    assert!(f[0].width >= (area(LAPTOP).canvas.width - GAP) * 0.55);
}
#[test]
fn an_unknown_minimum_is_never_squeezed_to_nothing() {
    let minimums = [(360., 360.), (0., 0.), (970., 600.)];
    let mut checked = 0;
    for kind in TIDY.into_iter().filter(|k| fits(3, *k, &area(LAPTOP), &minimums)) {
        let f = frames_of(&minimums, kind, LAPTOP);
        assert!(f[1].width >= USABLE.0 - 1. && f[1].height >= USABLE.1 - 1., "{kind:?}");
        checked += 1;
    }
    assert!(checked > 0);
}
#[test]
fn every_window_of_a_fitting_tidy_layout_is_usable() {
    for count in 2..=8 {
        for kind in TIDY.into_iter().filter(|k| fits(count, *k, &area(LAPTOP), &[])) {
            assert!(frames(count, kind, LAPTOP).iter().all(|f| f.width >= USABLE.0 - 1. && f.height >= USABLE.1 - 1.), "{kind:?} {count}");
        }
    }
}

// ---- Auto and Stack

#[test]
fn auto_lays_out_like_the_kind_that_suits_the_display() {
    for (count, on, kind) in [(3, AREA, Focus), (4, AREA, Grid), (4, MONITOR, Focus), (6, MONITOR, Grid)] {
        assert_eq!(frames(count, Auto, on), frames(count, kind, on), "{count} {kind:?}");
    }
}
#[test]
fn auto_picks_the_kind_for_the_windows_and_the_display() {
    let cases: [(usize, Rect, &[Size], RoomLayout); 5] = [
        (4, LAPTOP, &TYPICAL, Grid),
        (4, MONITOR, &TYPICAL, Focus),
        (2, LAPTOP, &[], Focus),
        (3, LAPTOP, &[(600., 400.), (480., 721.), (360., 360.)], Columns),
        (3, LAPTOP, &[BIG, BIG, BIG], Stack),
    ];
    for (count, on, minimums, kind) in cases {
        assert_eq!(auto(count, &area(on), minimums), kind, "{count} {minimums:?}");
    }
}
#[test]
fn two_wide_apps_never_fit_side_by_side() {
    assert!(!fits(2, Columns, &area(LAPTOP), &[BIG, BIG]));
}
#[test]
fn a_stack_keeps_the_main_share_and_fans_the_rest_with_title_bars_showing() {
    let f = frames_of(&TYPICAL, Stack, LAPTOP);
    let side = &f[1..];
    assert!(is_inside(&f, LAPTOP));
    assert!(f[0].width >= (area(LAPTOP).canvas.width - GAP) * 0.6 - 1.);
    assert!(side.iter().all(|s| (s.width, s.height) == (side[0].width, side[0].height)));
    assert!(side[0].y > side[1].y && side[1].y > side[2].y, "the second window is lowest");
    assert_eq!(side[0].y - side[1].y, PEEK);
    assert!(side.iter().all(|s| s.height >= 454.), "minimum heights still hold");
}
/// The original's own sixty mixtures, from the same generator.
fn sample_minimums(count: usize) -> Vec<Vec<Size>> {
    let sizes = [BIG, (606., 454.), (600., 400.), (360., 360.), (0., 0.)];
    let one = |seed: usize| {
        let mut value = (seed * 7919 + count) as u64;
        let next = |_| {
            value = value.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            sizes[((value >> 33) % 5) as usize]
        };
        (0..count).map(next).collect()
    };
    (0..60).map(one).collect()
}
#[test]
fn a_fitting_layout_is_clean_and_auto_overlaps_only_when_it_stacks() {
    for on in [r(0., 33., 1728., 1084.), r(0., 25., 3360., 1385.)] {
        for count in 1..=6 {
            for m in sample_minimums(count) {
                for kind in TIDY.into_iter().filter(|k| fits(count, *k, &area(on), &m)) {
                    let f = frames_of(&m, kind, on);
                    assert!(is_apart(&f) && is_inside(&f, on), "{kind:?} {m:?}");
                }
                assert!(auto(count, &area(on), &m) == Stack || is_apart(&frames_of(&m, Auto, on)), "{m:?}");
            }
        }
    }
}

// ---- Gaps

#[test]
fn no_gap_reaches_the_edges_with_windows_touching() {
    let f = layout::frames(2, Columns, &with_gap(AREA, 0.), &[]);
    assert_eq!((f[0].x, f[1].right(), f[1].x), (AREA.x, AREA.right(), f[0].right()));
    assert_eq!((f[0].y, f[0].bottom()), (AREA.y, AREA.bottom()));
}
#[test]
fn the_edges_take_the_full_gap_and_neighbours_are_one_gap_apart() {
    let f = layout::frames(2, Columns, &with_gap(AREA, 24.), &[]);
    assert_eq!([f[0].x - AREA.x, AREA.right() - f[1].right(), f[1].x - f[0].right()], [24.; 3]);
}
#[test]
fn an_absurd_gap_is_capped_and_a_non_finite_one_is_none() {
    let of = |gap| layout::frames(2, Columns, &with_gap(AREA, gap), &[]);
    assert!(of(10_000.).iter().all(|f| f.width > 0. && AREA.contains(f)));
    assert_eq!(of(f64::NAN), of(0.));
}
#[test]
fn on_a_finer_display_gaps_and_the_least_sizes_grow_with_its_scale() {
    let fine = Area::new(&Screen { scale: 1.5, ..screen(LAPTOP) }, GAP);
    assert_eq!(fine.gap, 24.);
    assert!(fits(3, Columns, &area(LAPTOP), &[]) && fits(3, Columns, &fine, &[]));
    assert!(layout::frames(8, Grid, &fine, &[]).iter().all(|f| LAPTOP.contains(f)));
    let stack = layout::frames(3, Stack, &fine, &[]);
    assert_eq!(stack[1].y - stack[2].y, PEEK * 1.5);
}

// ---- The grid

const BY_HAND: [Cell; 5] =
    [Cell::new(0, 4, 0, 6), Cell::new(4, 4, 0, 6), Cell::new(8, 4, 0, 6), Cell::new(0, 8, 6, 6), Cell::new(8, 4, 6, 6)];
fn room_by_hand(v: Rect) -> Vec<Rect> {
    let (x, y, w, h) = (v.x, v.y, v.width, v.height);
    vec![
        r(x + 10., y + 12., w / 3. - 22., h / 2. - 20.),
        r(x + w / 3. + 4., y + 8., w / 3. - 14., h / 2. - 14.),
        r(x + 2. * w / 3. + 6., y + 14., w / 3. - 20., h / 2. - 22.),
        r(x + 12., y + h / 2. + 6., 2. * w / 3. - 24., h / 2. - 18.),
        r(x + 2. * w / 3. + 8., y + h / 2. + 10., w / 3. - 20., h / 2. - 22.),
    ]
}
fn reading(frames: &[Rect], on: Rect) -> Reading {
    read(frames, &area(on), 1., &[])
}
#[test]
fn a_room_made_by_hand_is_custom_and_snaps_to_its_cells() {
    let read = reading(&room_by_hand(MONITOR), MONITOR);
    assert_eq!(read.kind, Custom, "two thirds and a third under three thirds is no grid");
    assert_eq!(read.cells.unwrap(), BY_HAND);
}
#[test]
fn a_custom_layout_is_drawn_with_exact_gaps_and_spans() {
    let f = grid_frames(&BY_HAND, &area(MONITOR), &[]).unwrap();
    assert_eq!((f[1].x - f[0].right(), f[2].x - f[1].right()), (GAP, GAP));
    assert_eq!((f[4].x - f[3].right(), f[3].y - f[0].bottom()), (GAP, GAP));
    assert_eq!((f[3].x, f[3].right(), f[4].right()), (f[0].x, f[1].right(), f[2].right()));
}
#[test]
fn a_custom_layout_fits_another_display() {
    let f = grid_frames(&BY_HAND, &area(LAPTOP), &[]).unwrap();
    assert!(f.len() == 5 && f.iter().all(|f| LAPTOP.contains(f)));
}
const REGION: Rect = r(0., 0., 2366., 1331.);
#[test]
fn grid_columns_widen_for_apps_and_keep_one_gap() {
    let thirds = [Cell::new(0, 4, 0, 12), Cell::new(4, 4, 0, 12), Cell::new(8, 4, 0, 12)];
    let f = grid_frames(&thirds, &area(REGION), &[(400., 300.), BIG, (600., 400.)]).unwrap();
    assert!(f[1].width >= 900. && f[2].width >= 600. && f[0].width >= 400.);
    assert_eq!((f[1].x - f[0].right(), f[2].x - f[1].right()), (GAP, GAP));
    let two = [Cell::new(0, 8, 0, 6), Cell::new(8, 4, 0, 6)];
    assert_eq!(grid_frames(&two, &area(REGION), &[]), grid_frames(&two, &area(REGION), &[(0., 0.); 2]));
}
fn covered(cells: &[Cell]) -> i64 {
    cells.iter().map(|c| c.columns * c.rows).sum()
}
#[test]
fn holes_between_windows_and_at_the_edges_are_filled() {
    let holey = [Cell::new(7, 5, 0, 12), Cell::new(0, 7, 6, 6), Cell::new(0, 7, 0, 5)];
    let filled = filling_holes(&holey);
    assert_eq!((covered(&filled), filled[0]), (144, holey[0]));
    assert_eq!(covered(&filling_holes(&[Cell::new(1, 4, 1, 10), Cell::new(6, 5, 0, 11)])), 144);
}
#[test]
fn growing_never_crosses_a_diagonal_neighbour() {
    let f = filling_holes(&[Cell::new(1, 1, 1, 1), Cell::new(0, 1, 0, 1)]);
    let rects: Vec<Rect> = f.iter().map(|c| r(c.column as f64, c.row as f64, c.columns as f64, c.rows as f64)).collect();
    assert!(is_apart(&rects));
}
#[test]
fn a_malformed_cell_is_left_alone_and_draws_nothing() {
    for cell in [Cell::new(-1, 4, 0, 12), Cell::new(0, 0, 0, 0), Cell::new(i64::MAX, i64::MAX, 0, 1)] {
        assert_eq!(filling_holes(&[cell]), [cell]);
        assert_eq!(grid_frames(&[cell], &area(AREA), &[]), None);
    }
}
#[test]
fn a_frame_or_a_display_that_cannot_be_has_no_cells() {
    let endless = r(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY);
    for (f, on) in [(endless, AREA), (r(f64::NAN, 0., 100., 100.), AREA), (AREA, endless), (r(1e30, 0., 100., 100.), AREA)] {
        assert_eq!(layout::cells(&[f], &area(on)), None, "{f:?} {on:?}");
    }
}

// ---- Reading an arrangement

const LOOSE: [Rect; 3] = [r(100., 200., 700., 500.), r(900., 120., 1100., 1200.), r(300., 800., 500., 400.)];
#[test]
fn rough_columns_are_columns_in_order() {
    let nudged = |f: &Rect| r(f.x + 18., f.y - 5., f.width - 12., f.height - 8.);
    let rough: Vec<Rect> = frames(3, Columns, MONITOR).iter().map(nudged).collect();
    assert_eq!(reading(&rough, MONITOR), Reading { kind: Columns, order: vec![0, 1, 2], cells: None });
}
#[test]
fn whoever_has_the_big_spot_becomes_the_main_window() {
    let f = frames(3, Focus, MONITOR);
    let mut read = reading(&[f[1], f[2], f[0]], MONITOR);
    assert_eq!((read.kind, read.order[0]), (Focus, 2));
    read.order.sort();
    assert_eq!(read.order, [0, 1, 2]);
}
#[test]
fn windows_side_by_side_snap_to_the_grid() {
    let read = reading(&LOOSE, MONITOR);
    assert_eq!((read.kind, read.order, read.cells.map(|c| c.len())), (Custom, vec![0, 1, 2], Some(3)));
}
#[test]
fn a_stack_a_cascade_and_a_lone_window_are_told_apart() {
    assert_eq!(reading(&frames(4, Stack, MONITOR), MONITOR).kind, Stack);
    let cascade: Vec<Rect> = (0..3).map(|i| r(100. + 40. * i as f64, 100. + 40. * i as f64, 900., 700.)).collect();
    assert_eq!(reading(&cascade, MONITOR).kind, Saved);
    assert_eq!(reading(&[AREA], AREA).kind, Focus);
}

// ---- Learning a room

fn on(visible: Rect, uuid: &str) -> LiveDisplay {
    LiveDisplay { display: Display { uuid: uuid.into(), name: uuid.into() }, screen: screen(visible) }
}
fn live(window: isize, app: &str, title: &str) -> Open {
    let frame = r(100., 100., 800., 600.);
    Open { window, app: app.into(), app_name: app.into(), title: title.into(), frame, is_minimized: false }
}
fn member(app: &str, title: &str, window: Option<isize>) -> RoomWindow {
    RoomWindow { title: title.into(), window, ..RoomWindow::new(app) }
}
fn side_by_side() -> Vec<Open> {
    let f = frames(2, Columns, MONITOR);
    vec![Open { frame: f[1], ..live(1, "app.a", "A") }, Open { frame: f[0], ..live(2, "app.b", "B") }]
}
fn build() -> Room {
    Room::new("Build", vec![member("app.gone", "Closed", Some(99))])
}
fn learned(room: &Room, windows: &[Open], kept: &[RoomWindow], keeps_order: bool, spans_displays: bool) -> (Room, RoomLayout) {
    let on = on(MONITOR, "MONITOR");
    learn(room, &Learning { windows, kept, on: &on, spans_displays, gap: GAP, minimums: &HashMap::new(), keeps_order })
}
fn apps(room: &Room) -> Vec<&str> {
    room.windows.iter().map(|w| &*w.app).collect()
}
#[test]
fn remembering_reads_the_layout_for_this_display_and_keeps_closed_windows() {
    let (room, kind) = learned(&build(), &side_by_side(), &build().windows, false, false);
    assert_eq!((kind, apps(&room)), (Columns, vec!["app.b", "app.a", "app.gone"]));
    assert_eq!((room.layout_on(Some("monitor")), room.layout_on(Some("laptop"))), (Columns, Auto));
    let (again, _) = learned(&room, &side_by_side(), &build().windows, false, false);
    assert_eq!(again.windows.len(), 3, "no member is there twice");
}
#[test]
fn the_pickers_order_wins_and_replaces_the_set() {
    assert_eq!(apps(&learned(&build(), &side_by_side(), &[], true, false).0), ["app.a", "app.b"]);
}
#[test]
fn loose_windows_and_those_of_several_displays_are_left_to_auto() {
    let one = |i: isize| Open { frame: r(100. + 40. * i as f64, 100., 900., 700.), ..live(i, &format!("app.{i}"), "") };
    assert_eq!(learned(&build(), &[one(0), one(1)], &[], true, false).1, Auto);
    assert_eq!(learned(&build(), &side_by_side(), &[], false, true).1, Auto);
}
#[test]
fn a_custom_reading_keeps_each_cell_and_a_part_of_the_display_is_the_same_frame_again() {
    let windows: Vec<Open> = LOOSE.iter().zip(0..).map(|(f, i)| Open { frame: *f, ..live(i, &format!("app.{i}"), "") }).collect();
    let (room, _) = learned(&build(), &windows, &[], false, false);
    assert!(room.windows.iter().all(|w| w.cell.is_some()));
    assert_eq!(room.windows[0].frame(&MONITOR), LOOSE[0]);
}

// ---- Which window is which

fn assigned(windows: &[RoomWindow], open: &[Open], claimed: &[isize]) -> Vec<(usize, usize)> {
    assign(windows, open, &claimed.iter().copied().collect()).into_iter().collect()
}
#[test]
fn the_window_itself_wins_over_its_title() {
    let open = [live(7, "chrome", "Old title"), live(42, "chrome", "Other")];
    assert_eq!(assigned(&[member("chrome", "Old title", Some(42))], &open, &[]), [(0, 1)]);
}
#[test]
fn titles_find_the_windows_of_an_app_started_again() {
    let saved = [member("figma", "Design — Flows v3", Some(1)), member("figma", "Portfolio — Case studies", Some(2))];
    let open = [live(90, "figma", "Portfolio — Case studies"), live(91, "figma", "Design — Flows v4")];
    assert_eq!(assigned(&saved, &open, &[]), [(0, 1), (1, 0)]);
}
#[test]
fn no_window_is_used_twice_and_none_of_another_app() {
    let saved = ["A", "B", "C"].map(|t| member("chrome", t, None));
    let all = assigned(&saved, &[live(1, "chrome", "Z"), live(2, "chrome", "B")], &[]);
    assert!(all.len() == 2 && all.contains(&(1, 1)) && all[0].1 != all[1].1, "{all:?}");
    assert!(assigned(&[member("teams", "Chat", None)], &[live(1, "chrome", "Chat")], &[]).is_empty());
}
#[test]
fn a_free_window_comes_before_another_rooms_which_does_when_none_is_free() {
    let saved = [member("chrome", "Project A", Some(1))];
    let (claimed, free) = (live(20, "chrome", "Project B"), live(30, "chrome", "New Tab"));
    assert_eq!(assigned(&saved, &[claimed.clone(), free], &[20]), [(0, 1)]);
    assert_eq!(assigned(&saved, &[claimed], &[20]), [(0, 0)]);
}
#[test]
fn titles_are_alike_when_near_but_never_when_very_short() {
    for (a, b, alike) in [
        ("Report — draft 3", "Report — draft 4", true),
        ("Café Notes", "cafe notes", true),
        ("abc", "abc", false),
        ("Inbox", "Calendar", false),
    ] {
        assert_eq!(is_similar(a, b), alike, "{a} {b}");
    }
}

// ---- Coming back

#[test]
fn a_frame_on_a_display_that_is_gone_comes_home_and_one_in_sight_stays() {
    let here = r(0., 0., 1728., 1117.);
    assert!(here.contains(&brought_onto(r(500., -1200., 2000., 900.), &here)));
    let seen = r(100., 100., 800., 600.);
    assert_eq!(brought_onto(seen, &here), seen);
}

// ---- The plan

fn build_room() -> Room {
    let editor = member("editor", "main.swift", Some(1));
    Room::new("Build", vec![editor, member("browser", "Docs", Some(2)), member("gone", "", None)])
}
fn desktop() -> Vec<Open> {
    vec![
        live(2, "browser", "Docs"),
        live(3, "browser", "Mail"),
        live(1, "editor", "main.swift"),
        live(4, "chat", "Team"),
        Open { is_minimized: true, ..live(5, "browser", "Old") },
        live(6, "explorer", "Downloads"),
    ]
}
fn plan_on(room: &Room, uuid: &str, minimums: &[(&str, Size)], unavailable: &[&str]) -> Plan {
    let minimums = minimums.iter().map(|(a, s)| (a.to_string(), *s)).collect();
    let unavailable = unavailable.iter().map(|a| a.to_string()).collect();
    Plan::new(room, &desktop(), &on(AREA, uuid), GAP, &minimums, &HashSet::new(), &unavailable)
}
fn plan_of(room: &Room) -> Plan {
    plan_on(room, "display-a", &[], &[])
}
fn placed(p: &Plan) -> Vec<Rect> {
    p.placements.iter().map(|p| p.frame).collect()
}
#[test]
fn each_window_of_the_room_gets_its_own_in_the_rooms_order_and_layout() {
    let p = plan_of(&build_room());
    assert_eq!(p.placements.iter().map(|p| (p.index, p.window)).collect::<Vec<_>>(), [(0, 1), (1, 2)]);
    assert_eq!(placed(&p), frames(2, Auto, AREA));
}
#[test]
fn a_closed_window_is_missing_and_only_the_rooms_apps_stay() {
    // The original parks Finder's windows too, for the desktop is one of them. Explorer's can go like any other's.
    let p = plan_of(&build_room());
    assert!(p.can_hide_apps);
    assert_eq!((p.missing, p.parks), (vec![2], vec![3]));
    assert_eq!(p.keeps, ["editor", "browser", "gone"].map(String::from).into());
}
#[test]
fn a_member_that_cannot_be_read_still_lets_the_others_be_placed_but_nothing_goes_away() {
    let p = plan_on(&build_room(), "display-a", &[], &["gone"]);
    assert_eq!(p.placements.iter().map(|p| p.window).collect::<Vec<_>>(), [1, 2]);
    assert!(p.parks.is_empty() && !p.can_hide_apps);
}
#[test]
fn a_layout_chosen_for_this_display_applies_here_and_nowhere_else() {
    let mut columns = build_room();
    columns.layouts_by_display.insert("display-a".into(), Columns);
    assert_eq!(placed(&plan_of(&columns)), frames(2, Columns, AREA));
    assert_eq!(placed(&plan_on(&columns, "other", &[], &[])), placed(&plan_of(&build_room())));
}
#[test]
fn as_arranged_is_kept_and_becomes_auto_when_too_big() {
    let mut saved = Room { layout: Saved, ..Room::new("Saved", vec![member("editor", "", Some(1))]) };
    saved.windows[0].unit = r(0.25, 0.25, 0.5, 0.5);
    assert_eq!(placed(&plan_of(&saved)), [saved.windows[0].frame(&AREA)]);
    saved.windows[0].unit = r(0., 0., 2., 2.);
    assert_eq!(placed(&plan_of(&saved)), [area(AREA).canvas]);
}
#[test]
fn a_custom_layout_missing_a_window_and_one_that_no_longer_fits_become_auto() {
    let half = |app: &str, id, at| RoomWindow { cell: Some(Cell::new(at, 6, 0, 12)), ..member(app, "", id) };
    let custom = Room { layout: Custom, ..Room::new("Custom", vec![half("editor", Some(1), 0), half("gone", None, 6)]) };
    assert_eq!(placed(&plan_of(&custom)), [area(AREA).canvas]);
    let big = (1500., 900.);
    let columns = Room { layout: Columns, ..build_room() };
    let p = plan_on(&columns, "display-a", &[("editor", big), ("browser", big)], &[]);
    assert_eq!(placed(&p), frames_of(&[big, big], Auto, AREA));
}

// ---- Tab's choices

fn three() -> Room {
    Room::new("Three", (0..3).map(|i| member(&format!("app.{i}"), "", Some(i + 1))).collect())
}
fn choices_of(room: &Room) -> Vec<RoomLayout> {
    let open: Vec<Open> = (0..3).map(|i| live(i + 1, &format!("app.{i}"), "")).collect();
    choices(room, &open, &on(MONITOR, "display-a"), GAP, &HashMap::new(), &HashSet::new())
}
#[test]
fn auto_leads_and_only_distinct_tidy_layouts_follow() {
    let all = choices_of(&three());
    assert!(all[0] == Auto && all.len() > 1);
    for hidden in [Focus, Stack, Saved, Custom] {
        assert!(!all.contains(&hidden), "{hidden:?} is like Auto, less tidy, or made only by hand");
    }
    let looks: Vec<Vec<Rect>> = all.iter().map(|k| plan::frames(&three(), &[0, 1, 2], *k, &area(MONITOR), &[(0., 0.); 3])).collect();
    assert!(looks.iter().enumerate().all(|(i, a)| !looks[i + 1..].contains(a)));
}
#[test]
fn one_window_offers_auto_alone_and_the_current_layout_stays_offered() {
    assert_eq!(choices_of(&Room::new("One", vec![member("app.0", "", Some(1))])), [Auto]);
    assert!(choices_of(&Room { layout: Stack, ..three() }).contains(&Stack));
}
#[test]
fn tab_goes_through_the_choices_and_back_round() {
    for (current, all, backwards, next) in [
        (Auto, &[Auto, Focus, Grid][..], false, Some(Focus)),
        (Auto, &[Auto, Focus, Grid], true, Some(Grid)),
        (Columns, &[Auto, Focus], false, Some(Focus)),
        (Auto, &[Auto], false, None),
    ] {
        assert_eq!(next_layout(current, all, backwards), next);
    }
}

// ---- The record

#[test]
fn a_bare_room_gets_its_defaults() {
    let room: Room = serde_json::from_str(r#"{"name":"Research","windows":[{"bundleID":"com.example.notes"}]}"#).unwrap();
    assert!(room.layout == Auto && room.layouts_by_display.is_empty() && room.windows[0].title.is_empty());
    let mut d = Defaults::default();
    RoomStore::default().add(&mut d, &room).unwrap();
    assert_eq!(RoomStore::load(&mut d).all()[0].windows[0].app_name, "com.example.notes");
}
fn design() -> Room {
    let window = RoomWindow { cell: Some(Cell::new(0, 12, 0, 12)), ..member("figma", "Flows", Some(12)) };
    let layouts_by_display = BTreeMap::from([("abc".into(), Stack)]);
    Room { layout: Grid, layouts_by_display, ..Room::new("Design", vec![window]) }
}
#[test]
fn a_room_is_read_back_as_it_was() {
    let room = design();
    let written = json!(room);
    assert_eq!(written["windows"][0]["unitFrame"], json!([[0.0, 0.0], [1.0, 1.0]]));
    assert_eq!(serde_json::from_value::<Room>(written).unwrap(), room);
    assert_eq!((room.layout_on(Some("ABC")), room.layout_on(None)), (Stack, Grid));
    assert_eq!(Room::id_of(&room.entry_id()), Some(room.id));
    assert_eq!(Room::id_of(&format!("window-layout:{}", room.id)), None);
}
#[test]
fn rooms_are_listed_by_the_last_time_they_were_entered() {
    let at = |name: &str, at| Room { last_entered_at: at, ..Room::new(name, vec![]) };
    let (older, never, newer) = (at("B", Some(10.)), at("0", None), at("A", Some(20.)));
    let mut all = [older.clone(), never.clone(), newer.clone()];
    all.sort_by(Room::by_entry);
    assert_eq!(all.iter().map(|r| &*r.name).collect::<Vec<_>>(), ["A", "B", "0"]);
    assert_eq!(Room::previous(Some(newer.id), &all).unwrap().name, "B");
    assert_eq!(Room::previous(None, &all).unwrap().name, "A");
    assert_eq!(Room::previous(Some(newer.id), &[never, newer.clone()]), None, "nowhere to go back to");
}
#[test]
fn an_edited_room_keeps_what_was_learned_only_where_the_app_is_the_same() {
    let learned = Room { last_entered_at: Some(30.), ..Room::new("Design", vec![member("figma", "", Some(12)), member("notes", "", Some(13))]) };
    let edited = Room { id: learned.id, ..Room::new("Design Review", vec![RoomWindow::new("figma"), RoomWindow::new("mail")]) };
    let edited = edited.keeping_runtime(&learned);
    assert_eq!((&*edited.name, edited.last_entered_at), ("Design Review", Some(30.)));
    assert_eq!(edited.windows.iter().map(|w| w.window).collect::<Vec<_>>(), [Some(12), None]);
}

// ---- The library

#[test]
fn a_room_needs_a_name_of_its_own_and_a_window() {
    let (mut d, mut store) = (Defaults::default(), RoomStore::default());
    let one = || vec![RoomWindow::new("a")];
    assert_eq!(store.add(&mut d, &Room::new("Empty", vec![])), Err(RoomError::NoWindows));
    assert_eq!(store.add(&mut d, &Room::new("  ", one())), Err(RoomError::EmptyName));
    let design = store.add(&mut d, &Room::new(" Design ", vec![member("figma", "", Some(1)), RoomWindow::new(" ")])).unwrap();
    assert_eq!((&*design.name, design.windows.len()), ("Design", 1));
    let before = d.revision;
    assert_eq!(store.add(&mut d, &Room::new("design", one())), Err(RoomError::DuplicateName));
    assert_eq!(d.revision, before, "nothing is written for one that is refused");
    let build = store.add(&mut d, &Room::new("Build", vec![member("editor", "", Some(2))])).unwrap();
    assert_eq!(store.all().iter().map(|r| &*r.name).collect::<Vec<_>>(), ["Build", "Design"]);
    assert_eq!(store.named(" BUILD ").unwrap().id, build.id);
    assert_eq!(store.claimed(Some(build.id)), HashSet::from([1]));
}
#[test]
fn a_displays_layout_and_the_last_entry_are_kept() {
    let (mut d, mut store) = (Defaults::default(), RoomStore::default());
    let build = store.add(&mut d, &Room::new("Build", vec![RoomWindow::new("editor")])).unwrap();
    store.set_layout(&mut d, build.id, "DISPLAY", Columns);
    store.mark_entered(&mut d, build.id, 100.);
    let again = RoomStore::load(&mut d);
    let build = again.get(build.id).unwrap();
    assert_eq!((build.layout_on(Some("display")), build.last_entered_at), (Columns, Some(100.)));
}
#[test]
fn one_bad_record_never_costs_the_library() {
    let mut d = Defaults::default();
    let mixed: Value = serde_json::from_str(r#"[{"name":"Kept","layout":"someday","windows":[{"bundleID":"a"}]},{"windows":[]}]"#).unwrap();
    d.set_raw("windowRooms", mixed);
    let store = RoomStore::load(&mut d);
    assert_eq!((store.all().len(), &*store.all()[0].name, store.all()[0].layout), (1, "Kept", Auto));
}
#[test]
fn a_room_can_be_removed_and_an_import_drops_doubles_and_empty_rooms() {
    let (mut d, mut store) = (Defaults::default(), RoomStore::default());
    let one = |name: &str| Room::new(name, vec![RoomWindow::new("a")]);
    store.add(&mut d, &one("Design")).unwrap();
    let build = store.add(&mut d, &one("Build")).unwrap();
    assert_eq!(store.remove(&mut d, build.id).unwrap().name, "Build");
    assert_eq!(store.all().len(), 1);
    assert_eq!(store.replace(&mut d, &[one("One"), one("one"), Room::new("Two", vec![])]), 1);
    assert_eq!(store.all()[0].name, "One");
}

// ---- What is learned along the way

#[test]
fn each_side_of_a_minimum_is_learned_on_its_own_and_only_when_it_grows() {
    let mut d = Defaults::default();
    assert!(minimums(&d).is_empty());
    assert!(learn_minimum(&mut d, "app", (900., 0.)));
    assert!(!learn_minimum(&mut d, "app", (800., 0.)));
    assert!(learn_minimum(&mut d, "app", (0., 600.)));
    assert!(!learn_minimum(&mut d, "app", (f64::INFINITY, 0.)));
    assert_eq!(minimums(&d)["app"], (900., 600.));
}
#[test]
fn the_ledger_is_on_disk_before_a_window_goes_and_keeps_the_first_word_about_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("room-parking.json");
    let parked = |title: &str| Parked { window: 5, app: "chrome".into(), title: title.into() };
    let mut ledger = Ledger::open(file.clone());
    assert!(ledger.is_empty() && ledger.record(parked("X")) && ledger.record(parked("Y")));
    assert_eq!(Ledger::open(file.clone()).all().collect::<Vec<_>>(), [&parked("X")]);
    ledger.keep(|p| p.app == "mail");
    assert!(ledger.is_empty() && Ledger::open(file.clone()).is_empty());
    assert!(!Ledger::open(dir.path().join("missing/room-parking.json")).record(parked("X")), "then it may not go");
    std::fs::write(&file, "{ not json").unwrap();
    assert!(Ledger::open(file).is_empty());
    let aside = std::fs::read_dir(dir.path()).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("room-parking.unreadable-"));
    assert_eq!(aside.count(), 1, "one that can't be read is kept");
}
