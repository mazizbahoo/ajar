//! Finding, fetching and putting in place a newer version, on a made-up GitHub.

mod common;
use ajar_app::updates::{feed, Origin};
use ajar_app::{App, DataDir};
use ajar_core::launcher::commands::CommandId;
use ajar_core::settings::Key;
use ajar_core::updates::{signed_text, Channel};
use ajar_platform::fake::Fake;
use base64::Engine;
use common::{Rig, Shell};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const KEY: [u8; 32] = [7; 32];

struct Copy {
    r: Rig,
    folder: PathBuf,
}
/// A released copy of 0.1.0 with its own folder, which stays between starts.
fn copy(dir: tempfile::TempDir, version: &str) -> Copy {
    let folder = dir.path().join("program");
    std::fs::create_dir_all(&folder).unwrap();
    if !folder.join("ajar.exe").exists() {
        std::fs::write(folder.join("ajar.exe"), "old program").unwrap();
        std::fs::write(folder.join("LICENSE"), "old licence").unwrap();
    }
    let origin = Origin { channel: Channel::Beta, key: Some(SigningKey::from_bytes(&KEY).verifying_key().to_bytes()), folder: folder.clone(), arch: "x64" };
    let (shell, fake) = (Arc::new(Shell::default()), Arc::new(Fake::sample()));
    let app = App::new(fake.clone(), shell.clone(), DataDir::new(dir.path().join("data")).released(origin), version);
    app.with(|c| c.set_setting(Key::CompactMode, false.into()));
    Copy { r: Rig { app, shell, fake, _dir: dir }, folder }
}
fn fresh() -> Copy {
    copy(tempfile::tempdir().unwrap(), "0.1.0")
}
fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn whole() -> Vec<u8> {
    archive(&[("ajar.exe", "new program"), ("ajar-dictation.exe", "new ears"), ("LICENSE", "new licence"), ("portable", ""), ("../evil.txt", "no")])
}
impl Copy {
    fn publish(&self, version: &str, archive: &[u8], signed_with: [u8; 32]) {
        let name = format!("Ajar-{version}-x64.zip");
        let at = |n: &str| format!("https://example.invalid/{n}");
        let releases = json!([{ "tag_name": format!("v{version}"), "prerelease": true, "draft": false, "assets": [
            { "name": name, "size": archive.len(), "browser_download_url": at(&name) },
            { "name": format!("{name}.sig"), "size": 88, "browser_download_url": at(&format!("{name}.sig")) },
        ]}]);
        let signature = SigningKey::from_bytes(&signed_with).sign(signed_text(&name, archive).as_bytes());
        let signature = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());
        let mut pages = self.r.fake.pages.lock().unwrap();
        pages.insert(feed(), releases.to_string().into_bytes());
        pages.insert(at(&name), archive.to_vec());
        pages.insert(at(&format!("{name}.sig")), signature.into_bytes());
    }
    fn pill(&self) -> Value {
        self.r.view()["update"].clone()
    }
    #[track_caller]
    fn until_pill(&self, title: &str) {
        self.r.until(|r| r.view()["update"]["title"] == title);
    }
    fn ask(&self) {
        self.r.app.with(|c| c.run_command(CommandId::CheckForUpdates));
    }
    fn asked(&self) -> usize {
        self.r.fake.calls.lock().unwrap().iter().filter(|c| c.contains(&feed())).count()
    }
    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.folder.join(name)).unwrap_or_default()
    }
    fn huds(&self) -> String {
        self.r.shell.0.lock().unwrap().iter().filter(|e| e.starts_with("hud ")).cloned().collect::<Vec<_>>().join("\n")
    }
    fn names(&self) -> Vec<String> {
        let mut all: Vec<_> = std::fs::read_dir(&self.folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }
}

