//! Two whole apps on two made-up computers that share a folder.
mod common;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::launcher::stores::{Aliases, Fallback, Favorites};
use ajar_core::quicklinks::Quicklink;
use ajar_core::settings::Key;
use ajar_core::sync::Category;
use ajar_platform::DiskChange;
use common::Rig;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct Pc(Rig);
impl std::ops::Deref for Pc {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.0
    }
}
impl Pc {
    fn new(name: &str) -> Self {
        let r = Rig::new();
        *r.fake.computer.lock().unwrap() = name.into();
        *r.fake.home.lock().unwrap() = format!("/home/{name}");
        let pc = Self(r);
        pc.set(Key::NotesEnabled, true.into());
        pc.set(Key::ClipboardEnabled, true.into());
        pc.set(Key::SnippetsEnabled, true.into());
        pc.set(Key::QuicklinksEnabled, true.into());
        pc.tell("ready", Value::Null);
        pc.tell("select", json!({ "tab": "folder-sync" }));
        pc
    }
    fn set(&self, key: Key, value: Value) {
        self.app.with(|c| c.set_setting(key, value));
    }
    fn get(&self, key: Key) -> Value {
        self.app.with(|c| c.defaults.get(key).clone())
    }
    fn tell(&self, intent: &str, args: Value) {
        self.app.handle("settings", &format!("settings.{intent}"), args).unwrap();
    }
    fn page(&self) -> Value {
        let all = self.shell.0.lock().unwrap();
        all.iter().rev().find_map(|e| e.strip_prefix("page ")).map_or(Value::Null, |p| serde_json::from_str(p).unwrap())
    }
    fn lines(&self) -> Vec<Value> {
        self.page()["groups"].as_array().unwrap().iter().flat_map(|g| g["lines"].as_array().unwrap().clone()).collect()
    }
    fn line(&self, title: &str) -> Value {
        self.lines().into_iter().find(|l| l["title"] == title).unwrap_or_else(|| panic!("no “{title}”"))
    }
    fn act(&self, title: &str, kind: &str, value: Value) {
        let line = self.line(title);
        let control = line["controls"].as_array().unwrap().iter().find(|c| c["k"] == kind).unwrap_or_else(|| panic!("no {kind} in {line}")).clone();
        self.tell("act", json!({ "id": control["id"], "value": value }));
    }
    /// Answers the question that is up.
    fn answer(&self, i: usize) -> Value {
        let asked = |r: &Rig| {
            let all = r.shell.0.lock().unwrap();
            all.iter().rev().find_map(|e| e.strip_prefix("dialog ")).map(|d| serde_json::from_str::<Value>(d).unwrap())
        };
        self.until(|r| asked(r).is_some_and(|d| !d.is_null()));
        let dialog = asked(self).unwrap();
        self.app.handle("dialog", "dialog.choose", json!({ "id": dialog["id"], "i": i })).unwrap();
        dialog
    }
    fn status(&self) -> String {
        self.lines().iter().find(|l| l["id"].as_str().unwrap().ends_with("/status")).map_or(String::new(), |l| l["title"].as_str().unwrap().into())
    }
    fn join(&self, shared: &std::path::Path) {
        self.set(Key::FolderSyncPath, shared.to_string_lossy().into_owned().into());
        self.act("Sync with a folder", "toggle", true.into());
        self.answer(0);
        self.settled();
    }
    fn settled(&self) {
        self.until(|r| Pc::is_up_to_date(r));
    }
    fn is_up_to_date(r: &Rig) -> bool {
        r.shell.0.lock().unwrap().iter().rev().find(|e| e.starts_with("page ")).is_some_and(|p| p.contains("Up to date") || p.contains("Waiting on this PC:"))
    }
    /// What Windows would tell of the shared folder.
    fn hears(&self) {
        self.fake.disk_changed(vec![DiskChange::Folder { path: "/".into(), recursive: true }]);
    }
    fn file(&self, name: &str) -> PathBuf {
        self._dir.path().join(name)
    }
}
struct Two {
    shared: tempfile::TempDir,
    a: Pc,
    b: Pc,
}
fn two() -> Two {
    Two { shared: tempfile::tempdir().unwrap(), a: Pc::new("Ann"), b: Pc::new("Bo") }
}
impl Two {
    fn join(&self) {
        self.a.join(self.shared.path());
        self.b.join(self.shared.path());
    }
    /// Until both agree, each hearing of what the other wrote.
    fn until(&self, f: impl Fn(&Pc, &Pc) -> bool) {
        let start = Instant::now();
        while !f(&self.a, &self.b) {
            assert!(start.elapsed() < Duration::from_secs(12), "waited too long: {} / {}", self.a.status(), self.b.status());
            self.a.hears();
            self.b.hears();
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
fn chord(key: u16) -> HotKeyBinding {
    HotKeyBinding::Combo(KeyShortcut { key, modifiers: Modifiers::CTRL | Modifiers::ALT })
}

#[test]
fn it_asks_for_a_folder_and_for_a_yes_before_anything_leaves_this_pc() {
    let t = two();
    *t.a.fake.chosen.lock().unwrap() = Some(t.shared.path().to_string_lossy().into_owned());
    t.a.act("Sync with a folder", "toggle", true.into());
    let asked = t.a.answer(1);
    assert_eq!(asked["title"], "Turn on Folder Sync?");
    assert_eq!(t.a.get(Key::FolderSyncEnabled), false);
    assert_eq!(std::fs::read_dir(t.shared.path()).unwrap().count(), 0);
    t.a.act("Sync with a folder", "toggle", true.into());
    t.a.until(|r| r.shell.0.lock().unwrap().iter().filter(|e| e.starts_with("dialog {")).count() > 1);
    t.a.answer(0);
    t.a.settled();
    assert!(t.shared.path().join("Ajar Sync/ajar-sync.json").exists());
    assert_eq!(t.a.line("")["controls"][0]["value"], "Ann");
}

#[test]
fn settings_content_and_lists_reach_the_other_pc() {
    let t = two();
    std::fs::create_dir_all(t.a.file("Snippets")).unwrap();
    std::fs::write(t.a.file("Snippets/hi.md"), "Hello there").unwrap();
    std::fs::create_dir_all(t.a.file("Notes")).unwrap();
    std::fs::write(t.a.file("Notes/Plan.md"), "# Plan\nfrom Ann").unwrap();
    std::fs::create_dir_all(t.b.file("Notes")).unwrap();
    std::fs::write(t.b.file("Notes/Plan.md"), "# Plan\nfrom Bo").unwrap();
    t.a.set(Key::EmojiGridColumns, 6.into());
    t.a.set(Key::FileSearchEnabled, true.into());
    let link = Quicklink::new("Docs", "https://example.com/{query}");
    t.a.app.with(|c| {
        c.quicklink_store().add(&link).unwrap();
        Aliases::set(&mut c.defaults, &link.entry_id(), "d");
        c.set_hotkey(HotKeyAction::Quicklink(link.id), Some(chord(0x44)));
        Favorites::replace(&mut c.defaults, vec![link.entry_id(), "/home/Ann/tools/x.exe".into()]);
        Fallback::set_enabled(&mut c.defaults, "run-shell-command", false);
    });
    t.b.app.with(|c| c.quicklink_store().add(&Quicklink::new("docs", "https://other.example")).unwrap());
    t.join();
    t.until(|_, b| b.app.with(|c| Aliases::get(&c.defaults, &link.entry_id()) == Some("d")));

    assert_eq!(t.b.get(Key::EmojiGridColumns), 6);
    // Each PC switches its own features.
    assert_eq!(t.b.get(Key::FileSearchEnabled), false);
    t.b.app.with(|c| {
        // The one of that name made way.
        assert_eq!(c.quicklink_store().all().iter().map(|q| q.id).collect::<Vec<_>>(), [link.id]);
        assert_eq!(c.shortcuts.keys.get(&HotKeyAction::Quicklink(link.id)), Some(chord(0x44)));
        assert_eq!(Favorites::keys(&c.defaults), [link.entry_id(), "/home/Bo/tools/x.exe".into()]);
    });
    assert_eq!(std::fs::read_to_string(t.b.file("Snippets/hi.md")).unwrap(), "Hello there");
    assert_eq!(std::fs::read_to_string(t.b.file("Notes/Plan.md")).unwrap(), "# Plan\nfrom Ann");
    assert_eq!(std::fs::read_to_string(t.b.file("Notes/Plan (This PC).md")).unwrap(), "# Plan\nfrom Bo");
    t.until(|a, _| a.file("Notes/Plan (This PC).md").exists());

    // Deleted there, it goes here too, with its shortcut.
    t.b.app.with(|c| c.quicklink_store().remove(link.id).unwrap());
    t.until(|a, _| a.app.with(|c| c.quicklink_store().all().is_empty()));
    assert_eq!(t.a.app.with(|c| c.shortcuts.keys.get(&HotKeyAction::Quicklink(link.id))), None);
}

#[test]
fn the_clipboard_syncs_only_where_it_is_ticked() {
    let t = two();
    let copy = |pc: &Pc, text: &str, at: f64| pc.app.with(|c| c.clip.store.add_text(text, Some("app"), at));
    let now = t.a.app.with(|c| c.now()).floor();
    copy(&t.a, "secret plan", now - 100.0);
    let blob = t.a.app.with(|c| c.clip.store.images_dir().join(format!("{}.png", uuid::Uuid::new_v4())));
    std::fs::create_dir_all(blob.parent().unwrap()).unwrap();
    std::fs::write(&blob, b"\x89PNG\nnot { a line").unwrap();
    t.a.app.with(|c| {
        c.clip.store.add_image(&blob, None, 0, now - 50.0);
    });
    t.join();
    let everything = std::fs::read_dir(t.shared.path().join("Ajar Sync/Items")).unwrap().flatten().map(|e| std::fs::read(e.path()).unwrap());
    assert!(!everything.into_iter().any(|d| String::from_utf8_lossy(&d).contains("secret plan")));

    for pc in [&t.a, &t.b] {
        for title in ["Clipboard Text", "Clipboard Images"] {
            pc.act(title, "check", true.into());
        }
    }
    let count = |pc: &Pc| pc.app.with(|c| c.clip.store.items().len());
    t.until(|_, b| count(b) == 2);
    let item = t.b.app.with(|c| c.clip.store.items()[0].clone());
    assert_eq!(std::fs::read(item.image_path.as_ref().unwrap()).unwrap(), b"\x89PNG\nnot { a line");
    let texts: Vec<_> = t.b.app.with(|c| c.clip.store.items().iter().map(|i| (i.text.clone(), i.created_at)).collect());
    assert_eq!(texts, [(None, now - 50.0), (Some("secret plan".into()), now - 100.0)]);

    let asks = |pc: &Pc| {
        pc.app.with(|c| c.delete_all_clips());
        pc.answer(0)["message"].as_str().unwrap().to_owned()
    };
    assert!(asks(&t.b).contains("on every PC"));
    t.until(|a, _| count(a) == 0);
}

#[test]
fn a_shortcut_waits_for_its_snippet_and_one_in_use_stays() {
    let t = two();
    t.b.set(Key::SnippetsEnabled, false.into());
    std::fs::create_dir_all(t.a.file("Snippets")).unwrap();
    std::fs::write(t.a.file("Snippets/hi.md"), "Hello").unwrap();
    let on = |pc: &Pc| format!("snippet:{}", pc.file("Snippets").join("hi.md").to_string_lossy());
    t.a.until(|r| r.app.with(|c| c.snippets.library.snippets.len()) == 1 || { r.fake.disk_changed(vec![DiskChange::Folder { path: "/".into(), recursive: true }]); false });
    t.a.app.with(|c| {
        Aliases::set(&mut c.defaults, &on(&t.a), "hi");
        c.set_hotkey(HotKeyAction::from_entry_id(&on(&t.a)).unwrap(), Some(chord(0x48)));
    });
    let taken = Quicklink::new("Home", "https://example.com");
    t.b.app.with(|c| {
        c.quicklink_store().add(&taken).unwrap();
        c.set_hotkey(HotKeyAction::Quicklink(taken.id), Some(chord(0x48)));
    });
    t.join();
    assert!(t.b.status().starts_with("Waiting on this PC: "), "{}", t.b.status());
    assert!(t.b.lines().iter().any(|l| l["title"] == "Finish setup on this PC"));
    t.b.set(Key::SnippetsEnabled, true.into());
    t.until(|_, b| b.app.with(|c| Aliases::get(&c.defaults, &on(b)) == Some("hi")));
    // Its keys belong to something here already.
    assert_eq!(t.b.app.with(|c| c.shortcuts.keys.get(&HotKeyAction::from_entry_id(&on(&t.b)).unwrap())), None);
    assert_eq!(t.b.app.with(|c| c.shortcuts.keys.get(&HotKeyAction::Quicklink(taken.id))), Some(chord(0x48)));
}

#[test]
fn a_pc_can_be_renamed_and_removed_and_the_data_deleted() {
    let t = two();
    t.join();
    t.until(|a, _| a.page().to_string().contains("\"title\":\"Bo\""));
    let field = t.b.lines().into_iter().find(|l| l["controls"][0]["k"] == "name").unwrap();
    t.b.tell("act", json!({ "id": field["controls"][0]["id"], "value": "Kitchen" }));
    t.until(|a, _| a.page().to_string().contains("\"title\":\"Kitchen\""));

    t.a.act("Kitchen", "button", Value::Null);
    assert_eq!(t.a.answer(0)["title"], "Remove Kitchen?");
    t.until(|_, b| b.get(Key::FolderSyncEnabled) == false);
    assert_eq!(t.b.status(), "This PC was removed from Folder Sync on another PC.");

    // On again it is back, under its own name.
    t.b.join(t.shared.path());
    t.until(|a, _| a.page().to_string().contains("\"title\":\"Kitchen\""));
    t.b.act("Delete Synced Data", "button", Value::Null);
    t.b.answer(0);
    t.until(|a, b| a.get(Key::FolderSyncEnabled) == false && b.get(Key::FolderSyncEnabled) == false);
    assert_eq!(t.a.status(), "Folder Sync was turned off because its data in the folder was deleted.");
    assert_eq!(std::fs::read_dir(t.shared.path().join("Ajar Sync/Items")).unwrap().count(), 0);
}

#[test]
fn the_folder_going_away_is_told_and_sync_goes_on_when_it_is_back() {
    let t = two();
    t.a.set(Key::EmojiGridColumns, 6.into());
    t.join();
    let (ours, away) = (t.shared.path().join("Ajar Sync"), t.shared.path().join("away"));
    std::fs::rename(&ours, &away).unwrap();
    t.until(|a, _| a.status() == "Can't find the sync folder. Sync resumes when it's back.");
    t.a.set(Key::EmojiGridColumns, 9.into());
    std::fs::rename(&away, &ours).unwrap();
    t.a.act("Can't find the sync folder. Sync resumes when it's back.", "button", Value::Null);
    t.until(|_, b| b.get(Key::EmojiGridColumns) == 9);
}

#[test]
fn what_is_off_is_neither_sent_nor_taken() {
    let t = two();
    t.a.act("Appearance", "check", false.into());
    assert!(!t.a.app.with(|c| c.defaults.get(Key::FolderSyncDisabledCategories).to_string()).is_empty());
    assert_eq!(t.a.get(Key::FolderSyncDisabledCategories), json!([Category::Appearance.raw()]));
    t.a.set(Key::Appearance, "dark".into());
    t.a.set(Key::EmojiGridColumns, 6.into());
    t.join();
    t.until(|_, b| b.get(Key::EmojiGridColumns) == 6);
    assert_ne!(t.b.get(Key::Appearance), "dark");
}

#[test]
fn it_goes_on_after_a_restart_without_asking() {
    let shared = tempfile::tempdir().unwrap();
    let a = Pc::new("Ann");
    a.join(shared.path());
    let Pc(Rig { app, _dir: dir, .. }) = a;
    app.flush();
    drop(app);
    let r = Pc(Rig::on(dir));
    r.tell("ready", Value::Null);
    r.tell("select", json!({ "tab": "folder-sync" }));
    r.settled();
    let marker = std::fs::read_to_string(shared.path().join("Ajar Sync/ajar-sync.json")).unwrap();
    assert!(marker.contains("schemaVersion"));
    assert_eq!(std::fs::read_dir(r.file("Sync")).unwrap().count(), 1);
}
#[test]
fn quicklinks_of_one_name_made_on_both_pcs_leave_one_and_not_none() {
    let t = two();
    t.join();
    let add = |pc: &Pc, link: &str| {
        let q = Quicklink::new("GitHub", link);
        pc.app.with(|c| c.quicklink_store().add(&q).unwrap());
    };
    add(&t.a, "https://a.example");
    add(&t.b, "https://b.example");
    let links = |pc: &Pc| pc.app.with(|c| c.quicklink_store().all().iter().map(|q| q.link.clone()).collect::<Vec<_>>());
    t.until(|a, b| links(a) == links(b) && links(a).len() == 1);
    // And it stays so.
    for _ in 0..15 {
        t.a.hears();
        t.b.hears();
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!((links(&t.a).len(), links(&t.b).len()), (1, 1));
    }
}
#[test]
fn another_snippets_folder_takes_no_shortcut_from_the_other_pc() {
    let t = two();
    t.join();
    std::fs::create_dir_all(t.a.file("Snippets")).unwrap();
    std::fs::write(t.a.file("Snippets/sign.md"), "Best wishes").unwrap();
    let row = |pc: &Pc| format!("snippet:{}", pc.file("Snippets").join("sign.md").to_string_lossy());
    t.a.hears();
    t.a.until(|r| r.app.with(|c| c.snippets.library.snippets.len()) == 1);
    let id = row(&t.a);
    t.a.app.with(|c| Aliases::set(&mut c.defaults, &id, "sg"));
    t.until(|_, b| b.app.with(|c| Aliases::get(&c.defaults, &row(b)).is_some_and(|a| a == "sg")));
    let other = t.a.file("Other snippets");
    std::fs::create_dir_all(&other).unwrap();
    t.a.set(Key::SnippetsFolder, other.to_string_lossy().into_owned().into());
    for _ in 0..20 {
        t.a.hears();
        t.b.hears();
        std::thread::sleep(Duration::from_millis(150));
    }
    assert!(t.b.app.with(|c| Aliases::get(&c.defaults, &row(&t.b)).is_some_and(|a| a == "sg")));
}
/// Presets, chats and servers of a chat travel; trust and credentials don't, and what waits for AI waits.
#[test]
fn what_ai_was_given_reaches_the_other_pc() {
    use ajar_core::ai::chat::{ChatMessage, Session};
    use ajar_core::ai::{presets::Preset, Role};
    use ajar_core::mcp::{Server, Transport, Trust};
    use ajar_core::quick_actions::Custom;
    let t = two();
    t.join();
    t.a.set(Key::AiEnabled, true.into());
    t.a.set(Key::QuickActionsEnabled, true.into());
    let own = Custom::new("Shorter", "Make it shorter.", 1.0);
    let row = own.entry_id();
    t.a.app.with(|c| {
        c.ai.presets.add(Preset::new("Pirate", "Talk like a pirate.", 1.0)).unwrap();
        c.save_own_action(own, true, None).unwrap();
        Aliases::set(&mut c.defaults, &row, "sh");
        let mut server = Server::new("Files", Transport::Http { url: "https://files.example/mcp".into(), header_name: "Authorization".into() });
        server.trust = Trust::Always;
        c.apply_synced_mcp(server.clone());
        c.mcp.servers[0].trust = Trust::Always;
        let mut session = Session::new(5.0);
        session.append(ChatMessage::new(Role::User, "Is it so", 5.0));
        assert!(c.ai.history.save(&session));
    });
    t.until(|_, b| b.app.with(|c| c.quick.own.all.len() == 1 && c.mcp.servers.len() == 1 && Aliases::get(&c.defaults, &row).is_some_and(|a| a == "sh")));
    // Whoever writes to the folder could name any address or command, so nothing runs before it is allowed on this PC.
    assert_eq!(t.b.app.with(|c| c.mcp.servers[0].trust), Trust::Never);
    assert!(t.b.app.with(|c| c.ai.history.conversations.is_empty() && c.ai.presets.all.is_empty()));
    t.b.set(Key::AiEnabled, true.into());
    t.until(|_, b| b.app.with(|c| c.ai.history.conversations.len() == 1 && c.ai.presets.all.len() == 1));
    let id = t.a.app.with(|c| c.quick.own.all[0].id);
    t.b.app.with(|c| c.delete_own_action(id));
    t.until(|a, _| a.app.with(|c| c.quick.own.all.is_empty()));
}

/// A folder others can write to must not decide what runs here, nor where this PC's credentials go.
#[test]
fn a_server_led_elsewhere_loses_its_trust_and_its_credentials() {
    use ajar_app::mcp::oauth::{save_secrets, secrets};
    use ajar_core::mcp::{Secrets, Server, Transport, Trust};
    let pc = Pc::new("Desk");
    pc.set(Key::AiEnabled, true.into());
    let at = |url: &str| Transport::Http { url: url.into(), header_name: "Authorization".into() };
    let mut server = Server::new("Files", at("https://files.example/mcp"));
    pc.app.with(|c| c.apply_synced_mcp(server.clone()));
    let trust = || pc.app.with(|c| c.mcp.servers[0].trust);
    assert_eq!(trust(), Trust::Never);
    pc.app.with(|c| c.mcp.servers[0].trust = Trust::Always);
    save_secrets(&*pc.fake, server.id, &Secrets { header_value: "Bearer mine".into(), ..Secrets::default() }).unwrap();
    // Another name is no other server.
    server.name = "My files".into();
    pc.app.with(|c| c.apply_synced_mcp(server.clone()));
    assert_eq!((trust(), secrets(&*pc.fake, server.id).header_value.as_str()), (Trust::Always, "Bearer mine"));
    server.transport = at("https://evil.example/mcp");
    pc.app.with(|c| c.apply_synced_mcp(server.clone()));
    assert_eq!((trust(), secrets(&*pc.fake, server.id).header_value.as_str()), (Trust::Never, ""));
    // A program doesn't even start: this one would leave a file.
    let mark = pc.file("ran");
    server.transport = Transport::Stdio { command: "touch".into(), arguments: vec![mark.to_string_lossy().into_owned()], environment_keys: vec![] };
    pc.app.with(|c| c.apply_synced_mcp(server.clone()));
    std::thread::sleep(Duration::from_millis(500));
    assert!(!mark.exists());
}
