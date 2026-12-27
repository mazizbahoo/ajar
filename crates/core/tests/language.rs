//! The original's `LanguageTests`, on our catalogs.

use ajar_core::l10n::{chosen, language, name, set_language, tr, LANGUAGES};
use ajar_core::{counted, tr};
use std::sync::{Mutex, MutexGuard};

/// One language at a time: it is the whole process's.
static ONE: Mutex<()> = Mutex::new(());
fn speak(language: &str) -> MutexGuard<'static, ()> {
    let guard = ONE.lock().unwrap_or_else(|e| e.into_inner());
    set_language(language);
    guard
}

#[test]
fn a_stored_choice_reads_back_and_the_first_start_asks_the_computer() {
    let system = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for (stored, computer, expected) in [
        (None, &[][..], "en"),
        (Some(""), &[], "en"),
        (None, &["fr-FR"], "fr"),
        (None, &["it-IT", "fr-FR"], "en"),
        (Some("de"), &["fr-FR"], "de"),
        (Some(""), &["fr-FR"], "en"),
        (Some("de-DE"), &[], "de"),
        (Some("pt-BR"), &[], "pt"),
        (Some("pt-PT"), &[], "pt"),
        (Some("zh-Hans-CN"), &[], "zh-Hans"),
        (Some("it"), &[], "en"),
        // Windows names Chinese by the country.
        (None, &["zh-CN"], "zh-Hans"),
        (None, &["zh-TW"], "en"),
        (Some("klingon"), &[], "en"),
    ] {
        assert_eq!(chosen(stored, &system(computer)), expected, "{stored:?} {computer:?}");
    }
}
#[test]
fn each_language_is_its_own_and_names_itself() {
    for (raw, _) in LANGUAGES {
        assert_eq!((chosen(Some(raw), &[]), chosen(None, &[raw.to_owned()])), (raw, raw));
        let _guard = speak(raw);
        assert_eq!(language(), raw);
    }
    let titles: std::collections::HashSet<_> = LANGUAGES.iter().map(|l| l.1).collect();
    assert_eq!(titles.len(), LANGUAGES.len());
}
#[test]
fn plural_forms_are_selected_by_the_count() {
    for (raw, one, two) in [
        ("en", "1 window", "2 windows"),
        ("de", "1 Fenster", "2 Fenster"),
        ("es", "1 ventana", "2 ventanas"),
        ("fr", "1 fenêtre", "2 fenêtres"),
        ("ja", "1個のウインドウ", "2個のウインドウ"),
        ("ko", "윈도우 1개", "윈도우 2개"),
        ("pt", "1 janela", "2 janelas"),
        ("ru", "1 окно", "2 окна"),
        ("zh-Hans", "1 个窗口", "2 个窗口"),
    ] {
        let _guard = speak(raw);
        let windows = |n: usize| counted!(n, "%@ window", "%@ windows");
        assert_eq!((windows(1).as_str(), windows(2).as_str()), (one, two), "{raw}");
    }
    let _guard = speak("ru");
    let windows = |n: usize| counted!(n, "%@ window", "%@ windows");
    assert_eq!((windows(5).as_str(), windows(21).as_str(), windows(11).as_str()), ("5 окон", "21 окно", "11 окон"));
}
#[test]
fn terms_keep_their_meaning() {
    let _guard = speak("fr");
    assert_eq!(tr("Hide from Root Search"), "Masquer de la recherche principale");
    for (key, french) in [("Medium", "Moyenne"), ("Light", "Clair"), ("Dark", "Sombre"), ("Time", "Heure"), ("Center", "Centrer"), ("Untitled", "Sans titre")] {
        assert_eq!(tr(key), french);
    }
}
#[test]
fn values_and_our_own_name_survive_translation() {
    for (raw, _) in LANGUAGES {
        let _guard = speak(raw);
        let text = tr!("%@ is an unofficial port of Tinycast to Windows, changed in 2026. It is not made or endorsed by the people behind Tinycast.", "Desk");
        assert!(text.contains("Desk") && text.contains("Tinycast") && !text.contains("%@"), "{raw}: {text}");
        let about = name("About Ajar");
        assert!(about.contains("Ajar") && !about.contains('%'), "{raw}: {about}");
        assert_eq!(tr("Never written anywhere"), "Never written anywhere");
    }
}
#[test]
fn our_commands_are_found_in_english_too() {
    use ajar_core::launcher::{index::AppIndex, AppEntry, CommandId};
    let _guard = speak("de");
    let entry = AppEntry::command(CommandId::ClipboardHistory);
    assert_eq!((entry.name.as_str(), entry.alternate_titles.as_slice()), ("Zwischenablageverlauf", &["Clipboard History".to_owned()][..]));
    let _ = AppIndex::default();
}
