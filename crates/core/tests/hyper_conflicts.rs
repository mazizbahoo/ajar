//! What may take the Hyper Key first. The original's cases, on what Windows keeps instead of macOS.
use ajar_core::hotkeys::conflicts::*;

const CAPS: u16 = 0x14;
fn map(pairs: &[(u16, u16)]) -> Vec<u8> {
    let mut words = vec![0, 0, 0, 0, pairs.len() as u16 + 1, 0];
    words.extend(pairs.iter().flat_map(|p| [p.0, p.1]));
    words.extend([0, 0]);
    words.iter().flat_map(|w: &u16| w.to_le_bytes()).collect()
}

#[test]
fn a_remapped_caps_lock_is_seen_and_one_left_alone_is_not() {
    assert!(is_in_scancode_map(&map(&[(0x1D, 0x3A)]), CAPS), "to Ctrl");
    assert!(is_in_scancode_map(&map(&[(0x01, 0x1D), (0, 0x3A)]), CAPS), "to nothing");
    assert!(!is_in_scancode_map(&map(&[(0x3A, 0x1D)]), CAPS), "another key made into Caps Lock");
    assert!(!is_in_scancode_map(&map(&[(0x3A, 0x3A)]), CAPS), "itself");
    assert!(is_in_scancode_map(&map(&[(0x3A, 0xE01D)]), 0xA3));
    assert!(!is_in_scancode_map(&map(&[(0x3A, 0xE01D)]), 0xA2), "only the right one of the two");
}
#[test]
fn a_broken_map_says_nothing() {
    for bytes in [vec![], vec![0; 7], vec![0xFF; 20], map(&[(0x1D, 0x3A)])[..14].to_vec()] {
        assert!(!is_in_scancode_map(&bytes, CAPS), "{bytes:?}");
    }
}
#[test]
fn keyboard_manager_is_read() {
    let to = |from: &str, to: &str| format!(r#"{{"remapKeys":{{"inProcess":[{{"originalKeys":"{from}","newRemapKeys":"{to}"}}]}}}}"#);
    assert!(is_in_keyboard_manager(&to("20", "162"), CAPS));
    assert!(!is_in_keyboard_manager(&to("162", "20"), CAPS));
    assert!(!is_in_keyboard_manager(&to("20", "20"), CAPS));
    assert!(is_in_keyboard_manager(&to("17", "20"), 0xA3), "either Ctrl");
    assert!(!is_in_keyboard_manager("not json", CAPS));
}
#[test]
fn running_remappers_are_named_once() {
    let running = ["AutoHotkey64.exe", "autohotkeyU32.exe", "notepad.exe", "PowerToys.KeyboardManagerEngine.exe"];
    assert_eq!(remappers(running), ["AutoHotkey", "PowerToys Keyboard Manager"]);
    assert!(remappers(["PowerToys.exe"]).is_empty(), "without its keyboard part");
}
