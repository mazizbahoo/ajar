//! What a command asks of us, and what it tells.

use super::session::Session;
use super::{Role, SignIn, Toast, ToastAction};
use crate::dialog::{Button, Dialog, Role as Verb, Tone};
use crate::Core;
use ajar_core::extensions::library::SYMBOL;
use ajar_core::extensions::screen::Keys;
use ajar_core::extensions::source::{Given, RaycastLink};
use ajar_core::extensions::{id_of, CommandRef, Mode};
use ajar_core::launcher::Kind;
use ajar_core::palette::PaletteMode;
use ajar_core::{brand, tr};
use ajar_platform::process::Talk;
use ajar_platform::{Clip, Error, FrontApp, Platform};
use serde_json::{json, Value};
use std::time::Duration;

/// How long a pill with a button stays, and with it the program the button belongs to.
const PILL: Duration = Duration::from_secs(7);

pub(super) fn reply(id: u64, answer: Result<Value, String>) -> String {
    match answer {
        Ok(v) => json!({ "id": id, "result": v }).to_string(),
        Err(e) => json!({ "id": id, "error": e }).to_string(),
    }
}
fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}
fn clip(p: &Value) -> Result<Clip, String> {
    let words = text(&p["text"]);
    Ok(match (text(&p["file"]), text(&p["html"])) {
        (Some(file), _) => Clip::File(file),
        (_, Some(html)) => Clip::Html { text: words.unwrap_or_else(|| plain(&html)), html },
        _ => Clip::Text(words.ok_or_else(|| tr!("There is nothing to copy."))?),
    })
}
/// The words of a piece of HTML, for apps that read only those.
fn plain(html: &str) -> String {
    let (mut out, mut is_tag) = (String::new(), false);
    for c in html.chars() {
        match c {
            '<' => is_tag = true,
            '>' if is_tag => is_tag = false,
            c if !is_tag => out.push(c),
            _ => {}
        }
    }
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&nbsp;", " "), ("&amp;", "&")].iter().fold(out, |t, (a, b)| t.replace(a, b))
}
/// `file://` as the path it means.
fn target(link: &str) -> String {
    let Some(path) = link.strip_prefix("file://") else { return link.into() };
    let path = ajar_core::deeplink::decoded(path).unwrap_or_else(|| path.into());
    match path.strip_prefix('/') {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.replace('/', "\\"),
        _ => path,
    }
}
fn app_view(name: &str, path: &str, identity: &str) -> Value {
    json!({ "name": name, "localizedName": name, "path": path, "windowsAppId": identity })
}

impl Core {
    fn reply_to(&mut self, run: u64, id: u64, answer: Result<Value, String>) {
        if let Some(s) = self.session(run) {
            s.answer(id, answer);
        }
    }
    /// Asks Windows for something off the lock, and passes its answer on.
    fn answer_with(&self, run: u64, id: u64, work: impl FnOnce(&dyn Platform) -> Result<Value, Error> + Send + 'static) {
        self.background(work, move |c, r| c.reply_to(run, id, r.map_err(|e| e.0)));
    }
    /// The app behind the palette, which an extension calls the frontmost one.
    fn behind(&self) -> Result<FrontApp, String> {
        self.paste_target().ok_or_else(|| tr!("No other app is in front."))
    }

