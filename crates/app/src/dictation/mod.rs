//! Dictation: what is said into the microphone becomes text where the caret is. Nothing listens before someone asks,
//! and the sound never leaves this PC's memory.

mod cues;
pub mod ducker;
pub(crate) mod models;

use crate::ai::chats::Surface;
use crate::dialog::{Dialog, Role, Tone};
use crate::Core;
use ajar_core::brand;
use ajar_core::dictation::chunks::{self, MAXIMUM_LIVE, MINIMUM_LIVE};
use ajar_core::dictation::format::{self, Context};
use ajar_core::dictation::spectrum::{follow, Spectrum, BARS};
use ajar_core::dictation::wire::MAXIMUM_SAMPLES;
use ajar_core::dictation::{Destination, Mode};
use ajar_core::hotkeys::{vk, HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::speech::{Listener, Microphone};
use ajar_platform::{FrontApp, Insertion, Platform};
use models::Models;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Less than a tenth of a second is no speech.
const LEAST: usize = 1_600;
/// How often what was said so far is looked at.
const LIVE_PACE: Duration = Duration::from_secs(2);
/// The sound of a Bluetooth headset comes back up to a quarter second after its first samples.
const BLUETOOTH_SETTLE: Duration = Duration::from_millis(500);
/// Between two pictures of the voice.
const LEVEL_PACE: Duration = Duration::from_millis(50);

/// Kept from the other apps only while a recording is on.
const ACCEPT: &str = "dictation.accept";
const CANCEL: &str = "dictation.cancel";

pub(crate) struct Dictation {
    session: Option<Session>,
    sessions: u64,
    /// The microphone of the last one is being let go.
    is_stopping: bool,
    pub models: Models,
    ducker: ducker::Ducker,
    /// Id and name of each, as last looked at.
    pub microphones: Vec<(String, String)>,
    pub may_listen: Option<bool>,
    told: Value,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Starting,
    Listening,
    Transcribing,
    /// The panel has gone; the text is on its way.
    Delivering,
}
#[derive(Clone)]
enum Target {
    App(Option<FrontApp>),
    /// The chat whose own microphone was pressed.
    Chat(Uuid),
}
struct Session {
    id: u64,
    phase: Phase,
    target: Target,
    /// Set once it is over, so nothing of it arrives late.
    over: Arc<AtomicBool>,
    heard: Arc<Mutex<Heard>>,
    microphone: Option<Box<dyn Microphone>>,
    /// Asked to stop before the microphone was there.
    finishes_at_once: bool,
    waits_for_cue: bool,
    live: Live,
}
#[derive(Default)]
struct Live {
    /// Everything before this sample is text already.
    offset: usize,
    text: String,
    failed: bool,
    /// A piece is being understood or inserted; the end waits for it.
    is_busy: bool,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.over.store(true, SeqCst);
    }
}

/// What came from the microphone.
#[derive(Default)]
struct Heard {
    samples: Vec<f32>,
    levels: [f32; BARS],
    /// Where the next picture of the voice begins.
    from: usize,
    pictured: Option<Instant>,
}
impl Heard {
    /// Adds what came. Answers a new picture of the voice where one is due, and whether that was all it takes.
    fn hear(&mut self, samples: &[f32], spectrum: &Spectrum) -> (Option<[f32; BARS]>, bool) {
        let room = MAXIMUM_SAMPLES - self.samples.len();
        if room == 0 {
            return (None, false);
        }
        self.samples.extend_from_slice(&samples[..samples.len().min(room)]);
        let is_full = self.samples.len() == MAXIMUM_SAMPLES;
        if self.pictured.is_some_and(|at| at.elapsed() < LEVEL_PACE) {
            return (None, is_full);
        }
        self.pictured = Some(Instant::now());
        follow(&mut self.levels, &spectrum.levels(&self.samples[self.from..]));
        self.from = self.samples.len();
        (Some(self.levels), is_full)
    }
}
fn lock(heard: &Mutex<Heard>) -> MutexGuard<'_, Heard> {
    heard.lock().unwrap_or_else(|e| e.into_inner())
}

