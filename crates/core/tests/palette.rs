//! Ported from the original's PaletteTests, with the same inputs and expected results.
use ajar_core::palette::placement::*;
use ajar_core::palette::PaletteMode as M;
use ajar_core::palette::*;

fn searching() -> PaletteState {
    let mut s = PaletteState::default();
    s.prepare(M::Launcher);
    s.set_query("clipboard");
    s.selection = 3;
    s
}

// ---- Escape
const NAV: EscapeBehavior = EscapeBehavior::NavigateBackOrClose;
const ROOT: EscapeBehavior = EscapeBehavior::CloseAndPopToRoot;
fn press() -> EscapePress<'static> {
    EscapePress {
        menu_open: false, menu_query: "", argument_focused: false, query: "", can_go_back: false,
        behavior: NAV, compact_root_expanded: false,
    }
}

#[test]
fn an_expanded_compact_root_collapses_before_it_closes() {
    for behavior in [NAV, ROOT] {
        let p = EscapePress { behavior, ..press() };
        let e = |p| EscapeAction::resolve(p);
        assert_eq!(e(EscapePress { query: "notes", compact_root_expanded: true, ..p }), EscapeAction::CollapsePalette);
        assert_eq!(e(EscapePress { compact_root_expanded: true, ..p }), EscapeAction::CollapsePalette);
        assert_eq!(e(p), EscapeAction::HidePalette);
        assert_eq!(e(EscapePress { menu_open: true, compact_root_expanded: true, ..p }), EscapeAction::CloseMenu);
        assert_eq!(e(EscapePress { argument_focused: true, compact_root_expanded: true, ..p }), EscapeAction::LeaveArgumentField);
    }
}

#[test]
fn each_press_undoes_the_innermost_step() {
    let p = press();
    let cases = [
        (EscapePress { menu_open: true, menu_query: "paste", ..p }, EscapeAction::ClearMenuQuery),
        (EscapePress { menu_open: true, query: "notes", ..p }, EscapeAction::CloseMenu),
        (EscapePress { query: "notes", ..p }, EscapeAction::ClearQuery),
        (p, EscapeAction::HidePalette),
        (EscapePress { can_go_back: true, ..p }, EscapeAction::GoBack),
        (EscapePress { query: "notes", can_go_back: true, ..p }, EscapeAction::ClearQuery),
        (EscapePress { can_go_back: true, behavior: ROOT, ..p }, EscapeAction::HidePalette),
        (EscapePress { query: "notes", behavior: ROOT, ..p }, EscapeAction::ClearQuery),
        (EscapePress { menu_open: true, can_go_back: true, behavior: ROOT, ..p }, EscapeAction::CloseMenu),
        (EscapePress { argument_focused: true, query: "search", ..p }, EscapeAction::LeaveArgumentField),
        (EscapePress { argument_focused: true, can_go_back: true, ..p }, EscapeAction::LeaveArgumentField),
        (EscapePress { menu_open: true, argument_focused: true, query: "search", ..p }, EscapeAction::CloseMenu),
    ];
    for (press, expected) in cases {
        assert_eq!(EscapeAction::resolve(press), expected, "{press:?}");
    }
}

// ---- Tab and filter
#[test]
fn the_tab_ring() {
    use TabAction::*;
    assert_eq!(TabAction::resolve(M::Launcher, true, true), Ask);
    assert_eq!(TabAction::resolve(M::Ai, true, true), FreshScreen(M::Clipboard));
    assert_eq!(TabAction::resolve(M::Clipboard, true, true), CarryQuery(M::Launcher));
    assert_eq!(TabAction::resolve(M::Launcher, false, true), CarryQuery(M::Clipboard));
    assert_eq!(TabAction::resolve(M::Clipboard, false, true), CarryQuery(M::Launcher));
    assert_eq!(TabAction::resolve(M::Launcher, false, false), CarryQuery(M::Launcher));
    assert_eq!(TabAction::resolve(M::Ai, true, false), CarryQuery(M::Launcher));
    for m in [M::AiHistory, M::Emoji, M::FileSearch, M::CalculatorHistory, M::Quicklinks, M::Snippets, M::CustomCommands, M::ExtensionCommand] {
        assert_eq!(TabAction::resolve(m, true, true), CarryQuery(M::Launcher));
    }
}

