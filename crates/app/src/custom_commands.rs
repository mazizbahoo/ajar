//! Custom commands at work: the library, the one way to run a command with its gates, and what is said afterwards.

use crate::dialog::{Button, Dialog, Role, Tone};
use crate::strip::{Field, Strip};
use crate::{Core, Window};
use ajar_core::custom_commands::editor::Draft;
use ajar_core::custom_commands::raycast;
use ajar_core::custom_commands::shell::{launch, Outcome, Termination, NOT_FOUND};
use ajar_core::custom_commands::store::CommandStore;
use ajar_core::custom_commands::{Argument, CommandError, CustomCommand, SYMBOL};
use ajar_core::launcher::{AppEntry, CommandId, Icon, IconTint, Kind};
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::snippets::template::Values;
use ajar_core::tr;
use ajar_platform::{Choose, Run, Stop};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Default)]
pub struct CustomCommands {
    pub store: CommandStore,
    pub editor: Option<Editor>,
    editors: u64,
    /// What the output window shows, with the button that ends it while it runs.
    shown: Option<Shown>,
    runs: u64,
    /// The last line typed into the launcher, which the library has no entry for.
    last_line: Option<(Uuid, String)>,
}
pub struct Editor {
    pub id: u64,
    pub draft: Draft,
    /// The draft as the form last started from it.
    pub first: Draft,
    /// The folder picked in Windows' own window, and how many were.
    pub picked: Option<(String, u64)>,
    /// Moves when the caret must go where the draft says.
    pub focus: u64,
}

struct Shown {
    run: u64,
    command: CustomCommand,
    started_at: f64,
    /// Everything it printed, or the end of a very long story.
    log: String,
    /// Its summary, a hint for a failure the user can fix, whether it went well, and when it ended.
    ended: Option<(String, Option<String>, bool, f64)>,
    stop: Arc<Stop>,
}
/// Past this the beginning goes: a command says at the end how it went.
const LOG_LIMIT: usize = 256 * 1024;

impl Core {
    // ---- The feature's switch

    pub(crate) fn custom_commands_setting_changed(&mut self, key: Key) {
        match key {
            Key::CustomCommandsEnabled => self.apply_custom_commands_enabled(),
            Key::CustomCommandsShowInLauncher => self.publish_custom_commands(),
            _ => {}
        }
    }
    pub(crate) fn apply_custom_commands_enabled(&mut self) {
        if !self.defaults.bool(Key::CustomCommandsEnabled) {
            self.cancel_custom_command();
            self.palette.remove_screen(PaletteMode::CustomCommandEditor);
            self.palette.remove_screen(PaletteMode::CustomCommands);
        }
        self.publish_custom_commands();
    }
    /// Either switch off keeps them out of the launcher altogether.
    fn publish_custom_commands(&mut self) {
        let listed =
            self.defaults.bool(Key::CustomCommandsEnabled) && self.defaults.bool(Key::CustomCommandsShowInLauncher);
        let all = self.commands.store.enabled().filter(|c| listed && c.in_root_search);
        let mut entries: Vec<AppEntry> = all.map(command_entry).collect();
        entries.sort_by(|a, b| ajar_core::text::name_compare(&a.name, &b.name));
        self.index.set(Kind::CustomCommand, entries);
    }
    pub fn custom_command(&self, id: Uuid) -> Option<&CustomCommand> {
        self.commands.store.get(id)
    }
    pub fn custom_command_of(&self, entry: &str) -> Option<&CustomCommand> {
        self.custom_command(CustomCommand::id_of(entry)?)
    }
    pub fn custom_command_rows(&self) -> Vec<CustomCommand> {
        self.commands.store.matching(self.palette.query())
    }

    // ---- The library

