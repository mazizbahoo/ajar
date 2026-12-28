//! Serves the real interface to a browser against the fake platform, for quick visual checks on any OS.
//!
//! `ajar-dev [port]` answers `POST /invoke/<window>/<command>` and streams events from `/events/<window>`.

use ajar_app::{view::Look, App, DataDir, Drag, Host, PaletteFrame, Window};
use ajar_platform::fake::Fake;
use ajar_platform::Appearance;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Browser {
    listeners: Mutex<Vec<(String, Sender<String>)>>,
}
impl Host for Browser {
    fn emit(&self, window: &str, event: &str, mut payload: Value) {
        if window == "preview" && payload["leaves"].is_null() {
            // Where the palette would stand on the first display.
            payload["avoid"] = json!([[425, 173], [750, 475]]);
        }
        let line = format!("data: {}\n\n", json!({ "event": event, "payload": payload }));
        self.listeners.lock().unwrap().retain(|(w, tx)| (window != "*" && w != window) || tx.send(line.clone()).is_ok());
    }
    fn show_palette(&self, _: PaletteFrame) {}
    fn hide_palette(&self, _: bool) {}
    fn resize_palette(&self, _: PaletteFrame) {}
    fn open_window(&self, window: Window) {
        self.emit("palette", "openWindow", json!({ "name": window.name, "arg": window.arg }));
    }
    fn close_window(&self, _: &str) {}
    fn look_changed(&self, _: &Look, _: &Appearance) {}
    fn show_tray(&self, _: bool) {}
    fn show_notes_tray(&self, _: bool) {}
    fn show_usage_tray(&self, _: Option<ajar_app::ai::gauge::Gauge>) {}
    fn show_calendar_tray(&self, _: Option<ajar_app::calendar::icon::TrayIcon>) {}
    fn show_command_trays(&self, _: Vec<ajar_app::extensions::TrayItem>) {}
    fn fit_notes(&self, height: Option<f64>, room: f64) {
        self.emit("notes", "fit", json!({ "height": height, "room": room }));
    }
    fn corner_notes(&self) {}
    fn drag(&self, _: Drag) {}
    fn share(&self, _: String) {}
    fn quit(&self) {}
    fn relaunch(&self) {}
}

fn data_folder() -> std::path::PathBuf {
    std::env::var("AJAR_DEV_DATA").map(Into::into).unwrap_or_else(|_| std::env::temp_dir().join("ajar-dev"))
}

fn main() {
    let port = std::env::args().nth(1).unwrap_or_else(|| "4870".into());
    let host = Arc::new(Browser::default());
    let fake = Arc::new(Fake::sample());
    ajar_core::l10n::listen();
    if let Ok(language) = std::env::var("AJAR_DEV_LANGUAGE") {
        fake.region.lock().unwrap().languages = vec![language];
    }
    if let Ok(home) = std::env::var("AJAR_DEV_HOME") {
        *fake.home.lock().unwrap() = home;
    }
    let mut data = DataDir::new(data_folder());
    // As if this copy came from a release, for the pictures of an update.
    if let Ok(key) = std::env::var("AJAR_DEV_UPDATE_KEY") {
        let folder = data_folder().join("program");
        std::fs::create_dir_all(&folder).expect("a folder for the program");
        let key = ajar_core::updates::public_key(Some(&key));
        data = data.released(ajar_app::updates::Origin { channel: ajar_core::updates::Channel::Beta, key, folder, arch: "x64" });
    }
    let app = App::new(fake.clone(), host.clone(), data, env!("CARGO_PKG_VERSION"));
    let root = std::path::PathBuf::from(std::env::var("AJAR_DEV_UI").unwrap_or_else(|_| "ui/dist".into()));
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).expect("port in use");
    println!("http://127.0.0.1:{port}/?view=palette");
    for stream in listener.incoming().flatten() {
        let (app, host, root, fake) = (app.clone(), host.clone(), root.clone(), fake.clone());
        std::thread::spawn(move || drop(serve(stream, &app, &fake, &host, &root)));
    }
}

