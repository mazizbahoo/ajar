//! Ported from `Tests/TinycastTests/Features/CustomCommands`, with Windows' own spellings added.

use ajar_core::custom_commands::console::{Decoder, Screen};
use ajar_core::custom_commands::editor::Draft;
use ajar_core::custom_commands::raycast::{command_at, scan, script_call};
use ajar_core::custom_commands::shell::{interpreter, launch, tail, Launch, Outcome, Termination};
use ajar_core::custom_commands::store::CommandStore;
use ajar_core::custom_commands::{Argument, CommandError, CustomCommand, SYMBOL};
use ajar_core::settings::Defaults;
use serde_json::json;
use std::collections::BTreeMap;

const HOME: &str = "/Users/me";

fn command(name: &str) -> CustomCommand {
    CustomCommand::new(name, "/usr/bin/true")
}
fn source() -> CustomCommand {
    CustomCommand {
        is_enabled: false,
        in_root_search: false,
        loads_profile: true,
        requires_confirmation: true,
        shows_confirmation: true,
        arguments: vec![Argument::new("Query", true)],
        shows_output: true,
        folder: Some("~/Documents".into()),
        icon: Some("hammer".into()),
        ..CustomCommand::new("Original", "printf '%s' \"$1\"")
    }
}
fn sleep_displays() -> CustomCommand {
    CustomCommand {
        requires_confirmation: true,
        ..CustomCommand::new("  Sleep Displays  ", "  /usr/bin/pmset displaysleepnow  ")
    }
}
fn blanks() -> CustomCommand {
    CustomCommand { arguments: vec![Argument::new("Kept", false), Argument::new("   ", false)], ..command("Blanks") }
}
fn store() -> (Defaults, CommandStore) {
    let mut d = Defaults::default();
    let s = CommandStore::load(&mut d);
    (d, s)
}
fn full() -> Draft {
    let mut e = Draft::new(None);
    e.value.name = "Test Command".into();
    e.value.command = "/usr/bin/true".into();
    (0..3).for_each(|_| e.add_argument());
    e
}
fn ids(e: &Draft) -> Vec<u64> {
    e.arguments.iter().map(|a| a.id).collect()
}

// ---- Editor

#[test]
fn a_new_editor_starts_on_its_name_with_the_usual_choices_and_cannot_save() {
    let e = Draft::new(None);
    assert_eq!(e.focused, "name");
    assert!(!e.can_save());
    let c = e.command();
    assert!(c.is_enabled && c.in_root_search);
    assert!(!c.loads_profile && !c.requires_confirmation && !c.shows_confirmation && !c.shows_output);
    assert!(c.arguments.is_empty() && c.folder.is_none() && c.icon.is_none());
}
#[test]
fn only_a_name_and_a_script_that_say_something_can_be_saved() {
    for (name, script, can) in [("   ", "/usr/bin/true", false), ("Test Command", "\n ", false), ("Test Command", "/usr/bin/true", true)] {
        let mut e = Draft::new(None);
        (e.value.name, e.value.command) = (name.into(), script.into());
        assert_eq!(e.can_save(), can);
    }
}
#[test]
fn shift_tab_wraps_to_the_last_option_and_tab_wraps_back() {
    let mut e = Draft::new(None);
    e.step(true);
    assert_eq!(e.focused, "output");
    e.step(false);
    assert_eq!(e.focused, "name");
}
#[test]
fn an_added_argument_has_the_caret_and_three_are_the_limit() {
    let mut e = full();
    let before = ids(&e);
    assert_eq!(e.focused, Draft::name_field(before[2]));
    e.add_argument();
    assert_eq!(ids(&e), before);
    assert!(!e.focus_order().contains(&"add".into()));
}
#[test]
fn a_removed_argument_hands_the_caret_on() {
    let mut e = full();
    let all = ids(&e);
    e.focused = format!("{}-remove", Draft::name_field(all[1]));
    e.remove_argument(all[1]);
    assert_eq!(ids(&e), [all[0], all[2]]);
    assert_eq!(e.focused, Draft::name_field(all[2]));
    assert!(e.focus_order().contains(&"add".into()));
    e.remove_argument(all[2]);
    e.remove_argument(all[0]);
    assert_eq!(e.focused, "add");
}
#[test]
fn editing_carries_every_field_the_id_and_the_switch() {
    let source = source();
    let mut e = Draft::new(Some(source.clone()));
    assert_eq!(e.command(), source);
    e.focused = "root".into();
    e.step(false);
    assert_eq!(e.focused, "profile");
    e.value.name = "Renamed".into();
    assert_eq!(e.command().id, source.id);
    assert!(!e.command().is_enabled);
}