    pub(super) fn extension_asked(&mut self, run: u64, id: u64, method: &str, p: Value) {
        let Some(s) = self.session(run) else { return };
        let (command, role) = (s.command.clone(), s.role);
        let quiet = role == Role::Quiet;
        let done = Ok(Value::Null);
        let answer = match method {
            "clipboard.copy" => {
                let marked = p["concealed"] == true;
                match clip(&p) {
                    Ok(clip) => return self.answer_with(run, id, move |p| p.write_clipboard(&clip, marked).map(|_| Value::Null)),
                    Err(e) => Err(e),
                }
            }
            "clipboard.clear" => return self.answer_with(run, id, |p| p.write_clipboard(&Clip::Text(String::new()), true).map(|_| Value::Null)),
            "clipboard.paste" => match (clip(&p), self.behind()) {
                _ if quiet => done,
                (Ok(clip), Ok(into)) => {
                    let write = move |p: &dyn Platform| p.write_clipboard(&clip, true);
                    if p["keepOpen"] == true && self.palette.is_visible() {
                        return self.paste_clip_in_place(write, move |c| c.reply_to(run, id, Ok(Value::Null)));
                    }
                    self.extension_closes(run, false, "default");
                    return self.answer_with(run, id, move |p| write(p).and_then(|change| p.paste(&into, change)).map(|()| Value::Null));
                }
                (Err(e), _) | (_, Err(e)) => Err(e),
            },
            "clipboard.read" => match p["offset"].as_u64().unwrap_or_default() as usize {
                0 => {
                    return self.answer_with(run, id, |p| {
                        let copy = p.read_clipboard().unwrap_or_default();
                        Ok(json!({ "text": p.clipboard_text().unwrap_or_default(), "file": copy.files.first(), "html": copy.html }))
                    })
                }
                n => {
                    let item = self.clip.store.items().iter().filter(|_| self.clip.store.is_open()).nth(n).cloned();
                    Ok(item.map_or_else(|| json!({ "text": "" }), |i| json!({ "text": i.text, "file": i.file_path() })))
                }
            },
            "window.close" => {
                self.extension_closes(run, p["clear"] == true, p["pop"].as_str().unwrap_or("default"));
                done
            }
            "window.root" => {
                self.extension_pops(run, p["clear"] == true);
                done
            }
            "hud" => {
                if !quiet {
                    let action = p["actions"].get(0).and_then(|a| Some((text(&a["title"])?, a["callback"].as_u64()?)));
                    self.extension_closes(run, p["clear"] == true, p["pop"].as_str().unwrap_or("default"));
                    let pill = Toast { style: "neutral".into(), title: text(&p["title"]).unwrap_or_default(), ..Toast::of(run) };
                    let actions = action.into_iter().map(|(title, callback)| ToastAction { title, keys: None, callback }).collect();
                    self.show_extension_toast(Toast { actions, ..pill });
                }
                done
            }
            "toast" => {
                if !quiet {
                    let actions = p["actions"].as_array().into_iter().flatten().filter_map(|a| {
                        Some(ToastAction { title: text(&a["title"])?, keys: Keys::read(&a["shortcut"]), callback: a["callback"].as_u64()? })
                    });
                    let toast = Toast {
                        id: p["id"].as_u64().unwrap_or_default(),
                        style: text(&p["style"]).unwrap_or_default(),
                        title: text(&p["title"]).unwrap_or_default(),
                        message: text(&p["message"]),
                        actions: actions.collect(),
                        ..Toast::of(run)
                    };
                    self.show_extension_toast(toast);
                }
                done
            }
            "toast.hide" => {
                if self.extensions.toast.as_ref().is_some_and(|t| t.run == run && Some(t.id) == p["id"].as_u64()) {
                    self.hide_extension_toast();
                }
                done
            }
            "alert" if quiet => Ok(false.into()),
            "alert" => return self.extension_alert(run, id, &command, &p),
            "open" => return self.extension_opens(run, id, &p),
            "reveal" => {
                let path = text(&p["path"]).unwrap_or_default();
                return self.answer_with(run, id, move |p| p.reveal(&path).map(|()| Value::Null));
            }
            "trash" => {
                let paths: Vec<String> = p["paths"].as_array().into_iter().flatten().filter_map(text).collect();
                return self.answer_with(run, id, move |p| paths.iter().try_for_each(|f| p.recycle(f)).map(|()| Value::Null));
            }
            "applications" => {
                let (of, scopes) = (text(&p["path"]), self.search_scopes());
                return self.answer_with(run, id, move |p| {
                    let opener = of.as_ref().and_then(|f| p.opener(f)).map(|(exe, _)| exe.to_lowercase());
                    let all = p.apps(&scopes).into_iter().map(|a| {
                        let path = a.executable.map_or(a.target, |e| e.to_string_lossy().into_owned());
                        (a.name, path, a.identity.unwrap_or(a.id))
                    });
                    let fits = all.filter(|(_, path, _)| of.is_none() || opener.as_deref() == Some(&path.to_lowercase()));
                    Ok(fits.map(|(n, p, i)| app_view(&n, &p, &i)).collect())
                });
            }
            "application.default" => {
                let path = text(&p["path"]).unwrap_or_default();
                return self.answer_with(run, id, move |p| match p.opener(&path) {
                    Some((exe, name)) => Ok(app_view(&name, &exe, &exe.to_lowercase())),
                    None => Err(Error(tr!("No app opens this file."))),
                });
            }
            "application.front" => self.behind().map(|f| {
                let name = self.app_named(&f.identity).map_or(f.name, |a| a.0);
                app_view(&name, &f.executable.map(|e| e.to_string_lossy().into_owned()).unwrap_or_default(), &f.identity)
            }),
            "selection.text" => match self.behind() {
                Ok(front) => {
                    // Pressing Ctrl C there needs its focus, which it has only while the palette is away.
                    let may_copy = !self.palette.is_visible();
                    return self.answer_with(run, id, move |p| {
                        let found = p.selected_text(&front, may_copy).filter(|t| !t.is_empty());
                        found.map(Value::from).ok_or_else(|| Error(tr!("No text is selected.")))
                    });
                }
                Err(e) => Err(e),
            },
            "selection.files" => match self.behind() {
                Ok(front) => {
                    return self.answer_with(run, id, move |p| {
                        let found = p.selected_files(&front).ok_or_else(|| Error(tr!("File Explorer isn’t in front.")))?;
                        Ok(found.iter().map(|path| json!({ "path": path })).collect())
                    })
                }
                Err(e) => Err(e),
            },
            "preferences.open" => {
                if !quiet {
                    self.configure_extension(&command.extension);
                }
                done
            }
            "command.subtitle" => {
                if let Some(i) = self.extensions.installed.get_mut(&command.extension) {
                    i.command_record(&command.command).refresh.subtitle = text(&p["subtitle"]);
                }
                self.keep_record(&command.extension);
                self.publish_extensions();
                done
            }
            "command.launch" => return self.extension_launches(run, id, &command, role, &p),
            "search.clear" => {
                if self.is_on_show(run) {
                    self.palette.rewrite_query("");
                    if p["scroll"] == true {
                        self.palette.selection = 0;
                        self.palette.tokens.follow += 1;
                    }
                }
                done
            }
            "create" if quiet => Err(tr!("A command that runs by itself can’t open another one.")),
            "create" => {
                let of = |name: &str| text(&p["values"][name]).unwrap_or_default();
                match p["kind"].as_str() {
                    Some("snippet") => self.create_snippet(&of("name"), &of("text"), &of("keyword")),
                    Some("quicklink") => {
                        let app = &p["values"]["application"];
                        let app = text(app).or_else(|| text(&app["path"])).map(|a| self.identity_of(&a));
                        self.create_quicklink(&of("name"), &text(&p["values"]["link"]).unwrap_or_else(|| of("target")), app);
                    }
                    _ => return self.reply_to(run, id, Err(tr!("%@ can’t do this yet.", brand::NAME))),
                }
                done
            }
            "quicklook" => {
                if !quiet {
                    self.toggle_quick_look(&text(&p["path"]).unwrap_or_default(), text(&p["name"]));
                }
                done
            }
            "oauth.authorize" => return self.extension_signs_in(run, id, role, &p),
            "oauth.set" | "oauth.get" | "oauth.remove" => {
                let name = format!("extension/{}/sign-in/{}", command.extension, p["provider"].as_str().unwrap_or_default());
                if method == "oauth.get" {
                    return self.answer_with(run, id, move |p| Ok(json!(p.secret(&name))));
                }
                let tokens = text(&p["tokens"]).filter(|_| method == "oauth.set");
                if let Some(i) = self.extensions.installed.get_mut(&command.extension) {
                    if tokens.is_some() {
                        i.record.secrets.insert(name.clone());
                    } else {
                        i.record.secrets.remove(&name);
                    }
                    self.keep_record(&command.extension);
                }
                return self.answer_with(run, id, move |p| p.set_secret(&name, tokens.as_deref()).map(|()| Value::Null));
            }
            _ => Err(tr!("%@ can’t do this yet.", brand::NAME)),
        };
        self.reply_to(run, id, answer);
    }