    /// Runs a change, then hands the launcher the list. The highlight stays on its row.
    fn change_commands<R>(&mut self, change: impl FnOnce(&mut CommandStore, &mut ajar_core::settings::Defaults) -> R) -> R {
        let light = self.custom_command_rows().get(self.palette.selection).map(|c| c.id);
        let done = change(&mut self.commands.store, &mut self.defaults);
        self.publish_custom_commands();
        if self.palette.mode() == PaletteMode::CustomCommands {
            let at = self.custom_command_rows().iter().position(|c| Some(c.id) == light);
            self.palette.selection = at.unwrap_or(self.palette.selection);
        }
        done
    }
    pub fn add_custom_command(&mut self, draft: &CustomCommand) -> Result<CustomCommand, CommandError> {
        self.change_commands(|s, d| s.add(d, draft))
    }
    /// Keeps the command and its shortcut, but takes it from everywhere that could run it.
    pub fn enable_custom_command(&mut self, id: Uuid, on: bool) {
        self.change_commands(|s, d| s.set_enabled(d, id, on));
    }
    pub fn show_custom_command_in_root(&mut self, id: Uuid, on: bool) {
        self.change_commands(|s, d| s.set_in_root_search(d, id, on));
    }
    pub fn delete_custom_command(&mut self, id: Uuid) {
        let Some(c) = self.custom_command(id) else { return };
        let dialog = Dialog::confirm(tr!("Delete “%@”?", c.name), tr!("Delete"), Role::Destructive)
            .message(tr!("Its shortcut, favorite slot and learned ranking go with it."))
            .symbol(c.symbol(), Tone::Danger);
        self.confirm(dialog, move |core| {
            let Some(entry) = core.custom_command(id).map(CustomCommand::entry_id) else { return };
            core.forget_entries([entry].into());
            core.change_commands(|s, d| s.remove(d, id));
        });
    }
    /// The whole library at once, as a backup brings it.
    pub fn replace_custom_commands(&mut self, incoming: &[CustomCommand]) -> usize {
        let ids = |c: &Core| c.commands.store.all().iter().map(CustomCommand::entry_id).collect::<HashSet<_>>();
        let before = ids(self);
        let count = self.change_commands(|s, d| s.replace(d, incoming));
        let now = ids(self);
        self.forget_entries(before.difference(&now).cloned().collect());
        count
    }

    // ---- The editor

    pub fn edit_custom_command(&mut self, c: Option<CustomCommand>) {
        if !self.defaults.bool(Key::CustomCommandsEnabled) {
            return;
        }
        self.commands.editors += 1;
        let draft = Draft::new(c);
        self.commands.editor =
            Some(Editor { id: self.commands.editors, first: draft.clone(), draft, picked: None, focus: 0 });
        self.show_palette(PaletteMode::CustomCommandEditor, false, None);
    }
    pub fn save_custom_command(&mut self) {
        let on = self.defaults.bool(Key::CustomCommandsEnabled);
        let Some(draft) = self.commands.editor.as_ref().map(|e| e.draft.clone()).filter(|d| on && d.can_save()) else { return };
        let mut value = draft.command();
        let saved = if draft.original.is_none() {
            self.add_custom_command(&value).map(|_| tr!("Command created")).map_err(|e| e.to_string())
        } else if let Some(current) = self.custom_command(value.id) {
            value.is_enabled = current.is_enabled;
            let saved = self.change_commands(|s, d| s.update(d, &value));
            saved.map(|_| tr!("Command saved")).map_err(|e| e.to_string())
        } else {
            Err(tr!("This command was deleted. Copy your changes before closing."))
        };
        match saved {
            Ok(told) => {
                self.cancel_custom_command();
                self.hud("success", &told);
            }
            Err(e) => {
                if let Some(editor) = &mut self.commands.editor {
                    editor.draft.error = Some(e);
                }
            }
        }
    }
    /// Leaves the editor for the screen under it.
    pub(crate) fn cancel_custom_command(&mut self) {
        if self.palette.mode() == PaletteMode::CustomCommandEditor && !self.palette.pop(true) {
            self.hide_palette(true);
            self.palette.prepare(PaletteMode::Launcher);
        }
        self.commands.editor = None;
    }
    pub fn choose_command_folder(&mut self) {
        let Some(editor) = &self.commands.editor else { return };
        let (id, now) = (editor.id, editor.draft.value.folder.clone().unwrap_or_default());
        let how = Choose::folder(tr!("Choose the folder this command runs in."), tr!("Choose"));
        // The palette stays up under Windows' window, though it loses the focus to it.
        self.lend_focus();
        self.background(
            move |p| {
                let home = p.home_folder();
                let at = now.strip_prefix('~').map_or(now.clone(), |rest| format!("{home}{rest}"));
                let how = Choose { at: Some(at).filter(|a| !a.is_empty()), ..how };
                p.choose_file(&how).map(|path| raycast::short(&path, &home))
            },
            move |c, picked| {
                c.take_focus_back();
                let (Some(path), Some(editor)) = (picked, &mut c.commands.editor) else { return };
                if editor.id == id {
                    editor.draft.value.folder = Some(path.clone());
                    editor.picked = Some((path, editor.picked.as_ref().map_or(1, |p| p.1 + 1)));
                }
            },
        );
    }

