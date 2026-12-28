//! The AI page: the default model, providers, API connections, presets and MCP servers.
mod common;
use ajar_core::settings::Key;
use ajar_platform::fake::Answer;
use common::Rig;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

const MODELS: &str = "https://openrouter.ai/api/v1/models/user";
const LOCAL: &str = "http://localhost:11434/v1/models";

struct Window(Rig);
impl std::ops::Deref for Window {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.0
    }
}
impl Window {
    /// With a model server on this PC and a provider that lists what it has.
    fn new() -> Self {
        let w = Self(Rig::new());
        let list = |ids: &[&str]| json!({ "data": ids.iter().map(|id| json!({ "id": id, "name": id })).collect::<Vec<_>>() }).to_string();
        w.answer(LOCAL, 200, &list(&["llama3"]));
        w.answer(MODELS, 200, &list(&["openai/gpt", "openai/gpt-mini", "zai/glm"]));
        w.app.with(|c| c.set_setting(Key::AiEnabled, true.into()));
        w.tell("ready", Value::Null);
        w.tell("select", json!({ "tab": "ai" }));
        w
    }
    fn answer(&self, url: &str, status: u16, body: &str) {
        self.fake.answers.lock().unwrap().insert(url.into(), vec![Answer::new(status, &[body])]);
    }
    fn tell(&self, intent: &str, args: Value) {
        self.app.handle("settings", &format!("settings.{intent}"), args).unwrap();
    }
    fn last(&self, event: &str) -> Value {
        let prefix = format!("{event} ");
        let all = self.shell.0.lock().unwrap();
        let found = all.iter().rev().find_map(|e| e.strip_prefix(&prefix).map(|p| serde_json::from_str(p).unwrap()));
        found.unwrap_or(Value::Null)
    }
    /// The lines of what is on top.
    fn lines(&self) -> Vec<Value> {
        let panel = self.last("editor");
        let of = if panel.is_null() { self.last("page") } else { panel };
        of["groups"].as_array().unwrap().iter().flat_map(|g| g["lines"].as_array().unwrap().clone()).collect()
    }
    fn find(&self, title: &str) -> Option<Value> {
        self.lines().into_iter().find(|l| l["title"] == title)
    }
    fn line(&self, title: &str) -> Value {
        self.find(title).unwrap_or_else(|| panic!("no “{title}” in {:?}", self.titles()))
    }
    fn titles(&self) -> Vec<String> {
        self.lines().iter().filter_map(|l| l["title"].as_str().map(Into::into)).collect()
    }
    /// The control of a line, found by its kind, its title or its label.
    fn control(&self, title: &str, what: &str) -> Value {
        let line = self.line(title);
        let is_it = |c: &&Value| c["k"] == what || c["title"] == what || c["label"] == what;
        line["controls"].as_array().unwrap().iter().find(is_it).unwrap_or_else(|| panic!("no {what} in {line}")).clone()
    }
    fn act(&self, title: &str, what: &str, value: Value) {
        self.tell("act", json!({ "id": self.control(title, what)["id"], "value": value }));
    }
    /// The same for a line without a title.
    fn bar(&self, what: &str, value: Value) {
        let all: Vec<Value> = self.lines().iter().flat_map(|l| l["controls"].as_array().unwrap().clone()).collect();
        let c = all.iter().find(|c| c["k"] == what || c["title"] == what || c["label"] == what);
        self.tell("act", json!({ "id": c.unwrap_or_else(|| panic!("no {what}"))["id"], "value": value }));
    }
    fn edit(&self, what: &str) {
        self.tell("edit", json!({ "what": what }));
    }
    fn panel(&self) -> String {
        self.last("editor")["title"].as_str().unwrap_or_default().into()
    }
    fn setting(&self, key: Key) -> Value {
        self.app.with(|c| c.defaults.get(key).clone())
    }
    fn secret(&self, prefix: &str) -> Option<String> {
        self.fake.secrets.lock().unwrap().iter().find(|(k, _)| k.starts_with(prefix)).map(|(_, v)| v.clone())
    }
    fn confirm(&self) {
        let id = self.last("dialog")["id"].clone();
        self.app.handle("dialog", "dialog.choose", json!({ "id": id, "i": 0 })).unwrap();
    }
    fn see(&self, title: &str) {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !Window::has(self, title) {
            assert!(std::time::Instant::now() < end, "no “{title}” in {:?}", self.titles());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn has(r: &Rig, title: &str) -> bool {
        let all = r.shell.0.lock().unwrap();
        let last = |event: &str| all.iter().rev().find(|e| e.starts_with(event)).cloned().unwrap_or_default();
        let title = format!("\"title\":{}", json!(title));
        let editor = last("editor ");
        if editor.is_empty() || editor == "editor null" { last("page ") } else { editor }.contains(&title)
    }
    /// A connection to OpenRouter, saved with a key and one model.
    fn connect(&self) {
        self.act("Providers", "button", Value::Null);
        self.bar("Add API Connection", json!("openRouter"));
        self.act("Name", "field", json!("Work"));
        self.act("API Key", "field", json!("sk-1"));
        self.see("Find a model");
        self.bar("models", json!("openai/gpt"));
        self.edit("save");
    }
}

#[test]
fn the_default_model_is_chosen_among_what_is_there() {
    let w = Window::new();
    w.until(|r| Window::has(r, "llama3"));
    let pick = w.control("Default model", "pick");
    assert_eq!((pick["options"][0]["title"].as_str(), pick["options"][0]["section"].as_str()), (Some("llama3"), Some("On This PC")));
    w.connect();
    w.edit("cancel");
    let options = w.control("Default model", "pick")["options"].clone();
    let other = options.as_array().unwrap().iter().find(|o| o["title"] == "openai/gpt").unwrap().clone();
    assert_eq!(other["section"], "Work");
    w.act("Default model", "pick", other["value"].clone());
    assert_eq!(w.control("Default model", "pick")["value"], other["value"]);
    // Off, it leaves the page as it was, out of use.
    w.act("Enable AI", "toggle", false.into());
    let page = w.last("page");
    let group = page["groups"].as_array().unwrap().iter().find(|g| g["name"] == "Chat").unwrap().clone();
    assert_eq!(group["off"], true);
}
#[test]
fn a_connection_is_made_changed_and_removed() {
    let w = Window::new();
    w.act("Providers", "button", Value::Null);
    assert_eq!(w.panel(), "AI Providers");
    w.bar("Add API Connection", json!("openRouter"));
    assert_eq!(w.panel(), "Add API Connection");
    assert_eq!(w.control("Base URL", "field")["value"], "https://openrouter.ai/api/v1");
    assert!(w.find("Enter an API key to search its available models.").is_some());
    // Without a model it can't be used.
    w.edit("save");
    assert_eq!(w.last("editor")["error"], "Select or add at least one model.");
    w.act("API Key", "field", json!("sk-1"));
    w.see("Find a model");
    let asked = w.fake.asked.lock().unwrap().iter().filter(|a| a.url.starts_with(MODELS)).count();
    assert_eq!(asked, 1);
    w.act("Find a model", "field", json!("gpt"));
    assert_eq!(w.control("", "models")["options"].as_array().map(Vec::len), Some(2));
    // Return takes the one that is typed out, and nothing else.
    w.act("Find a model", "field", Value::Null);
    assert!(w.find("openai/gpt").is_none());
    w.act("Find a model", "field", json!("openai/gpt"));
    w.act("Find a model", "field", Value::Null);
    assert_eq!(w.control("Find a model", "field")["epoch"], 1);
    assert!(w.find("openai/gpt").is_some());
    // One the list doesn't have.
    w.act("Find a model", "field", json!("mine"));
    w.bar("Use “mine” anyway", Value::Null);
    w.act("mine", "Remove mine", Value::Null);
    w.edit("save");
    assert_eq!((w.panel().as_str(), w.secret("ai-key/").as_deref()), ("AI Providers", Some("sk-1")));
    let saved = w.setting(Key::AiConnections);
    assert_eq!((&saved[0]["models"], saved.to_string().contains("sk-1")), (&json!(["openai/gpt"]), false));
    assert_eq!(w.line("API key")["controls"][0]["text"], "Stored in Credential Manager");

    // The key stays with the address it was saved for.
    w.bar("Edit…", Value::Null);
    assert!(w.find("A key is already stored in Credential Manager").is_some());
    w.act("Base URL", "field", json!("https://example.com/v1"));
    assert!(w.find("The saved key stays with the endpoint it was saved for. Enter a key for this one.").is_some());
    w.edit("cancel");
    assert_eq!(w.panel(), "AI Providers");

    w.bar("Remove API Connection", Value::Null);
    w.confirm();
    assert_eq!((w.setting(Key::AiConnections), w.secret("ai-key/")), (Value::Null, None));
    assert!(w.find("None yet").is_some());
}
#[test]
fn a_refused_key_is_said_before_anything_is_saved() {
    let w = Window::new();
    w.answer(MODELS, 401, "{}");
    w.act("Providers", "button", Value::Null);
    w.bar("Add API Connection", json!("openRouter"));
    w.act("API Key", "field", json!("wrong"));
    w.see("The API key was rejected. Check it and try again.");
    assert!(w.find("Model ID").is_none());
    w.edit("save");
    assert_eq!(w.last("editor")["error"], "Resolve the API key or endpoint error before saving.");
    assert_eq!(w.secret("ai-key/"), None);
    // An endpoint without a list takes the name of a model by hand.
    w.answer(MODELS, 404, "");
    w.act("The API key was rejected. Check it and try again.", "button", Value::Null);
    w.see("Model ID");
    w.act("Model ID", "field", json!(" my-model "));
    w.act("Model ID", "field", Value::Null);
    w.edit("save");
    assert_eq!(w.setting(Key::AiConnections)[0]["models"], json!(["my-model"]));
}
#[test]
fn only_what_is_typed_last_is_asked_for() {
    let w = Window::new();
    w.act("Providers", "button", Value::Null);
    w.bar("Add API Connection", json!("openRouter"));
    for key in ["s", "sk", "sk-2"] {
        w.act("API Key", "field", json!(key));
    }
    w.see("Find a model");
    std::thread::sleep(Duration::from_millis(600));
    let asked = w.fake.asked.lock().unwrap();
    let keys: Vec<_> = asked.iter().filter(|a| a.url.starts_with(MODELS)).map(|a| format!("{:?}", a.headers)).collect();
    assert!(keys.len() == 1 && keys[0].contains("Bearer sk-2"), "{keys:?}");
}
#[test]
fn models_are_hidden_from_the_pickers_and_the_default_never() {
    let w = Window::new();
    w.connect();
    w.bar("Edit…", Value::Null);
    w.see("Find a model");
    w.bar("models", json!("zai/glm"));
    w.edit("save");
    w.bar("segments", json!("models"));
    assert!(w.find("2 of 2 models in the model picker").is_some());
    w.act("zai/glm", "check", false.into());
    assert!(w.find("1 of 2 models in the model picker").is_some());
    w.edit("cancel");
    let options = w.control("Default model", "pick")["options"].to_string();
    assert!(options.contains("openai/gpt") && !options.contains("zai/glm"), "{options}");
}
#[test]
fn a_tool_is_started_with_what_was_set_for_it() {
    let w = Window::new();
    w.act("Providers", "button", Value::Null);
    w.act("Claude", "choose", Value::Null);
    w.bar("segments", json!("advanced"));
    w.act("Command path", "field", json!(" C:\\claude.exe "));
    w.bar("Add Variable", Value::Null);
    w.bar("Name", json!("2BAD"));
    assert!(w.find("A name is letters, digits and underscores, and does not start with a digit.").is_some());
    assert_eq!(w.secret("ai-launch"), None);
    w.bar("Name", json!("ANTHROPIC_BASE_URL"));
    w.bar("Value of ANTHROPIC_BASE_URL", json!("https://example.com"));
    let stored = w.setting(Key::AiInstalledOverrides).to_string();
    assert!(stored.contains("claude.exe") && stored.contains("ANTHROPIC_BASE_URL") && !stored.contains("example.com"), "{stored}");
    let all = w.fake.secrets.lock().unwrap().values().cloned().collect::<Vec<_>>();
    assert_eq!(all, [r#"{"ANTHROPIC_BASE_URL":"https://example.com"}"#]);
}
#[test]
fn a_route_that_is_off_is_left_alone() {
    let w = Window::new();
    w.act("Providers", "button", Value::Null);
    w.until(|r| Window::has(r, "Local Model"));
    w.act("Local Model", "choose", Value::Null);
    w.bar("Enable Local Model", false.into());
    assert!(w.find("Turned off").is_some());
    assert_eq!(w.line("Local Model")["subtitle"], "Off");
    w.edit("cancel");
    assert!(w.find("No AI provider configured").is_some());
}
#[test]
fn a_preset_is_written_changed_and_deleted() {
    let w = Window::new();
    w.bar("Add Chat Preset", Value::Null);
    assert_eq!((w.panel().as_str(), &w.last("editor")["off"]), ("New Chat Preset", &json!(true)));
    w.act("Name", "field", json!("Writer"));
    w.bar("area", json!("Write short."));
    assert_eq!(w.last("editor")["off"], false);
    // The local model takes no instructions, so it is not offered.
    assert!(w.find("No AI provider configured").is_some());
    w.act("Icon", "icon", json!("book"));
    w.edit("save");
    assert_eq!((w.panel(), w.line("Writer")["icon"]["symbol"].as_str()), (String::new(), Some("book")));
    w.act("Writer", "Edit Writer", Value::Null);
    assert_eq!(w.panel(), "Edit Writer");
    w.act("Name", "field", json!("Author"));
    w.edit("save");
    w.act("Author", "Delete Author", Value::Null);
    w.confirm();
    assert!(w.find("Author").is_none());
}
#[test]
fn a_server_is_tried_saved_and_removed() {
    let w = Window::new();
    let stub = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/stubs/mcp.cjs");
    // A program starts in the user's own folder.
    *w.fake.home.lock().unwrap() = std::env::temp_dir().to_string_lossy().into_owned();
    w.act("Enable MCP servers", "toggle", true.into());
    w.bar("Add MCP Server", Value::Null);
    w.act("Name", "field", json!("My Files"));
    assert_eq!(w.line("Handle")["controls"][0]["text"], "@my-files");
    w.edit("save");
    assert!(!w.last("editor")["error"].is_null());
    w.act("Connection", "segments", true.into());
    w.bar("Test Connection", Value::Null);
    assert_eq!(w.last("editor")["error"], "Enter the command that starts this server.");
    w.act("Command", "field", json!("node"));
    w.act("Arguments", "field", json!(format!("\"{}\"", stub.display())));
    w.act("Environment", "area", json!("API_KEY=s3cret\nMODE="));
    w.bar("Test Connection", Value::Null);
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while !w.last("editor").to_string().contains("2 tools") {
        assert!(std::time::Instant::now() < end, "{:?}", w.lines().last());
        std::thread::sleep(Duration::from_millis(10));
    }
    w.edit("save");
    assert_eq!(w.panel(), "");
    let line = w.line("My Files")["subtitle"].as_str().unwrap().to_owned();
    assert!(line.starts_with("@my-files · ") && line.ends_with(&format!("node {}", stub.display())), "{line}");
    let saved = w.setting(Key::McpServers).to_string();
    assert!(!saved.contains("s3cret") && w.secret("mcp/").unwrap().contains("s3cret"), "{saved}");
    // What it was opened with is what comes back.
    w.act("My Files", "Edit My Files", Value::Null);
    let typed = w.control("Arguments", "field")["value"].as_str().unwrap().to_owned();
    assert_eq!(ajar_core::mcp::arguments(&typed), [stub.to_string_lossy()]);
    w.edit("cancel");
    w.act("My Files", "Remove My Files", Value::Null);
    w.confirm();
    assert!(w.find("No MCP servers yet.").is_some() && w.secret("mcp/").is_none());
}
#[test]
fn the_system_prompt_is_kept_as_it_is_typed() {
    let w = Window::new();
    w.bar("area", json!("Be brief."));
    assert_eq!(w.setting(Key::AiSystemPrompt), "Be brief.");
    w.act("Send a system prompt", "toggle", false.into());
    assert_eq!(w.setting(Key::AiSystemPromptEnabled), false);
}