    pub(super) fn extension_said(&mut self, run: u64, method: &str, p: Value) {
        let is_shown = self.is_on_show(run);
        let Some(s) = self.session(run) else { return };
        let (command, role) = (s.command.clone(), s.role);
        let words = || (text(&p["message"]).unwrap_or_else(|| tr!("Something went wrong.")), text(&p["stack"]).unwrap_or_default());
        match method {
            "screen" => self.extension_drew(run, p),
            "log" => self.note_extension_log(&command, p["level"].as_str().unwrap_or("info"), p["text"].as_str().unwrap_or_default()),
            "failed" => self.extension_ended(run, Some(words())),
            "problem" => {
                let (title, stack) = words();
                self.note_extension_log(&command, "error", if stack.is_empty() { &title } else { &stack });
                if role != Role::Quiet {
                    self.show_extension_toast(Toast { style: "failure".into(), title, ..Toast::of(run) });
                }
            }
            "done" => {
                if p["missed"] == true {
                    self.report(&tr!("The menu has changed. Open it again."));
                }
                self.extension_ended(run, None);
            }
            "left" if is_shown => {
                if !self.palette.pop(false) {
                    self.hide_palette(true);
                    self.palette.prepare(PaletteMode::Launcher);
                }
            }
            "store" => {
                if let (Some(key), Some(i)) = (text(&p["key"]), self.extensions.installed.get_mut(&command.extension)) {
                    i.command_record(&command.command).stored.insert(key, p["value"].clone());
                    self.keep_record(&command.extension);
                }
            }
            "draft" => {
                if let Some(i) = self.extensions.installed.get_mut(&command.extension) {
                    i.command_record(&command.command).draft = Some(p["values"].clone()).filter(|v| !v.is_null());
                    self.keep_record(&command.extension);
                }
            }
            "form.focus" => s.focus_field(p["node"].as_u64()),
            _ => {}
        }
    }