impl Dictation {
    pub fn new(data: PathBuf, cache: PathBuf, platform: Arc<dyn Platform>) -> Self {
        Self {
            session: None,
            sessions: 0,
            is_stopping: false,
            models: Models::new(cache.join("Dictation")),
            ducker: ducker::Ducker::new(data, platform),
            microphones: vec![],
            may_listen: None,
            told: Value::Null,
        }
    }
    fn session(&mut self, id: u64) -> Option<&mut Session> {
        self.session.as_mut().filter(|s| s.id == id)
    }
}

impl crate::App {
    /// Before we go: the volume comes back, and the program that listens ends.
    pub fn stop_dictation(&self) {
        let ducker = self.with(|c| {
            c.cancel_dictation();
            c.dictation.models.end();
            c.dictation.ducker.clone()
        });
        ducker.restore_now();
    }
}

impl Core {
    /// A crash may have left the volume down.
    pub(crate) fn load_dictation(&mut self) {
        self.dictation.ducker.recover();
        self.sync_hold();
    }
    fn dictation_is_on(&self) -> bool {
        self.defaults.bool(Key::DictationEnabled)
    }
    fn is_held_to_talk(&self) -> bool {
        Mode::from_raw(self.defaults.str(Key::DictationMode)) == Mode::PushToTalk
    }
    fn sync_hold(&mut self) {
        let holds = self.is_held_to_talk().then_some(HotKeyAction::Dictation);
        self.shortcuts.keys.set_hold(holds);
    }
    pub(crate) fn dictation_setting_changed(&mut self, key: Key) {
        match key {
            Key::DictationEnabled if !self.defaults.bool(key) => {
                self.cancel_dictation();
                self.dictation.models.stop_download();
                self.dictation.models.release();
            }
            Key::DictationEnabled => self.look_at_dictation(),
            Key::DictationMode => {
                self.cancel_dictation();
                self.sync_hold();
            }
            Key::DictationIdleRelease => self.release_model_later(),
            _ => {}
        }
    }
    /// What its page shows of this PC.
    pub(crate) fn look_at_dictation(&mut self) {
        let is_on = self.dictation_is_on();
        self.background(
            move |p| (p.allows_device("microphone"), if is_on { p.microphones() } else { vec![] }),
            |c, (may, all)| (c.dictation.may_listen, c.dictation.microphones) = (Some(may), all),
        );
        if is_on {
            self.look_at_models();
        }
    }
    pub(crate) fn switch_dictation(&mut self, on: bool) {
        if !on {
            return self.set_setting(Key::DictationEnabled, false.into());
        }
        let message = tr!("Dictation needs microphone access. Audio is processed on this PC.");
        let dialog = Dialog::confirm(tr!("Enable Dictation?"), tr!("Continue"), Role::Standard).message(message).symbol("waveform", Tone::Neutral);
        self.confirm(dialog, |c| {
            c.background(
                |p| p.allows_device("microphone"),
                |c, may| {
                    c.dictation.may_listen = Some(may);
                    if may {
                        c.set_setting(Key::DictationEnabled, true.into());
                    } else {
                        c.report(&tr!("Allow %@ to use the microphone in Windows Settings.", brand::NAME));
                    }
                },
            );
        });
    }
    /// Why the shortcut can't be held to talk.
    pub(crate) fn hold_issue(&self) -> Option<String> {
        let binding = self.shortcuts.keys.get(&HotKeyAction::Dictation)?;
        if !can_be_held(binding) {
            return Some(tr!("Record a single modifier or a key combination for hold to talk."));
        }
        let owner = self.shortcuts.keys.owner(binding, &HotKeyAction::Dictation)?;
        Some(tr!("This shortcut is also used by %@. Record another shortcut.", self.hotkey_name(owner)))
    }
    /// Held to talk, only a key that can be told down from up works, and only one that is nobody else's.
    pub(crate) fn allows_dictation_key(&self) -> bool {
        self.dictation_is_on() && (!self.is_held_to_talk() || self.hold_issue().is_none())
    }

    // ---- The shortcut and the microphone button