#[test]
fn the_header_filter() {
    for m in [M::Clipboard, M::FileSearch, M::Emoji, M::Dictionary, M::Ai] {
        assert!(has_header_filter(false, m, false));
        assert!(!has_header_filter(true, m, false));
    }
    for m in [M::Launcher, M::AiHistory, M::CalculatorHistory, M::Quicklinks, M::Snippets, M::Schedule, M::Uninstall, M::ExtensionCommand] {
        assert!(!has_header_filter(false, m, false));
    }
    assert!(has_header_filter(false, M::ExtensionCommand, true));
    assert!(!has_header_filter(true, M::ExtensionCommand, true));
}

#[test]
fn only_an_empty_compact_launcher_can_show_widgets_alone() {
    let r = Presentation::resolve;
    assert_eq!(r(true, M::Launcher, false, "", true), Presentation::CompactWidgets);
    assert_eq!(r(true, M::Launcher, false, "", false), Presentation::CompactBar);
    assert_eq!(r(false, M::Launcher, false, "", true), Presentation::Expanded);
    assert_eq!(r(true, M::Clipboard, false, "", true), Presentation::Expanded);
    assert_eq!(r(true, M::Launcher, true, "", true), Presentation::Expanded);
    assert_eq!(r(true, M::Launcher, false, "notes", true), Presentation::Expanded);
    assert_eq!(r(true, M::Launcher, false, " ", true), Presentation::Expanded);
    assert_eq!(r(true, M::Launcher, false, " ", false), Presentation::CompactBar);
}

// ---- Shortcuts. Chords are written c=command s=shift o=option t=control, then the key.
fn chord(spec: &str, key: Option<char>, delete: bool) -> Option<Shortcut> {
    let has = |c| spec.contains(c);
    Shortcut::resolve(Mods { command: has('c'), shift: has('s'), option: has('o'), control: has('t') }, delete, key)
}

#[test]
fn chords_resolve_as_the_original_reads_them() {
    use Shortcut::*;
    assert_eq!(chord("c", None, true), Some(CommandDelete));
    assert_eq!(chord("", None, true), None);
    assert_eq!(chord("t", None, true), None);
    let table = [
        ("t", 'x', Some(Delete)), ("ts", 'x', Some(DeleteAll)), ("ct", 'x', Some(Delete)), ("c", 'x', None),
        ("cs", 'c', Some(CopyFile)), ("co", 'c', Some(CopyName)), ("ct", 'c', Some(CopyPath)), ("c", 'c', None),
        ("csot", 'c', Some(CopyFile)), ("cot", 'c', Some(CopyName)), ("cs", 'v', Some(PasteFile)), ("c", 'v', None),
        ("cs", 't', Some(CopyText)), ("c", 't', None), ("cso", 't', Some(CopyText)),
        ("c", 'y', Some(QuickLook)), ("cs", 'y', Some(QuickLook)), ("c", 'o', Some(OpenInApp)), ("cs", 'o', None),
        ("c", 'i', Some(ShowDetails)), ("cs", 'i', None), ("cs", 'f', Some(ToggleFavorite)), ("cst", 'f', Some(ToggleFavorite)),
        ("c", 'f', Some(ShowInFinder)), ("cs", 'h', Some(HideFromSearch)), ("c", 'h', None),
        ("ts", 'q', Some(Quit)), ("t", 'q', None), ("tos", 'q', Some(ForceQuit)), ("ts", 'm', Some(MinimizeWindow)),
        ("c", 'm', None), ("ts", 'h', Some(HideApp)), ("c", 'r', Some(Restart)), ("cs", 'r', Some(Restart)),
        ("c", 'j', Some(ContinueInChat)), ("c", 'n', Some(NewItem)), ("cs", 'n', None), ("c", 'e', Some(Edit)), ("", 'e', None),
        ("cs", 'e', None), ("co", 'e', None), ("ct", 'e', None), ("c", 'd', Some(Duplicate)), ("cs", 'd', None),
        ("co", ',', Some(Settings)), ("c", ',', None), ("c", 'k', None), ("c", 'p', None), ("", 'a', None),
    ];
    for (mods, key, expected) in table {
        assert_eq!(chord(mods, Some(key), false), expected, "{mods}+{key}");
    }
}

