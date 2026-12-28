//! Quick Actions: reads what is selected in the app in front, asks a model to work on it, and puts the answer in its
//! place, or shows it first in a panel beside the pointer.

use crate::dialog::{Dialog, Role, Tone};
use crate::Core;
use ajar_core::ai::installed::Phase;
use ajar_core::ai::{Event, Installed, Message, Request, Role as Speaker, Selection, Source};
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::{AppEntry, Kind};
use ajar_core::quick_actions::store::Actions;
use ajar_core::quick_actions::{self as model, diff, languages, models::Models, Action, Choices, Custom, Refusal};
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::{brand, tr};
use ajar_platform::commands::Stop;
use ajar_platform::{FrontApp, Insertion};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// The note's window answers at once, or it has gone.
const ANSWERS: Duration = Duration::from_secs(1);

/// Whose text it is.
#[derive(Clone)]
enum Target {
    App(FrontApp),
    /// Our own note, whose window keeps what was selected by the number of the run.
    Note(u64),
}
#[derive(PartialEq)]
enum Step {
    Reading,
    Working,
    Finished,
    Failed(String),
}
struct Run {
    turn: u64,
    action: Action,
    target: Target,
    step: Step,
    original: String,
    output: String,
    /// The language to translate to.
    language: String,
    previews: bool,
    /// The server on this PC is being asked first, for the model it may have.
    waits: bool,
    stop: Option<Arc<Stop>>,
}
impl Run {
    fn is_busy(&self) -> bool {
        matches!(self.step, Step::Reading | Step::Working)
    }
}
/// On its way into the note, until its window says it is there.
struct Replacing {
    turn: u64,
    title: String,
    text: String,
}

pub struct QuickActions {
    /// The user's own.
    pub own: Actions,
    run: Option<Run>,
    turns: u64,
    replacing: Option<Replacing>,
    told: Value,
}
impl QuickActions {
    pub fn new(folder: &Path) -> Self {
        Self { own: Actions::new(folder), run: None, turns: 0, replacing: None, told: Value::Null }
    }
}

impl Core {
    // ---- On and off

    pub(crate) fn load_quick_actions(&mut self) {
        self.quick.own.load();
        if self.quick.own.is_available {
            let is_gone = |a: &HotKeyAction| matches!(a, HotKeyAction::QuickAction(id) if self.quick.own.get(*id).is_none());
            let gone: Vec<HotKeyAction> = self.shortcuts.keys.all().map(|(a, _)| a.clone()).filter(is_gone).collect();
            for action in gone {
                self.set_hotkey(action, None);
            }
        }
        self.publish_builtin();
    }
    /// Turning it on is agreeing to it: it reads other apps' text, and types over it.
    pub(crate) fn enable_quick_actions(&mut self, on: bool) {
        if !on {
            return self.set_setting(Key::QuickActionsEnabled, false.into());
        }
        let name = brand::NAME;
        let dialog = Dialog::confirm(tr!("Enable Quick Actions?"), tr!("Continue"), Role::Standard)
            .message(tr!("Allow %@ to read and replace selected text in other apps. %@ reads your selection only when you run a Quick Action.", name, name))
            .symbol(SettingsTab::QuickActions.symbol(), Tone::Neutral);
        self.confirm(dialog, |c| c.set_setting(Key::QuickActionsEnabled, true.into()));
    }
    pub(crate) fn quick_actions_setting_changed(&mut self, key: Key) {
        if key != Key::QuickActionsEnabled {
            return;
        }
        if self.defaults.bool(key) {
            self.prepare_quick_actions();
        } else {
            self.cancel_quick_action();
            self.apply_routes();
        }
    }
    /// Looks at what could do the work, for a model to be there before it is wanted.
    pub(crate) fn prepare_quick_actions(&mut self) {
        self.prepare_models();
        self.resolve_quick_model();
    }

    // ---- Which model