#[test]
fn an_update_is_found_fetched_and_put_in_place_on_the_way_out() {
    let c = fresh();
    c.publish("0.2.0", &whole(), KEY);
    c.ask();
    c.until_pill("v0.2.0");
    assert!(c.huds().contains("Checking for updates…"));
    assert_eq!((c.pill()["action"].as_str(), c.pill()["tone"].as_str()), (Some("Update"), Some("progress")));
    c.r.send("palette.update", json!({}));
    c.until_pill("Update ready");
    // Nothing changes while it runs.
    assert_eq!(c.read("ajar.exe"), "old program");
    c.r.send("palette.update", json!({}));
    assert!(c.r.shell.0.lock().unwrap().iter().any(|e| e == "relaunch"));
    c.r.app.install_staged_update();
    assert_eq!((c.read("ajar.exe"), c.read("ajar-dictation.exe"), c.read("LICENSE")), ("new program".into(), "new ears".into(), "new licence".into()));
    assert_eq!(c.names(), [".ajar-files", "LICENSE", "ajar-dictation.exe", "ajar.exe"], "no leftovers, no mark of the portable copy, nothing from outside");
    assert!(!Path::new(&c.folder).parent().unwrap().join("evil.txt").exists());
    assert!(c.r.fake.calls.lock().unwrap().iter().any(|l| l.starts_with("installed update") && l.ends_with("0.2.0")));

    // The next start says so once.
    let Copy { r, .. } = c;
    let next = copy(r._dir, "0.2.0");
    next.r.app.start(true);
    assert!(next.huds().contains("Updated to Ajar 0.2.0"));
    let again = copy(next.r._dir, "0.2.0");
    again.r.app.start(true);
    assert_eq!(again.huds(), "");
}

#[test]
fn an_older_start_says_that_the_update_did_not_get_its_place() {
    let c = fresh();
    c.publish("0.2.0", &whole(), KEY);
    c.ask();
    c.until_pill("v0.2.0");
    c.r.send("palette.update", json!({}));
    c.until_pill("Update ready");
    // Another installer was here meanwhile, so the attempt fails.
    std::fs::write(c.folder.join("ajar.exe"), "an even newer program").unwrap();
    c.r.app.install_staged_update();
    let Copy { r, .. } = c;
    let next = copy(r._dir, "0.1.0");
    next.r.app.start(true);
    assert!(next.huds().contains("Ajar 0.2.0 could not be installed."));
}

/// The computer may go off without asking anyone.
#[test]
fn an_update_nobody_tried_to_install_is_no_failure_and_leaves_nothing_behind() {
    let c = fresh();
    c.publish("0.2.0", &whole(), KEY);
    c.ask();
    c.until_pill("v0.2.0");
    c.r.send("palette.update", json!({}));
    c.until_pill("Update ready");
    let Copy { r, .. } = c;
    let next = copy(r._dir, "0.1.0");
    next.r.app.start(true);
    assert_eq!(next.huds(), "");
    assert!(!next.r._dir.path().join("data/Updates").exists());
}

#[test]
fn one_that_was_cancelled_does_not_get_in_the_way_of_the_next() {
    let c = fresh();
    c.publish("0.2.0", &whole(), KEY);
    c.ask();
    c.until_pill("v0.2.0");
    for _ in 0..5 {
        c.r.send("palette.update", json!({}));
        c.r.send("palette.updateLater", json!({}));
    }
    c.until_pill("v0.2.0");
    c.r.send("palette.update", json!({}));
    c.until_pill("Update ready");
    c.r.app.install_staged_update();
    assert_eq!(c.read("ajar.exe"), "new program");
    assert_eq!(c.read(".ajar-files"), "LICENSE\r\najar-dictation.exe\r\najar.exe\r\n", "for the uninstaller, which knows only its own version's");
}

