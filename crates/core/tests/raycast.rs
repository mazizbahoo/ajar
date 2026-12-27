//! Reading a Raycast export: the container, what it is mapped to, and its clipboard.

use aes_gcm::aead::consts::U16;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{aes::Aes256, AesGcm, Nonce};
use ajar_core::backup::raycast::{self, Choice, Here, Import, RaycastError, Skipped};
use ajar_core::clipboard::store::ClipboardStore;
use ajar_core::clipboard::{ClipFilter, ClipItem, ClipKind};
use ajar_core::hotkeys::{vk, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::settings::Key;
use serde_json::{json, Value};
use std::io::Write;

const CLOCK: f64 = 1_700_000_000.0;

// ---- A container, sealed here so that no real export is kept

const PASSPHRASE: &str = "12345678";
const PAYLOAD: &str = r#"{"raycast_version":"1.104.24"}"#;
const GZIPPED_PAYLOAD: &str = "1f8b08000000000002ffab562a4aac4c4e2c2e892f4b2d2acecccf53b25232d4333430d1333251aa05006ff155481e000000";
const GZIPPED_HEADER: &str = "1f8b08000000000000ffab564a2c28084b2d2acecccf53b25232d233d033d53350d2514acd4b2eaa2c28010b572b659601258d0900a0aee2c49c1290310480522d506972466a6e22dc6ae35a00c6d2b25e8b000000";
/// Worked out before, for this password and salt.
const KEY: &str = "6bde995d0108cc306025fb76b772bf5bbf54dd40ccc5828e8233b5db6fbc72eb";
const PAYLOAD_START: usize = 12 + GZIPPED_HEADER.len() / 2;

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}
fn key() -> [u8; 32] {
    unhex(KEY).try_into().unwrap()
}
fn header(schema: i64) -> String {
    let (iv, salt) = ("33".repeat(16), "22".repeat(16));
    format!(r#"{{"appVersion":"2.0.5.0","encryption":{{"iv":"{iv}","salt":"{salt}"}},"schemaVersion":{schema}}}"#)
}
fn export_with(gzipped_header: &[u8]) -> Vec<u8> {
    let cipher = AesGcm::<Aes256, U16>::new(&key().into());
    let locked = cipher.encrypt(Nonce::<U16>::from_slice(&[0x33; 16]), unhex(GZIPPED_PAYLOAD).as_slice()).unwrap();
    let mut file = b"RAYCFG3\n".to_vec();
    file.extend((gzipped_header.len() as u32).to_le_bytes());
    file.extend(gzipped_header);
    file.extend(locked);
    file
}
fn export() -> Vec<u8> {
    export_with(&unhex(GZIPPED_HEADER))
}

#[test]
fn an_export_is_recognised_from_its_signature_alone() {
    for (bytes, expected) in [(&b"RAYCFG3\n"[..], true), (b"", false), (&[0xa5; 512], false), (b"RAYCFG3", false)] {
        assert_eq!(raycast::is_export(bytes), expected);
    }
}
#[test]
fn the_container_opens_to_its_payload() {
    let payload = raycast::decrypt_with(&export(), |salt| {
        assert_eq!(salt, &[0x22; 16]);
        key()
    });
    assert_eq!(payload.unwrap(), PAYLOAD.as_bytes());
    // With the key made from the password too.
    assert_eq!(raycast::decrypt(&export(), PASSPHRASE).unwrap(), PAYLOAD.as_bytes());
}
#[test]
fn a_wrong_key_is_told_as_a_wrong_passphrase() {
    assert_eq!(raycast::decrypt_with(&export(), |_| [0; 32]), Err(RaycastError::WrongPassphrase));
}
#[test]
fn a_file_without_its_first_byte_is_no_export() {
    assert_eq!(raycast::decrypt(&export()[1..], PASSPHRASE), Err(RaycastError::NotRaycast));
}
#[test]
fn an_unknown_schema_is_corrupt() {
    assert_eq!(raycast::gunzip(&unhex(GZIPPED_HEADER), 1024).unwrap(), header(3).as_bytes());
    let mut zip = flate2::write::GzEncoder::new(vec![], Default::default());
    zip.write_all(header(4).as_bytes()).unwrap();
    assert_eq!(raycast::decrypt(&export_with(&zip.finish().unwrap()), PASSPHRASE), Err(RaycastError::Corrupt));
}
#[test]
fn a_file_that_was_cut_says_what_it_can() {
    let file = export();
    for length in 0..PAYLOAD_START {
        let expected = if length < 8 { RaycastError::NotRaycast } else { RaycastError::Corrupt };
        assert_eq!(raycast::decrypt(&file[..length], ""), Err(expected), "{length}");
    }
}
#[test]
fn a_header_length_out_of_range_is_corrupt() {
    for length in [0u32, 1, 0x0010_0001, 0xffff_ffff] {
        let mut file = export();
        file[8..12].copy_from_slice(&length.to_le_bytes());
        assert_eq!(raycast::decrypt(&file, ""), Err(RaycastError::Corrupt), "{length}");
    }
}
#[test]
fn unpacking_refuses_other_bytes_and_keeps_to_its_limit() {
    let (zipped, limit) = (unhex(GZIPPED_PAYLOAD), PAYLOAD.len());
    assert_eq!(raycast::gunzip(&[0; 32], 1024), Err(RaycastError::Corrupt));
    assert_eq!(raycast::gunzip(&zipped, limit).unwrap(), PAYLOAD.as_bytes());
    assert_eq!(raycast::gunzip(&zipped, limit - 1), Err(RaycastError::TooLarge));
}

// ---- What it is mapped to

fn map(json: Value) -> Import {
    let app_at = |path: &str| (path == "C:/Apps/Paint.exe").then(|| "paint".to_owned());
    raycast::map(json.to_string().as_bytes(), &Here { now: CLOCK, file_exists: &|_| false, app_at: &app_at }).unwrap()
}
fn command(group: &str, name: &str, change: impl Fn(&mut Value)) -> Value {
    let mut hotkey = json!({
        "kind": { "type": "SingleStep", "shortcut": {
            "key": { "type": "LayoutIndependent", "code": 1 }, "modifiers": [{ "modifier": "Meta" }],
        } },
        "locality": "Global",
    });
    change(&mut hotkey);
    json!({ "extensionId": format!("e:r:{group}"), "id": format!("c:r:{group}::-::{name}"), "macosHotkey": hotkey })
}
fn on(group: &str, name: &str, code: Value) -> Value {
    command(group, name, |h| h["kind"]["shortcut"]["key"]["code"] = code.clone())
}
fn held(group: &str, name: &str, modifiers: &[&str]) -> Value {
    let all: Vec<Value> = modifiers.iter().map(|m| json!({ "modifier": m })).collect();
    command(group, name, |h| h["kind"]["shortcut"]["modifiers"] = all.clone().into())
}
fn mapped(commands: Vec<Value>, hyper: &str) -> Import {
    map(json!({
        "settings": { "general": { "hyperKeyCode": hyper, "hyperKeyIncludeShift": true }, "commands": commands },
        "snippets": { "snippets": [{ "title": "Signature", "text": "Sam", "keyword": "!sig" }] },
    }))
}
fn ctrl(key: u16) -> HotKeyBinding {
    HotKeyBinding::Combo(KeyShortcut::new(key, Modifiers::CTRL))
}

#[test]
fn shortcuts_keep_their_owner_and_only_what_was_chosen_comes() {
    let commands = vec![
        on("window-management", "leftHalf", 123.into()),
        on("window-management", "topRightQuarter", 124.into()),
        on("notes", "showNotes", 45.into()),
        on("file-search", "searchFiles", 3.into()),
        on("snippets", "searchSnippets", 1.into()),
        on("emoji-picker", "searchEmoji", 49.into()),
        on("clipboard-history", "history", 9.into()),
    ];
    let all = mapped(commands, "left_option");
    let shortcuts = all.clone().selecting(&[Choice::Shortcuts].into());
    let hot = shortcuts.backup.hotkeys.unwrap();
    let windows = hot.window_commands.unwrap();
    assert_eq!((windows["left-half"], windows["top-right-quarter"]), (ctrl(vk::LEFT), ctrl(vk::RIGHT)));
    let expected = [
        ("command:clipboard-history", b'V' as u16),
        ("command:search-emoji", vk::SPACE),
        ("command:search-files", b'F' as u16),
        ("command:search-snippets", b'S' as u16),
        ("command:show-notes", b'N' as u16),
    ];
    assert_eq!(hot.commands.unwrap(), expected.map(|(id, key)| (id.to_owned(), ctrl(key))).into());
    let settings = shortcuts.backup.settings.unwrap();
    assert_eq!(settings[Key::HyperKey.raw()], "leftAlt");
    assert_eq!(settings[Key::HyperKeyIncludesShift.raw()], true);
    assert_eq!(shortcuts.skipped, Skipped::default());
    assert!(shortcuts.snippets.is_empty());

    let snippets = all.selecting(&[Choice::Snippets].into());
    assert!(snippets.backup.settings.is_none() && snippets.backup.hotkeys.is_none());
    assert_eq!(snippets.snippets.len(), 1);
}
#[test]
fn a_hotkey_we_cannot_have_never_becomes_a_simpler_one() {
    let set = |at: &str, value: &str| command("notes", "showNotes", |h| *h.pointer_mut(at).unwrap() = value.into());
    let wrong = vec![
        held("notes", "showNotes", &["Meta", "Unknown"]),
        held("notes", "showNotes", &["Shift"]),
        held("notes", "showNotes", &[]),
        on("notes", "showNotes", 128.into()),
        on("notes", "showNotes", true.into()),
        set("/kind/type", "DoubleTap"),
        set("/locality", "Local"),
        set("/kind/shortcut/key/type", "LayoutDependent"),
        on("window-management", "unknown", 1.into()),
        on("notes", "leftHalf", 1.into()),
        on("third-party", "showNotes", 1.into()),
    ];
    let count = wrong.len();
    let result = mapped(wrong.into_iter().chain([json!({ "id": "no-shortcut" })]).collect(), "f8");
    assert_eq!((&result.backup.hotkeys, &result.backup.settings), (&None, &None));
    assert_eq!(result.skipped, Skipped { windows: 1, unsupported: count - 1, hyper_key: true, ..Default::default() });
    assert_eq!(result.selecting(&[Choice::Snippets].into()).skipped, Skipped::default());
}
#[test]
fn the_first_of_two_shortcuts_stays_and_a_missing_app_is_told() {
    let mut app = on("applications", "app", 1.into());
    app["id"] = "c:r:applications::*::application::=::/nonexistent/Some.app".into();
    let result = mapped(vec![on("notes", "showNotes", 45.into()), on("notes", "showNotes", 4.into()), app], "none");
    assert_eq!(result.backup.hotkeys.unwrap().commands.unwrap()["command:show-notes"], ctrl(b'N' as u16));
    assert_eq!(result.skipped, Skipped { duplicates: 1, unavailable_apps: 1, ..Default::default() });
    assert!(result.backup.settings.is_none());
}
#[test]
fn a_mac_s_modifiers_become_ours() {
    for (from, to) in [
        (&["Meta"][..], Modifiers::CTRL),
        (&["Ctrl"], Modifiers::CTRL),
        (&["Alt", "Shift"], Modifiers::ALT | Modifiers::SHIFT),
        // The two would fall together, so one of them is the Windows key.
        (&["Ctrl", "Meta"], Modifiers::CTRL | Modifiers::WIN),
        (&["Meta", "Ctrl", "Alt", "Shift"], Modifiers::hyper(true)),
    ] {
        let hot = mapped(vec![held("notes", "showNotes", from)], "none").backup.hotkeys.unwrap();
        let expected = HotKeyBinding::Combo(KeyShortcut::new(b'S' as u16, to));
        assert_eq!(hot.commands.unwrap()["command:show-notes"], expected, "{from:?}");
    }
}
#[test]
fn a_hotkey_of_raycast_s_windows_app_is_told_and_not_guessed() {
    let mut own = on("notes", "showNotes", 1.into());
    own["windowsHotkey"] = own["macosHotkey"].take();
    assert_eq!(mapped(vec![own], "none").skipped, Skipped { unsupported: 1, ..Default::default() });
}
#[test]
fn general_settings_apps_and_quicklinks_are_mapped() {
    let app = |order: Value, alias: &str, path: &str| {
        let id = format!("c:r:applications::*::application::=::{path}");
        json!({ "extensionId": "e:r:applications", "id": id, "favoriteOrder": order, "alias": alias })
    };
    let result = map(json!({
        "settings": {
            "general": {
                "openAtLogin": true, "showInMenuBar": false, "popToRootTimeout": 90, "windowMode": "compact",
                "globalHotkey": on("", "", 49.into())["macosHotkey"],
            },
            "commands": [app(1.into(), " pt ", "C:/Apps/Paint.exe"), app(0.into(), "gone", "/gone.app")],
        },
        "emoji": { "preferences": { "skinTone": "default" } },
        "quicklinks": { "quicklinks": [{ "name": "Search", "link": "https://example.com/?q={Query}" }] },
    }));
    let settings = result.backup.settings.unwrap();
    let expected = json!({
        "launchAtLogin": true, "showInMenuBar": false, "emojiSkinTone": "none", "popToRootTimeout": 90, "compactMode": true,
    });
    assert_eq!(Value::Object(settings), expected);
    assert_eq!(result.backup.hotkeys.unwrap().toggle_palette, Some(ctrl(vk::SPACE)));
    assert_eq!(result.backup.favorite_apps, Some(vec!["paint".to_owned()]));
    assert_eq!(result.backup.launcher_aliases, Some([("paint".to_owned(), "pt".to_owned())].into()));
    assert_eq!(result.quicklinks[0].link, "https://example.com/?q={argument}");
}
#[test]
fn content_that_is_no_object_is_corrupt() {
    let here = Here { now: CLOCK, file_exists: &|_| false, app_at: &|_| None };
    for content in ["[]", "no json"] {
        assert_eq!(raycast::map(content.as_bytes(), &here), Err(RaycastError::Corrupt));
    }
}

// ---- The clipboard

const EARLY: &str = "2001-01-01T00:00:00.123Z";
fn text(content: &str) -> Value {
    typed(content, "text/plain")
}
fn typed(content: &str, mime: &str) -> Value {
    json!({ "mimeType": mime, "content": content })
}
fn image(path: &str) -> Value {
    json!({ "mimeType": "image/png", "contentType": "url", "content": path })
}
fn dated(at: Value, pinned: Value, forms: &[Value]) -> Value {
    json!({ "createdAt": at, "pinned": pinned, "items": [{ "representations": forms }] })
}
fn entry(pinned: bool, forms: &[Value]) -> Value {
    dated(EARLY.into(), pinned.into(), forms)
}
fn clips(entries: Vec<Value>, existing: &[&str]) -> (Vec<ClipItem>, usize) {
    raycast::clipboard(&json!({ "clipboardEntries": entries }), CLOCK, &|p| existing.contains(&p))
}
fn only(entry: Value, existing: &[&str]) -> ClipItem {
    let (mut items, _) = clips(vec![entry], existing);
    assert_eq!(items.len(), 1);
    items.remove(0)
}

#[test]
fn text_and_pictures_that_exist_come_and_the_missing_are_counted() {
    let rich = [typed("<b>rich text</b>", "text/html"), typed("plain text", "text/plain;charset=utf-8"), image("/synthetic/text.png")];
    let all = vec![
        entry(true, &rich),
        entry(false, &[text("ordinary")]),
        entry(true, &[image("/synthetic/pin.png")]),
        entry(true, &[image("/synthetic/missing.png")]),
        entry(false, &[image("/synthetic/missing.png")]),
    ];
    let (items, missing) = clips(all, &["/synthetic/pin.png"]);
    let texts: Vec<_> = items.iter().map(|i| i.text.as_deref()).collect();
    let paths: Vec<_> = items.iter().map(|i| i.image_path.as_deref()).collect();
    assert_eq!(texts, [Some("plain text"), Some("ordinary"), None]);
    assert_eq!(paths, [None, None, Some("/synthetic/pin.png")]);
    assert_eq!(missing, 2);
    // Plain text wins even when the picture is there.
    let clip = only(entry(true, &rich), &["/synthetic/text.png"]);
    assert_eq!((clip.kind, clip.text.as_deref(), clip.image_path, clip.source), (ClipKind::Text, Some("plain text"), None, None));
}
#[test]
fn a_pin_keeps_the_date_it_was_copied() {
    let clip = only(entry(true, &[text("pinned")]), &[]);
    assert!((clip.created_at - 978_307_200.123).abs() < 0.000_001);
    assert_eq!(clip.pinned_at, Some(clip.created_at));
    let clip = only(dated("2001-01-02T00:00:00Z".into(), true.into(), &[image("/synthetic/pin.png")]), &["/synthetic/pin.png"]);
    assert_eq!((clip.kind, clip.text, clip.source), (ClipKind::Image, None, None));
    assert_eq!(clip.image_path.as_deref(), Some("/synthetic/pin.png"));
    assert_eq!((clip.created_at, clip.pinned_at), (978_393_600.0, Some(978_393_600.0)));
}
#[test]
fn empty_text_falls_through_to_the_picture() {
    let clip = only(entry(true, &[text(""), image("/synthetic/pin.png")]), &["/synthetic/pin.png"]);
    assert_eq!(clip.kind, ClipKind::Image);
}
#[test]
fn only_a_true_true_is_a_pin() {
    for pinned in [json!(null), json!(false), json!("true"), json!("false"), json!(0), json!(1), json!(42), json!(1.0), json!([]), json!({ "pinned": true })] {
        assert_eq!(only(dated(EARLY.into(), pinned.clone(), &[text("malformed")]), &[]).pinned_at, None, "{pinned}");
    }
}
#[test]
fn a_date_that_cannot_be_read_is_now() {
    for at in [json!("invalid"), json!(""), json!(null)] {
        let clip = only(dated(at, true.into(), &[text("fallback")]), &[]);
        assert_eq!((clip.created_at, clip.pinned_at), (CLOCK, Some(CLOCK)));
    }
}
#[test]
fn no_history_brings_nothing() {
    assert_eq!(raycast::clipboard(&Value::Null, CLOCK, &|_| false), (vec![], 0));
}
#[test]
fn old_pins_stay_and_old_copies_go() {
    let folder = tempfile::tempdir().unwrap();
    let open = || {
        let mut store = ClipboardStore::new(folder.path(), 90.0 * 86_400.0);
        store.open();
        store.load(CLOCK);
        store
    };
    let mut store = open();
    let at = |day: &str, pinned: bool, forms: &[Value]| dated(day.into(), pinned.into(), forms);
    let all = vec![
        at("2001-01-02T00:00:00Z", true, &[text("later pin")]),
        entry(true, &[text("earlier pin")]),
        entry(false, &[text("expired ordinary")]),
        at("2023-11-14T22:00:00Z", false, &[text("recent ordinary")]),
        at("2001-01-03T00:00:00Z", true, &[image("/synthetic/retained.png")]),
    ];
    let (items, _) = clips(all, &["/synthetic/retained.png"]);
    assert_eq!(ClipboardStore::import(store.path(), None, items), Some(5));
    let texts = |s: &ClipboardStore| -> Vec<String> { s.search("", ClipFilter::All).iter().filter_map(|i| i.text.clone()).collect() };
    store.load(CLOCK);
    store.prune(CLOCK);
    let kept = ["earlier pin", "later pin", "recent ordinary"];
    assert_eq!(texts(&store), kept);
    store.close();
    let store = open();
    assert_eq!(texts(&store), kept);
    let pins: Vec<_> = store.items().iter().filter(|i| i.pinned_at.is_some()).cloned().collect();
    assert_eq!(pins.len(), 3);
    assert!(pins.iter().all(|p| p.pinned_at == Some(p.created_at)));
    assert!(pins.iter().any(|p| p.image_path.as_deref() == Some("/synthetic/retained.png")));
}