    pub(crate) fn change_quick_models(&mut self, change: impl FnOnce(&Core, &mut Models)) {
        let before = Models::load(&self.defaults);
        let mut models = before.clone();
        change(self, &mut models);
        if models != before {
            models.save(&mut self.defaults);
        }
    }
    /// The model on this PC goes first, so whether it is there has to be known before anything is settled.
    fn awaits_local(&self) -> bool {
        matches!(self.ai.local, Phase::Idle | Phase::Checking) && self.ai.routes.is_enabled(&Source::Local)
    }
    fn resolve_quick_model(&mut self) {
        if !self.defaults.bool(Key::QuickActionsEnabled) || self.awaits_local() {
            return;
        }
        self.change_quick_models(|c, models| {
            let is_there = c.ai.local == Phase::Ready && c.ai.routes.is_enabled(&Source::Local);
            let local = c.ai.routes.local_models.first().filter(|_| is_there);
            models.resolve(local.map(String::as_str), c.ai.routes.default_model.as_ref());
        });
    }
    /// The server on this PC has answered, or doesn't.
    pub(crate) fn local_checked(&mut self) {
        self.resolve_quick_model();
        if self.quick.run.as_mut().is_some_and(|run| std::mem::take(&mut run.waits)) {
            self.ask_for_quick_action();
        }
    }
    /// A route that went must not leave a choice that nothing can answer.
    pub(crate) fn repair_quick_models(&mut self) {
        self.change_quick_models(|c, models| {
            let fallback = c.ai.routes.default_model.as_ref();
            models.repair(&c.ai.routes.connections, fallback);
            let all = c.ai.model_groups().into_iter().flat_map(|g| g.options);
            let available: Vec<Selection> = all.map(|o| c.ai.with_default_effort(&o.selection)).collect();
            let is_gone = |kind: &Installed| !c.ai.routes.installed.contains(kind) || c.ai.status(*kind).is_gone();
            let gone: Vec<Source> = Installed::ALL.into_iter().filter(is_gone).map(Source::Installed).collect();
            models.repair_installed(&available, &gone, fallback);
        });
    }

    // ---- The user's own

    /// In the launcher, beside the four that come with the app.
    pub(crate) fn own_quick_actions(&self) -> Vec<AppEntry> {
        if !self.defaults.bool(Key::QuickActionsEnabled) {
            return vec![];
        }
        self.quick.own.all.iter().map(own_entry).collect()
    }
    /// Its model is kept only once the action is, so a save that is refused leaves neither.
    pub fn save_own_action(&mut self, draft: Custom, is_new: bool, chosen: Option<Selection>) -> Result<(), String> {
        let action = Action::Custom(draft.clone());
        let saved = if is_new { self.quick.own.add(draft).map(drop) } else { self.quick.own.update(draft) };
        saved.map_err(|e| e.to_string())?;
        self.change_quick_models(|_, models| models.set_own(&action, chosen));
        self.publish_builtin();
        Ok(())
    }
    pub(crate) fn preview_own_action(&mut self, id: Uuid, previews: bool) {
        let Some(own) = self.quick.own.get(id).cloned() else { return };
        if let Err(why) = self.quick.own.update(Custom { previews_result: previews, ..own }) {
            self.quick_action_not_saved(why.to_string());
        }
    }
    pub(crate) fn ask_to_delete_own_action(&mut self, id: Uuid) {
        let Some(own) = self.quick.own.get(id) else { return };
        let dialog = Dialog::confirm(tr!("Delete “%@”?", own.name), tr!("Delete"), Role::Destructive)
            .message(tr!("Its instructions, shortcut and learned ranking go with it."))
            .symbol(own.symbol(), Tone::Danger);
        self.confirm(dialog, move |c| c.delete_own_action(id));
    }
    pub fn delete_own_action(&mut self, id: Uuid) {
        match self.quick.own.remove(id) {
            Ok(Some(gone)) => self.forget_own_actions(vec![gone]),
            Ok(None) => {}
            Err(why) => self.quick_action_not_saved(why.to_string()),
        }
    }
    /// Only once their records are gone, so one that is kept never loses its shortcut.
    pub(crate) fn forget_own_actions(&mut self, gone: Vec<Custom>) {
        self.forget_entries(gone.iter().map(Custom::entry_id).collect());
        self.change_quick_models(|_, models| gone.into_iter().for_each(|a| models.set_own(&Action::Custom(a), None)));
        self.publish_builtin();
    }
    fn quick_action_not_saved(&mut self, why: String) {
        self.ask(Dialog::notice(tr!("Couldn’t Save the Change"), why, model::SYMBOL, Tone::Danger), |_, _, _| {});
    }