    // ---- Coming and going

    /// It wants the palette away. What it still has to do goes on.
    fn extension_closes(&mut self, run: u64, clear: bool, pop: &str) {
        let is_shown = self.is_on_show(run);
        if let Some(s) = self.session(run) {
            s.has_closed = true;
            s.is_suspended = pop == "suspended";
        }
        // Only its own palette, or the launcher it was started from.
        if self.session(run).is_none_or(|s| s.role == Role::Quiet) || !self.palette.is_visible() {
            return;
        }
        self.hide_palette(true);
        if pop == "immediate" || clear && !is_shown {
            self.palette.prepare(PaletteMode::Launcher);
        } else if clear {
            self.palette.rewrite_query("");
        }
    }
    fn extension_pops(&mut self, run: u64, clear: bool) {
        if !self.is_on_show(run) {
            return;
        }
        if let Some(s) = self.session(run) {
            s.has_closed = true;
        }
        self.palette.return_to_launcher(clear);
    }
    fn extension_opens(&mut self, run: u64, id: u64, p: &Value) {
        let link = text(&p["target"]).unwrap_or_default();
        let app = text(&p["application"]).map(|a| self.identity_of(&a));
        if let Some(link) = RaycastLink::parse(&link).filter(|_| app.is_none()) {
            let Some(s) = self.session(run) else { return };
            let (from, role) = (s.command.clone(), s.role);
            return match link {
                RaycastLink::Command { command, given } if self.extensions.get(&command).is_some() => self.extension_starts(run, id, &from, role, command, given),
                _ if role == Role::Quiet => self.reply_to(run, id, Err(tr!("A command that runs by itself can’t open another one."))),
                link => {
                    self.open_raycast_link(link, true);
                    self.reply_to(run, id, Ok(Value::Null));
                }
            };
        }
        let to = target(&link);
        self.answer_with(run, id, move |p| p.open_with(&to, app.as_deref(), false).map(|()| Value::Null));
    }
    /// An extension names an app by its path, its name or its id.
    fn identity_of(&self, app: &str) -> String {
        let is_it = |e: &&ajar_core::launcher::AppEntry| {
            e.kind == Kind::Application && [Some(&e.name), Some(&e.id), Some(&e.target), e.bundle_id.as_ref()].iter().flatten().any(|n| n.eq_ignore_ascii_case(app))
        };
        self.index.entries().iter().find(is_it).and_then(|e| e.bundle_id.clone()).unwrap_or_else(|| app.to_lowercase())
    }
    fn extension_launches(&mut self, run: u64, id: u64, from: &CommandRef, role: Role, p: &Value) {
        let own = self.extensions.installed.get(&from.extension).map(|i| (i.manifest.owner.clone(), i.manifest.name.clone())).unwrap_or_default();
        let (owner, name) = (text(&p["owner"]).unwrap_or(own.0), text(&p["extension"]).unwrap_or(own.1));
        let command = CommandRef::new(id_of(&owner, &name), p["name"].as_str().unwrap_or_default());
        let in_background = p["background"] == true;
        if self.extensions.get(&command).is_none() {
            return self.reply_to(run, id, Err(tr!("This extension is no longer installed.")));
        }
        let arguments = p["arguments"].as_object().into_iter().flatten();
        let given = Given {
            arguments: arguments.map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_owned))).collect(),
            context: Some(p["context"].clone()).filter(|c| !c.is_null()),
            fallback_text: text(&p["fallbackText"]),
            in_background,
        };
        self.extension_starts(run, id, from, role, command, given);
    }
    /// One command starts another, whichever way it asked for that.
    fn extension_starts(&mut self, run: u64, id: u64, from: &CommandRef, role: Role, command: CommandRef, given: Given) {
        if role == Role::Quiet && !given.in_background {
            return self.reply_to(run, id, Err(tr!("A command that runs by itself can’t open another one.")));
        }
        let other = command.extension.clone();
        let key = format!("launch {other}");
        let go = move |c: &mut Core| {
            c.reply_to(run, id, Ok(Value::Null));
            match given.in_background {
                true => c.start_extension(&command, given, Role::Quiet, None),
                false => c.run_extension_from_outside(&command, given),
            }
        };
        let is_settled = self.extensions.installed.get(&from.extension).is_some_and(|i| i.record.settled.contains(&key));
        if other == from.extension || is_settled {
            return go(self);
        }
        // Nobody asked for anything, so there is nobody to answer.
        if role == Role::Quiet {
            return self.reply_to(run, id, Err(tr!("It wasn’t allowed.")));
        }
        // Another one's data may be behind that command.
        let title = |c: &Core, id: &str| c.extensions.installed.get(id).map_or_else(String::new, |i| i.manifest.title.clone());
        let (this, that) = (title(self, &from.extension), title(self, &other));
        let buttons = vec![Button::new(tr!("Always Allow"), Verb::Standard), Button::new(tr!("Run Once"), Verb::Standard), Button::new(tr!("Cancel"), Verb::Cancel)];
        let mut dialog = Dialog::new(tr!("Let “%@” run a command of “%@”?", this, that), buttons).symbol(SYMBOL, Tone::Neutral);
        dialog.default_index = dialog.cancel_index;
        let from = from.extension.clone();
        self.ask(dialog, move |c, answer, _| match answer {
            0 => {
                c.settle(&from, key);
                go(c);
            }
            1 => go(c),
            _ => c.reply_to(run, id, Err(tr!("It wasn’t allowed."))),
        });
    }
    fn settle(&mut self, extension: &str, key: String) {
        if let Some(i) = self.extensions.installed.get_mut(extension) {
            i.record.settled.push(key);
            self.keep_record(extension);
        }
    }
    fn extension_alert(&mut self, run: u64, id: u64, command: &CommandRef, p: &Value) {
        let title = text(&p["title"]).unwrap_or_default();
        let key = format!("alert {title}");
        let remembers = p["remember"] == true;
        if remembers && self.extensions.installed.get(&command.extension).is_some_and(|i| i.record.settled.contains(&key)) {
            return self.reply_to(run, id, Ok(true.into()));
        }
        let is_grave = p["primary"]["style"] == "destructive";
        let mut buttons = vec![Button::new(text(&p["primary"]["title"]).unwrap_or_else(|| tr!("OK")), if is_grave { Verb::Destructive } else { Verb::Standard })];
        if remembers {
            buttons.push(Button::new(tr!("Don’t Ask Again"), buttons[0].role));
        }
        buttons.push(Button::new(text(&p["dismiss"]["title"]).unwrap_or_else(|| tr!("Cancel")), Verb::Cancel));
        let mut dialog = Dialog::new(title, buttons).symbol(SYMBOL, if is_grave { Tone::Danger } else { Tone::Neutral });
        dialog.message = text(&p["message"]);
        let extension = command.extension.clone();
        self.ask(dialog, move |c, answer, _| {
            if remembers && answer == 1 {
                c.settle(&extension, key);
            }
            c.reply_to(run, id, Ok((answer == 0 || remembers && answer == 1).into()));
        });
    }

    // ---- Pills

    /// One at a time, like every readout. The one whose words change stays the same one.
    pub(super) fn show_extension_toast(&mut self, mut toast: Toast) {
        toast.voice = self.session(toast.run).and_then(|s| s.voice.clone());
        self.extensions.showing += 1;
        toast.showing = self.extensions.showing;
        let tone = match toast.style.as_str() {
            "failure" => "danger",
            "animated" => "progress",
            "neutral" => "neutral",
            _ => "success",
        };
        let message = match &toast.message {
            Some(m) if !toast.title.is_empty() => format!("{} · {m}", toast.title),
            Some(m) => m.clone(),
            None => toast.title.clone(),
        };
        let action = toast.actions.first().map(|a| a.title.clone());
        self.cx.host.emit("hud", "hud", json!({ "tone": tone, "message": message, "action": action }));
        let showing = toast.showing;
        if tone != "progress" {
            self.later(PILL, move |c| {
                if c.extensions.toast.as_ref().is_some_and(|t| t.showing == showing) {
                    c.extensions.toast = None;
                }
            });
        }
        self.extensions.toast = Some(toast);
    }
    pub(super) fn hide_extension_toast(&mut self) {
        if self.extensions.toast.take().is_some() {
            self.cx.host.emit("hud", "hud", json!({ "gone": true }));
        }
    }
    /// The button on the pill, or one of the chords the toast gave its actions.
    pub(crate) fn press_extension_toast(&mut self, keys: Option<&Keys>) -> bool {
        let Some(toast) = &self.extensions.toast else { return false };
        let pressed = toast.actions.iter().find(|a| keys.is_none() || a.keys.as_ref() == keys);
        let Some((action, voice)) = pressed.zip(toast.voice.as_ref()) else { return false };
        voice.say(json!({ "method": "callback", "params": { "id": action.callback } }).to_string());
        self.hide_extension_toast();
        true
    }
    /// A command that is through may have left a pill: one of work that goes on is over with it, and one with a button
    /// keeps the program for as long as it can be pressed.
    /// One that goes before its own end takes along what it stood for: its spinner and its open sign-in.
    pub(super) fn drop_session(&mut self, s: Session) {
        self.extensions.sign_ins.retain(|i| i.run != s.run);
        self.settle_toast(s.run, None);
    }
    pub(super) fn is_at_work(&self, run: u64) -> bool {
        self.extensions.toast.as_ref().is_some_and(|t| t.run == run && t.style == "animated")
    }
    pub(super) fn settle_toast(&mut self, run: u64, talk: Option<Talk>) {
        let Some(toast) = self.extensions.toast.as_ref().filter(|t| t.run == run) else { return };
        if toast.style == "animated" {
            self.hide_extension_toast();
        } else if !toast.actions.is_empty() {
            self.later(PILL, move |_| drop(talk));
        }
    }

    // ---- Signing in

    fn extension_signs_in(&mut self, run: u64, id: u64, role: Role, p: &Value) {
        let url = text(&p["url"]).filter(|u| u.starts_with("https://") || u.starts_with("http://localhost") || u.starts_with("http://127.0.0.1"));
        let (Some(url), Some(state)) = (url, text(&p["state"])) else {
            return self.reply_to(run, id, Err(tr!("This sign-in has no address that can be opened.")));
        };
        if role != Role::Front {
            return self.reply_to(run, id, Err(tr!("Sign in from one of the extension’s commands first.")));
        }
        let provider = text(&p["provider"]).unwrap_or_default();
        let dialog = Dialog::confirm(tr!("Sign in to %@", provider), tr!("Open Browser"), Verb::Standard)
            .message(text(&p["description"]).unwrap_or_else(|| tr!("Your browser opens. %@ comes back when you are done.", brand::NAME)))
            .symbol("person.crop.circle", Tone::Neutral);
        self.ask(dialog, move |c, answer, _| {
            if answer != 0 {
                return c.reply_to(run, id, Err(tr!("The sign-in was cancelled.")));
            }
            c.extensions.sign_ins.push(SignIn { state, run, call: id });
            c.act(move |p| p.open(&url));
        });
    }

    // ---- Links

    /// A `raycast://` link. False when it isn't one, or when there is nothing here for it.
    pub(crate) fn open_raycast_link(&mut self, link: RaycastLink, is_own: bool) -> bool {
        if !self.extensions_are_on() {
            return false;
        }
        match link {
            RaycastLink::SignedIn { state, code } => {
                let at = self.extensions.sign_ins.iter().position(|i| i.state == state);
                let Some(at) = at else { return true };
                let i = self.extensions.sign_ins.remove(at);
                let code = code.map(Value::from).map_err(|e| if e.is_empty() { tr!("The sign-in was cancelled.") } else { e });
                self.reply_to(i.run, i.call, code);
                if self.session(i.run).is_some_and(|s| s.mode == Mode::View) {
                    self.show_palette(PaletteMode::ExtensionCommand, true, None);
                }
            }
            RaycastLink::Install { owner, extension } => self.show_in_store(&owner, &extension),
            RaycastLink::Command { command, given } if self.extensions.get(&command).is_some() => match is_own {
                true => self.run_extension_from_outside(&command, given),
                false => self.run_linked_extension(command, given),
            },
            RaycastLink::Command { .. } | RaycastLink::Other => self.show_launcher(),
        }
        true
    }
}

impl Session {
    pub fn answer(&self, id: u64, answer: Result<Value, String>) {
        if let Some(voice) = &self.voice {
            voice.say(reply(id, answer));
        }
    }
}
impl Toast {
    fn of(run: u64) -> Self {
        Self { run, id: 0, style: String::new(), title: String::new(), message: None, actions: vec![], showing: 0, voice: None }
    }
}