#[test]
fn what_the_compact_bar_and_an_open_menu_do_with_chords() {
    use Shortcut::*;
    for s in [CopyFile, CopyName, CopyPath, CopyText, PasteFile, QuickLook, OpenInApp, ShowDetails, ToggleFavorite, HideFromSearch, Quit, ForceQuit, MinimizeWindow, HideApp, Restart, Edit, Duplicate, ShowInFinder] {
        assert!(s.requires_expanded(), "{s:?}");
    }
    for s in [CommandDelete, Delete, DeleteAll, Pin, FavoriteSlot(0), ContinueInChat, NewItem, Settings, CopyCalculation] {
        assert!(!s.requires_expanded(), "{s:?}");
    }
    for s in [Delete, DeleteAll, CopyFile, CopyName, CopyPath, CopyText, CopyCalculation, QuickLook, OpenInApp, ShowDetails, ToggleFavorite, HideFromSearch, MinimizeWindow, NewItem, Settings, Edit, Duplicate, ShowInFinder] {
        assert!(s.closes_menu(), "{s:?}");
    }
    for s in [CommandDelete, PasteFile, Quit, ForceQuit, HideApp, Restart, Pin, FavoriteSlot(0), ContinueInChat] {
        assert!(!s.closes_menu(), "{s:?}");
    }
}

// ---- Navigation
#[test]
fn a_prepared_screen_is_a_root() {
    assert!(!searching().can_go_back());
}

#[test]
fn returning_to_search_uses_only_the_launcher_query() {
    for original in ["", "C++ & café"] {
        for clear in [false, true] {
            let mut s = searching();
            s.note_visible(true);
            s.set_query(original);
            s.push(M::Clipboard);
            s.set_query("another screen");
            s.push(M::ExtensionCommand);
            s.set_query("extension search");
            s.draft = Some(ArgumentDraft { entry_id: "fixture".into(), values: Default::default(), launch_context: None });
            s.editing_field = true;
            let focus = s.tokens.focus;
            s.return_to_launcher(clear);
            assert!(s.is_visible());
            assert_eq!(s.mode(), M::Launcher);
            assert!(!s.can_go_back());
            assert_eq!(s.query(), if clear { "" } else { original });
            assert!(s.draft.is_none() && !s.editing_field);
            assert_ne!(s.tokens.focus, focus);
        }
    }
}

#[test]
fn a_directly_opened_command_returns_to_an_empty_search() {
    let mut s = searching();
    s.prepare(M::ExtensionCommand);
    s.set_query("only in the command");
    s.return_to_launcher(false);
    assert_eq!((s.mode(), s.query()), (M::Launcher, ""));
}

#[test]
fn closing_discards_extension_input_even_when_the_query_is_preserved() {
    let mut s = searching();
    s.note_visible(true);
    s.argument_entry = Some("x".into());
    s.pending_argument_entry = Some("x".into());
    s.draft = Some(ArgumentDraft { entry_id: "x".into(), values: Default::default(), launch_context: None });
    assert!(s.draft_for("x").is_some() && s.draft_for("other").is_none());
    s.note_visible(false);
    assert!(s.draft.is_none() && s.argument_entry.is_none() && s.pending_argument_entry.is_none());
    assert_eq!(s.query(), "clipboard");
}

#[test]
fn the_back_step_restores_the_screen_its_query_and_its_selection() {
    let mut s = searching();
    s.push(M::Clipboard);
    assert_eq!((s.mode(), s.query(), s.selection), (M::Clipboard, "", 0));
    assert!(s.can_go_back());
    let (reset, follow) = (s.tokens.reset, s.tokens.follow);
    assert!(s.pop(false));
    assert_eq!((s.mode(), s.query(), s.selection), (M::Launcher, "clipboard", 3));
    assert_eq!(s.restored_selection(), Some(3));
    assert_eq!(s.tokens.reset, reset);
    assert_ne!(s.tokens.follow, follow);
    assert!(!s.pop(false));
    assert_eq!((s.mode(), s.query()), (M::Launcher, "clipboard"));
    s.set_query("files");
    assert_eq!(s.restored_selection(), None);
}

#[test]
fn disabling_a_screen_closes_it_and_skips_it_on_the_way_back() {
    let mut s = searching();
    s.push(M::Emoji);
    s.push(M::Clipboard);
    s.set_query("copy");
    s.remove_screen(M::Emoji);
    assert_eq!((s.mode(), s.query()), (M::Clipboard, "copy"));
    assert!(s.pop(false));
    assert_eq!((s.mode(), s.query()), (M::Launcher, "clipboard"));
    s.push(M::Emoji);
    s.remove_screen(M::Emoji);
    assert_eq!(s.mode(), M::Launcher);
    assert!(!s.can_go_back());
}