    // ---- Running one

    pub(crate) fn run_own_action(&mut self, id: Uuid) {
        if let Some(own) = self.quick.own.get(id).cloned() {
            self.run_quick_action(Action::Custom(own));
        }
    }
    pub(crate) fn run_quick_action(&mut self, action: Action) {
        // One at a time: two would race for one selection, and the second write over the first one's work.
        let is_busy = self.quick.run.as_ref().is_some_and(Run::is_busy) || self.quick.replacing.is_some();
        if !self.defaults.bool(Key::QuickActionsEnabled) || is_busy {
            return;
        }
        self.quick.turns += 1;
        let turn = self.quick.turns;
        let from_notes = if self.palette.is_visible() { self.ui.over_notes } else { self.cx.host.has_focus("notes") };
        // A result that is still shown stands in front of the app it came from.
        let shown = self.quick.run.take().map(|run| run.target);
        let target = match shown {
            Some(Target::App(app)) => Some(Target::App(app)),
            Some(Target::Note(_)) => Some(Target::Note(turn)),
            None if from_notes => Some(Target::Note(turn)),
            None => self.paste_target().map(Target::App),
        };
        self.hide_palette(true);
        let Some(target) = target else { return self.report(&Refusal::NoTarget.to_string()) };
        let language = self.target_language();
        let previews = Choices::load(&self.defaults).previews(&action);
        self.quick.run = Some(Run {
            turn,
            action,
            target: target.clone(),
            step: Step::Reading,
            original: String::new(),
            output: String::new(),
            language,
            previews,
            waits: false,
            stop: None,
        });
        match target {
            Target::App(app) => {
                let held = self.snippets.turn.clone();
                self.background(
                    move |p| {
                        let _held = held.lock();
                        let name = if app.name.is_empty() { tr!("That app") } else { app.name.clone() };
                        model::selection(p.read_selection(&app), &name, || p.copy_selection(&app))
                    },
                    move |c, read| c.selection_was_read(turn, read),
                );
            }
            Target::Note(_) => {
                self.cx.host.emit("notes", "selection", json!({ "turn": turn }));
                self.later(ANSWERS, move |c| {
                    if c.quick.run.as_ref().is_some_and(|run| run.step == Step::Reading) {
                        c.selection_was_read(turn, Err(Refusal::NoTarget));
                    }
                });
            }
        }
    }
    fn target_language(&self) -> String {
        let own = Choices::load(&self.defaults).language;
        if languages::name(&own).is_some() {
            return own;
        }
        languages::nearest(self.cx.platform.region().languages.first().map_or("", String::as_str)).into()
    }
    fn current_run(&mut self, turn: u64) -> Option<&mut Run> {
        self.quick.run.as_mut().filter(|run| run.turn == turn)
    }
    fn selection_was_read(&mut self, turn: u64, read: Result<String, Refusal>) {
        let Some(run) = self.current_run(turn) else { return };
        match read {
            Err(why) => {
                self.quick.run = None;
                self.report(&why.to_string());
            }
            Ok(text) => {
                (run.original, run.step) = (text, Step::Working);
                if !run.previews {
                    // Without a panel, nothing else on the screen says that a model is at work.
                    let message = run.action.progress_title();
                    self.cx.host.emit("hud", "hud", json!({ "tone": "progress", "message": message, "cancels": true }));
                }
                self.ask_for_quick_action();
            }
        }
    }
    fn ask_for_quick_action(&mut self) {
        let Some(run) = &self.quick.run else { return };
        let (turn, action) = (run.turn, run.action.clone());
        if Models::load(&self.defaults).of(&action).is_none() && self.awaits_local() {
            self.current_run(turn).into_iter().for_each(|run| run.waits = true);
            return self.check_local();
        }
        self.resolve_quick_model();
        self.repair_quick_models();
        let chosen = Models::load(&self.defaults).of(&action).cloned().or_else(|| self.ai.routes.default_model.clone());
        let missing = || tr!("Choose a model in Settings → Quick Actions.");
        let engine = chosen.as_ref().ok_or_else(missing).and_then(|m| self.engine(Some(m)));
        let engine = match engine {
            Ok(engine) => engine,
            Err(why) => return self.quick_action_failed(turn, why),
        };
        let choices = Choices::load(&self.defaults);
        let own = action.built_in().and_then(|a| choices.instructions(a));
        let Some(run) = self.current_run(turn) else { return };
        let told = model::instructions(&action, own, languages::name(&run.language).unwrap_or("English"));
        let message = Message::new(Speaker::User, &model::message(&action, &run.original));
        let job = self.job(engine, Request { instructions: Some(told), ..Request::new(vec![message]) });
        let goes_on = move |c: &mut Core, some: Vec<Event>| {
            let Some(run) = c.current_run(turn) else { return };
            for event in some {
                if let Event::Text(more) = event {
                    run.output += &more;
                }
            }
        };
        let stop = self.stream(job, goes_on, move |c, trouble| c.quick_action_ended(turn, trouble, chosen));
        self.current_run(turn).into_iter().for_each(|run| run.stop = Some(stop.clone()));
    }
    fn quick_action_ended(&mut self, turn: u64, trouble: Option<String>, chosen: Option<Selection>) {
        let Some(run) = self.current_run(turn) else { return };
        run.stop = None;
        run.output = run.output.trim().into();
        let trouble = trouble.or_else(|| run.output.is_empty().then(|| tr!("The model returned nothing.")));
        if let Some(why) = trouble {
            self.quick_action_failed(turn, why);
        } else if run.previews {
            run.step = Step::Finished;
        } else {
            self.deliver_quick_action();
        }
        self.usage_after_reply(chosen.as_ref());
    }
    /// Said where the user looks: in the panel, or in place of the progress.
    fn quick_action_failed(&mut self, turn: u64, why: String) {
        let Some(run) = self.current_run(turn) else { return };
        if run.previews {
            run.step = Step::Failed(why);
        } else {
            self.quick.run = None;
            self.report(&why);
        }
    }
    fn end_progress(&self) {
        self.cx.host.emit("hud", "hud", json!({ "gone": true }));
    }
    /// Stops what is under way and closes the panel.
    pub fn cancel_quick_action(&mut self) {
        let Some(run) = self.quick.run.take() else { return };
        if let Some(stop) = &run.stop {
            stop.set();
        }
        if !run.previews && run.step == Step::Working {
            self.end_progress();
        }
    }