// ---- Store

#[test]
fn adding_trims_and_keeps_the_flags() {
    let (mut d, mut s) = store();
    let added = s.add(&mut d, &sleep_displays()).unwrap();
    assert_eq!((&*added.name, &*added.command), ("Sleep Displays", "/usr/bin/pmset displaysleepnow"));
    assert!(added.requires_confirmation);
    assert_eq!(CustomCommand::id_of(&added.entry_id()), Some(added.id));
    assert_eq!(s.add(&mut d, &command("sleep displays")), Err(CommandError::DuplicateName));
}
#[test]
fn an_update_keeps_the_id_and_clears_what_it_leaves_out() {
    let (mut d, mut s) = store();
    let added = s.add(&mut d, &sleep_displays()).unwrap();
    let draft = CustomCommand { id: added.id, loads_profile: true, ..command("Sleep Screens") };
    s.update(&mut d, &draft).unwrap();
    let now = s.get(added.id).unwrap();
    assert_eq!(now.name, "Sleep Screens");
    assert!(now.loads_profile && !now.requires_confirmation);
}
#[test]
fn a_disabled_command_leaves_the_browser_and_a_hidden_one_stays() {
    let (mut d, mut s) = store();
    let id = s.add(&mut d, &command("Sleep Screens")).unwrap().id;
    s.set_in_root_search(&mut d, id, false);
    assert_eq!(s.matching("").len(), 1);
    assert!(!s.get(id).unwrap().in_root_search && s.get(id).unwrap().is_enabled);
    s.set_enabled(&mut d, id, false);
    assert!(s.matching("").is_empty());
    assert_eq!(s.get(id).unwrap().command, "/usr/bin/true");
    assert_eq!(CommandStore::load(&mut d), s, "both survive a restart");
}
#[test]
fn the_browser_searches_names_and_never_scripts() {
    let (mut d, mut s) = store();
    s.add(&mut d, &command("Sleep Screens")).unwrap();
    for (query, found) in [("  SCREENS\n", 1), ("/usr/bin/true", 0), ("No such command", 0)] {
        assert_eq!(s.matching(query).len(), found, "{query}");
    }
}
#[test]
fn an_import_keeps_every_flag_and_drops_what_is_blank() {
    let (mut d, mut s) = store();
    let all = CustomCommand { is_enabled: true, arguments: vec![Argument::new("  Query  ", true)], ..source() };
    s.replace(&mut d, &[all.clone()]);
    assert_eq!(s.all(), [CustomCommand { arguments: vec![Argument::new("Query", true)], ..all }]);
    s.replace(&mut d, &[blanks()]);
    assert_eq!(s.all()[0].arguments, [Argument::new("Kept", false)]);
}
#[test]
fn an_older_record_loads_switched_on_and_shown() {
    let (mut d, _) = store();
    d.set_raw("customCommands", json!([{ "id": "6F9619FF-8B86-4D01-B42D-00CF4FC964FF", "name": "Legacy", "command": "/usr/bin/true" }]));
    let s = CommandStore::load(&mut d);
    assert_eq!(s.all()[0].name, "Legacy");
    assert!(s.all()[0].is_enabled && s.all()[0].in_root_search);
}
#[test]
fn a_batch_is_one_change_without_names_that_are_taken() {
    let (mut d, mut s) = store();
    s.replace(&mut d, &[blanks()]);
    let before = d.revision;
    let added = s.add_all(&mut d, &["One", "blanks", "Two", "one"].map(command));
    assert_eq!((added, d.revision), (2, before + 1));
    let names: Vec<_> = s.all().iter().map(|c| &*c.name).collect();
    assert_eq!(names, ["Blanks", "One", "Two"]);
}
#[test]
fn an_icon_and_a_folder_are_trimmed_and_blank_ones_mean_none() {
    let (mut d, mut s) = store();
    let dressed = CustomCommand { folder: Some("  ~/Developer  ".into()), icon: Some("  hammer  ".into()), ..command("Iconned") };
    let bare = CustomCommand { folder: Some("   ".into()), ..command("Bare") };
    s.replace(&mut d, &[dressed, bare]);
    assert_eq!((s.all()[0].symbol(), s.all()[0].folder.as_deref()), ("hammer", Some("~/Developer")));
    assert_eq!((s.all()[1].symbol(), s.all()[1].folder.as_deref()), (SYMBOL, None));
}