    // ---- Raycast's scripts

    /// Adds a folder of script commands, without the names that are here already.
    pub fn import_scripts(&mut self) {
        self.hide_palette(false);
        let how = Choose::folder(tr!("Choose a folder of Raycast script commands."), tr!("Import"));
        self.background(
            move |p| p.choose_file(&how).map(|folder| raycast::scan(Path::new(&folder), &p.home_folder())),
            |c, found| {
                let Some(found) = found else { return };
                let nothing = |c: &mut Core, message| c.tell(tr!("Nothing to Import"), message, Tone::Neutral);
                if found.is_empty() {
                    return nothing(c, tr!("No Raycast script commands were found in this folder."));
                }
                let count = found.len();
                // They run whatever they hold, so this warns as a backup with commands in it does.
                let dialog = Dialog::confirm(tr!("Import %@ scripts?", count.to_string()), tr!("Import"), Role::Standard)
                    .message(tr!("Imported commands run these files with your user account. Only import scripts you trust."))
                    .symbol(SYMBOL, Tone::Danger);
                c.confirm(dialog, move |c| {
                    let added = c.change_commands(|s, d| s.add_all(d, &found));
                    if added == 0 {
                        return nothing(c, tr!("Every script in this folder is already in your library."));
                    }
                    let message = if added == count {
                        tr!("Imported %@ commands.", added.to_string())
                    } else {
                        let skipped = (count - added).to_string();
                        tr!("Imported %@ commands. Skipped %@ already in your library.", added.to_string(), skipped)
                    };
                    c.tell(tr!("Scripts Imported"), message, Tone::Success);
                });
            },
        );
    }
    fn tell(&mut self, title: String, message: String, tone: Tone) {
        self.ask(Dialog::notice(title, message, SYMBOL, tone), |_, _, _| {});
    }

    // ---- Running

    /// The one way in, so nothing gets past a required value or the question.
    pub fn run_custom_command(&mut self, id: Uuid, values: Values) {
        if !self.defaults.bool(Key::CustomCommandsEnabled) {
            return;
        }
        let Some(command) = self.custom_command(id).filter(|c| c.is_enabled).cloned() else { return };
        let Some(values) = command.positional(&values) else { return self.show_arguments(&command, values) };
        self.hide_if_visible();
        if !command.requires_confirmation {
            return self.start_command(command, values);
        }
        let message = tr!("Are you sure you want to run this command?\n\n%@", command.command);
        // Not a warning: their own command only wants a second Enter.
        let dialog = Dialog::confirm(command.name.clone(), tr!("Run"), Role::Standard)
            .message(message)
            .symbol(command.symbol(), Tone::Neutral);
        self.confirm(dialog, move |c| c.start_command(command, values));
    }
    /// Opens root search on that row alone, with the caret in the first field still empty.
    fn show_arguments(&mut self, command: &CustomCommand, values: Values) {
        self.show_palette(PaletteMode::Launcher, false, Some(&command.name));
        // After it is shown, which clears everything a screen starts with.
        let entry = command.entry_id();
        self.palette.argument_entry = Some(entry.clone());
        for (field, value) in values {
            self.palette.arguments.insert((entry.clone(), field), value);
        }
        self.palette.pending_argument_entry = Some(entry);
    }
    /// A line typed into the launcher, once, in the window every shown run has.
    pub fn run_shell_line(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.hide_if_visible();
        // Someone who types a short name here means their own.
        let name = tr!("Run Shell Command");
        let command = CustomCommand { loads_profile: true, shows_output: true, ..CustomCommand::new(&name, text) };
        self.commands.last_line = Some((command.id, text.into()));
        self.start_command(command, vec![]);
    }
    fn hide_if_visible(&mut self) {
        if self.palette.is_visible() {
            self.hide_palette(false);
        }
    }