    // ---- Putting it in place

    fn deliver_quick_action(&mut self) {
        let Some(run) = self.quick.run.take() else { return };
        let (turn, title, text) = (run.turn, run.action.title(), run.output);
        match run.target {
            Target::App(app) => {
                let held = self.snippets.turn.clone();
                self.background(
                    move |p| {
                        let _held = held.lock();
                        let what = Insertion { text: text.clone(), cursor_from_end: 0, keyword: None };
                        let is_there = p.insert_text(&app, &what, &|| true).unwrap_or(false);
                        if !is_there {
                            // An answer that lands nowhere would otherwise be lost.
                            let _ = p.copy_text(&text);
                        }
                        is_there
                    },
                    move |c, is_there| c.quick_action_landed(&title, is_there),
                );
            }
            Target::Note(at) => {
                self.cx.host.emit("notes", "replace", json!({ "turn": at, "text": text }));
                self.quick.replacing = Some(Replacing { turn, title, text });
                self.later(ANSWERS, move |c| c.note_was_replaced(turn, false));
            }
        }
    }
    fn quick_action_landed(&mut self, title: &str, is_there: bool) {
        match is_there {
            true => self.hud("success", &tr!("%@ applied", title)),
            false => self.report(&tr!("%@ couldn't replace the selection — copied instead", title)),
        }
    }
    fn note_was_replaced(&mut self, turn: u64, is_there: bool) {
        let Some(done) = self.quick.replacing.take_if(|r| r.turn == turn) else { return };
        if !is_there {
            let text = done.text;
            self.act(move |p| p.copy_text(&text));
        }
        self.quick_action_landed(&done.title, is_there);
    }
    /// The note's window tells what was selected in it, or whether the answer is in its place.
    pub(crate) fn note_answers(&mut self, args: &Value) -> Option<()> {
        let turn = args["turn"].as_u64()?;
        if let Some(there) = args["replaced"].as_bool() {
            self.note_was_replaced(turn, there);
        } else if self.current_run(turn).is_some_and(|run| run.step == Step::Reading) {
            self.selection_was_read(turn, model::accepted(args["text"].as_str()?.into()));
        }
        Some(())
    }