// ---- Values

#[test]
fn values_come_in_order_and_a_required_blank_holds_the_run() {
    assert_eq!([0, 1].map(Argument::field_id), ["$1", "$2"]);
    let search = CustomCommand { arguments: vec![Argument::new("Query", false), Argument::new("Query", true)], ..command("Search") };
    let typed = |all: &[(&str, &str)]| all.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>();
    assert_eq!(search.positional(&typed(&[("$2", "swift")])), None);
    assert_eq!(search.positional(&typed(&[("$1", "google")])).unwrap(), ["google", ""]);
    assert_eq!(search.positional(&typed(&[("$2", "swift"), ("$1", "google")])).unwrap(), ["google", "swift"]);
    assert_eq!(command("Plain").positional(&typed(&[])), Some(vec![]));
}
#[test]
fn three_arguments_count_after_the_blanks_are_gone() {
    let all = ["a", " ", "b", "c", "d"].map(|n| Argument::new(n, false));
    let names: Vec<_> = Argument::sanitized(&all).into_iter().map(|a| a.name).collect();
    assert_eq!(names, ["a", "b", "c"]);
}

// ---- Raycast's scripts

const SHELL: &str = "#!/bin/bash\n\n# Required parameters:\n# @raycast.schemaVersion 1\n# @raycast.title Chrome CDP\n# @raycast.mode silent\n\n# Optional parameters:\n# @raycast.icon 📘\n# @raycast.needsConfirmation false\n\nCDP_PORT=9222\n# @raycast.mode fullOutput\n";
const APPLE: &str = "#!/usr/bin/osascript\n\n# @raycast.schemaVersion 1\n# @raycast.title Facebook\n# @raycast.mode fullOutput\n# @raycast.needsConfirmation true\n# @raycast.currentDirectoryPath ~/Sites\n# @raycast.argument1 { \"type\": \"text\", \"placeholder\": \"Profile\" }\n# @raycast.argument2 { \"type\": \"text\", \"placeholder\": \"Tab\", \"optional\": true }\n\ntell application id \"com.vivaldi.Vivaldi\"\n";