#[test]
fn chat_history_and_new_chats() {
    let mut s = searching();
    s.push(M::Ai);
    s.set_query("why is the sky blue");
    s.push(M::AiHistory);
    assert!(s.pop(false));
    assert_eq!((s.mode(), s.query()), (M::Ai, "why is the sky blue"));
    s.replace(M::Ai);
    assert!(s.can_go_back());
    assert!(s.pop(false));
    assert_eq!((s.mode(), s.query()), (M::Launcher, "clipboard"));
}

#[test]
fn summons_ring_hops_and_resets() {
    let mut s = searching();
    s.push(M::Clipboard);
    s.prepare(M::Emoji);
    assert!(!s.can_go_back());
    let mut s = searching();
    s.push(M::Clipboard);
    s.reset_navigation();
    assert!(!s.can_go_back());
    assert_eq!(s.mode(), M::Clipboard);
    let mut s = searching();
    s.push_carrying_query(M::Clipboard);
    assert_eq!((s.mode(), s.query(), s.selection), (M::Clipboard, "clipboard", 3));
    assert!(s.pop(false));
    assert_eq!((s.mode(), s.query()), (M::Launcher, "clipboard"));
}

#[test]
fn leaving_an_editor_restores_its_browser() {
    for (browser, editor) in [(M::Snippets, M::SnippetEditor), (M::Quicklinks, M::QuicklinkEditor), (M::CustomCommands, M::CustomCommandEditor)] {
        let mut s = searching();
        s.push(browser);
        s.set_query("sign-off");
        s.selection = 2;
        s.push(editor);
        assert_eq!(s.query(), "");
        s.editing_field = true;
        assert!(s.pop(true));
        assert_eq!((s.mode(), s.query(), s.selection, s.restored_selection()), (browser, "sign-off", 2, Some(2)));
        assert!(!s.editing_field);
        let mut hop = s.clone();
        hop.push_carrying_query(M::Launcher);
        assert_eq!(hop.restored_selection(), None);
        s.set_query("new search");
        assert_eq!(s.restored_selection(), None);
        assert!(s.pop(false));
        assert_eq!((s.mode(), s.query()), (M::Launcher, "clipboard"));
    }
}

#[test]
fn switching_away_from_an_editor_never_restores_it() {
    for editor in [M::SnippetEditor, M::QuicklinkEditor, M::EventEditor, M::CustomCommandEditor] {
        for next in [M::Clipboard, M::QuicklinkEditor] {
            let mut s = searching();
            s.push(editor);
            s.push(next);
            assert!(s.pop(false));
            assert_eq!((s.mode(), s.query()), (M::Launcher, "clipboard"));
            assert!(!s.can_go_back());
        }
        let mut s = searching();
        s.prepare(editor);
        s.push(M::Clipboard);
        assert!(!s.can_go_back());
    }
}

#[test]
fn a_form_is_shown_by_a_native_editor_or_an_extensions_form() {
    for m in M::ALL {
        let mut s = PaletteState::default();
        s.set_mode(*m);
        assert_eq!(s.shows_form(), m.is_native_editor());
        s.shows_extension_form = true;
        assert_eq!(s.shows_form(), m.is_native_editor() || *m == M::ExtensionCommand);
    }
}

#[test]
fn a_preserved_selection_survives_until_the_filter_or_query_moves() {
    let base = || {
        let mut s = PaletteState::default();
        s.prepare(M::Clipboard);
        s.selection = 2;
        s.preserve_selection();
        s
    };
    let mut s = base();
    s.set_filter("");
    assert_eq!(s.restored_selection(), Some(2));
    s.set_filter("link");
    assert_eq!(s.restored_selection(), None);
    let mut s = base();
    s.set_query("another");
    assert_eq!(s.restored_selection(), None);
}

#[test]
fn a_multi_line_paste_collapses_to_one_line() {
    let mut s = searching();
    s.set_query("\nfirst pasted row,\r\nsecond pasted row\u{2028}third\n");
    assert!(s.collapse_line_breaks());
    assert_eq!(s.query(), "first pasted row, second pasted row third");
    assert!(!s.collapse_line_breaks());
}