    // ---- The panel

    pub(crate) fn sync_quick_action(&mut self) {
        let view = self.quick.run.as_ref().filter(|run| run.previews && run.step != Step::Reading).map_or(Value::Null, panel);
        if view != self.quick.told {
            self.cx.host.emit("quickaction", "quickaction", view.clone());
            self.quick.told = view;
        }
    }
    pub(crate) fn quick_action_intent(&mut self, command: &str, args: &Value) -> Option<Value> {
        let run = self.quick.run.as_ref().filter(|run| run.previews);
        let is_finished = run.is_some_and(|run| run.step == Step::Finished);
        match command {
            "close" if run.is_some() => self.cancel_quick_action(),
            "copy" if is_finished => {
                let text = run?.output.clone();
                self.act(move |p| p.copy_text(&text));
            }
            "replace" if is_finished => self.deliver_quick_action(),
            "language" if run.is_some_and(|run| run.action.translates()) => {
                let tag = args["value"].as_str().filter(|tag| languages::name(tag).is_some())?;
                self.translate_again(tag);
            }
            // What a click meant for a moment ago is no mistake of the page's.
            "close" | "copy" | "replace" | "language" => {}
            _ => return None,
        }
        Some(Value::Null)
    }
    fn translate_again(&mut self, tag: &str) {
        self.quick.turns += 1;
        let turn = self.quick.turns;
        let Some(run) = &mut self.quick.run else { return };
        if let Some(stop) = run.stop.take() {
            stop.set();
        }
        run.output.clear();
        (run.turn, run.step, run.language) = (turn, Step::Working, tag.into());
        self.ask_for_quick_action();
    }
}

pub(crate) fn own_entry(own: &Custom) -> AppEntry {
    AppEntry::new(own.entry_id(), own.name.clone(), Kind::QuickAction, Icon::tile(own.symbol(), SettingsTab::QuickActions.tint()))
}
fn panel(run: &Run) -> Value {
    let (state, message) = match &run.step {
        Step::Reading | Step::Working => ("running", None),
        Step::Finished => ("finished", None),
        Step::Failed(why) => ("failed", Some(why)),
    };
    let changes = (run.step == Step::Finished && run.action.shows_diff()).then(|| diff::diff(&run.original, &run.output));
    let all: Vec<&str> = languages::ALL.iter().map(|(tag, _)| *tag).collect();
    json!({
        "title": run.action.title(), "symbol": run.action.symbol(), "state": state, "message": message,
        "text": run.output, "diff": changes, "markdown": run.action.renders_markdown(),
        "language": run.action.translates().then_some(&run.language), "languages": run.action.translates().then_some(all),
    })
}