    pub(crate) fn press_dictation(&mut self) {
        if !self.dictation_is_on() || self.dictation_is_ending() {
            return;
        }
        let binding = self.shortcuts.keys.get(&HotKeyAction::Dictation);
        let holds = self.is_held_to_talk();
        if holds && !binding.is_some_and(can_be_held) {
            return self.report(&tr!("Hold to talk needs a key combination or a single modifier"));
        }
        if self.dictation.session.is_some() {
            if !holds {
                self.finish_dictation();
            }
            return;
        }
        let target = self.paste_target();
        self.begin_dictation(Target::App(target));
        // Windows tells when the keys go down and never when they come up again.
        let (Some(s), Some(shortcut)) = (&self.dictation.session, binding.and_then(HotKeyBinding::shortcut).filter(|_| holds)) else { return };
        let (id, over) = (s.id, s.over.clone());
        self.background(
            move |p| p.wait_for_release(shortcut, &|| over.load(SeqCst)),
            move |c, ()| {
                if c.dictation.session(id).is_some() {
                    c.release_dictation();
                }
            },
        );
    }
    pub(crate) fn release_dictation(&mut self) {
        if self.is_held_to_talk() && self.dictation.session.is_some() {
            self.finish_dictation();
        }
    }
    /// The chat's own microphone: a click starts and a click ends, whatever the shortcut does.
    pub(crate) fn toggle_chat_dictation(&mut self) {
        if !self.dictation_is_on() || self.dictation_is_ending() {
            return;
        }
        if !self.has_dictation_model() {
            return self.open_settings(Some(ajar_core::settings::SettingsTab::Dictation.slug()));
        }
        let chat = self.ai.chat(Surface::Window).session.id;
        match &self.dictation.session {
            None => self.begin_dictation(Target::Chat(chat)),
            Some(s) if matches!(s.target, Target::Chat(id) if id == chat) => self.finish_dictation(),
            Some(_) => {}
        }
    }
    /// What the chat's microphone shows; None while dictation is off.
    pub(crate) fn chat_dictation(&self, chat: Uuid) -> Option<Value> {
        let own = self.dictation.session.as_ref().filter(|s| matches!(s.target, Target::Chat(id) if id == chat));
        let phase = own.map(|s| if matches!(s.phase, Phase::Starting | Phase::Listening) { "listening" } else { "transcribing" });
        self.dictation_is_on().then(|| json!({ "hasModel": self.has_dictation_model(), "phase": phase }))
    }
    /// The last one still lets go of its microphone or its model.
    fn dictation_is_ending(&self) -> bool {
        self.dictation.session.is_none() && (self.dictation.is_stopping || self.dictation.models.is_transcribing)
    }

    // ---- From the first word to the last