#[test]
fn only_what_the_release_key_signed_is_installed() {
    let refused = |c: &Copy, words: &str| {
        c.ask();
        c.until_pill("v0.2.0");
        c.r.send("palette.update", json!({}));
        c.until_pill("Update failed");
        c.r.send("palette.update", json!({}));
        let message = c.r.app.with(|c| c.dialog().unwrap().message.clone().unwrap());
        assert!(message.contains(words), "{message}");
        c.r.app.install_staged_update();
        assert_eq!(c.read("ajar.exe"), "old program");
        assert_eq!(c.names(), ["LICENSE", "ajar.exe"]);
    };
    let c = fresh();
    c.publish("0.2.0", &whole(), [8; 32]);
    refused(&c, "is not signed");
    // Good bytes under another version's name are an old release passed off as a new one.
    let c = fresh();
    c.publish("0.1.5", &whole(), KEY);
    let old = c.r.fake.pages.lock().unwrap()["https://example.invalid/Ajar-0.1.5-x64.zip.sig"].clone();
    c.publish("0.2.0", &whole(), KEY);
    c.r.fake.pages.lock().unwrap().insert("https://example.invalid/Ajar-0.2.0-x64.zip.sig".into(), old);
    refused(&c, "is not signed");
    let c = fresh();
    c.publish("0.2.0", &whole(), KEY);
    c.r.fake.pages.lock().unwrap().remove("https://example.invalid/Ajar-0.2.0-x64.zip.sig");
    refused(&c, "is not signed");
    let c = fresh();
    c.publish("0.2.0", &archive(&[("readme.txt", "hello")]), KEY);
    refused(&c, "does not contain Ajar");
    let c = fresh();
    c.publish("0.2.0", b"no archive at all", KEY);
    refused(&c, "could not be expanded");
    let c = fresh();
    c.publish("0.2.0", &whole(), KEY);
    c.r.fake.pages.lock().unwrap().remove("https://example.invalid/Ajar-0.2.0-x64.zip");
    refused(&c, "The download did not finish.");
}

#[test]
fn a_changed_archive_or_a_changed_program_ends_it() {
    let ready = || {
        let c = fresh();
        c.publish("0.2.0", &whole(), KEY);
        c.ask();
        c.until_pill("v0.2.0");
        c.r.send("palette.update", json!({}));
        c.until_pill("Update ready");
        c
    };
    let c = ready();
    std::fs::write(c.r._dir.path().join("data/Updates/1/Ajar-0.2.0-x64.zip"), archive(&[("ajar.exe", "someone else's")])).unwrap();
    c.r.app.install_staged_update();
    assert_eq!(c.read("ajar.exe"), "old program");
    // Another installer was here meanwhile.
    let c = ready();
    std::fs::write(c.folder.join("ajar.exe"), "an even newer program").unwrap();
    c.r.app.install_staged_update();
    assert_eq!(c.read("ajar.exe"), "an even newer program");
}

#[test]
fn a_place_that_can_not_be_taken_leaves_everything_as_it_was() {
    let c = fresh();
    // A folder with something in it can't be cleared away for the file.
    std::fs::create_dir_all(c.folder.join("LICENSE.old/x")).unwrap();
    c.publish("0.2.0", &whole(), KEY);
    c.ask();
    c.until_pill("v0.2.0");
    c.r.send("palette.update", json!({}));
    c.until_pill("Update ready");
    c.r.app.install_staged_update();
    assert_eq!((c.read("ajar.exe"), c.read("LICENSE")), ("old program".into(), "old licence".into()));
    assert_eq!(c.names(), ["LICENSE", "LICENSE.old", "ajar.exe"]);
}

#[test]
fn later_means_later_and_asking_brings_it_back() {
    let c = fresh();
    c.publish("0.2.0", &whole(), KEY);
    c.ask();
    c.until_pill("v0.2.0");
    c.r.send("palette.updateLater", json!({}));
    assert_eq!(c.pill(), Value::Null);
    c.ask();
    c.until_pill("v0.2.0");
    c.r.send("palette.update", json!({}));
    c.until_pill("Update ready");
    c.r.send("palette.updateLater", json!({}));
    assert_eq!(c.pill(), Value::Null);
    // What is ready is shown again, not fetched again.
    let asked = c.asked();
    c.ask();
    c.until_pill("Update ready");
    assert_eq!(c.asked(), asked);
}

#[test]
fn without_a_newer_one_or_without_a_connection_it_says_so() {
    let c = fresh();
    c.ask();
    c.r.until(|_| c.huds().contains("Ajar could not reach GitHub."));
    c.publish("0.1.0", &whole(), KEY);
    c.ask();
    c.r.until(|_| c.huds().contains("Ajar is up to date"));
    assert_eq!(c.pill(), Value::Null);
}

