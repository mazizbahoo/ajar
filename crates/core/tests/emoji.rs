//! The original's EmojiTests, EmojiTests+Grid and EmojiSearchTests.
use ajar_core::emoji::*;
use ajar_core::grid::Grid;
use std::collections::HashSet;

fn raw(text: &str) -> Index {
    Index::new(parse(text, &[]))
}
fn shipped(languages: &[&str]) -> Index {
    Index::new(catalog(&strings(languages)))
}
fn strings(of: &[&str]) -> Vec<String> {
    of.iter().map(|s| s.to_string()).collect()
}
fn find(index: &Index, query: &str, frequent: &Frequent) -> Vec<String> {
    index.search(query, frequent, 320).iter().map(|i| index.entries[*i].glyph.clone()).collect()
}
fn plain(index: &Index, query: &str) -> Vec<String> {
    find(index, query, &Frequent::default())
}
fn tally(glyph: &str, count: u64, last_used: f64) -> FrequentEmoji {
    FrequentEmoji { glyph: glyph.into(), count, last_used }
}

// ---- The catalog

#[test]
fn shipped_catalog_has_unique_glyphs_and_populates_every_category() {
    let entries = catalog(&[]);
    assert!(entries.len() > 1900);
    assert_eq!(entries.iter().map(|e| &e.glyph).collect::<HashSet<_>>().len(), entries.len());
    assert_eq!(entries.iter().map(|e| e.category).collect::<HashSet<_>>().len(), Category::ALL.len());
    let wave = entries.iter().find(|e| e.name == "waving hand").unwrap();
    assert!(wave.tones && wave.keywords.contains("hello"));
    assert_eq!(wave.title(), "Waving Hand");
    for (glyph, category) in [("€", Category::Currency), ("※", Category::Cjk), ("⌘", Category::KeysAndTechnical)] {
        assert_eq!(entries.iter().find(|e| e.glyph == glyph).unwrap().category, category);
    }
    assert!(!entries.iter().any(|e| e.glyph == "\u{f8ff}"), "only Apple's fonts draw its logo");
}
#[test]
fn category_menu_includes_the_catalog_and_three_overview_options() {
    assert_eq!(Filter::all().len(), Category::ALL.len() + 3);
    assert_eq!(Filter::all()[0], Filter::All);
    assert!(Filter::all().into_iter().all(|f| Filter::from_raw(f.raw()) == f));
    assert!(Category::Symbols.is_symbols() && !Category::Flags.is_symbols());
}
#[test]
fn zoom_respects_density_bounds_and_the_configured_default() {
    let cases = [
        (6, Zoom::In, 8, None),
        (10, Zoom::Out, 8, None),
        (8, Zoom::In, 8, Some(7)),
        (8, Zoom::Out, 8, Some(9)),
        (6, Zoom::ActualSize, 9, Some(9)),
        (9, Zoom::ActualSize, 9, None),
    ];
    for (columns, zoom, usual, expected) in cases {
        assert_eq!(zoomed(columns, zoom, usual), expected, "{columns} {zoom:?}");
    }
}
#[test]
fn localized_terms_follow_english_in_language_preference_order() {
    let entries = parse("A|alpha|ob|0|red\nB|beta|ob|0|", &["A|rouge,vif\nbad line\nB|bleu", "A|rot"]);
    assert_eq!(entries.iter().map(|e| e.keywords.as_str()).collect::<Vec<_>>(), ["red,rouge,vif,rot", "bleu"]);
}
#[test]
fn a_shipped_pack_uses_catalog_glyphs_and_is_reachable_by_its_language() {
    let entries = catalog(&[]);
    let mut glyphs: HashSet<&str> = entries.iter().map(|e| e.glyph.as_str()).collect();
    glyphs.insert("\u{f8ff}");
    for language in ["de", "es", "fr", "ja", "ko", "pt", "ru", "zh-Hans"] {
        let lines: Vec<_> = pack(language).unwrap().lines().collect();
        assert!(lines.len() > 1500);
        for line in lines {
            let (glyph, terms) = line.split_once('|').unwrap();
            assert!(glyphs.contains(glyph) && !terms.is_empty() && !terms.contains('|'), "{language}: {line}");
        }
        assert_eq!(keyword_languages(&strings(&[language])), [language]);
    }
}
#[test]
fn preferred_locales_select_distinct_available_packs() {
    let cases: [(&[&str], &[&str]); 7] = [
        (&["en-US"], &[]),
        (&["en-GB", "fr-CA"], &["fr"]),
        (&["fr-FR", "de-DE", "fr-CA"], &["fr", "de"]),
        (&["zh-CN"], &["zh-Hans"]),
        (&["zh-Hans-CN", "zh-SG"], &["zh-Hans"]),
        (&["pt-PT"], &["pt"]),
        (&["sr-Latn-RS"], &[]),
    ];
    for (preferred, expected) in cases {
        assert_eq!(keyword_languages(&strings(preferred)), expected);
    }
    assert!(keyword_languages(&strings(&["zh-Hant-TW", "zh-HK"])).is_empty());
}
#[test]
fn tones_are_applied_only_where_they_belong() {
    assert_eq!(Tone::Dark.apply("👋"), "👋🏿");
    let entries = catalog(&[]);
    let victory = entries.iter().find(|e| e.name == "victory hand").unwrap();
    assert!(victory.glyph.contains('\u{fe0f}'));
    let toned = victory.display(Tone::Light);
    assert!(!toned.contains('\u{fe0f}') && toned.contains('\u{1f3fb}'));
    assert_eq!(victory.display(Tone::None), victory.glyph);
    let hands = entries.iter().find(|e| e.glyph == "🧑‍🤝‍🧑").unwrap();
    assert!(!hands.tones);
    assert_eq!(hands.display(Tone::Dark), hands.glyph);
}