#[test]
fn the_arrows_walk_the_compact_bar_and_back() {
    for count in 0..=4 {
        let commands: Vec<i32> = (0..count).collect();
        let mut s = CompactBarSelection::<i32>(None);
        s.step(-1, &commands);
        assert_eq!(s.0, None);
        for c in &commands {
            s.step(1, &commands);
            assert_eq!(s.0, Some(*c));
        }
        s.step(1, &commands);
        assert_eq!(s.0, commands.last().copied());
        for _ in &commands {
            s.step(-1, &commands);
        }
        assert_eq!(s.0, None);
    }
    let mut s = CompactBarSelection(Some(9));
    s.step(1, &[1, 2]);
    assert_eq!(s.0, Some(1));
    let mut s = CompactBarSelection(Some(2));
    s.reconcile(&[2, 1]);
    assert_eq!(s.0, Some(2));
    s.reconcile(&[1]);
    assert_eq!(s.0, None);
}

// ---- Placement: the original's displays, turned upside down.
const W: f64 = 750.0;
const H: f64 = 475.0;
const BAR: (f64, f64) = (W, 56.0);
const TOP: f64 = 0.18;
fn laptop() -> Rect { Rect::new(0.0, 25.0, 2560.0, 1415.0) }
fn external() -> Rect { Rect::new(2560.0, 25.0, 1920.0, 1055.0) }

#[test]
fn home_centres_below_the_top_margin_and_is_restorable() {
    for screen in [laptop(), external(), Rect::new(0.0, 25.0, 1440.0, 875.0)] {
        for scale in [1.0, 1.1, 1.2] {
            let h = home(screen, W * scale, TOP);
            assert!((h.x - (screen.mid_x() - W * scale / 2.0)).abs() < 0.001);
            assert!((h.y - (screen.y + screen.h * TOP)).abs() < 0.001);
            assert!(h.y + H * scale < screen.max_y());
            assert!(restored(h, (W * scale, 56.0 * scale), screen, 40.0).is_some());
        }
    }
}

#[test]
fn a_drop_comes_back_on_its_own_display_only() {
    let drop = Point { x: 2960.0, y: 285.0 };
    assert_eq!(restored(drop, BAR, external(), 40.0), Some(drop));
    assert_eq!(restored(drop, BAR, laptop(), 40.0), None);
    let o = offset(drop, external());
    assert_eq!(o, Point { x: 400.0, y: 260.0 });
    assert_eq!(at_offset(o, external()), drop);
    let small = Rect::new(2560.0, 25.0, 1440.0, 775.0);
    assert!(restored(at_offset(o, small), BAR, small, 40.0).is_some());
    let edge = offset(Point { x: external().max_x() - 10.0, y: 285.0 }, external());
    assert_eq!(restored(at_offset(edge, small), BAR, small, 40.0), None);
}

#[test]
fn a_bar_slid_off_an_edge_is_restorable_while_the_minimum_shows() {
    let l = laptop();
    assert!(restored(Point { x: l.max_x() - 40.0, y: 500.0 }, BAR, l, 40.0).is_some());
    assert!(restored(Point { x: l.max_x() - 39.0, y: 500.0 }, BAR, l, 40.0).is_none());
    let top = l.y - 56.0 + 40.0;
    assert!(restored(Point { x: 800.0, y: top }, BAR, l, 40.0).is_some());
    assert!(restored(Point { x: 800.0, y: top - 1.0 }, BAR, l, 40.0).is_none());
}

#[test]
fn the_centre_line_and_its_detents() {
    let d = 12.0;
    for screen in [laptop(), external()] {
        let h = home(screen, W, TOP);
        let ey = expanded_center_y(screen, H);
        let free = (h.y + ey) / 2.0;
        let centered = Snap { at: Point { x: h.x, y: free }, centered: true, height: None };
        let snap = |x, y, prev, speed| snapped(Point { x, y }, h, ey, d, prev, speed);
        let fast = MAX_SNAP_ENTRY_SPEED + 1.0;
        assert_eq!(snap(h.x + d, free, None, 0.0).at.x, h.x);
        assert_eq!(snap(h.x - d, free, None, 0.0).at.x, h.x);
        assert!(!snap(h.x + d + 1.0, free, None, 0.0).centered);
        assert_eq!(snap(h.x + d * 2.0, h.y + 1.0, Some(centered), 0.0).height, Some(HeightSnap::Home));
        assert!(!snap(h.x + d * 2.0 + 1.0, h.y + 1.0, Some(centered), 0.0).centered);
        assert_eq!(snap(h.x + d + 1.0, ey + 1.0, None, 0.0).height, None);
        assert_eq!(snap(h.x + 1.0, h.y + d, None, 0.0).height, Some(HeightSnap::Home));
        assert_eq!(snap(h.x + 1.0, ey - d, None, 0.0).at.y, ey);
        assert_eq!(snap(h.x + 1.0, free, None, 0.0).at.y, free);
        assert!(!snap(h.x + 1.0, free, None, fast).centered);
        assert!(snap(h.x + 1.0, free, None, fast - 1.0).centered);
        assert!(snap(h.x + d * 2.0, free, Some(centered), fast).centered);
        assert_eq!(snap(h.x + 1.0, h.y + 1.0, Some(centered), fast).height, None);
        let held = Snap { at: h, centered: true, height: Some(HeightSnap::Home) };
        assert_eq!(snap(h.x + 1.0, h.y + 1.0, Some(held), fast).height, Some(HeightSnap::Home));
    }
}