    fn start_command(&mut self, command: CustomCommand, values: Vec<String>) {
        let run = Run { launch: launch(&command.command, &values, command.loads_profile), folder: command.folder.clone() };
        if command.shows_output {
            return self.stream_command(command, run);
        }
        self.background(move |p| p.run_command(&run), move |c, outcome| c.report_command(&command, &outcome));
    }
    fn stream_command(&mut self, command: CustomCommand, run: Run) {
        self.commands.runs += 1;
        let (id, stop) = (self.commands.runs, Arc::new(Stop::default()));
        // Takes the window over from an earlier run, which goes on by itself.
        self.commands.shown =
            Some(Shown { run: id, command, started_at: self.now(), log: String::new(), ended: None, stop: stop.clone() });
        self.publish_run();
        // Open before the first word, so a slow command is seen working.
        self.open_window(Window {
            name: "output",
            title: tr!("Command Output"),
            arg: None,
            size: (720.0, 460.0),
            is_resizable: true,
            frame: None,
        });
        let cx = self.cx.clone();
        std::thread::spawn(move || {
            let app = cx.app.clone();
            let with = |f: &mut dyn FnMut(&mut Core)| {
                if let Some(app) = app.upgrade() {
                    app.with(f);
                }
            };
            let mut outcome = cx.platform.stream_command(&run, &stop, &mut |text| {
                with(&mut |c| c.command_printed(id, &text));
            });
            if let Termination::LaunchFailed(reason) = &mut outcome.termination {
                with(&mut |c| c.command_printed(id, reason));
            }
            with(&mut |c| c.command_ended(id, &outcome));
        });
    }
    fn command_printed(&mut self, run: u64, text: &str) {
        let Some(shown) = self.commands.shown.as_mut().filter(|s| s.run == run) else { return };
        shown.log += text;
        if shown.log.len() <= LOG_LIMIT {
            return self.cx.host.emit("output", "printed", json!({ "run": run, "text": text }));
        }
        let mut from = shown.log.len() - LOG_LIMIT / 2;
        while !shown.log.is_char_boundary(from) {
            from += 1;
        }
        shown.log.drain(..from);
        self.publish_run();
    }
    fn command_ended(&mut self, run: u64, outcome: &Outcome) {
        let now = self.now();
        let Some(shown) = self.commands.shown.as_mut().filter(|s| s.run == run) else { return };
        let hint = profile_hint(&shown.command, outcome);
        shown.ended = Some((summary(outcome), hint, outcome.succeeded(), now));
        self.publish_run();
    }
    /// All of the window at once: when a run starts or ends, and when its log lost its beginning.
    fn publish_run(&self) {
        let Some(s) = &self.commands.shown else { return };
        let ended = s.ended.as_ref().map(|(summary, hint, succeeded, at)| {
            json!({ "summary": summary, "hint": hint, "succeeded": succeeded, "at": at, "took": at - s.started_at })
        });
        self.cx.host.emit("output", "run", json!({
            "run": s.run, "name": s.command.name, "text": s.command.command, "symbol": s.command.symbol(), "log": s.log,
            "elapsed": self.now() - s.started_at, "ended": ended,
            "words": { "running": tr!("Running"), "copy": tr!("Copy Output"), "stop": tr!("Stop"), "again": tr!("Run Again"),
                       "settings": tr!("Open Settings") },
        }));
    }
    pub(crate) fn output_intent(&mut self, command: &str) -> Option<Value> {
        match command {
            "ready" => self.publish_run(),
            "close" => self.cx.host.close_window("output"),
            "settings" => self.open_settings(Some("commands")),
            "copy" => {
                let text = plain(&self.commands.shown.as_ref()?.log);
                self.act(move |p| p.copy_text(&text));
            }
            "stop" => {
                let shown = self.commands.shown.as_ref().filter(|s| s.ended.is_none())?;
                // Off the lock: ending it may take the system a moment.
                let stop = shown.stop.clone();
                self.background(move |_| stop.set(), |_, ()| {});
            }
            "again" => {
                let id = self.commands.shown.as_ref()?.command.id;
                match self.commands.last_line.clone().filter(|l| l.0 == id) {
                    Some((_, text)) => self.run_shell_line(&text),
                    None => self.run_custom_command(id, Values::new()),
                }
            }
            _ => return None,
        }
        Some(Value::Null)
    }

