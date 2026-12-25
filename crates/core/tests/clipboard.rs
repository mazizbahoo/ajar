//! The original's clipboard cases, with the same inputs and expected results.

use ajar_core::clipboard::capture::*;
use ajar_core::clipboard::sequence::*;
use ajar_core::clipboard::*;
use std::sync::Arc;

fn text(t: &str) -> ClipItem {
    ClipItem::text(t, 0.0, None)
}
fn file(p: &str) -> ClipItem {
    ClipItem::file(p, 0.0, None)
}
fn image(p: &str) -> ClipItem {
    ClipItem::image(p, 0.0, None)
}

// ---- What an entry is

#[test]
fn text_form_tells_links_addresses_colours_and_prose_apart() {
    use TextForm::*;
    let long = format!("https://apple.com/{}", "a".repeat(4096));
    #[rustfmt::skip]
    let rows = [
        ("https://apple.com", Link), ("http://apple.com/path?q=1", Link),
        ("apple.com", Link), ("apple.com/store", Link), ("www.Apple.com", Link),
        ("vscode://file/tmp/x", Link), ("docs.google.com", Link), ("bit.ly/abc", Link),
        ("hi@apple.com", Email), ("mailto:hi@apple.com", Email), ("first.last@mail.example.co.uk", Email),
        ("report.pdf", Plain), ("index.html", Plain), ("App.swift", Plain), ("data.json", Plain),
        ("Safari.app", Plain), ("image.png", Plain), ("hello world", Plain),
        ("visit apple.com today", Plain), ("3.14", Plain), ("", Plain), ("   ", Plain),
        ("no-dot-at-all", Plain), ("two@at@signs.com", Plain), ("@apple.com", Plain),
        ("hi@localhost", Plain), ("line one\nline two", Plain), ("#FF5733", Color),
        ("#0f0", Color), ("rgb(255, 87, 51)", Color), ("hsl(11, 100%, 60%)", Color),
        (long.as_str(), Plain),
    ];
    for (t, form) in rows {
        assert_eq!(text(t).text_form(), Some(form), "{t:.40}");
    }
    assert_eq!(image("/tmp/x.png").text_form(), None);
}
#[test]
fn text_that_isnt_ascii_is_classified_too() {
    for t in ["日本語", "né@", "ééééééé", "…", "“quote”"] {
        assert_eq!(text(t).text_form(), Some(TextForm::Plain), "{t}");
    }
}
#[test]
fn a_files_path_is_neither_prose_nor_a_colour_nor_a_link() {
    let f = file("/Users/me/apple.com/#FF5733.txt");
    assert_eq!((f.text_form(), f.color()), (None, None));
    assert!(!ClipFilter::Link.matches(&f) && !ClipFilter::Text.matches(&f) && ClipFilter::File.matches(&f));
}
#[test]
fn bare_hex_is_a_colour_and_keeps_its_text() {
    for t in ["FF5733", "abcdef", "12345a", " \t0aBcD0\n"] {
        let i = text(t);
        assert!(i.color().is_some() && ClipFilter::Color.matches(&i) && !ClipFilter::Text.matches(&i), "{t}");
        assert_eq!(i.plain_text(), Some(t));
    }
    for t in ["645075", "127606", "859367", "123456", "000000", " \t012345\n"] {
        let i = text(t);
        assert!(i.color().is_none() && ClipFilter::Text.matches(&i) && !ClipFilter::Color.matches(&i), "{t}");
        assert_eq!(i.plain_text(), Some(t));
    }
}
#[test]
fn file_kind_reads_the_ending_and_the_folder_flag() {
    use FileKind::*;
    let rows = [
        ("/a/b.mov", false, Movie),
        ("/a/b.png", false, Image),
        ("/a/b.pdf", false, Pdf),
        ("/a/b.m4a", false, Audio),
        ("/a/README", false, Other),
        ("/a/b", true, Folder),
        ("C:\\Pictures\\Shot.PNG", false, Image),
        ("C:\\a.png\\notes", false, Other),
        ("C:\\x\\.png", false, Other),
    ];
    for (path, folder, kind) in rows {
        assert_eq!(FileKind::of(path, folder), kind, "{path}");
    }
}
#[test]
fn enter_chords_trade_around_the_default() {
    use DefaultAction::*;
    let rows = [
        (Paste, [Paste, Copy, PastePlainText]),
        (Copy, [Copy, Paste, PastePlainText]),
        (PastePlainText, [PastePlainText, Copy, Paste]),
    ];
    for item in [text("hello"), file("/Users/me/report.pdf")] {
        for (default, expected) in rows {
            assert_eq!(Chord::ALL.map(|c| default.action(c, &item)), expected.map(Some), "{default:?}");
        }
    }
    for (default, first) in [(Paste, Paste), (Copy, Copy), (PastePlainText, Paste)] {
        let chords = Chord::ALL.map(|c| default.action(c, &image("/tmp/shot.png")));
        assert_eq!((chords[0], chords[2]), (Some(first), None), "{default:?}");
    }
}
#[test]
fn plain_text_is_the_text_or_a_path_but_never_an_image() {
    assert_eq!(text("hi").plain_text(), Some("hi"));
    assert_eq!(file("/a/b.pdf").plain_text(), Some("/a/b.pdf"));
    assert_eq!(image("/a/b.png").plain_text(), None);
}
#[test]
fn copy_text_is_offered_for_images_and_image_files() {
    let lost = ClipItem { image_path: None, ..image("") };
    let rows = [
        (image("/tmp/shot.png"), true),
        (lost, false),
        (text("hello"), false),
        (file("/Users/me/shot.png"), true),
        (file("/Users/me/notes.txt"), false),
        (file("/Users/me/report.pdf"), false),
    ];
    for (item, offered) in rows {
        assert_eq!(item.offers_text_extraction(), offered, "{item:?}");
    }
}
#[test]
fn quick_look_is_offered_for_what_can_be_previewed() {
    let rows = [
        (image("/tmp/shot.png"), true),
        (file("/Users/me/report.pdf"), true),
        (file("/Users/me/clip.mov"), true),
        (file("/Users/me/archive.zip"), false),
        (file("/Users/me/Documents"), false),
        (text("/Users/me/report.pdf"), false),
    ];
    for (item, offered) in rows {
        assert_eq!(item.offers_quick_look(), offered, "{item:?}");
    }
}

