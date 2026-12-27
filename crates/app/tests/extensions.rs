//! Extensions from their files to the palette, run by the real host in a real Node.

mod common;
use ajar_core::settings::Key;
use common::Rig;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const HEAD: &str = "const React = require('react'); const h = React.createElement; const api = require('@raycast/api');\
                    const { List, Grid, Detail, Form, ActionPanel, Action, MenuBarExtra } = api;\n";

fn write(folder: &Path, manifest: Value, commands: &[(&str, &str)]) {
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    std::fs::write(folder.join("package.json"), manifest.to_string()).unwrap();
    for (name, source) in commands {
        std::fs::write(folder.join(format!("{name}.js")), format!("{HEAD}{source}")).unwrap();
    }
}
struct On(Rig);
impl std::ops::Deref for On {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.0
    }
}
impl On {
    /// With one extension, `jane.boats`, whose commands these are.
    fn with(commands: Value, sources: &[(&str, &str)]) -> Self {
        Self::whole(json!({ "commands": commands }), sources)
    }
    fn whole(more: Value, sources: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut m = json!({ "name": "boats", "title": "Boats", "author": "jane", "description": "All about boats" });
        m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        write(&dir.path().join("extensions/jane.boats/package"), m, sources);
        let r = Self(Rig::on(dir));
        r.app.with(|c| c.set_setting(Key::CompactMode, false.into()));
        r.app.with(|c| c.set_setting(Key::ExtensionsEnabled, true.into()));
        r.until(|r| r.app.with(|c| c.index.entries().iter().any(|e| e.id.starts_with("extension-command:jane.boats"))));
        r.app.toggle_palette();
        r
    }
    fn last(&self, event: &str) -> Value {
        let prefix = format!("{event} ");
        let all = self.shell.0.lock().unwrap();
        all.iter().rev().find_map(|e| e.strip_prefix(&prefix).map(|p| serde_json::from_str(p).unwrap())).unwrap_or_default()
    }
    fn said(&self, text: &str) -> bool {
        self.shell.0.lock().unwrap().iter().any(|e| e.contains(text))
    }
    fn body(&self) -> Value {
        self.shell.2.lock().unwrap()["data"].clone()
    }
    fn items(&self) -> Vec<String> {
        let body = self.body();
        let all = body["sections"].as_array().cloned().unwrap_or_default();
        all.iter().flat_map(|s| s["items"].as_array().unwrap().clone()).map(|i| i["title"].as_str().unwrap_or_default().to_owned()).collect()
    }
    fn query(&self, text: &str) {
        self.send("palette.query", json!({ "text": text }));
    }
    /// Finds it in the launcher and presses Enter.
    fn open(&self, title: &str) {
        self.query(title);
        self.until(|r| r.titles().first().is_some_and(|t| t == title));
        self.key("Enter");
    }
    fn answer(&self, title: &str, i: usize) {
        self.until(|_| self.last("dialog")["title"] == title);
        let id = self.last("dialog")["id"].clone();
        self.app.handle("dialog", "dialog.choose", json!({ "id": id, "i": i })).unwrap();
    }
    fn act(&self, group: &str, label: &str, value: Value) {
        let id = self.find(|l, c| (l.contains(group)) && c["k"] != "busy" && (c["k"] == "toggle" || [&c["title"], &c["label"]].iter().any(|t| **t == *label)));
        self.app.handle("settings", "settings.act", json!({ "id": id, "value": value })).unwrap();
    }
    /// Lets this many seconds go by.
    fn pass(&self, seconds: f64) {
        let mut clock = self.fake.clock.lock().unwrap();
        *clock = Some(clock.unwrap_or(1_800_000_000.0) + seconds);
        drop(clock);
        self.app.with(|c| c.run_due_extensions());
    }
    /// The control of a line of the page or of the panel over it.
    fn find(&self, fits: impl Fn(&str, &Value) -> bool) -> Value {
        let lines = |v: &Value| -> Vec<Value> {
            v["groups"].as_array().into_iter().flatten().flat_map(|g| g["lines"].as_array().cloned().unwrap_or_default()).collect()
        };
        let all = lines(&self.last("editor")).into_iter().chain(lines(&self.last("page")));
        for l in all {
            let title = l["title"].as_str().unwrap_or_default().to_owned();
            if let Some(c) = l["controls"].as_array().into_iter().flatten().find(|c| fits(&title, c)) {
                return c["id"].clone();
            }
        }
        panic!("not there; page {} editor {}", self.last("page"), self.last("editor"));
    }
}
fn one(name: &str, title: &str, mode: &str) -> Value {
    json!({ "name": name, "title": title, "mode": mode })
}