    // ---- What is said afterwards

    /// A window that already shows how a run ended needs no dialog to say it again.
    fn report_command(&mut self, command: &CustomCommand, outcome: &Outcome) {
        if outcome.succeeded() {
            if command.shows_confirmation {
                // What it said beats a bare "it ran".
                self.hud("success", &outcome.last_line().unwrap_or_else(|| tr!("Ran %@", command.name)));
            }
            return;
        }
        let hint = profile_hint(command, outcome);
        let mut parts = vec![summary(outcome)];
        if let Termination::LaunchFailed(reason) = &outcome.termination {
            parts.push(reason.clone());
        }
        parts.extend(outcome.errors.clone());
        parts.extend(hint.clone());
        let mut actions = vec![Button::new(tr!("OK"), Role::Cancel)];
        if hint.is_some() {
            actions.push(Button::new(tr!("Open Settings…"), Role::Standard));
        }
        let mut dialog = Dialog::new(tr!("“%@” Failed", command.name), actions)
            .message(parts.join("\n\n"))
            .symbol(command.symbol(), Tone::Danger);
        // Enter takes the way out where there is one.
        (dialog.default_index, dialog.cancel_index) = (dialog.actions.len() - 1, 0);
        self.ask(dialog, |c, i, _| {
            if i == 1 {
                c.open_settings(Some("commands"));
            }
        });
    }
}

fn summary(outcome: &Outcome) -> String {
    match &outcome.termination {
        Termination::LaunchFailed(_) => tr!("The shell could not be started."),
        Termination::Stopped => tr!("Stopped"),
        Termination::Exited(0) => tr!("Finished successfully."),
        Termination::Exited(n) => tr!("The command exited with status %@.", n.to_string()),
    }
}
/// A plain typo ends the same way, so it says "if".
fn profile_hint(command: &CustomCommand, outcome: &Outcome) -> Option<String> {
    let unknown = outcome.termination == Termination::Exited(NOT_FOUND) && !command.loads_profile;
    unknown.then(|| tr!("If this is a shell alias or function, turn on Load Shell Environment for this command."))
}
/// The log as it reads, without colours and without lines that were written over.
fn plain(log: &str) -> String {
    let (mut out, mut hidden) = (String::new(), false);
    for c in log.chars() {
        match c {
            '\x1b' => hidden = true,
            _ if hidden => hidden = !c.is_ascii_alphabetic(),
            '\r' => out.truncate(out.rfind('\n').map_or(0, |i| i + 1)),
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn command_entry(c: &CustomCommand) -> AppEntry {
    AppEntry::new(c.entry_id(), c.name.clone(), Kind::CustomCommand, Icon::tile(c.symbol(), command_tint()))
}
/// The colour of their own page in Settings.
fn command_tint() -> IconTint {
    CommandId::RunShellCommand.tint()
}
pub(crate) fn command_strip(c: &CustomCommand, icon: Icon, after_query: bool) -> Option<Strip> {
    let field = |(i, a): (usize, &Argument)| Field {
        id: Argument::field_id(i),
        title: a.name.clone(),
        options: vec![],
        is_optional: a.is_optional,
        is_secret: false,
    };
    let fields: Vec<Field> = c.arguments.iter().enumerate().map(field).collect();
    (!fields.is_empty()).then(|| Strip { entry: c.entry_id(), icon: Some(icon), after_query, fields })
}