// ---- Paste Sequentially

struct Walk {
    history: Vec<Arc<ClipItem>>,
}
fn walk() -> Walk {
    let all = [text("newest"), image("/scratch/shot.png"), text("middle"), file("/scratch/report.pdf"), text("oldest")];
    Walk { history: all.into_iter().map(Arc::new).collect() }
}
fn ids(items: &[Arc<ClipItem>]) -> Vec<String> {
    items.iter().map(|i| i.id.clone()).collect()
}
fn pasted(s: &mut PasteSequence, live: &[Arc<ClipItem>]) -> Vec<String> {
    std::iter::from_fn(|| s.next(live)).map(|i| i.id.clone()).collect()
}
impl Walk {
    fn fresh(&self) -> PasteSequence {
        PasteSequence::new(&self.history, 1, 0.0)
    }
    fn pick(&self, order: &[usize]) -> Vec<Arc<ClipItem>> {
        order.iter().map(|i| self.history[*i].clone()).collect()
    }
}

#[test]
fn a_walk_pastes_every_kind_newest_first_and_stops() {
    let w = walk();
    let mut s = w.fresh();
    assert_eq!(pasted(&mut s, &w.history), ids(&w.history));
    assert!(s.next(&w.history).is_none());
    assert!(PasteSequence::new(&[], 1, 0.0).next(&[]).is_none());
}
#[test]
fn promotion_mid_walk_neither_repeats_nor_skips() {
    let w = walk();
    let mut s = w.fresh();
    s.next(&w.history);
    assert_eq!(pasted(&mut s, &w.pick(&[2, 0, 1, 3, 4])), ids(&w.pick(&[1, 2, 3, 4])));
}
#[test]
fn a_capture_mid_walk_waits_for_the_next_walk() {
    let w = walk();
    let mut live = vec![Arc::new(text("captured"))];
    live.extend(w.history.clone());
    assert_eq!(pasted(&mut w.fresh(), &live), ids(&w.history));
}
#[test]
fn deleted_and_cleared_entries_are_passed_over() {
    let w = walk();
    let left = w.pick(&[0, 1, 3, 4]);
    assert_eq!(pasted(&mut w.fresh(), &left), ids(&left));
    let mut s = w.fresh();
    s.next(&w.history);
    assert!(s.next(&[]).is_none());
}
#[test]
fn our_paste_keeps_the_walk_and_a_new_copy_ends_it() {
    let mut s = walk().fresh();
    s.record_paste(4, 0.0);
    assert!(s.continues(4, 0.0) && !s.continues(5, 0.0));
}
#[test]
fn a_blocked_press_retries_only_that_entry() {
    let w = walk();
    let mut s = w.fresh();
    s.next(&w.history);
    s.record_paste(2, 0.0);
    let live = w.pick(&[0, 2, 4]);
    assert_eq!(s.next(&live).unwrap().id, w.history[2].id);
    s.record_paste(3, 0.0);
    s.retry_last(3);
    assert!(s.is_settling(0.0) && s.continues(3, 1.0));
    assert_eq!(s.next(&live).unwrap().id, w.history[2].id);
    assert_eq!(s.next(&live).unwrap().id, w.history[4].id);
}
#[test]
fn a_late_failure_cannot_rewind_a_newer_paste() {
    let w = walk();
    let mut s = w.fresh();
    s.next(&w.history);
    s.record_paste(2, 0.0);
    s.next(&w.history);
    s.record_paste(3, 1.0);
    s.retry_last(2);
    assert_eq!(s.next(&w.history).unwrap().id, w.history[2].id);
}
#[test]
fn a_walk_times_out_from_its_last_paste_and_settles_first() {
    let mut s = walk().fresh();
    assert!(s.continues(1, IDLE_TIMEOUT - 1.0) && !s.continues(1, IDLE_TIMEOUT));
    s.record_paste(2, IDLE_TIMEOUT - 1.0);
    assert!(s.continues(2, 2.0 * (IDLE_TIMEOUT - 1.0)));
    let mut s = walk().fresh();
    s.record_paste(2, 0.0);
    assert!(s.is_settling(SETTLE_INTERVAL / 2.0) && !s.is_settling(SETTLE_INTERVAL));
}