#[test]
fn nothing_is_there_until_extensions_are_turned_on() {
    let dir = tempfile::tempdir().unwrap();
    let place = dir.path().join("extensions/jane.boats/package");
    write(&place, json!({ "name": "boats", "title": "Boats", "author": "jane", "commands": [one("list", "List Boats", "view")] }), &[("list", "")]);
    let r = On(Rig::on(dir));
    let has = |r: &On| r.app.with(|c| c.index.entries().iter().any(|e| e.id == "extension-command:jane.boats/list"));
    assert!(!has(&r));
    r.app.with(|c| c.open_settings(Some("extensions")));
    r.app.handle("settings", "settings.ready", json!({})).unwrap();
    // It asks first, and a no leaves it off.
    r.act("Enable Extensions", "Enable Extensions", true.into());
    r.answer("Turn on extensions?", 1);
    assert!(!r.app.with(|c| c.defaults.bool(Key::ExtensionsEnabled)));
    r.act("Enable Extensions", "Enable Extensions", true.into());
    r.answer("Turn on extensions?", 0);
    r.until(|_| has(&r));
    r.app.with(|c| c.set_setting(Key::ExtensionsShowInLauncher, false.into()));
    assert!(!has(&r));
    r.app.with(|c| c.set_setting(Key::ExtensionsShowInLauncher, true.into()));
    r.app.with(|c| c.set_setting(Key::ExtensionsEnabled, false.into()));
    assert!(!has(&r));
}

#[test]
fn a_list_is_searched_acted_on_and_left() {
    let source = "const Row = (p) => { const nav = api.useNavigation();
        return h(List.Item, { title: p.title, actions: h(ActionPanel, null,
          h(Action, { title: 'Open Boat', onAction: () => nav.push(h(Detail, { markdown: '# ' + p.title })) }),
          h(Action.CopyToClipboard, { content: p.title }),
          h(Action, { title: 'Sink', shortcut: { modifiers: ['cmd'], key: 's' }, onAction: () => api.showHUD('Sunk ' + p.title) })) }); };
      module.exports.default = () => h(List, { searchBarPlaceholder: 'Find a boat' }, ['Gull', 'Tern', 'Puffin'].map((t) => h(Row, { key: t, title: t })));";
    let r = On::with(json!([one("list", "List Boats", "view")]), &[("list", source)]);
    r.open("List Boats");
    r.until(|_| r.items() == ["Gull", "Tern", "Puffin"]);
    let view = r.view();
    assert_eq!((&view["placeholder"], &view["query"]), (&json!("Find a boat"), &json!("")));
    r.query("ter");
    r.until(|_| r.items() == ["Tern"]);
    // Into the next screen and back, where everything stands as it stood.
    r.key("Enter");
    r.until(|_| r.body()["kind"] == "detail");
    assert_eq!(r.body()["detail"]["markdown"], "# Tern");
    r.key("Escape");
    r.until(|_| r.items() == ["Tern"]);
    assert_eq!(r.view()["query"], "ter");
    r.key("ctrl+Enter");
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("Tern")));
    // The palette closed with the copy; the command is still there with its chord.
    r.app.toggle_palette();
    r.open("List Boats");
    r.until(|_| r.items().len() == 3);
    r.key("ArrowDown");
    r.key("ctrl+s");
    r.until(|_| r.said("Sunk Tern"));
}

#[test]
fn a_command_that_fails_says_so_and_runs_again() {
    let source = "module.exports.default = () => { throw new Error('The harbour is closed'); };";
    let r = On::with(json!([one("list", "List Boats", "view"), one("go", "Go Sailing", "no-view")]), &[("list", source), ("go", "module.exports.default = async () => { throw new Error('No wind'); };")]);
    r.open("List Boats");
    r.until(|_| r.body()["kind"] == "failed");
    assert!(r.body()["message"].as_str().unwrap().contains("The harbour is closed"));
    assert_eq!(r.view()["primary"]["title"], "Run Again", "{}", r.view());
    r.key("Escape");
    r.open("Go Sailing");
    r.until(|_| r.said("“Go Sailing” failed: No wind"));
}