// ---- The grid

#[test]
fn vertical_moves_keep_the_column_across_sections_and_clamp_to_partial_rows() {
    let grid = Grid::new([16, 10, 3], 8);
    for (from, to) in [(0, 8), (8, 16), (15, 23), (20, 25), (16, 24), (25, 27), (28, 28)] {
        assert_eq!(grid.down(from), to, "down from {from}");
    }
    for (from, to) in [(8, 0), (26, 24), (28, 25), (3, 3), (18, 10), (23, 15)] {
        assert_eq!(grid.up(from), to, "up from {from}");
    }
    let one = Grid::new([5], 8);
    assert_eq!((one.up(2), one.down(2)), (2, 2));
    for (counts, from, to) in [(vec![3, 0, 2], 0, 3), (vec![3, 0, 2], 2, 4), (vec![0, 3], 1, 1)] {
        assert_eq!(Grid::new(counts, 3).down(from), to);
    }
    for (counts, from, to) in [(vec![3, 0, 2], 3, 0), (vec![3, 0, 2], 4, 1), (vec![0, 3], 2, 2)] {
        assert_eq!(Grid::new(counts, 3).up(from), to);
    }
    assert_eq!(Grid::new([], 8).down(0), 0);
    assert_eq!(Grid::new([12, 8], 6).down(2), 8);
    assert_eq!(Grid::new([20], 10).down(7), 17);
    let grid = Grid::new([8, 20, 5], 8);
    assert_eq!((grid.down(3), grid.up(11), grid.down(27), grid.up(31)), (11, 3, 31, 27));
}
#[test]
fn every_vertical_move_is_one_visual_row_in_the_same_column() {
    let rows = |count: usize| count.div_ceil(8);
    let small = (1..=9).flat_map(|a| (1..=9).flat_map(move |b| (1..=9).map(move |c| vec![a, b, c])));
    for counts in [vec![8, 20, 5], vec![33], vec![1]].into_iter().chain(small) {
        let cell = |flat: usize| {
            let (mut row, mut start) = (0, 0);
            for count in &counts {
                if flat < start + count {
                    return (row + (flat - start) / 8, (flat - start) % 8);
                }
                row += rows(*count);
                start += count;
            }
            unreachable!("{flat} is past the end")
        };
        let lengths: Vec<usize> = counts.iter().flat_map(|c| (0..rows(*c)).map(move |r| (c - r * 8).min(8))).collect();
        let grid = Grid::new(counts.clone(), 8);
        for flat in 0..counts.iter().sum() {
            let (row, column) = cell(flat);
            let expected = |row: Option<usize>| row.and_then(|r| Some((r, column.min(lengths.get(r)? - 1))));
            let (down, up) = (grid.down(flat), grid.up(flat));
            assert_eq!((down != flat).then(|| cell(down)), expected(Some(row + 1)), "down from {flat} in {counts:?}");
            assert_eq!((up != flat).then(|| cell(up)), expected(row.checked_sub(1)), "up from {flat} in {counts:?}");
        }
        let count: usize = counts.iter().sum();
        for flat in 0..count {
            let wanted = |to: usize| (count > 1).then_some(to);
            assert_eq!(horizontal_move(flat, 1, count), wanted((flat + 1).min(count - 1)));
            assert_eq!(horizontal_move(flat, -1, count), wanted(flat.saturating_sub(1)));
        }
    }
    assert_eq!(horizontal_move(0, 1, 0), None);
}
#[test]
fn selection_follows_the_glyph_or_its_nearest_slot_when_history_changes() {
    let old = strings(&["a", "b", "x", "d"]);
    let cases: [(usize, &[&str], usize); 4] =
        [(3, &["x", "a", "b", "d"], 1), (6, &["n", "a", "b", "x", "d"], 7), (4, &["a", "b"], 2), (0, &[], 0)];
    for (from, new, to) in cases {
        assert_eq!(follow(from, 1, &old, &strings(new)), to);
    }
}

