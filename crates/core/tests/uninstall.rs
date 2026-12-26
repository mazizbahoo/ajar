//! The original's UninstallTests, with the folders and names Windows has. Group containers, plug-ins and Full Disk
//! Access have no counterpart; what an installed app registers has no counterpart there.
use ajar_core::uninstall::*;
use std::collections::BTreeSet;

const HOME: &str = r"C:\Users\tester";
const ROAMING: &str = r"C:\Users\tester\AppData\Roaming";
const PROGRAMS: &str = r"C:\Program Files";
const APP: &str = r"C:\Program Files\Test App";

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}
fn own() -> Own {
    Own { id: "io.github.mazizbahoo.ajar".into(), executable: r"C:\Program Files\Ajar\ajar.exe".into() }
}
fn target(path: &str, id: Option<&str>, name: &str) -> Target {
    Target { path: path.into(), id: id.map(Into::into), name: name.into(), ..Default::default() }
}
fn identity(id: &str, name: &str, others: Others) -> Identity {
    Identity::make(&target(APP, Some(id), name), &others, &own()).unwrap()
}
fn alone(id: &str, name: &str) -> Identity {
    identity(id, name, Others::default())
}
fn folders() -> Folders {
    Folders {
        home: HOME.into(),
        data: strings(&[ROAMING, r"C:\Users\tester\AppData\Local", r"C:\ProgramData"]),
        shortcuts: vec![],
        programs: strings(&[PROGRAMS, r"C:\Users\tester\AppData\Local\Programs"]),
        windows: r"C:\Windows".into(),
    }
}

// ---- Ids

#[test]
fn an_id_claims_only_itself_and_its_children() {
    let channels = || Others { ids: strings(&["com.example.app", "com.example.app.beta", "com.example.app.dev"]), ..Default::default() };
    let books = || alone("com.apple.iBooksX", "Books");
    let stable = || identity("com.example.app", "Example", channels());
    let dev = || identity("com.example.app.dev", "Example Dev", channels());
    let vendor = || alone("com.adobe", "Vendor App");
    for (app, name, expected) in [
        (books(), "com.apple.iBooksX", true), (books(), "com.apple.iBooksX.CacheDelete", true), (books(), "com.apple.iBooks", false),
        (books(), "com.apple.iBooksXtra", false), (books(), "COM.Apple.IBOOKSX", true), (stable(), "com.example.app", true),
        (stable(), "com.example.app.dev", false), (stable(), "com.example.app.beta.ini", false), (stable(), "com.example.app.helper", true),
        (dev(), "com.example.app.dev", true), (dev(), "com.example.app", false), (vendor(), "com.adobe", true),
        (vendor(), "com.adobe.Photoshop", false),
    ] {
        assert_eq!(matches_id(name, &app), expected, "{name}");
    }
}
#[test]
fn endings_come_off_before_an_id_is_compared() {
    let bar = alone("com.foo.Bar", "Test App");
    for (name, expected) in [
        ("com.foo.Bar.ini", Some(Evidence::Id)), ("com.foo.Bar.json.lock", Some(Evidence::Id)), ("com.foo.bar.LOG", Some(Evidence::Id)),
        ("com.foo.BarHelper.ini", None), ("notcom.foo.Bar", None),
    ] {
        assert_eq!(evidence(name, &bar), expected, "{name}");
    }
    assert_eq!(matchable_forms("com.foo.Bar.exe"), ["com.foo.Bar.exe"], "a program is no leftover");
}

// ---- Names