#[test]
fn directives_become_a_command() {
    let c = command_at("/Users/me/scripts/chrome cdp.sh", SHELL, "/Users/tests").unwrap();
    assert_eq!((&*c.name, &*c.command), ("Chrome CDP", r#"/bin/bash '/Users/me/scripts/chrome cdp.sh' "$@""#));
    assert!(!c.shows_output && !c.requires_confirmation);
    assert_eq!(c.folder.as_deref(), Some("/Users/me/scripts"));
    let c = command_at("/tmp/facebook.applescript", APPLE, HOME).unwrap();
    assert_eq!(c.command, r#"/usr/bin/osascript '/tmp/facebook.applescript' "$@""#);
    assert!(c.shows_output && c.requires_confirmation);
    assert_eq!(c.folder.as_deref(), Some("~/Sites"));
    assert_eq!(c.arguments, [Argument::new("Profile", false), Argument::new("Tab", true)]);
}
#[test]
fn a_file_without_an_interpreter_or_a_title_is_no_script_command() {
    assert_eq!(command_at("/tmp/notes.txt", "# @raycast.title Notes\n", HOME), None);
    assert_eq!(command_at("/tmp/helper.sh", "#!/bin/bash\n# @raycast.schemaVersion 1\necho hi\n", HOME), None);
}
#[test]
fn the_path_is_one_quoted_word() {
    let at = |path, source| command_at(path, source, HOME).unwrap().command;
    assert_eq!(at("/tmp/x.js", "#!/usr/bin/env node\n// @raycast.title Node\n"), r#"/usr/bin/env node '/tmp/x.js' "$@""#);
    assert_eq!(at("/tmp/it's here.sh", "#!/bin/zsh\n# @raycast.title Quoted\n"), r#"/bin/zsh '/tmp/it'\''s here.sh' "$@""#);
}
#[test]
fn on_windows_the_line_starts_the_program_by_its_name() {
    let at = |path, source| command_at(path, source, r"C:\Users\me").unwrap();
    let c = at(r"C:\Users\me\scripts\it's here.sh", "#!/bin/bash\n# @raycast.title Quoted\n");
    assert_eq!(c.command, r"& 'bash' 'C:\Users\me\scripts\it''s here.sh' @args");
    assert_eq!(c.folder.as_deref(), Some(r"~\scripts"));
    assert_eq!(script_call(&c.command).unwrap(), ["bash", r"C:\Users\me\scripts\it's here.sh"]);
    let c = at(r"D:\x.js", "#!/usr/bin/env node --no-warnings\n// @raycast.title Node\n");
    assert_eq!(c.command, r"& 'node' '--no-warnings' 'D:\x.js' @args");
    let c = at(r"D:\tidy.ps1", "# @raycast.title Tidy\n# @raycast.mode compact\nGet-ChildItem\n");
    assert_eq!((&*c.command, c.shows_output), (r"& 'D:\tidy.ps1' @args", true));
}
#[test]
fn a_folder_yields_its_scripts_in_name_order_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    std::fs::create_dir(dir.path().join("nested")).unwrap();
    write("b-second.sh", "#!/bin/bash\n# @raycast.title Second\n");
    write("a-first.sh", "#!/bin/bash\r\n# @raycast.title First\r\n");
    write("plain.txt", "just notes\n");
    write(".hidden.sh", "#!/bin/bash\n# @raycast.title Hidden\n");
    write("nested/linked.sh", "#!/bin/bash\n# @raycast.title Linked\n");
    write("long.sh", &format!("#!/bin/bash\n# @raycast.title Long\n# {}\n", "é".repeat(9000)));
    let names = || scan(dir.path(), HOME).into_iter().map(|c| c.name).collect::<Vec<_>>();
    assert_eq!(names(), ["First", "Second", "Long"]);
    #[cfg(unix)]
    {
        let link = |to: &str, at: &str| std::os::unix::fs::symlink(dir.path().join(to), dir.path().join(at)).unwrap();
        link("nested/linked.sh", "c-linked.sh");
        link("missing.sh", "d-dangling.sh");
        link("nested", "e-folder");
        assert_eq!(names(), ["First", "Second", "Linked", "Long"]);
        let linked = &scan(dir.path(), HOME)[2];
        assert!(linked.command.contains("c-linked.sh"), "it follows whatever the link points at");
    }
}

// ---- Starting

#[test]
fn values_never_enter_the_text() {
    let evil = vec!["; rm -rf ~".to_string(), String::new()];
    assert_eq!(launch("echo $1", &evil, true), Launch::PowerShell { text: "echo $1".into(), values: evil.clone(), loads_profile: true });
    let text = "#!/usr/bin/env python3 -u\nprint(1)";
    let Launch::Program { program, arguments, values, script } = launch(text, &evil, false) else { panic!() };
    assert_eq!((&*program, arguments, values, script.as_deref()), ("python3", vec!["-u".to_string()], evil.clone(), Some(text)));
    let Launch::Program { program, arguments, values, script } = launch(r"& 'bash' 'C:\a b.sh' @args", &evil, false) else { panic!() };
    assert_eq!((&*program, arguments, values, script), ("bash", vec![r"C:\a b.sh".to_string()], evil.clone(), None));
    for shell in [r"& 'C:\tidy.ps1' @args", "& 'a' @args; & 'b' @args", "& $tool @args", "& 'a", "& @args"] {
        assert!(matches!(launch(shell, &evil, false), Launch::PowerShell { .. }), "{shell}");
    }
}
#[test]
fn a_shebang_line_names_its_program() {
    assert_eq!(interpreter("#!/bin/bash -l\nls"), Some(("/bin/bash".into(), vec!["-l".into()])));
    assert_eq!(interpreter("#!\"C:\\Program Files\\node.exe\" --x\n"), Some((r"C:\Program Files\node.exe".into(), vec!["--x".into()])));
    assert_eq!(interpreter("#!/usr/bin/env -S deno run"), Some(("deno".into(), vec!["run".into()])));
    assert_eq!(interpreter("#!\nls"), None);
    assert_eq!(interpreter("ls"), None);
}
#[test]
fn the_report_is_the_last_line_that_says_something() {
    let of = |text: &str| Outcome { output: tail(text.as_bytes(), 4096), ..Outcome::new(Termination::Exited(0)) }.last_line();
    assert_eq!(of("first\nall done\n").as_deref(), Some("all done"));
    assert_eq!(of("only line\r\n\r\n\r\n").as_deref(), Some("only line"));
    assert_eq!(of(""), None);
    assert_eq!(tail("né".as_bytes(), 1), None, "half a character is none");
    assert_eq!(tail("né!".as_bytes(), 2).as_deref(), Some("!"));
}

// ---- What it prints

#[test]
fn a_character_cut_in_two_waits_for_its_other_half() {
    let mut d = Decoder::default();
    d.append(&[0x63, 0x61, 0x66, 0xC3]);
    assert!(d.can_flush());
    assert_eq!(d.take(true).as_deref(), Some("caf"));
    assert!(!d.can_flush());
    d.append(&[0xA9]);
    assert_eq!(d.take(true).as_deref(), Some("é"));
    d.append(b"one\ntw");
    assert_eq!(d.take(false).as_deref(), Some("one\n"));
    assert_eq!(d.take(false), None);
    d.append(&[0xC3]);
    assert_eq!(d.take(true).as_deref(), Some("tw"));
    assert_eq!(d.rest().as_deref(), Some("Ã"));
}
/// What is left on the page after the window has read it: a carriage return clears its line.
fn page(parts: &[&str]) -> String {
    let mut screen = Screen::new(20, 5);
    let mut page = String::new();
    let mut hidden = false;
    for c in parts.iter().map(|p| screen.feed(p)).collect::<String>().chars() {
        match c {
            '\x1b' => hidden = true,
            _ if hidden => hidden = c != 'm',
            '\r' => page.truncate(page.rfind('\n').map_or(0, |i| i + 1)),
            c => page.push(c),
        }
    }
    page
}
#[test]
fn a_painted_screen_reads_as_text() {
    assert_eq!(page(&["\x1b[?25l\x1b[2J\x1b[m\x1b[H\x1b]0;title\x07one\r\ntwo\x1b[?25h"]), "one\ntwo");
    assert_eq!(page(&["a\x1b[3Cb"]), "a   b", "skipped places are spaces");
    assert_eq!(page(&["one\x1b[4;3Htwo"]), "one\n\n\n  two", "and skipped rows are lines");
    assert_eq!(page(&["\r1%", "\r2%", "\r3%\r\n"]), "3%\n");
    assert_eq!(page(&["abcdef\x1b[1;3HX"]), "abXdef");
    assert_eq!(page(&["abcdef\r\x1b[Kxy"]), "xy");
    assert_eq!(page(&["abcdef\x1b[1;4H\x1b[3X\x1b[3C\r\ng"]), "abc\ng");
    assert_eq!(page(&["ab\x1b[", "2Cc"]), "ab  c", "a sequence may come in two parts");
    assert_eq!(page(&["a\tb"]), "a       b");
}
#[test]
fn a_line_wider_than_the_screen_stays_one_line() {
    let long = "0123456789".repeat(5);
    assert_eq!(page(&[&long, "\r\nnext"]), format!("{long}\nnext"));
    let many = (0..12).map(|i| format!("line {i}\r\n")).collect::<String>();
    assert_eq!(page(&[&many]), many.replace('\r', ""));
    assert_eq!(page(&["日本\x1b[1;5Hx"]), "日本x");
}
#[test]
fn colours_pass_through() {
    let mut s = Screen::new(80, 25);
    assert_eq!(s.feed("\x1b[1;31mred\x1b[0m plain\r\n"), "\x1b[1;31mred\x1b[0m plain\n");
}

/// At the bottom of its screen the console ends a full row, steps back to its last cell and writes it once more to
/// say that the line goes on.
#[test]
fn a_line_that_wraps_on_the_last_row_stays_one() {
    use ajar_core::custom_commands::console::Screen;
    let mut s = Screen::new(5, 3);
    let raw = "a\r\nb\r\nyyyyy\r\n\x1b[2;5Hyyyyyy\r\n\x1b[2;5Hyyy\r\nzzzzz\x1b[3;1H\nend\r\n";
    assert_eq!(s.feed(raw), "a\nb\nyyyyyyyyyyyy\nzzzzz\nend\n");
    // The same in single bytes, as slow output comes.
    let mut s = Screen::new(5, 3);
    assert_eq!(raw.chars().map(|c| s.feed(&c.to_string())).collect::<String>(), "a\nb\nyyyyyyyyyyyy\nzzzzz\nend\n");
    // One that ends with its row is over once something else follows.
    let mut s = Screen::new(5, 3);
    assert_eq!(s.feed("zzzzz\r\n\r\nx\r\nwwwww\r\n\x1b[31mred"), "zzzzz\n\nx\nwwwww\x1b[31m\nred");
}