// ---- Pins and usage

#[test]
fn pins_keep_their_authored_order_through_edits_and_reload() {
    let mut pins = Pinned::from_json(r#"["A","","A","B"]"#);
    assert_eq!(pins.glyphs, ["A", "B"]);
    pins.toggle("C");
    pins.swap("C", "B");
    assert_eq!(pins.glyphs, ["A", "C", "B"]);
    pins.swap("A", "missing");
    assert_eq!(pins.glyphs, ["A", "C", "B"]);
    pins.toggle("C");
    assert_eq!(pins.glyphs, ["A", "B"]);
    pins.replace(strings(&["B", "B", "D", ""]));
    assert_eq!(Pinned::from_json(&pins.to_json()).glyphs, ["B", "D"]);
}
#[test]
fn a_new_use_in_a_full_history_evicts_its_oldest_glyph() {
    let mut f = Frequent::default();
    f.replace((0..300).map(|i| tally(&i.to_string(), 100, i as f64)).collect());
    f.record("new", 1000.0);
    assert_eq!((f.records[0].glyph.as_str(), f.records.len()), ("new", 300));
    assert!(!f.records.iter().any(|r| r.glyph == "0"));
}
#[test]
fn importing_duplicate_tallies_keeps_the_newest_one_and_still_ranks() {
    let index = raw("A|alpha|ob|0|red\nB|beta|ob|0|red");
    let mut f = Frequent::default();
    f.record("B", 1.0);
    f.replace(vec![tally("B", 2, 200.0), tally("B", 1, 100.0)]);
    assert_eq!(find(&index, "red", &f)[0], "B");
    assert_eq!(f.records, [tally("B", 2, 200.0)]);
}

// ---- Search

#[test]
fn catalog_names_and_aliases_reach_their_expected_rank() {
    let index = shipped(&[]);
    let cases = [
        ("pray", "🙏", 5),
        (":+1:", "👍", 1),
        (":-1:", "👎", 1),
        (":rocket:", "🚀", 1),
        ("hand waving", "👋", 1),
        ("face joy", "😂", 1),
        ("tears joy", "😂", 1),
        ("birthday", "🎂", 1),
        ("party", "🎉", 1),
        ("states united", "🇺🇸", 1),
        ("face screaming in fear", "😱", 1),
        ("leaf fluttering in wind", "🍃", 1),
        ("family: man boy", "👨‍👦", 1),
        ("family: man  girl", "👨‍👧", 1),
        ("couple with heart: woman man", "👩‍❤️‍👨", 1),
    ];
    for (query, glyph, rank) in cases {
        let found = plain(&index, query);
        assert!(found.iter().take(rank).any(|g| g == glyph), "{query}: {:?}", &found[..found.len().min(5)]);
    }
    for (query, wave) in [("hand waving", true), ("and waving", false), ("hello missing", false)] {
        assert_eq!(plain(&index, query).iter().any(|g| g == "👋"), wave, "{query}");
    }
    for (query, same) in [("  RED\t HEART\n", "red heart"), ("piñata", "ＰＩＮＡＴＡ")] {
        assert!(!plain(&index, query).is_empty());
        assert_eq!(plain(&index, query), plain(&index, same));
    }
    for query in [" ", "quuxxyz"] {
        assert!(plain(&index, query).is_empty());
    }
}
#[test]
fn localized_terms_rank_beside_the_english_ones() {
    let index = shipped(&["fr-FR", "ja-JP", "en-US"]);
    let cases = [
        ("poulet", "🐔"),
        ("gateau", "🎂"),
        ("gâteau d'anniversaire", "🎂"),
        ("allemagne", "🇩🇪"),
        ("ねこ", "🐱"),
        ("ネコ", "🐱"),
        ("寿司", "🍣"),
    ];
    for (query, glyph) in cases {
        assert!(plain(&index, query).iter().take(3).any(|g| g == glyph), "{query}");
    }
    assert!(plain(&index, "poulet").iter().any(|g| g == "🍗"));
    let english = shipped(&[]);
    for query in ["chicken", "birthday", "party", "pray", "red heart", "hand waving", "cat"] {
        let top = |index| plain(index, query).into_iter().take(5).collect::<Vec<_>>();
        assert_eq!(top(&index), top(&english), "{query}");
    }
    assert_eq!(shipped(&["en-US"]).entries, english.entries);
    let chinese = shipped(&["zh-Hans-CN", "en-US"]);
    for (query, glyph) in [("猫", "🐱"), ("汉堡", "🍔"), ("cat", "🐱")] {
        assert!(plain(&chinese, query).iter().take(3).any(|g| g == glyph), "{query}");
    }
}
#[test]
fn a_term_stays_inside_one_keyword_and_words_may_meet_across_them() {
    let index = raw("A|zebra|ob|0|red,blue\nB|ladybug bug|ob|0|red");
    for query in ["db", "red,blue zebra"] {
        assert!(!plain(&index, query).contains(&"A".to_owned()), "{query}");
    }
    assert_eq!(plain(&index, "red blue")[0], "A");
    assert_eq!(plain(&index, "bug red")[0], "B");
}
#[test]
fn phrases_names_leading_words_and_keywords_rank_in_that_order() {
    let index = raw("A|zebra|ob|0|red blue\nB|blue red|ob|0|\nC|zebra|ob|0|red,blue");
    assert_eq!(plain(&index, "red blue"), ["A", "B", "C"]);
    assert_eq!(plain(&index, "blue red")[0], "B");
    let index = raw("A|red balloon|ob|0|\nB|zebra|ob|0|red\nC|redwood|ob|0|\nD|red|ob|0|");
    assert_eq!(plain(&index, "red"), ["D", "A", "B", "C"]);
}
#[test]
fn usage_breaks_ties_and_nothing_more() {
    let mut f = Frequent::default();
    f.record("🙏", 1.0);
    assert_eq!(find(&shipped(&[]), "pray", &f)[0], "🙏");
    let mut f = Frequent::default();
    f.record("B", 1.0);
    assert_eq!(find(&raw("A|alpha|ob|0|\nB|beta|ob|0|alpha"), "alpha", &f)[0], "A");
}
#[test]
fn history_uses_recency_while_search_breaks_ties_by_count_then_recency() {
    let index = raw("A|alpha|ob|0|red\nB|beta|ob|0|red");
    let mut f = Frequent::default();
    let order = |f: &Frequent| f.records.iter().map(|r| r.glyph.clone()).collect::<Vec<_>>();
    f.replace(vec![tally("A", 2, 100.0), tally("B", 1, 200.0)]);
    assert_eq!(order(&f), ["B", "A"]);
    assert_eq!(find(&index, "red", &f)[0], "A");
    f.record("A", 300.0);
    assert_eq!(order(&f), ["A", "B"]);
    assert_eq!(order(&Frequent::from_json(&f.to_json())), ["A", "B"]);
    f.replace(vec![tally("A", 2, 100.0), tally("B", 2, 200.0)]);
    assert_eq!(find(&index, "red", &f)[0], "B");
    f.replace(vec![]);
    assert_eq!(find(&index, "red", &f)[0], "A");
}
#[test]
fn a_memoized_search_knows_whose_usage_and_which_limit() {
    let index = raw("A|alpha|ob|0|red\nB|beta|ob|0|red");
    let (mut f, mut other) = (Frequent::default(), Frequent::default());
    f.record("🙏", 1.0);
    other.record("B", 1.0);
    assert_eq!(find(&index, "red", &other)[0], "B");
    assert_eq!(find(&index, "red", &f)[0], "A");
    let index = shipped(&[]);
    for limit in [1, 12, 0] {
        assert_eq!(index.search("face", &f, limit).len(), limit);
    }
}