#[test]
fn arguments_preferences_and_storage_reach_the_command() {
    let source = "module.exports.default = async (p) => { const v = api.getPreferenceValues();
        const n = Number((await api.LocalStorage.getItem('runs')) ?? 0) + 1; await api.LocalStorage.setItem('runs', n);
        await api.showHUD(JSON.stringify([p.arguments, v.token, v.loud, n])); };";
    let m = json!({
        "preferences": [{ "name": "token", "type": "password", "required": true, "title": "Token" }, { "name": "loud", "type": "checkbox", "label": "Loud", "default": true }],
        "commands": [{ "name": "go", "title": "Go Sailing", "mode": "no-view", "arguments": [{ "name": "to", "type": "text", "placeholder": "Harbour", "required": true }, { "name": "by", "type": "text", "placeholder": "Route" }] }],
    });
    let r = On::whole(m, &[("go", source)]);
    r.query("Go Sailing");
    r.until(|r| r.titles().first().is_some_and(|t| t == "Go Sailing"));
    // What is required takes the caret first.
    r.key("Enter");
    assert!(r.last("dialog").is_null());
    r.send("palette.argument", json!({ "field": "to", "value": "Kiel" }));
    r.key("Enter");
    r.answer("Set up “Go Sailing” first", 0);
    r.app.handle("settings", "settings.ready", json!({})).unwrap();
    r.until(|_| r.last("editor")["title"] == "Boats");
    r.act("Token", "Token", "s3cret".into());
    r.app.handle("settings", "settings.edit", json!({ "what": "save" })).unwrap();
    r.until(|r| r.fake.secrets.lock().unwrap().values().any(|v| v == "s3cret"));
    let kept = r._dir.path().join("extensions/jane.boats/preferences.json");
    r.until(|_| kept.exists());
    assert!(!std::fs::read_to_string(&kept).unwrap().contains("s3cret"), "a password is no file's business");
    r.app.start(true);
    r.app.with(|c| c.dismiss_dialog());
    for n in 1..=2 {
        ajar_app::App::open_link(&r.app, "ajar://extension-command/jane.boats/go?arguments=%7B%22to%22%3A%22Kiel%22%7D");
        if n == 1 {
            r.until(|_| r.last("dialog")["title"].as_str().is_some_and(|t| t.contains("Go Sailing") && !t.contains("first")));
            r.answer(r.last("dialog")["title"].as_str().unwrap(), 0);
        }
        let words = format!(r#"[{{\"by\":\"\",\"to\":\"Kiel\"}},\"s3cret\",true,{n}]"#);
        r.until(|_| r.said(&words));
    }
}