#[test]
fn a_drag_lights_the_guide_it_reaches() {
    let l = laptop();
    let h = home(l, W, TOP);
    let at = |x: f64, y: f64| Point { x: h.x + x, y: h.y + y };
    let begin = |x: f64, y: f64| Drag::begin(at(x, y), h, l, H, 1.0);
    // Resting on both lines is nothing new; leaving and coming back is.
    let mut d = begin(0.0, 0.0);
    assert_eq!(d.track(at(1.0, 1.0), 1.0).flash, None);
    assert_eq!(d.track(at(0.0, 100.0), 1.0).flash, None);
    assert_eq!(d.track(at(0.0, 4.0), 1.0).flash, Some(Flash::Horizontal));
    assert_eq!(d.track(at(100.0, 100.0), 1.0).flash, None);
    assert_eq!(d.track(at(5.0, 100.0), 1.0).flash, Some(Flash::Vertical));
    // The line and the height within six points light all three.
    let mut d = begin(100.0, 10.0);
    assert_eq!(d.track(at(5.0, 10.0), 1.0).flash, Some(Flash::Vertical));
    assert_eq!(d.track(at(5.0, 6.0), 1.0).flash, Some(Flash::Both));
    let mut d = begin(100.0, 20.0);
    assert_eq!(d.track(at(5.0, 20.0), 1.0).flash, Some(Flash::Vertical));
    assert_eq!(d.track(at(5.0, 6.0), 1.0).flash, Some(Flash::Horizontal));
    // Being near is not being there, so a quick start is not held.
    let mut d = begin(5.0, 5.0);
    assert!(!d.track(at(5.0, 7.0), 0.001).snap.centered);
    // Another display begins afresh.
    let e = external();
    let mut d = begin(0.0, 0.0);
    d.cross(home(e, W, TOP), e);
    let there = home(e, W, TOP);
    assert_eq!(d.track(there, 100.0).flash, Some(Flash::Both));
}

#[test]
fn the_guides_leave_a_gap_at_every_crossing() {
    let l = Rect::new(0.0, 0.0, 2560.0, 1440.0);
    let h = Point { x: 905.0, y: 250.0 };
    let [left, right, top] = guides::lines(h, W, l);
    assert_eq!(left.strip, Rect::new(902.0, 0.0, 2.0, 1440.0));
    assert_eq!(right.strip, Rect::new(h.x + W + 1.0, 0.0, 2.0, 1440.0));
    assert_eq!(top.strip, Rect::new(0.0, 248.0, 2560.0, 2.0));
    let around = |line: &guides::Line, crossing: f64| {
        let before = line.dashes().map(|d| d.1).filter(|e| *e <= crossing).last().unwrap();
        let after = line.dashes().map(|d| d.0).find(|a| *a >= crossing).unwrap();
        (crossing - before, after - crossing)
    };
    for (line, crossing) in [(&left, 249.0), (&right, 249.0), (&top, 903.0), (&top, 903.0 + W + 4.0)] {
        let (before, after) = around(line, crossing);
        assert!((before - 6.0).abs() < 0.001 && (after - 6.0).abs() < 0.001, "{before} {after}");
    }
    assert!(left.dashes().skip(1).next().is_some_and(|(a, b)| (b - a - 8.0).abs() < 0.001));
    let seen = |x: f64, y: f64| guides::opacity(Point { x: h.x + x, y: h.y + y }, h);
    assert_eq!(seen(36.0, -36.0), (1.0, 1.0));
    assert_eq!(seen(0.0, 126.0), (1.0, 0.5));
    assert_eq!(seen(-126.0, 0.0), (0.5, 0.5));
    assert_eq!(seen(0.0, 400.0), (1.0, 0.0));
}