#[test]
fn a_name_matches_only_exactly_and_where_it_is_safe() {
    let shared = Others { names: strings(&["Mail", "Notes"]), ..Default::default() };
    for (app, name, expected) in [
        (alone("net.freemacsoft.AppCleaner", "AppCleaner"), "AppCleaner", Some(Evidence::Name)),
        (alone("com.apple.iBooksX", "Books"), "Books Reader", None), (alone("com.other.BooksReader", "Books Reader"), "Books", None),
        (identity("com.third.Mailer", "Mail", shared), "Mail", None), (alone("com.third.Mailer", "Mail"), "Mail", Some(Evidence::Name)),
        (alone("com.foo.Go", "Go"), "Go", None), (alone("dev.zed.Zed", "Zed"), "Zed", Some(Evidence::Name)),
        (alone("dev.zed.Zed", "Zed"), "dev.zed.Zed-Preview", Some(Evidence::Id)),
        (identity("dev.zed.Zed", "Zed", Others { ids: strings(&["dev.zed.Zed", "dev.zed.Zed-Preview"]), ..Default::default() }), "dev.zed.Zed-Preview", None),
        (alone("com.foo.Prefs", "Preferences"), "Preferences", None), (alone("com.foo.Pack", "Packages"), "Packages", None),
        (alone("com.foo.Ms", "Microsoft"), "Microsoft", None),
    ] {
        assert_eq!(evidence(name, &app), expected, "{name}");
    }
}
#[test]
fn the_programs_file_name_counts_too_and_only_once() {
    let t = Target { executable: Some(r"C:\Program Files\Test App\Code.exe".into()), ..target(APP, None, "Visual Studio Code") };
    assert_eq!(Identity::make(&t, &Others::default(), &own()).unwrap().names(), ["visual studio code", "code"]);
    assert_eq!(safe_names(&[Some("AppCleaner"), Some("AppCleaner")], &Others::default()), ["appcleaner"]);
    assert!(safe_names(&[Some("update"), Some("launcher")], &Others::default()).is_empty(), "many programs have these");
}
#[test]
fn a_makers_folder_is_looked_into_and_never_taken() {
    let t = Target { publisher: Some("Google LLC".into()), ..target(APP, None, "Google Chrome") };
    let chrome = Identity::make(&t, &Others::default(), &own()).unwrap();
    assert!(is_vendor_folder("Google", &chrome) && !is_vendor_folder("Mozilla", &chrome));
    assert_eq!(evidence("Google", &chrome), None);
    assert!(matches_in_vendor_folder("Chrome", &chrome) && matches_in_vendor_folder("Google Chrome", &chrome));
    assert!(!matches_in_vendor_folder("DriveFS", &chrome));
    assert_eq!(evidence("Chrome", &chrome), None, "without its maker the short name says too little");
    // Another app of the maker's makes its name no name for one of them.
    let t = Target { publisher: Some("Zoom, Inc.".into()), ..target(APP, None, "Zoom") };
    assert_eq!(evidence("Zoom", &Identity::make(&t, &Others::default(), &own()).unwrap()), Some(Evidence::Name));
    let others = Others { publishers: strings(&["Zoom Inc"]), ..Default::default() };
    assert!(Identity::make(&t, &others, &own()).is_none());
    let t = Target { publisher: Some("Microsoft Corporation".into()), ..target(APP, None, "Word") };
    assert!(!is_vendor_folder("Microsoft", &Identity::make(&t, &Others::default(), &own()).unwrap()));
    for (publisher, folder) in [("Example GmbH & Co. KG", "example gmbh &"), ("Adobe Inc.", "adobe"), ("Limited", "limited"), ("JetBrains s.r.o.", "jetbrains s.r.o.")] {
        assert_eq!(vendor_folder(publisher), folder);
    }
}
#[test]
fn a_shortcut_belongs_to_the_app_only_by_where_it_leads() {
    let app = alone("com.foo.Bar", "Zed");
    for (to, expected) in [
        (r"C:\Program Files\Test App\bin\cli.exe", true), (r"c:\program files\TEST APP", true),
        (r"C:\Program Files\Test App 2\cli.exe", false), (r"C:\tools\zed.exe", false),
    ] {
        assert_eq!(leads_into(to, &app), expected, "{to}");
    }
}

// ---- Refusals

#[test]
fn we_refuse_our_own_uninstall_however_it_is_named() {
    let make = |t| Identity::make(&t, &Others::default(), &own());
    assert!(make(target(r"C:\Elsewhere", Some("io.github.mazizbahoo.ajar"), "Ajar")).is_none());
    assert!(make(target(r"C:\Program Files\Ajar", Some("com.impostor.app"), "Impostor")).is_none());
    let t = Target { executable: Some(own().executable.to_uppercase()), ..target(r"C:\Elsewhere", None, "Impostor") };
    assert!(make(t).is_none());
    assert!(make(target(r"C:\Program Files\Ajar Dev", Some("io.github.mazizbahoo.ajar.dev"), "Ajar Dev")).is_some());
    assert!(make(target(APP, None, "Go")).is_none(), "nothing could be told from another app");
}