    fn begin_dictation(&mut self, target: Target) {
        if !self.has_dictation_model() {
            return self.report(&tr!("Download the dictation model in Settings first"));
        }
        self.dictation.sessions += 1;
        let id = self.dictation.sessions;
        let plays = self.defaults.bool(Key::DictationPlaysSounds);
        let heard: Arc<Mutex<Heard>> = Arc::default();
        let listener = self.dictation_listener(id, heard.clone());
        self.dictation.session = Some(Session {
            id,
            phase: Phase::Starting,
            target,
            over: Arc::default(),
            heard,
            microphone: None,
            finishes_at_once: false,
            waits_for_cue: plays,
            live: Live::default(),
        });
        if !plays {
            self.dictation.ducker.begin();
        }
        let device = self.defaults.opt_str(Key::DictationMicrophone).map(str::to_owned);
        self.background(
            move |p| p.listen(device.as_deref(), listener),
            move |c, started| {
                let Some(s) = c.dictation.session(id) else { return let_go(started.ok()) };
                match started {
                    Ok(microphone) => {
                        (s.microphone, s.phase) = (Some(microphone), Phase::Listening);
                        let has_sound = s.waits_for_cue && !lock(&s.heard).samples.is_empty();
                        if has_sound {
                            c.start_cue(id);
                        }
                        c.live_later(id);
                        if c.dictation.session(id).is_some_and(|s| s.finishes_at_once) {
                            c.finish_dictation();
                        }
                    }
                    Err(e) => {
                        c.end_dictation();
                        c.report(&e.0);
                    }
                }
            },
        );
    }
    /// Runs where the sound comes in, so it takes no lock of the app's there.
    fn dictation_listener(&self, id: u64, heard: Arc<Mutex<Heard>>) -> Listener {
        let (app, host, spectrum) = (self.cx.app.clone(), self.cx.host.clone(), Spectrum::default());
        let mut is_first = true;
        let tell = move |f: fn(&mut Core, u64)| {
            let app = app.clone();
            std::thread::spawn(move || app.upgrade().map(|a| a.with(|c| f(c, id))));
        };
        Box::new(move |samples| {
            let (levels, is_full) = lock(&heard).hear(samples, &spectrum);
            if let Some(levels) = levels {
                host.emit("dictation", "levels", json!(levels.map(|l| (f64::from(l) * 1000.0).round() / 1000.0)));
                if std::mem::take(&mut is_first) {
                    tell(Core::start_cue);
                }
            }
            if is_full {
                tell(|c, id| {
                    if c.dictation.session(id).is_some() {
                        c.finish_dictation();
                    }
                });
            }
        })
    }
    /// The sound says that one is heard, so it waits for the first samples.
    fn start_cue(&mut self, id: u64) {
        let Some(s) = self.dictation.session(id) else { return };
        // Whether it is a headset is known once the microphone is there, which asks again.
        let Some(is_bluetooth) = s.microphone.as_ref().map(|m| m.is_bluetooth()) else { return };
        if !std::mem::take(&mut s.waits_for_cue) {
            return;
        }
        let play = move |c: &mut Core| {
            if c.dictation.session(id).is_some_and(|s| s.phase == Phase::Listening) {
                c.act(|p| {
                    p.play(&cues::START);
                    Ok(())
                });
                c.dictation.ducker.begin();
            }
        };
        if is_bluetooth { self.later(BLUETOOTH_SETTLE, play) } else { play(self) }
    }
    /// Return, the shortcut again, or letting go of it.
    fn finish_dictation(&mut self) {
        let Some(s) = &mut self.dictation.session else { return };
        match s.phase {
            Phase::Starting => s.finishes_at_once = true,
            Phase::Listening => {
                s.phase = Phase::Transcribing;
                let is_busy = s.live.is_busy;
                if self.defaults.bool(Key::DictationPlaysSounds) {
                    let platform = self.cx.platform.clone();
                    self.dictation.ducker.restore(move || platform.play(&cues::STOP));
                } else {
                    self.dictation.ducker.end();
                }
                // A piece that is under way comes first, and the rest begins after it.
                if !is_busy {
                    self.transcribe_rest();
                }
            }
            _ => {}
        }
    }
    fn transcribe_rest(&mut self) {
        let Some(s) = &mut self.dictation.session else { return };
        let (id, microphone, heard) = (s.id, s.microphone.take(), s.heard.clone());
        self.background(
            move |_| {
                drop(microphone);
                std::mem::take(&mut lock(&heard).samples)
            },
            move |c, mut samples| {
                let Some(s) = c.dictation.session(id) else { return };
                let rest = samples.split_off(s.live.offset.min(samples.len()));
                if rest.len() >= LEAST {
                    return c.transcribe(rest, move |c, said| c.deliver_rest(id, said.map_err(|f| f.message())));
                }
                if s.live.text.is_empty() {
                    c.end_dictation();
                    return c.report(&tr!("No speech was recorded"));
                }
                c.finish_without_rest();
            },
        );
    }
    fn deliver_rest(&mut self, id: u64, said: Result<String, String>) {
        let Some(s) = self.dictation.session(id) else { return };
        let said = match said {
            Ok(said) => said,
            Err(why) => {
                self.end_dictation();
                return self.report(&why);
            }
        };
        s.phase = Phase::Delivering;
        let destination = self.dictation_destination();
        self.insert_dictation(id, said, destination.pastes(), move |c, text, done| {
            let Some(s) = c.dictation.session(id) else { return };
            if text.is_empty() {
                return c.finish_without_rest();
            }
            let (all, lost) = (format!("{}{text}", s.live.text), s.live.failed);
            c.end_dictation();
            if destination.copies() {
                c.act(move |p| p.copy_text(&all));
            }
            match done {
                Err(()) => c.report(&tr!("Couldn't paste dictation into this app")),
                Ok(()) if lost => c.report(&tr!("Couldn't paste some dictation into this app")),
                Ok(()) => {}
            }
        });
    }
    /// Everything there was is inserted already.
    fn finish_without_rest(&mut self) {
        let destination = self.dictation_destination();
        let Some(s) = &mut self.dictation.session else { return };
        let (text, lost) = (std::mem::take(&mut s.live.text), s.live.failed);
        self.end_dictation();
        if !text.is_empty() && destination.copies() {
            self.act(move |p| p.copy_text(&text));
        }
        if lost && destination.pastes() {
            self.report(&tr!("Couldn't paste some dictation into this app"));
        }
    }
    /// A chat's microphone belongs to its field: the text goes there and never to the clipboard.
    fn dictation_destination(&self) -> Destination {
        match self.dictation.session.as_ref().map(|s| &s.target) {
            Some(Target::Chat(_)) => Destination::Paste,
            _ => Destination::from_raw(self.defaults.str(Key::DictationDestination)),
        }
    }
    /// Shapes what was said to fit where it goes, and puts it there unless it is only shaped. `then` hears the text.
    fn insert_dictation(&mut self, id: u64, said: String, pastes: bool, then: impl FnOnce(&mut Core, String, Result<(), ()>) + Send + 'static) {
        let adapts = self.defaults.bool(Key::DictationAdaptsCapitalization);
        let around = self.ai.window.caret();
        let Some(s) = self.dictation.session(id) else { return };
        let (live, over, target) = (s.live.text.clone(), s.over.clone(), s.target.clone());
        // Where the app tells nothing of its text, ours that is there already does.
        let own = move || (!live.is_empty()).then(|| Context::new(&live, ""));
        let shape = move |context: Option<Context>| {
            let context = if pastes { context.or_else(own) } else { None };
            format::format(&said, context.as_ref(), adapts)
        };
        match target {
            Target::Chat(_) => {
                let text = shape(around.map(|(before, after)| Context::new(&before, &after)));
                let text = self.without_echo(id, text);
                if !text.is_empty() {
                    self.cx.host.emit("chat", "insert", json!(text));
                }
                then(self, text, Ok(()));
            }
            Target::App(app) => {
                let (turn, echo) = (self.snippets.turn.clone(), self.live_text(id));
                self.background(
                    move |p| {
                        let context = app.as_ref().filter(|_| pastes).and_then(|a| p.text_around_caret(a));
                        let text = echo(shape(context.map(|(before, after)| Context::new(&before, &after))));
                        if text.is_empty() || !pastes {
                            return (text, Ok(()));
                        }
                        let Some(app) = app else { return (text, Err(())) };
                        let _turn = turn.lock();
                        let what = Insertion { text: text.clone(), cursor_from_end: 0, keyword: None };
                        let done = p.insert_text(&app, &what, &|| !over.load(SeqCst));
                        (text, if done.is_ok_and(|d| d) { Ok(()) } else { Err(()) })
                    },
                    move |c, (text, done)| then(c, text, done),
                );
            }
        }
    }
    /// While one still speaks, a piece begins a little before the last one ended, and may repeat its words.
    fn live_text(&self, id: u64) -> impl FnOnce(String) -> String + Send + 'static {
        let live = self.dictation.session.as_ref().filter(|s| s.id == id && s.phase != Phase::Delivering).map(|s| s.live.text.clone());
        move |text| live.map_or(text.clone(), |live| format::strip_echo(&text, &live))
    }
    fn without_echo(&self, id: u64, text: String) -> String {
        self.live_text(id)(text)
    }

    // ---- Text while one still speaks

    fn live_later(&mut self, id: u64) {
        if self.dictation_destination().pastes() && self.defaults.bool(Key::DictationLiveInsertion) {
            self.later(LIVE_PACE, move |c| c.insert_live(id));
        }
    }
    fn insert_live(&mut self, id: u64) {
        let is_on = self.defaults.bool(Key::DictationLiveInsertion);
        let Some(s) = self.dictation.session(id).filter(|s| is_on && s.phase == Phase::Listening) else { return };
        let from = s.live.offset;
        let heard = lock(&s.heard);
        let (all, count) = (&heard.samples, heard.samples.len());
        let fresh = count.saturating_sub(from);
        let is_due = fresh >= MINIMUM_LIVE && (fresh >= MAXIMUM_LIVE || chunks::ends_in_pause(all, from, count));
        let end = if is_due { chunks::live_cut(all, from, count) } else { from };
        if end <= from {
            drop(heard);
            return self.live_later(id);
        }
        let piece = all[chunks::live_overlap_start(all, from)..end].to_vec();
        drop(heard);
        s.live.is_busy = true;
        self.transcribe(piece, move |c, said| {
            // What failed here is part of the rest.
            let Ok(said) = said else { return c.live_done(id) };
            let Some(s) = c.dictation.session(id) else { return };
            s.live.offset = end;
            c.insert_dictation(id, said, true, move |c, text, done| {
                if let Some(s) = c.dictation.session(id) {
                    s.live.text += &text;
                    s.live.failed |= done.is_err();
                    c.live_done(id);
                }
            });
        });
    }
    fn live_done(&mut self, id: u64) {
        let Some(s) = self.dictation.session(id) else { return };
        s.live.is_busy = false;
        match s.phase {
            Phase::Listening => self.live_later(id),
            Phase::Transcribing => self.transcribe_rest(),
            _ => {}
        }
    }

    // ---- The end

    pub(crate) fn cancel_dictation(&mut self) {
        if self.dictation.session.is_none() {
            return;
        }
        // The program can't be told to stop, only be ended.
        if self.dictation.models.is_transcribing {
            self.dictation.models.release();
        }
        self.end_dictation();
    }
    fn end_dictation(&mut self) {
        let Some(mut s) = self.dictation.session.take() else { return };
        self.dictation.ducker.end();
        if let Some(microphone) = s.microphone.take() {
            self.dictation.is_stopping = true;
            self.background(move |_| drop(microphone), |c, ()| c.dictation.is_stopping = false);
        }
    }
    /// Another chat came up, or the window went: its field is no longer the one that was spoken into.
    pub(crate) fn sync_dictation(&mut self) {
        let open = self.ai.window.is_open().then(|| self.ai.chat(Surface::Window).session.id);
        if matches!(self.dictation.session.as_ref().map(|s| &s.target), Some(Target::Chat(id)) if Some(*id) != open) {
            self.cancel_dictation();
        }
        let phase = self.dictation.session.as_ref().map(|s| s.phase);
        let view = match phase {
            Some(Phase::Listening) => json!({ "isTranscribing": false }),
            Some(Phase::Transcribing) => json!({ "isTranscribing": true }),
            _ => Value::Null,
        };
        if view != self.dictation.told {
            self.cx.host.emit("dictation", "dictation", view.clone());
            self.dictation.told = view;
        }
    }

    // ---- Return and Escape

    /// They are taken from the app in front, which keeps the keyboard so that the text can go there.
    pub(crate) fn dictation_combos(&self, combos: &mut BTreeMap<String, KeyShortcut>) {
        if !matches!(self.dictation.session.as_ref().map(|s| s.phase), Some(Phase::Listening | Phase::Transcribing)) {
            return;
        }
        let held = self.is_held_to_talk().then(|| self.shortcuts.keys.get(&HotKeyAction::Dictation)).flatten();
        let held = match held {
            Some(HotKeyBinding::Combo(s)) => s.modifiers,
            Some(HotKeyBinding::Modifier(key)) => key.modifier().into(),
            _ => Modifiers::NONE,
        };
        for (name, key) in [(ACCEPT, vk::RETURN), (CANCEL, vk::ESCAPE)] {
            combos.insert(name.into(), KeyShortcut::new(key, Modifiers::NONE));
            if held != Modifiers::NONE {
                combos.insert(format!("{name}.held"), KeyShortcut::new(key, held));
            }
        }
    }
    /// Whether this was one of the two.
    pub(crate) fn dictation_key(&mut self, id: &str) -> bool {
        match id.trim_end_matches(".held") {
            ACCEPT => self.finish_dictation(),
            CANCEL => self.cancel_dictation(),
            _ => return false,
        }
        true
    }
}

fn can_be_held(binding: HotKeyBinding) -> bool {
    binding.shortcut().is_some() || binding.hold_key().is_some()
}
/// Off this thread, for it waits until the last sound is in.
fn let_go(microphone: Option<Box<dyn Microphone>>) {
    std::thread::spawn(move || drop(microphone));
}