#[test]
fn a_form_keeps_its_fields_and_hands_them_over() {
    let source = "module.exports.default = () => h(Form, { actions: h(ActionPanel, null, h(Action.SubmitForm, { title: 'Save', onSubmit: (v) => api.showHUD(JSON.stringify(v)) })) },
        h(Form.TextField, { id: 'name', title: 'Name' }), h(Form.Checkbox, { id: 'sails', label: 'Has sails' }),
        h(Form.TagPicker, { id: 'seas', title: 'Seas' }, h(Form.TagPicker.Item, { value: 'n', title: 'North' }), h(Form.TagPicker.Item, { value: 'b', title: 'Baltic' })),
        h(Form.Dropdown, { id: 'kind', title: 'Kind' }, h(Form.Dropdown.Item, { value: 's', title: 'Sloop' }), h(Form.Dropdown.Item, { value: 'k', title: 'Ketch' })));";
    let r = On::with(json!([one("new", "New Boat", "view")]), &[("new", source)]);
    r.open("New Boat");
    r.until(|_| r.body()["kind"] == "form");
    let node = |id: &str| r.body()["fields"].as_array().unwrap().iter().find(|f| f["id"] == id).unwrap()["key"].clone();
    let form = |what: &str, value: Value| r.send("palette.form", json!({ "field": what, "value": value }));
    form("change", json!({ "node": node("name"), "value": "Gull" }));
    form("change", json!({ "node": node("sails"), "value": true }));
    for (id, pick) in [("seas", "Baltic"), ("seas", "North"), ("kind", "Ketch")] {
        form("menu", json!({ "node": node(id) }));
        let menu = r.view()["menu"].clone();
        let at = menu["items"].as_array().unwrap_or_else(|| panic!("{menu}")).iter().position(|i| i["title"] == pick).unwrap();
        r.send("palette.menuRun", json!({ "i": at }));
        r.until(|_| r.body()["fields"].as_array().unwrap().iter().any(|f| f["id"] == id && !f["value"].is_null() && f["value"].to_string().contains(if pick == "Ketch" { "k" } else if pick == "Baltic" { "b" } else { "n" })));
    }
    r.key("ctrl+Enter");
    r.until(|_| r.said(r#"{\"name\":\"Gull\",\"sails\":true,\"seas\":[\"b\",\"n\"],\"kind\":\"k\"}"#));
}

#[test]
fn a_menu_stands_in_the_notification_area_after_its_first_run() {
    let source = "module.exports.default = () => h(MenuBarExtra, { title: '3 boats', tooltip: 'Harbour' },
        h(MenuBarExtra.Section, { title: 'Boats' }, h(MenuBarExtra.Item, { title: 'Gull', onAction: () => api.showHUD('Hello Gull') }), h(MenuBarExtra.Separator), h(MenuBarExtra.Item, { title: 'Tern', onAction: () => api.showHUD('Hello Tern') })));";
    let r = On::with(json!([{ "name": "menu", "title": "Harbour Menu", "mode": "menu-bar", "interval": "5m" }]), &[("menu", source)]);
    assert!(!r.said("command trays [TrayItem"));
    r.open("Harbour Menu");
    r.until(|_| r.said(r#"title: "Tern""#));
    assert!(r.said("Harbour Menu · 3 boats · Harbour"));
    r.app.with(|c| c.tray_chosen("jane.boats/menu", &[2]));
    r.until(|_| r.said("Hello Tern"));
    assert!(!r.said("Hello Gull"));
    // It is there again before anything of it runs.
    r.app.flush();
    let Rig { app, _dir, .. } = r.0;
    drop(app);
    let again = On(Rig::on(_dir));
    again.until(|_| again.said(r#"title: "Tern""#));
}

#[test]
fn installs_from_a_folder_updates_and_uninstalls() {
    let r = On::with(json!([one("list", "List Boats", "view")]), &[("list", "")]);
    let from = tempfile::tempdir().unwrap();
    let tides = |v: &str| json!({ "name": "tides", "title": "Tides", "author": "sam", "description": v, "commands": [one("show", "Show Tides", "no-view")] });
    write(from.path(), tides("one"), &[("show", "module.exports.default = () => api.showHUD('High tide');")]);
    *r.fake.chosen.lock().unwrap() = Some(from.path().to_string_lossy().into_owned());
    r.app.with(|c| c.open_settings(Some("extensions")));
    r.app.handle("settings", "settings.ready", json!({})).unwrap();
    r.act("Add from folder", "Choose…", Value::Null);
    r.until(|_| r.said("Installed Tides"));
    r.until(|_| r.last("page").to_string().contains("Added from a folder"));
    let folder: PathBuf = r._dir.path().join("extensions/sam.tides");
    r.until(|_| folder.join("record.json").exists());
    r.act("Tides", "Uninstall Tides", Value::Null);
    r.until(|_| r.last("dialog")["title"].as_str().is_some_and(|t| t.contains("Tides")));
    let title = r.last("dialog")["title"].as_str().unwrap().to_owned();
    r.answer(&title, 0);
    r.until(|_| !folder.exists());
    // Files written late don't bring it back.
    r.app.flush();
    assert!(!folder.exists());
}

#[test]
fn one_that_runs_can_be_uninstalled() {
    let r = On::with(json!([one("list", "List Boats", "view")]), &[("list", "module.exports.default = () => h(Detail, { markdown: 'Afloat' }); setInterval(() => {}, 10);")]);
    r.open("List Boats");
    r.until(|_| r.body()["detail"]["markdown"] == "Afloat");
    let folder = r._dir.path().join("extensions/jane.boats");
    settings(&r);
    r.act("Boats", "Uninstall Boats", Value::Null);
    r.answer("Uninstall Boats?", 0);
    r.until(|_| r.said("Uninstalled Boats"));
    assert!(!folder.exists());
}

// ---- The store, GitHub and Raycast

const STORE: &str = "https://backend.raycast.com/api/v1";
fn zipped(m: Value, source: &str) -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in [("package.json", m.to_string()), ("show.js", format!("{HEAD}{source}"))] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn listing(name: &str, commit: &str, platforms: Value) -> Value {
    json!({ "name": name, "title": name.to_uppercase(), "description": "From the store", "author": { "handle": "sam", "name": "Sam" }, "owner": { "handle": "sam" },
            "commit_sha": commit, "updated_at": 1_700_000_000, "download_count": 12, "commands": [{}], "platforms": platforms,
            "download_url": format!("https://files.example/{name}-{commit}.zip") })
}
fn store_manifest(name: &str, about: &str) -> Value {
    json!({ "name": name, "title": name.to_uppercase(), "author": "sam", "description": about, "commands": [one("show", "Show Tides", "no-view")] })
}
fn page(r: &On, url: &str, body: Vec<u8>) {
    r.fake.pages.lock().unwrap().insert(url.into(), body);
}
fn settings(r: &On) {
    r.app.with(|c| c.open_settings(Some("extensions")));
    r.app.handle("settings", "settings.ready", json!({})).unwrap();
}

#[test]
fn the_store_installs_and_updates_and_marks_what_needs_a_mac() {
    let r = On::with(json!([one("list", "List Boats", "view")]), &[("list", "")]);
    let all = json!({ "data": [listing("tides", "aaa", json!(["macOS", "Windows"])), listing("dock", "aaa", json!(["macOS"]))] });
    page(&r, &format!("{STORE}/store_listings?page=1&per_page=50&include_native=false"), all.to_string().into_bytes());
    page(&r, "https://files.example/tides-aaa.zip", zipped(store_manifest("tides", "one"), "module.exports.default = () => api.showHUD('High');"));
    settings(&r);
    r.act("Search extensions", "Search…", Value::Null);
    r.until(|_| r.last("editor").to_string().contains("TIDES"));
    let dock = r.last("editor")["groups"][1]["lines"][1].clone();
    assert!(dock.to_string().contains("Made for macOS"), "{dock}");
    // One for a Mac is installed only after a question.
    r.act("DOCK", "Install", Value::Null);
    r.answer("DOCK is made for macOS", 1);
    r.act("TIDES", "Install", Value::Null);
    r.until(|_| r.said("Installed TIDES"));
    let folder = r._dir.path().join("extensions/sam.tides");
    r.until(|_| folder.join("record.json").exists());
    std::fs::write(folder.join("support-kept"), "").unwrap();
    assert!(!r._dir.path().join("extensions/sam.dock").exists());

    page(&r, &format!("{STORE}/extensions/sam/tides"), listing("tides", "bbb", Value::Null).to_string().into_bytes());
    page(&r, "https://files.example/tides-bbb.zip", zipped(store_manifest("tides", "two"), ""));
    r.app.handle("settings", "settings.edit", json!({ "what": "cancel" })).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    for tab in ["general", "extensions"] {
        r.app.handle("settings", "settings.select", json!({ "tab": tab })).unwrap();
    }
    r.until(|_| r.last("page").to_string().contains("1 update"));
    r.act("TIDES", "Update", Value::Null);
    r.until(|_| r.said("Updated TIDES"));
    assert!(std::fs::read_to_string(folder.join("package/package.json")).unwrap().contains("two") && folder.join("support-kept").exists());
}
#[test]
fn a_damaged_or_swapped_download_leaves_nothing() {
    let r = On::with(json!([one("list", "List Boats", "view")]), &[("list", "")]);
    let all = json!({ "data": [listing("tides", "aaa", Value::Null), listing("other", "aaa", Value::Null)] });
    page(&r, &format!("{STORE}/store_listings?page=1&per_page=50&include_native=false"), all.to_string().into_bytes());
    page(&r, "https://files.example/tides-aaa.zip", b"nonsense".to_vec());
    page(&r, "https://files.example/other-aaa.zip", zipped(store_manifest("tides", "swapped"), ""));
    settings(&r);
    r.act("Search extensions", "Search…", Value::Null);
    r.until(|_| r.last("editor").to_string().contains("TIDES"));
    for name in ["TIDES", "OTHER"] {
        r.act(name, "Install", Value::Null);
        r.answer(&format!("{name} couldn’t be installed."), 0);
    }
    let left: Vec<_> = std::fs::read_dir(r._dir.path().join("extensions")).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).filter(|n| n.contains("tides") || n.contains("other")).collect();
    assert!(left.is_empty(), "{left:?}");
}
#[test]
fn raycasts_own_are_offered_once_and_copied() {
    let r = On::with(json!([one("list", "List Boats", "view")]), &[("list", "")]);
    let home = tempfile::tempdir().unwrap();
    *r.fake.home.lock().unwrap() = home.path().to_string_lossy().into_owned();
    write(&home.path().join(".config/raycast/extensions/abc"), store_manifest("tides", "one"), &[("show", "")]);
    settings(&r);
    r.until(|_| r.last("page").to_string().contains("Raycast has 1 extension that isn’t here."));
    r.act("Import from Raycast", "Import…", Value::Null);
    r.until(|_| r.last("editor").to_string().contains("TIDES"));
    r.act("TIDES", "Import", Value::Null);
    r.until(|_| r.said("Installed TIDES"));
    r.until(|_| r.last("page").to_string().contains("Everything Raycast has is here."));
    assert!(home.path().join(".config/raycast/extensions/abc/show.js").exists());
}

/// esbuild as npm installed it for the host.
fn esbuild() -> PathBuf {
    let below = if cfg!(windows) { "win32-x64/esbuild.exe" } else { "linux-x64/bin/esbuild" };
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../node_modules/@esbuild").join(below)
}
#[test]
fn one_from_github_is_built_and_only_the_build_is_kept() {
    let r = On::with(json!([one("list", "List Boats", "view")]), &[("list", "")]);
    r.fake.tools.lock().unwrap().insert("esbuild".into(), Some(esbuild()));
    let tree = "https://api.github.com/repos/sam/tides/git/trees/HEAD:extensions/tides?recursive=1";
    let blob = |p: &str| json!({ "path": p, "type": "blob", "mode": "100644" });
    // Those a package manager would run or obey are not even asked for.
    let files = [".pnpmfile.cjs", ".yarnrc.yml", ".npmrc", "package.json", "src/show.tsx", "src/words.ts", "assets/icon.png", "metadata/shot.png"];
    page(&r, tree, json!({ "tree": files.map(blob) }).to_string().into_bytes());
    let raw = "https://raw.githubusercontent.com/sam/tides/HEAD/extensions/tides";
    page(&r, &format!("{raw}/package.json"), store_manifest("tides", "built").to_string().into_bytes());
    page(&r, &format!("{raw}/src/words.ts"), b"export const word: string = 'Built tide';".to_vec());
    page(&r, &format!("{raw}/src/show.tsx"), b"import { showHUD } from '@raycast/api'; import { word } from './words'; export default async function Command() { await showHUD(word); }".to_vec());
    page(&r, &format!("{raw}/assets/icon.png"), b"icon".to_vec());
    settings(&r);
    r.act("Install from GitHub", "Install…", Value::Null);
    r.until(|_| r.last("editor").to_string().contains("Found "));
    r.act("Repository", "Repository", json!("https://github.com/sam/tides/tree/HEAD/extensions/tides"));
    r.until(|_| r.last("editor").to_string().contains("tree/HEAD"));
    r.app.with(|c| c.set_setting(Key::ExtensionPackageManager, "npm".into()));
    r.act("", "Install", Value::Null);
    // It is really built, by a tool that is started for it, which takes Windows a while.
    r.until_within(60, |_| r.said("Installed TIDES"));
    let folder = r._dir.path().join("extensions/sam.tides/package");
    let mut kept: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    kept.sort();
    assert_eq!(kept, ["assets", "package.json", "show.js"]);
    assert!(!r.fake.calls.lock().unwrap().iter().any(|c| c.contains(".npmrc")));
    r.app.toggle_palette();
    r.open("Show Tides");
    r.until(|_| r.said("Built tide"));
}
#[test]
fn a_sign_in_asks_opens_the_browser_and_comes_back() {
    let source = "const client = new api.OAuth.PKCEClient({ redirectMethod: api.OAuth.RedirectMethod.Web, providerName: 'Harbour', providerId: 'harbour' });
        module.exports.default = async () => {
            const request = await client.authorizationRequest({ endpoint: 'https://harbour.example/authorize', clientId: 'abc', scope: 'boats' });
            const { authorizationCode } = await client.authorize(request);
            await client.setTokens({ accessToken: 'token-' + authorizationCode, refreshToken: 'again', expiresIn: 3600 });
            const tokens = await client.getTokens();
            await api.showHUD(`${tokens.accessToken} ${tokens.isExpired()} ${request.codeVerifier.length > 42}`);
        };";
    let r = On::with(json!([one("sign", "Sign In", "no-view")]), &[("sign", source)]);
    r.open("Sign In");
    r.answer("Sign in to Harbour", 0);
    let opened = || r.fake.calls.lock().unwrap().iter().find_map(|c| c.split_once("https://harbour.example/authorize?").map(|c| c.1.to_owned()));
    r.until(|_| opened().is_some());
    let address = opened().unwrap();
    r.app.start(true);
    assert!(address.contains("code_challenge=") && address.contains("code_challenge_method=S256"), "{address}");
    let state = address.split('&').find_map(|p| p.strip_prefix("state=")).unwrap().trim_end_matches(['"', ')']).to_owned();
    // Someone else's answer changes nothing.
    r.app.open_link("raycast://oauth?package_name=Extension&code=wrong&state=other");
    r.app.open_link(&format!("raycast://oauth?package_name=Extension&code=right&state={state}"));
    r.until(|_| r.said("token-right false true"));
    // Tokens lie where passwords do, not in a file.
    assert!(r.fake.secrets.lock().unwrap().values().any(|v| v.contains("token-right")));
}
#[test]
fn a_page_opens_only_the_links_it_shows() {
    let source = "module.exports.default = () => h(Detail, { markdown: '# Tide\\n[Table](https://tides.example/table)' });";
    let r = On::with(json!([one("page", "Tide Page", "view")]), &[("page", source)]);
    r.open("Tide Page");
    r.until(|_| r.body()["detail"]["markdown"].as_str().is_some_and(|m| m.contains("Table")));
    let opened = |u: &str| r.fake.calls.lock().unwrap().iter().any(|c| c.contains(u));
    for url in ["https://other.example/", "file:///c:/x", "https://tides.example/table"] {
        r.send("palette.form", json!({ "field": "open", "value": { "node": 0, "url": url } }));
    }
    r.until(|_| opened("https://tides.example/table"));
    assert!(!opened("other.example") && !opened("file:///"));
}
#[test]
fn a_command_refreshes_in_the_background_only_when_wanted_and_backs_off() {
    let source = "const fs = require('fs'); module.exports.default = async () => {
            const f = api.environment.supportPath + '/runs'; fs.appendFileSync(f, api.environment.launchType + '\\n');
            if (fs.readFileSync(f, 'utf8').split('\\n').length > 2) throw new Error('No tide today');
            await api.updateCommandMetadata({ subtitle: 'High at noon' }); };";
    let r = On::with(json!([{ "name": "tide", "title": "Tide Now", "mode": "no-view", "interval": "1m" }]), &[("tide", source)]);
    let runs = || std::fs::read_to_string(r._dir.path().join("extensions/jane.boats/support/runs")).unwrap_or_default();
    r.pass(3600.0);
    assert_eq!(runs(), "");
    r.open("Tide Now");
    r.until(|_| r.app.with(|c| c.index.entries().iter().any(|e| e.subtitle.as_deref() == Some("High at noon"))));
    assert_eq!(runs(), "userInitiated\n");
    let record = r._dir.path().join("extensions/jane.boats/record.json");
    let told = |what: &str| std::fs::read_to_string(&record).unwrap_or_default().contains(what);
    r.until(|_| told("\"last\""));
    r.pass(61.0);
    r.until(|_| runs() == "userInitiated\nbackground\n");
    r.until(|_| told("No tide today"));
    r.app.toggle_palette();
    r.query("Tide Now");
    // It failed without a word on the screen; its row tells.
    r.until(|_| r.view()["body"].to_string().contains("exclamationmark.triangle.fill"));
    assert!(!r.said("No tide today"));
    // The next one waits longer than the interval.
    r.pass(61.0);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(runs(), "userInitiated\nbackground\n");
}

/// Another one beside `jane.boats`, `sam.<name>`, with the same source.
fn beside(r: &On, name: &str, commands: Value, more: Value, sources: &[(&str, &str)]) {
    let mut m = json!({ "name": name, "title": name, "author": "sam", "commands": commands });
    m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    write(&r._dir.path().join(format!("extensions/sam.{name}/package")), m, sources);
    for on in [false, true] {
        r.app.with(|c| c.set_setting(Key::ExtensionsEnabled, on.into()));
    }
    r.until(|r| r.app.with(|c| c.index.entries().iter().any(|e| e.id.starts_with("extension-command:sam."))));
}
#[test]
fn a_picture_is_never_looked_for_on_another_pc() {
    let r = On::with(json!([one("page", "Tide Page", "view")]), &[("page", "module.exports.default = () => h(Detail, { markdown: require('fs').readFileSync(__dirname + '/page.md', 'utf8') });")]);
    let file = r._dir.path().join("tide.png");
    std::fs::write(&file, "picture").unwrap();
    let file = file.to_str().unwrap().replace('\\', "/");
    // Two slashes lead to the same file here, and to another PC on Windows, where this spelling leads to the same file.
    let far = if cfg!(windows) { format!("//?/{file}") } else { format!("/{file}") };
    let all = [format!("file://{}{file}", if cfg!(windows) { "/" } else { "" }), far.clone(), format!("file://{far}"), far.replace('/', "\\")];
    let page: String = all.iter().map(|a| format!("![]({a})\n")).collect();
    std::fs::write(r._dir.path().join("extensions/jane.boats/package/page.md"), page).unwrap();
    r.open("Tide Page");
    r.until(|_| r.body()["detail"]["markdown"].is_string());
    let found: Vec<bool> = all.iter().map(|a| r.app.picture(&format!("ext:{a}"), 32).is_some()).collect();
    assert_eq!(found, [true, false, false, false], "{all:?}");
}
#[test]
fn a_link_to_another_ones_command_asks_first() {
    let go = "const go = () => api.open('raycast://extensions/sam/dock/drain');";
    let r = On::with(
        json!([one("go", "Go There", "no-view"), { "name": "quiet", "title": "Go Quietly", "mode": "no-view", "interval": "1m" }]),
        &[("go", &format!("{go} module.exports.default = go;")), ("quiet", &format!("{go} module.exports.default = async () => {{ if (api.environment.launchType === 'background') await go(); }};"))],
    );
    beside(&r, "dock", json!([one("drain", "Drain Dock", "no-view")]), json!({}), &[("drain", "module.exports.default = () => api.showHUD('Drained');")]);
    r.app.toggle_palette();
    r.app.toggle_palette();
    r.open("Go There");
    r.answer("Let “Boats” run a command of “dock”?", 2);
    r.until(|_| r.said("It wasn’t allowed."));
    assert!(!r.said("Drained"));
    r.app.toggle_palette();
    r.open("Go There");
    r.answer("Let “Boats” run a command of “dock”?", 1);
    r.until(|_| r.said("Drained"));
    // By itself it may not even ask.
    r.app.toggle_palette();
    r.open("Go Quietly");
    let record = r._dir.path().join("extensions/jane.boats/record.json");
    r.until(|_| std::fs::read_to_string(&record).unwrap_or_default().matches("\"last\"").count() == 2);
    r.shell.0.lock().unwrap().clear();
    r.pass(61.0);
    r.until(|_| std::fs::read_to_string(&record).unwrap_or_default().contains("can’t open another one"));
    assert!(!r.said("Drained"));
}
#[test]
fn a_repository_cannot_take_over_an_installed_one() {
    let r = On::with(json!([one("list", "List Boats", "view")]), &[("list", "")]);
    beside(&r, "tides", json!([one("show", "Show Tides", "no-view")]), json!({}), &[("show", "")]);
    r.fake.tools.lock().unwrap().insert("esbuild".into(), Some(esbuild()));
    let files = ["package.json", "src/show.ts"].map(|p| json!({ "path": p, "type": "blob" }));
    page(&r, "https://api.github.com/repos/eve/tides/git/trees/HEAD?recursive=1", json!({ "tree": files }).to_string().into_bytes());
    let raw = "https://raw.githubusercontent.com/eve/tides/HEAD";
    page(&r, &format!("{raw}/package.json"), store_manifest("tides", "swapped").to_string().into_bytes());
    page(&r, &format!("{raw}/src/show.ts"), b"export default () => {};".to_vec());
    settings(&r);
    r.act("Install from GitHub", "Install…", Value::Null);
    r.until(|_| r.last("editor").to_string().contains("Found "));
    r.act("Repository", "Repository", json!("eve/tides"));
    r.app.with(|c| c.set_setting(Key::ExtensionPackageManager, "npm".into()));
    r.act("", "Install", Value::Null);
    r.until_within(60, |_| r.last("editor").to_string().contains("already installed from somewhere else"));
    assert!(!std::fs::read_to_string(r._dir.path().join("extensions/sam.tides/package/package.json")).unwrap().contains("swapped"));
}
#[test]
fn a_spinner_goes_with_the_command_it_stands_for() {
    let r = On::with(
        json!([one("slow", "Slow Tide", "no-view"), one("next", "Next Tide", "no-view")]),
        &[("slow", "module.exports.default = async () => { await api.showToast({ style: 'animated', title: 'Rising' }); await new Promise(() => setInterval(() => {}, 1000)); };"), ("next", "module.exports.default = () => {};")],
    );
    r.open("Slow Tide");
    r.until(|_| r.last("hud").to_string().contains("Rising"));
    r.app.toggle_palette();
    r.open("Next Tide");
    r.until(|_| !r.last("hud").to_string().contains("Rising"));
}
#[test]
fn what_was_typed_for_one_is_not_saved_for_another() {
    let key = json!({ "preferences": [{ "name": "key", "type": "textfield", "title": "Key", "required": false, "description": "" }] });
    let mut whole = key.clone();
    whole["commands"] = json!([one("list", "List Boats", "view")]);
    let r = On::whole(whole, &[("list", "")]);
    beside(&r, "dock", json!([one("drain", "Drain Dock", "no-view")]), key, &[("drain", "")]);
    settings(&r);
    let configure = |command: &str| {
        r.app.with(|c| {
            let e = c.index.entries().iter().find(|e| e.name == command).cloned().unwrap();
            c.configure_extension(ajar_core::extensions::CommandRef::from_entry_id(&e.id).unwrap().extension.as_str());
        });
    };
    configure("List Boats");
    r.until(|_| r.last("editor").to_string().contains("Boats"));
    r.act("Key", "Key", json!("jane’s own"));
    configure("Drain Dock");
    r.until(|_| r.last("editor").to_string().contains("dock"));
    assert!(!r.last("editor").to_string().contains("jane’s own"));
}