#[test]
fn automatic_checks_ask_once_offer_once_and_stop_when_switched_off() {
    let c = fresh();
    c.publish("0.2.0", &whole(), KEY);
    c.r.app.with(|c| c.set_setting(Key::AutomaticallyCheckForUpdates, false.into()));
    c.r.app.with(|c| c.apply_update_checks(Duration::ZERO));
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(c.asked(), 0);
    assert!(!c.r._dir.path().join("data/update-check.json").exists());

    c.r.app.with(|c| c.set_setting(Key::AutomaticallyCheckForUpdates, true.into()));
    // It waits after the start.
    assert_eq!(c.asked(), 0);
    c.r.app.with(|c| c.apply_update_checks(Duration::ZERO));
    c.until_pill("v0.2.0");
    assert_eq!((c.asked(), c.huds()), (1, String::new()));
    c.r.send("palette.updateLater", json!({}));
    // What it knows is fresh, and it was offered already.
    c.r.app.with(|c| c.apply_update_checks(Duration::ZERO));
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!((c.asked(), c.pill()), (1, Value::Null));

    // The next start offers it from what was kept.
    let Copy { r, .. } = c;
    let next = copy(r._dir, "0.1.0");
    next.r.app.with(|c| c.apply_update_checks(Duration::ZERO));
    next.until_pill("v0.2.0");
    assert_eq!(next.asked(), 0);
    // By hand works with the automatic ones off, too.
    next.r.app.with(|c| c.set_setting(Key::AutomaticallyCheckForUpdates, false.into()));
    next.publish("0.3.0", &whole(), KEY);
    next.ask();
    next.until_pill("v0.3.0");
}

#[test]
fn a_local_build_neither_updates_nor_offers_to() {
    let r = Rig::expanded();
    assert!(!r.app.with(|c| c.offers(CommandId::CheckForUpdates)));
    r.app.with(|c| c.run_command(CommandId::CheckForUpdates));
    r.app.with(|c| c.apply_update_checks(Duration::ZERO));
    std::thread::sleep(Duration::from_millis(40));
    assert!(r.shell.0.lock().unwrap().iter().any(|e| e.contains("This is a local build")));
    assert!(!r.fake.calls.lock().unwrap().iter().any(|c| c.contains(&feed())));
    assert!(fresh().r.app.with(|c| c.offers(CommandId::CheckForUpdates)));
}

#[test]
fn about_says_where_it_stands() {
    let c = fresh();
    c.r.app.with(|c| c.open_settings(Some("about")));
    let status = |c: &Copy| c.r.app.with(|c| c.update_status());
    assert_eq!(status(&c), "Not checked yet");
    c.publish("0.1.0", &whole(), KEY);
    c.ask();
    c.r.until(|_| status(&c) == "Last checked just now");
    c.publish("0.2.0", &whole(), KEY);
    c.ask();
    c.r.until(|_| status(&c) == "Version 0.2.0 is available");
}
/// `scripts/release/sign.mjs` and the app have to mean the same thing by a signature.
#[test]
fn what_the_release_script_signs_is_accepted_here() {
    use ajar_core::updates::{is_signed, public_key};
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/release/sign.mjs");
    let run = |argument: &std::ffi::OsStr, key: &str| {
        let out = std::process::Command::new("node").arg(&script).arg(argument).env("AJAR_SIGNING_KEY", key).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let key = run("--new".as_ref(), "");
    let public = public_key(Some(run("--public".as_ref(), &key).trim())).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("Ajar-0.2.0-x64.zip");
    std::fs::write(&archive, whole()).unwrap();
    run(archive.as_os_str(), &key);
    let signature = std::fs::read(dir.path().join("Ajar-0.2.0-x64.zip.sig")).unwrap();
    assert!(is_signed("Ajar-0.2.0-x64.zip", &whole(), &signature, &public));
    assert!(!is_signed("Ajar-0.3.0-x64.zip", &whole(), &signature, &public));
}
/// Windows lets a program that runs be renamed but not written to, which is what the swap relies on.
#[cfg(windows)]
#[test]
fn a_program_that_is_running_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("program").join("ajar.exe");
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::copy(r"C:\Windows\System32\PING.EXE", &program).unwrap();
    let c = copy(dir, "0.1.0");
    let mut running = std::process::Command::new(&program).args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    c.publish("0.2.0", &whole(), KEY);
    c.ask();
    c.until_pill("v0.2.0");
    c.r.send("palette.update", json!({}));
    c.until_pill("Update ready");
    c.r.app.install_staged_update();
    assert_eq!(std::fs::read_to_string(&program).unwrap(), "new program");
    assert!(running.try_wait().unwrap().is_none());
    running.kill().unwrap();
    running.wait().unwrap();
}