fn serve(mut stream: TcpStream, app: &Arc<App>, fake: &Fake, host: &Browser, root: &std::path::Path) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line.split(' ').nth(1).unwrap_or("/").to_owned();
    let (mut length, mut range) = (0, None);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? <= 2 {
            break;
        }
        if let Some(v) = header.to_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
        if let Some(v) = header.to_lowercase().strip_prefix("range:") {
            range = Some(v.trim().to_owned());
        }
    }
    let path = path.split('?').next().unwrap_or("/");
    if let Some(window) = path.strip_prefix("/events/") {
        let (tx, rx) = channel();
        host.listeners.lock().unwrap().push((window.into(), tx));
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\n: hi\n\n")?;
        for line in rx {
            stream.write_all(line.as_bytes())?;
        }
        return Ok(());
    }
    if let Some((window, command)) = path.strip_prefix("/invoke/").and_then(|p| p.split_once('/')) {
        let mut body = vec![0; length];
        reader.read_exact(&mut body)?;
        let args = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let answer = match command {
            "dev.start" => {
                app.start(false);
                json!({ "ok": null })
            }
            "dev.show" => {
                app.with(|c| c.show_palette(Default::default(), true, None));
                json!({ "ok": null })
            }
            "dev.flyout" => {
                let kind = if args["kind"] == "calendar" { ajar_app::flyout::Kind::Calendar } else { ajar_app::flyout::Kind::Usage };
                app.with(|c| c.toggle_flyout(kind));
                json!({ "ok": null })
            }
            // A calendar file as the only account, and the calendar on.
            "dev.calendar" => {
                app.with(|c| {
                    let account = json!([{ "id": "dev", "source": "file", "name": "", "address": args["path"], "user": "" }]);
                    c.defaults.set_raw("calendarAccounts", account);
                    c.set_setting(ajar_core::settings::Key::CalendarEnabled, true.into());
                });
                json!({ "ok": null })
            }
            // Files on the web, by address.
            "dev.pages" => {
                for (url, body) in args.as_object().into_iter().flatten() {
                    let body = body.as_array().map(|b| b.iter().filter_map(|n| Some(n.as_u64()? as u8)).collect());
                    let mut pages = fake.pages.lock().unwrap();
                    match body {
                        Some(body) => pages.insert(url.clone(), body),
                        None => pages.remove(url),
                    };
                }
                json!({ "ok": null })
            }
            "dev.update" => {
                app.with(|c| c.run_command(ajar_core::launcher::commands::CommandId::CheckForUpdates));
                json!({ "ok": null })
            }
            // Dictation on, with a model whose files are empty, a microphone, and what it will hear.
            "dev.dictation" => {
                let model = ajar_core::dictation::Model::from_raw(args["model"].as_str().unwrap_or("redux"));
                for file in model.files() {
                    let file = data_folder().join("Dictation").join(model.folder_name()).join(file);
                    std::fs::create_dir_all(file.parent().unwrap())?;
                    std::fs::write(file, "")?;
                }
                app.with(|c| {
                    c.set_setting(ajar_core::settings::Key::DictationModel, model.raw().into());
                    c.set_setting(ajar_core::settings::Key::DictationEnabled, true.into());
                    c.set_setting(ajar_core::settings::Key::DictationPlaysSounds, false.into());
                });
                fake.speech.words.lock().unwrap().push(args["words"].as_str().unwrap_or_default().into());
                fake.speech.waits.store(args["waits"] == true, std::sync::atomic::Ordering::SeqCst);
                json!({ "ok": null })
            }
            "dev.dictate" => {
                app.with(|c| c.perform(ajar_core::hotkeys::HotKeyAction::Dictation));
                json!({ "ok": null })
            }
            // Something like a voice.
            "dev.say" => {
                let sum = |n: usize| (1..=24).map(|k| (n as f32 * 0.006 * (k * k) as f32).sin() / (k as f32).sqrt()).sum::<f32>();
                fake.speech.say(&(0..16_000).map(|n| sum(n) * 0.06).collect::<Vec<_>>());
                json!({ "ok": null })
            }
            // What is selected in the app in front, and what the model answers, a piece at a time.
            "dev.selection" => {
                *fake.front.lock().unwrap() = Some(ajar_platform::FrontApp { identity: "notepad".into(), name: "Notepad".into(), ..Default::default() });
                if let Some(id) = args["connection"].as_str() {
                    fake.secrets.lock().unwrap().insert(format!("ai-key/{id}"), "sk-1".into());
                }
                *fake.selection.lock().unwrap() = (args["text"].as_str().unwrap_or_default().into(), false);
                let words: Vec<String> = args["answer"].as_str().unwrap_or_default().split_inclusive(' ').map(|t| format!("data: {}\n\n", json!({ "choices": [{ "delta": { "content": t } }] }))).collect();
                let mut pieces: Vec<&str> = words.iter().map(String::as_str).collect();
                pieces.push("data: [DONE]\n\n");
                let url = "https://openrouter.ai/api/v1/chat/completions".to_owned();
                fake.answers.lock().unwrap().insert(url, vec![ajar_platform::fake::Answer::new(200, &pieces)]);
                json!({ "ok": null })
            }
            "dev.run" => {
                let known = ajar_core::launcher::CommandId::ALL.iter().find(|c| args["command"] == c.raw());
                if let Some(command) = known {
                    app.with(|c| c.run_command(*command));
                }
                json!({ "ok": null })
            }
            "dev.said" => json!({ "ok": ajar_core::l10n::all_said() }),
            // What the next file chooser answers, and which programs run.
            "dev.choose" => {
                *fake.chosen.lock().unwrap() = args["path"].as_str().map(Into::into);
                *fake.programs.lock().unwrap() = serde_json::from_value(args["programs"].clone()).unwrap_or_default();
                json!({ "ok": null })
            }
            // Windows on the made-up desktop: app, title and frame, from front to back.
            "dev.windows" => {
                let all: Vec<(String, String, [f64; 4])> = serde_json::from_value(args).unwrap_or_default();
                let mut desk = fake.desk.lock().unwrap();
                desk.windows.clear();
                desk.open.clear();
                for (i, (app, title, [x, y, w, h])) in all.into_iter().enumerate() {
                    desk.add(i as isize + 1, &app, &title, ajar_core::window_management::Rect::new(x, y, w, h));
                }
                // The first one is in front, with a menu bar like many others.
                use ajar_core::menu_search::{read_label, Node};
                let leaf = |text: &str| {
                    let (title, keycaps) = read_label(text);
                    Node { title, keycaps, ..Default::default() }
                };
                let menu = |title: &str, items: &[&str]| Node { children: items.iter().map(|i| leaf(i)).collect(), ..leaf(title) };
                let mut file = menu("File", &["&New File\tCtrl+N", "&Open…\tCtrl+O", "&Save\tCtrl+S", "Save &As…\tCtrl+Shift+S"]);
                file.children.push(menu("Export As", &["PDF", "Web Page"]));
                *fake.menus.lock().unwrap() = vec![
                    leaf("Window"),
                    file,
                    menu("Edit", &["Undo\tCtrl+Z", "Copy\tCtrl+C", "Find && Replace\tCtrl+H"]),
                    menu("View", &["Zoom In\tCtrl++", "Full Screen\tF11"]),
                ];
                let front = desk.open.first().map(|w| ajar_platform::FrontApp {
                    window: w.window,
                    identity: w.identities[0].clone(),
                    name: w.app_name.clone(),
                    ..Default::default()
                });
                *fake.front.lock().unwrap() = front;
                json!({ "ok": null })
            }
            // One more app, at a path under the made-up home. `guarded` can't be moved.
            "dev.app" => {
                let text = |k: &str| args[k].as_str().unwrap_or_default().to_owned();
                let id = text("path");
                fake.guarded.lock().unwrap().insert(text("guarded"));
                fake.apps.lock().unwrap().push(ajar_platform::AppInfo {
                    target: id.clone(),
                    identity: Some(id.clone()),
                    name: text("name"),
                    id,
                    ..Default::default()
                });
                json!({ "ok": null })
            }
            // What is playing, and the weather anywhere.
            "dev.widgets" => {
                use ajar_core::widgets::{city, request, Place, Session};
                *fake.playing.lock().unwrap() = Some(Session {
                    app: "Music".into(),
                    app_name: "Music".into(),
                    title: "Nocturne in E-flat major".into(),
                    artist: "Frédéric Chopin".into(),
                    playing: true,
                    position: Some(83.0),
                    duration: Some(271.0),
                    can_play: true,
                    can_pause: true,
                    can_toggle: true,
                    can_next: true,
                    can_previous: true,
                    ..Default::default()
                });
                if let Some(at) = Place::from_value(&args["place"]).and_then(|p| request(&p, None)) {
                    fake.pages.lock().unwrap().insert(at.url, forecast());
                }
                let cities = args["cities"].to_string().into_bytes();
                fake.pages.lock().unwrap().insert(city::address(args["query"].as_str().unwrap_or_default(), "en"), cities);
                json!({ "ok": null })
            }
            "dev.quicklinks" => {
                let all = ajar_core::quicklinks::archive::decode(&args.to_string());
                json!({ "ok": all.map(|all| app.with(|c| c.replace_quicklinks(&all))).ok() })
            }
            "dev.commands" => {
                let all = serde_json::from_value::<Vec<_>>(args);
                json!({ "ok": all.map(|all| app.with(|c| c.replace_custom_commands(&all))).ok() })
            }
            // How the next commands go: what they print, and the status they end with. None lets them run on.
            "dev.runs" => {
                use ajar_core::custom_commands::shell::{Outcome, Termination};
                let status = args["status"].as_i64();
                *fake.endless.lock().unwrap() = status.is_none();
                *fake.prints.lock().unwrap() = serde_json::from_value(args["prints"].clone()).unwrap_or_default();
                let outcome = Outcome {
                    errors: args["errors"].as_str().map(str::to_owned),
                    ..Outcome::new(Termination::Exited(status.unwrap_or(0) as i32))
                };
                *fake.outcomes.lock().unwrap() = vec![outcome];
                json!({ "ok": null })
            }
            "dev.copy" => {
                let text = |k: &str| args[k].as_str().map(str::to_owned);
                *fake.front.lock().unwrap() = Some(ajar_platform::FrontApp {
                    identity: text("from").unwrap_or("notepad".into()),
                    name: "Notepad".into(),
                    ..Default::default()
                });
                let files = text("file").into_iter().collect::<Vec<_>>();
                let image = files.is_empty().then(|| text("image")).flatten().and_then(|p| std::fs::read(p).ok());
                let copy = ajar_platform::Copy {
                    files: files.clone(),
                    has_image: image.is_some(),
                    image: image.map(ajar_core::clipboard::capture::ImageData::Png),
                    text: text("text"),
                    ..Default::default()
                };
                fake.copies(copy, false);
                json!({ "ok": null })
            }
            _ => match app.handle(window, command, args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "error": e }),
            },
        };
        return respond(stream, "application/json", answer.to_string().as_bytes());
    }
    let ours = |kind: &str| path.strip_prefix("/icon/")?.split_once(&format!("/{kind}%3A")).map(|(n, id)| (n, format!("{kind}:{}", ajar_core::deeplink::decoded(id).unwrap_or_default())));
    if let Some((pixels, key)) = ours("clip").or_else(|| ours("look")).or_else(|| ours("widget-art")).or_else(|| ours("ext-icon")).or_else(|| ours("ext-store")).or_else(|| ours("ext")) {
        return match app.picture(&key, pixels.parse().unwrap_or(64)) {
            Some(picture) => respond(stream, ajar_app::pictures::mime(&picture), &picture),
            None => missing(stream),
        };
    }
    if let Some(id) = path.strip_prefix("/media/") {
        let part = app.media(id).and_then(|file| ajar_app::media::read(&file, range.as_deref()));
        let Some(part) = part else {
            return missing(stream);
        };
        let (status, length) = (part.status, part.bytes.len());
        write!(stream, "HTTP/1.1 {status} OK\r\nContent-Length: {length}\r\nConnection: close\r\n")?;
        part.headers().iter().try_for_each(|(k, v)| write!(stream, "{k}: {v}\r\n"))?;
        stream.write_all(b"\r\n")?;
        return stream.write_all(&part.bytes);
    }
    if let Some(key) = path.strip_prefix("/icon/") {
        return respond(stream, "image/svg+xml", stand_in_icon(key).as_bytes());
    }
    let name = path.trim_start_matches('/');
    let file = if name.is_empty() || name.contains("..") { "index.html" } else { name };
    let kind = match file.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    };
    match std::fs::read(root.join(file)) {
        Ok(bytes) => respond(stream, kind, &bytes),
        Err(_) => missing(stream),
    }
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}
/// A day of weather from this hour on, as the weather service writes it.
fn forecast() -> Vec<u8> {
    let start = (now() / 3600.0).floor() * 3600.0;
    let skies = ["clearsky_day", "partlycloudy_day", "cloudy", "rain", "heavyrainandthunder", "fog", "snow", "clearsky_night"];
    let hours = (0..24).map(|h| {
        let at = ajar_app::calculator::instant(start + f64::from(h) * 3600.0).to_string();
        json!({ "time": at, "data": {
            "instant": { "details": { "air_temperature": 14.0 + f64::from(h % 9) } },
            "next_1_hours": { "summary": { "symbol_code": skies[h as usize % skies.len()] } } } })
    });
    json!({ "properties": { "timeseries": hours.collect::<Vec<_>>() } }).to_string().into_bytes()
}

fn missing(mut stream: TcpStream) -> std::io::Result<()> {
    stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
}

fn respond(mut stream: TcpStream, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(body)
}

/// The fake computer has no real icons, so each app gets its initial on a colour of its own.
fn stand_in_icon(key: &str) -> String {
    let name = key.rsplit("%5C").next().unwrap_or(key);
    let hue = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    let letter = name.chars().find(char::is_ascii_alphanumeric).unwrap_or('A');
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect x="2" y="2" width="28" height="28" rx="7" fill="hsl({hue} 60% 48%)"/><text x="16" y="22" font-family="sans-serif" font-size="17" font-weight="600" fill="#fff" text-anchor="middle">{letter}</text></svg>"##
    )
}