// ---- Reading a copy

#[derive(Default)]
struct Board {
    files: Vec<String>,
    text: Option<String>,
    image: Option<Vec<u8>>,
    rtf: Option<String>,
    html: Option<String>,
}
impl Copied for Board {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }
    fn text(&self) -> Option<String> {
        self.text.clone()
    }
    fn image(&self) -> Option<ImageData> {
        self.image.clone().map(ImageData::Png)
    }
    fn has_image(&self) -> bool {
        self.image.is_some()
    }
    fn rtf(&self) -> Option<Vec<u8>> {
        self.rtf.clone().map(String::into_bytes)
    }
    fn html(&self) -> Option<String> {
        self.html.clone()
    }
}
fn capture(b: Board) -> Option<Captured> {
    read(&b, &|_| true)
}
fn words(t: &str) -> Option<Captured> {
    Some(Captured::Text(t.into()))
}

#[test]
fn a_copied_file_reads_as_its_path_never_its_name() {
    let b = Board { files: vec!["C:\\Screen Recording.mov".into()], text: Some("Screen Recording.mov".into()), ..Default::default() };
    assert_eq!(capture(b), Some(Captured::Files(vec!["C:\\Screen Recording.mov".into()])));
}
#[test]
fn several_files_read_back_reversed_up_to_the_cap() {
    let all: Vec<String> = (0..40).map(|i| format!("C:\\f{i}.txt")).collect();
    for count in [1, MAX_FILES - 1, MAX_FILES, MAX_FILES + 1, 40] {
        let mut expected = all[..count.min(MAX_FILES)].to_vec();
        expected.reverse();
        assert_eq!(durable_files(all[..count].to_vec(), &|_| true), expected);
    }
}
#[test]
fn rejected_files_use_up_no_room_and_looking_stops_at_the_cap() {
    let all: Vec<String> = (0..100).map(|i| i.to_string()).collect();
    let seen = std::cell::Cell::new(0);
    let kept = durable_files(all.clone(), &|_| {
        seen.set(seen.get() + 1);
        seen.get() > 40
    });
    let mut expected = all[40..40 + MAX_FILES].to_vec();
    expected.reverse();
    assert_eq!(kept, expected);
    assert_eq!(seen.get(), 40 + MAX_FILES);
}
#[test]
fn files_that_wont_stay_fall_through_to_the_rest_of_the_copy() {
    let b = || Board { files: vec!["C:\\Temp\\staged.png".into()], image: Some(vec![1]), ..Default::default() };
    assert_eq!(read(&b(), &|_| false), Some(Captured::Image(ImageData::Png(vec![1]))));
    assert_eq!(read(&Board { image: None, ..b() }, &|_| false), None);
    assert_eq!(read(&Board::default(), &|_| true), None);
}
#[test]
fn temporary_folders_and_the_copying_apps_own_beside_pixels_are_volatile() {
    let temp = vec!["C:\\Users\\me\\AppData\\Local\\Temp\\".to_string()];
    let packages = Some("C:\\Users\\me\\AppData\\Local\\Packages");
    let photo = "c:/users/ME/AppData/Local/Packages/Chat_abc/temp/photo.jpg";
    let staged = |path: &str, source: Option<&str>, pixels| is_volatile(path, &volatile_roots(&temp, packages, source, pixels));
    assert!(staged(photo, Some("Chat_abc!App"), true));
    assert!(!staged(photo, Some("Chat_abc!App"), false));
    assert!(!staged(photo, Some("c:\\windows\\explorer.exe"), true));
    assert!(!staged(photo, None, true));
    assert!(!staged("C:\\Users\\me\\Pictures\\photo.jpg", Some("Chat_abc!App"), true));
    assert!(staged("C:\\Users\\me\\AppData\\Local\\Temp\\x.png", None, false));
}
#[test]
fn text_comes_before_the_picture_of_it_and_long_text_is_left_out() {
    let sheet = Board { text: Some("a\tb".into()), image: Some(vec![1]), ..Default::default() };
    assert_eq!(capture(sheet), words("a\tb"));
    let blank = Board { text: Some(" \n".into()), image: Some(vec![1]), ..Default::default() };
    assert!(matches!(capture(blank), Some(Captured::Image(_))));
    let long = |n| Board { text: Some("é".repeat(n)), image: Some(vec![1]), ..Default::default() };
    assert!(matches!(capture(long(MAX_TEXT)), Some(Captured::Text(_))));
    assert_eq!(capture(long(MAX_TEXT + 1)), None);
}
#[test]
fn html_reads_as_its_text_without_its_style() {
    let html = "<style>p{}</style><p>brew update</p><div>ls &amp;&amp; pwd</div>";
    let read = |html: &str| capture(Board { html: Some(html.into()), ..Default::default() });
    assert_eq!(read(html), words("brew update\nls && pwd\n"));
    let windows = format!("Version:0.9\r\nStartHTML:0001\r\n<html><body>\r\n<!--StartFragment-->{html}<!--EndFragment-->\r\n</body></html>");
    assert_eq!(read(&windows), words("brew update\nls && pwd\n"));
    assert_eq!(read("<b>a</b>  b&nbsp;&#8364;&#x41; &nope; & <"), words("a b €A &nope; & "));
    assert_eq!(read(&"<p>x</p>".repeat(40_000)), None);
}
#[test]
fn broken_html_never_fails() {
    for html in ["<", "<!--", "<script", "<style>", "&", "&#xffffffff;", "日本<語", "Version:0.9 日本", "<pre>a  b\n", "</pre>é", "İ<b>İ</b>"] {
        html_text(html);
    }
}
#[test]
fn rtf_reads_as_its_text() {
    let read = |rtf: &str| capture(Board { rtf: Some(rtf.into()), ..Default::default() });
    let head = "{\\rtf1\\ansi{\\fonttbl{\\f0 Helvetica;}}{\\colortbl;\\red255\\green0\\blue0;}{\\*\\generator Riched20}";
    assert_eq!(read(&format!("{head}\\f0\\fs24 from rtf}}")), words("from rtf"));
    assert_eq!(read(&format!("{head}caf\\'e9 \\u8364? \\{{x\\}}\\par next}}")), words("café € {x}\nnext"));
    for broken in ["{\\rtf1", "\\'", "}}}", "\\u-10179?\\u-8704?", "\\u99999999999 x", "{\\*"] {
        rtf_text(broken.as_bytes());
    }
}