// ---- Paths

#[test]
fn only_a_child_of_the_folder_apart_from_the_app_is_a_candidate() {
    let inside = |name: &str| format!(r"{ROAMING}\{name}");
    for (path, root, expected) in [
        (inside("TestApp"), ROAMING, true), (ROAMING.into(), ROAMING, false), (HOME.into(), r"C:\Users", false), (r"C:\".into(), ROAMING, false),
        (PROGRAMS.into(), "C:", false), (inside(r"Nested\Deeper"), ROAMING, false), (inside(r"..\..\Windows"), ROAMING, false),
        (APP.into(), PROGRAMS, false), (format!(r"{APP}\bin"), APP, false), ("TestApp".into(), "", false),
    ] {
        assert_eq!(is_acceptable(&path, root, HOME, APP), expected, "{path}");
    }
    assert_eq!(abbreviate(ROAMING, HOME), r"~\AppData\Roaming");
    assert_eq!((abbreviate(HOME, HOME), abbreviate(r"C:\ProgramData", HOME)), ("~".into(), r"C:\ProgramData".into()));
}

// ---- What may go

#[test]
fn a_row_is_locked_for_its_most_telling_reason() {
    let ok = Facts { exists: true, may_delete: true, ..Default::default() };
    for (facts, expected) in [
        (ok.clone(), Protection::Removable), (Facts::default(), Protection::Missing),
        (Facts { is_system: true, ..ok.clone() }, Protection::SystemProtected),
        (Facts { is_read_only_drive: true, ..ok.clone() }, Protection::SystemProtected),
        (Facts { may_delete: false, ..ok.clone() }, Protection::NotDeletable),
        (Facts { may_delete: false, is_system: true, ..ok }, Protection::SystemProtected),
    ] {
        assert_eq!(Protection::of(&facts), expected, "{facts:?}");
    }
    assert!(Protection::ALL.iter().all(|p| p.reason().is_none() == (*p == Protection::Removable)));
}

// ---- The plan

fn candidate(path: &str, protection: Protection, bytes: Option<u64>) -> Candidate {
    let size = bytes.map(|bytes| Size { bytes, is_lower_bound: false });
    Candidate { path: path.into(), name: path.into(), location: "~".into(), evidence: Evidence::Name, size, protection }
}
fn rows(a: Option<u64>, c: Option<u64>) -> Vec<Candidate> {
    use Protection::*;
    vec![candidate("/a", Removable, a), candidate("/b", SystemProtected, Some(20)), candidate("/c", Removable, c)]
}
fn checked(p: &Plan) -> Vec<String> {
    p.checked().into_iter().map(|c| c.path).collect()
}
#[test]
fn everything_that_can_go_is_checked_and_nothing_else_ever_is() {
    let mut p = Plan::new(rows(Some(10), Some(40)));
    assert_eq!((checked(&p), p.removable(), p.bytes()), (strings(&["/a", "/c"]), 2, 50));
    p.toggle("/b");
    p.toggle("/nope");
    assert_eq!(checked(&p), ["/a", "/c"]);
    p.toggle("/c");
    assert_eq!((checked(&p), p.bytes()), (strings(&["/a"]), 10));
    p.toggle("/c");
    assert_eq!(checked(&p), ["/a", "/c"]);
    let mut locked = rows(None, None);
    locked[0].protection = Protection::NotDeletable;
    assert_eq!(checked(&Plan::with_checked(locked, BTreeSet::from(["/a".into(), "/c".into()]))), ["/c"]);
    assert!(Plan::with_checked(rows(None, None), BTreeSet::new()).checked().is_empty());
}
#[test]
fn a_size_that_arrives_fills_only_its_own_row() {
    let mut p = Plan::new(rows(None, None));
    assert_eq!((checked(&p).len(), p.bytes()), (2, 0));
    p.set_size("/c", Size { bytes: 500, is_lower_bound: false });
    p.set_size("/nowhere", Size { bytes: 9, is_lower_bound: false });
    assert_eq!(p.candidates.iter().map(|c| c.size.map(|s| s.bytes)).collect::<Vec<_>>(), [None, Some(20), Some(500)]);
    assert_eq!(p.bytes(), 500);
    p.set_size("/a", Size { bytes: 7, is_lower_bound: true });
    assert_eq!(p.candidates[0].size.unwrap().text(), "≥ 7 bytes");
    assert_eq!(checked(&p), ["/a", "/c"]);
}
#[test]
fn nothing_of_one_app_is_ever_taken_for_anothers() {
    let apps = [
        ("com.apple.iBooksX", "Books"), ("com.apple.Safari", "Safari"), ("net.freemacsoft.AppCleaner", "AppCleaner"),
        ("com.google.Chrome", "Google Chrome"), ("com.microsoft.VSCode", "Visual Studio Code"), ("org.mozilla.firefox", "Firefox"),
        ("com.spotify.client", "Spotify"), ("com.tinyspeck.slackmacgap", "Slack"),
    ];
    for (id, name) in apps {
        let shapes = [id.to_owned(), format!("{id}.ini"), format!("{id}.helper"), id.to_lowercase(), name.into(), format!("{name}.log")];
        for (other_id, other_name) in apps.iter().filter(|a| a.0 != id) {
            let other = alone(other_id, other_name);
            assert!(shapes.iter().all(|s| evidence(s, &other).is_none()), "{name} matched {other_name}");
        }
    }
}

// ---- What an app registers

fn entry(name: &str, folder: Option<&str>, uninstall: &str) -> Registration {
    Registration { key: name.into(), name: name.into(), folder: folder.map(Into::into), uninstall: Some(uninstall.into()), ..Default::default() }
}
#[test]
fn an_entry_is_found_by_where_the_app_is_before_its_name() {
    let steam = r#""C:\Program Files\Steam\uninstall.exe""#;
    let game = r#""C:\Program Files\Steam\steam.exe" steam://uninstall/1"#;
    let all = [
        entry("Steam", None, steam), entry("Portal", Some(r"C:\Program Files\Steam\common\Portal"), game), entry("Half-Life", None, game),
        entry("Example 1.2.3 (x64)", None, "MsiExec.exe /I{1}"), entry("Example Tools", None, "MsiExec.exe /I{2}"),
        entry("Broad", Some(PROGRAMS), "MsiExec.exe /I{3}"),
        Registration { icon: Some(r#""C:\Odd\thing.exe",0"#.into()), ..entry("Odd Thing", None, "MsiExec.exe /I{4}") },
    ];
    let of = |name: &str, exe: &str| registration_of(&all, name, exe, &folders()).map(|r| r.name.clone());
    assert_eq!(of("Steam", r"C:\Program Files\Steam\steam.exe").as_deref(), Some("Steam"));
    assert_eq!(of("Portal", r"C:\Program Files\Steam\common\Portal\hl2.exe").as_deref(), Some("Portal"));
    assert_eq!(of("Unknown", r"C:\Program Files\Steam\other.exe"), None, "a guess could remove another app");
    assert_eq!(of("Example", r"C:\Program Files\Example\example.exe").as_deref(), Some("Example 1.2.3 (x64)"));
    assert_eq!(of("Whatever", r"C:\odd\THING.exe").as_deref(), Some("Odd Thing"));
    assert_eq!(of("Notepad", r"C:\Windows\notepad.exe"), None);
}
#[test]
fn the_uninstaller_that_asks_least_is_run() {
    let r = entry("A", None, r#""C:\A\unins000.exe""#);
    assert_eq!(r.command().as_deref(), Some(r#""C:\A\unins000.exe""#));
    let quiet = Registration { quiet_uninstall: Some(r#""C:\A\unins000.exe" /SILENT"#.into()), ..r.clone() };
    assert_eq!(quiet.command().as_deref(), Some(r#""C:\A\unins000.exe" /SILENT"#));
    let msi = Registration { key: r"HKLM\x\{AB-12}".into(), is_msi: true, ..r.clone() };
    assert_eq!(msi.command().as_deref(), Some("msiexec.exe /x {AB-12} /qb"));
    assert_eq!(Registration { uninstall: Some(" ".into()), ..r }.command(), None);
    for (line, program) in [
        (r#""C:\A b\u.exe" /S"#, r"C:\A b\u.exe"), (r"C:\A b\u.exe /S", r"C:\A b\u.exe"), ("rundll32 x,y", "rundll32"), ("", ""),
    ] {
        assert_eq!(program_of(line), program);
    }
}
#[test]
fn an_app_stands_for_its_own_folder_and_never_for_a_shared_one() {
    let path = |exe: &str, r: Option<&Registration>| app_path(exe, r, "Tides", &folders());
    let registered = entry("Tides", Some(r"C:\Program Files\Maker\Tides\"), "x");
    assert_eq!(path(r"C:\Program Files\Maker\Tides\bin\tides.exe", Some(&registered)), r"C:\Program Files\Maker\Tides");
    assert_eq!(path(r"C:\Program Files\Tides\tides.exe", None), r"C:\Program Files\Tides");
    assert_eq!(path(r"C:\Users\tester\Downloads\tides.exe", None), r"C:\Users\tester\Downloads\tides.exe");
    assert_eq!(path(r"C:\Users\tester\Tides\tides.exe", None), r"C:\Users\tester\Tides\tides.exe", "it may hold their own work");
    let broad = entry("Tides", Some(PROGRAMS), "x");
    assert_eq!(path(r"C:\Program Files\other\tides.exe", Some(&broad)), r"C:\Program Files\other\tides.exe");
}
#[test]
fn a_name_alone_never_leads_to_a_copy_that_stands_elsewhere() {
    let of = |r: Registration, exe: &str| registration_of(&[r], "Harbour", exe, &folders()).is_some();
    let portable = r"D:\Portable\harbour\harbour64.exe";
    assert!(!of(entry("Harbour", Some(r"C:\Program Files\Harbour"), "MsiExec.exe /I{1}"), portable));
    assert!(!of(entry("Harbour", None, r#""C:\Program Files\Harbour\uninstall.exe""#), portable));
    let icon = Registration { icon: Some(r"C:\Program Files\Harbour\harbour.exe,0".into()), ..entry("Harbour", None, "MsiExec.exe /I{1}") };
    assert!(!of(icon, portable));
    // Nothing says where it is, or what it says is no place of the app's own.
    assert!(of(entry("Harbour", None, "MsiExec.exe /I{1}"), portable));
    let cached = Registration { icon: Some(r"C:\Windows\Installer\{1}\icon.ico".into()), ..entry("Harbour", None, r#""C:\ProgramData\Package Cache\{1}\setup.exe" /uninstall"#) };
    assert!(of(cached, portable));
    // An uninstaller in a folder beside the program.
    assert!(of(entry("Harbour", None, r"D:\Games\Harbour\uninst\u.exe"), r"D:\Games\Harbour\harbour.exe"));
    assert!(of(entry("Harbour", None, r"D:\Games\Harbour\uninst\u.exe"), r"D:\Games\Harbour\bin\harbour.exe"));
}
#[test]
fn an_entry_tells_whether_it_goes_by_a_name() {
    let r = entry("Example 1.2.3 (x64)", None, "x");
    assert!(r.is_called("example") && !r.is_called("Example Tools") && !entry("Git", None, "x").is_called("Git Bash"));
}
#[test]
fn a_command_without_quotes_is_split_where_a_file_ends() {
    let files = [r"C:\Program Files\Foo\uninstall.bat", r"C:\Program.exe", r"C:\my.exe tools\u.exe"];
    let split = |line: &str| split_command(line, &|p| files.contains(&p)).map(|(a, b)| (a.to_owned(), b.to_owned()));
    let two = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
    assert_eq!(split(r"C:\Program Files\Foo\uninstall.bat /x"), two(files[0], "/x"));
    assert_eq!(split(r"C:\my.exe tools\u.exe /S"), two(files[2], "/S"));
    assert_eq!(split(r"C:\Program Files\Gone\uninstall.bat /x"), None, "a guess could start another program");
    assert_eq!(split(r#""C:\A b\u.exe" /S "D:\x y""#), two(r"C:\A b\u.exe", r#"/S "D:\x y""#));
    assert_eq!(split("MsiExec.exe /X{1}"), two("MsiExec.exe", "/X{1}"));
    assert_eq!(split(" "), None);
    assert_eq!(program_of(r"C:\Program Files\Foo\uninstall.bat /x"), files[0]);
}
