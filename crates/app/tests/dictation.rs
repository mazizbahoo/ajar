//! Dictation from the shortcut to the text, and the volume of everything else meanwhile.

mod common;

use ajar_app::dictation::ducker::Ducker;
use ajar_core::dictation::volume::Snapshot;
use ajar_core::dictation::Model;
use ajar_core::hotkeys::{vk, HotKeyAction, HotKeyBinding, KeyShortcut, ModifierKey, Modifiers};
use ajar_core::settings::Key;
use ajar_platform::fake::{Fake, Speech};
use ajar_platform::{HotKeyEvent, Platform};
use common::Rig;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::Duration;

const DOWN: KeyShortcut = KeyShortcut { key: b'D' as u16, modifiers: Modifiers::ALT };

fn install(folder: &std::path::Path, model: Model) {
    for file in model.files() {
        let file = folder.join("Dictation").join(model.folder_name()).join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "model").unwrap();
    }
}
fn rig(settings: &[(Key, Value)]) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    install(dir.path(), Model::Redux);
    let r = Rig::on(dir);
    let speech = &r.fake.speech;
    speech.microphones.lock().unwrap().extend([("built-in".into(), "Built-in".into(), false), ("head".into(), "Headset".into(), true)]);
    speech.outputs.lock().unwrap().push(("speakers".into(), 0.5));
    r.app.with(|c| {
        c.set_hotkey(HotKeyAction::Dictation, Some(HotKeyBinding::Combo(DOWN)));
        c.set_setting(Key::DictationEnabled, true.into());
        c.set_setting(Key::DictationPlaysSounds, false.into());
        settings.iter().for_each(|(k, v)| c.set_setting(*k, v.clone()));
    });
    *r.fake.front.lock().unwrap() = Some(front());
    r.fake.take_calls();
    r
}
fn front() -> ajar_platform::FrontApp {
    ajar_platform::FrontApp { identity: "notepad".into(), name: "Notepad".into(), window: 7, ..Default::default() }
}
fn says(words: &str) -> Vec<String> {
    vec![words.into()]
}
fn voice(seconds: f32) -> Vec<f32> {
    (0..(seconds * 16_000.0) as usize).map(|n| (n as f32 * 0.17).sin() * 0.4).collect()
}
trait Dictates {
    fn starts(&self);
    fn listens(&self);
    fn ends(&self);
    fn calls_with(&self, word: &str) -> Vec<String>;
    fn told(&self, event: &str) -> Vec<Value>;
    fn hud(&self) -> Option<String>;
}
impl Dictates for Rig {
    /// Again after another one, which may still let go of its microphone.
    #[track_caller]
    fn starts(&self) {
        for _ in 0..20 {
            self.fake.presses(DOWN);
            for _ in 0..20 {
                if self.told("dictation").last().is_some_and(|v| !v.is_null()) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        panic!("it never started");
    }
    /// Until the panel is up.
    #[track_caller]
    fn listens(&self) {
        self.until(|r| r.fake.speech.is_recording() && r.told("dictation").last().is_some_and(|v| v["isTranscribing"] == false));
    }
    #[track_caller]
    fn ends(&self) {
        self.until(|r| !r.fake.speech.is_recording() && r.told("dictation").last().is_some_and(Value::is_null));
    }
    fn calls_with(&self, word: &str) -> Vec<String> {
        self.fake.calls.lock().unwrap().iter().filter(|c| c.contains(word)).cloned().collect()
    }
    fn told(&self, event: &str) -> Vec<Value> {
        let start = format!("{event} ");
        self.shell.0.lock().unwrap().iter().filter_map(|l| serde_json::from_str(l.strip_prefix(&start)?).ok()).collect()
    }
    fn hud(&self) -> Option<String> {
        self.told("hud").last().map(|h| h["message"].as_str().unwrap_or_default().to_owned())
    }
}

// ---- The shortcut

#[test]
fn a_press_starts_and_a_press_ends_with_the_text_in_the_app_in_front() {
    let r = rig(&[]);
    *r.fake.speech.words.lock().unwrap() = says("Hello there.");
    *r.fake.speech.around.lock().unwrap() = Some(("I said".into(), "".into()));
    assert!(r.fake.presses(DOWN));
    r.listens();
    r.fake.speech.say(&voice(1.0));
    r.fake.presses(DOWN);
    r.ends();
    r.until(|r| !r.calls_with("insert").is_empty());
    assert!(r.calls_with("insert")[0].contains(" hello there."), "{:?}", r.calls_with("insert"));
    assert_eq!(r.fake.speech.asked.lock().unwrap()[0], (16_000, Model::Redux, None));
    assert_eq!(r.hud(), None);
}
#[test]
fn enter_ends_and_escape_cancels_only_while_it_listens() {
    let r = rig(&[]);
    let (enter, escape) = (KeyShortcut::new(vk::RETURN, Modifiers::NONE), KeyShortcut::new(vk::ESCAPE, Modifiers::NONE));
    assert!(!r.fake.presses(enter) && !r.fake.presses(escape));
    r.fake.presses(DOWN);
    r.listens();
    r.fake.speech.say(&voice(1.0));
    assert!(r.fake.presses(escape));
    r.ends();
    assert!(r.fake.speech.asked.lock().unwrap().is_empty());
    *r.fake.speech.words.lock().unwrap() = says("Kept.");
    r.starts();
    r.listens();
    r.fake.speech.say(&voice(1.0));
    assert!(r.fake.presses(enter));
    r.until(|r| r.calls_with("insert").len() == 1);
    r.ends();
    assert!(!r.fake.presses(enter), "Enter is the app's again");
}
#[test]
fn held_to_talk_it_lasts_as_long_as_the_key() {
    let r = rig(&[(Key::DictationMode, json!("pushToTalk"))]);
    *r.fake.speech.words.lock().unwrap() = says("Held.");
    r.fake.speech.is_held.store(true, SeqCst);
    r.fake.presses(DOWN);
    r.listens();
    r.fake.speech.say(&voice(1.0));
    // Windows repeats a key that is held.
    r.fake.presses(DOWN);
    assert!(r.fake.speech.is_recording());
    r.fake.speech.is_held.store(false, SeqCst);
    r.until(|r| r.calls_with("insert").len() == 1);
    r.ends();
}
#[test]
fn a_lone_modifier_is_held_and_another_key_breaks_it_off() {
    let r = rig(&[(Key::DictationMode, json!("pushToTalk"))]);
    let key = ModifierKey::RightControl;
    r.app.with(|c| c.set_hotkey(HotKeyAction::Dictation, Some(HotKeyBinding::Modifier(key))));
    r.fake.key_event(HotKeyEvent::Modifiers([key].into()));
    r.listens();
    r.fake.speech.say(&voice(1.0));
    r.fake.key_event(HotKeyEvent::EndKey);
    assert!(r.fake.speech.is_recording());
    r.fake.key_event(HotKeyEvent::OtherInput);
    r.ends();
    assert!(r.fake.speech.asked.lock().unwrap().is_empty());
    r.fake.key_event(HotKeyEvent::Modifiers(Default::default()));
    *r.fake.speech.words.lock().unwrap() = says("Again.");
    r.until(|r| r.app.with(|_| true) && !r.fake.speech.is_recording());
    std::thread::sleep(Duration::from_millis(30));
    r.fake.key_event(HotKeyEvent::Modifiers([key].into()));
    r.listens();
    r.fake.speech.say(&voice(1.0));
    r.fake.key_event(HotKeyEvent::Modifiers(Default::default()));
    r.until(|r| r.calls_with("insert").len() == 1);
}
#[test]
fn a_double_tap_can_not_be_held() {
    let r = rig(&[(Key::DictationMode, json!("pushToTalk"))]);
    let tap = HotKeyBinding::DoubleModifier(ModifierKey::RightControl);
    r.app.with(|c| c.set_hotkey(HotKeyAction::Dictation, Some(tap)));
    assert!(!r.fake.keyboard.lock().unwrap().taps.contains(&tap));
    r.app.with(|c| c.set_setting(Key::DictationMode, json!("toggle")));
    assert!(r.fake.keyboard.lock().unwrap().taps.contains(&tap));
    r.app.with(|c| c.set_setting(Key::DictationEnabled, false.into()));
    assert!(!r.fake.keyboard.lock().unwrap().taps.contains(&tap));
}

// ---- What is told

#[test]
fn what_goes_wrong_is_said_in_a_sentence() {
    let r = rig(&[(Key::DictationModel, json!("ultra"))]);
    r.fake.presses(DOWN);
    r.until(|r| r.hud().as_deref() == Some("Download the dictation model in Settings first"));
    assert!(r.calls_with("listen").is_empty());
    r.app.with(|c| c.set_setting(Key::DictationModel, json!("redux")));
    r.fake.presses(DOWN);
    r.listens();
    r.fake.speech.say(&voice(0.05));
    r.fake.presses(DOWN);
    r.until(|r| r.hud().as_deref() == Some("No speech was recorded"));
    r.starts();
    r.listens();
    r.fake.speech.say(&voice(1.0));
    r.fake.presses(DOWN);
    r.until(|r| r.hud().as_deref() == Some("The dictation model couldn't process the recording."));
    r.ends();
    r.fake.speech.microphones.lock().unwrap().clear();
    r.until(|r| r.fake.presses(DOWN) && r.hud().as_deref() == Some("No microphone is available."));
}
#[test]
fn copying_is_an_answer_too_and_a_failed_paste_keeps_the_text() {
    let r = rig(&[(Key::DictationDestination, json!("copy"))]);
    *r.fake.speech.words.lock().unwrap() = vec!["to copy".into(), "Both.".into()];
    r.fake.presses(DOWN);
    r.listens();
    r.fake.speech.say(&voice(1.0));
    r.fake.presses(DOWN);
    r.ends();
    r.until(|r| r.fake.clipboard_text().as_deref() == Some("to copy"));
    assert!(r.calls_with("insert").is_empty());
    r.app.with(|c| c.set_setting(Key::DictationDestination, json!("both")));
    *r.fake.paste_fails.lock().unwrap() = Some("no".into());
    r.starts();
    r.listens();
    r.fake.speech.say(&voice(1.0));
    r.fake.presses(DOWN);
    r.until(|r| r.hud().as_deref() == Some("Couldn't paste dictation into this app"));
    r.until(|r| r.fake.clipboard_text().as_deref() == Some("Both."));
}
#[test]
fn cancelling_while_it_transcribes_ends_the_program_and_drops_the_text() {
    let r = rig(&[]);
    r.fake.speech.waits.store(true, SeqCst);
    *r.fake.speech.words.lock().unwrap() = says("Too late.");
    r.fake.presses(DOWN);
    r.listens();
    r.fake.speech.say(&voice(1.0));
    r.fake.presses(DOWN);
    r.until(|r| !r.fake.speech.asked.lock().unwrap().is_empty());
    assert!(r.fake.presses(KeyShortcut::new(vk::ESCAPE, Modifiers::NONE)));
    r.ends();
    std::thread::sleep(Duration::from_millis(50));
    assert!(r.calls_with("insert").is_empty() && r.hud().is_none());
    // The next one starts the program anew.
    r.fake.speech.waits.store(false, SeqCst);
    r.starts();
    r.listens();
    r.fake.speech.say(&voice(1.0));
    r.fake.presses(DOWN);
    r.until(|r| r.calls_with("insert").len() == 1);
    assert_eq!(r.calls_with("start listening program").len(), 2);
}
#[test]
fn the_program_is_used_again_and_another_model_takes_its_place() {
    let r = rig(&[]);
    install(r._dir.path(), Model::Ultra);
    *r.fake.speech.words.lock().unwrap() = vec!["One.".into(), "Two.".into(), "Three.".into()];
    r.app.with(|c| c.set_setting(Key::DictationEnabled, true.into()));
    for (n, model) in ["redux", "redux", "ultra"].into_iter().enumerate() {
        r.app.with(|c| c.set_setting(Key::DictationModel, json!(model)));
        r.starts();
        r.listens();
        r.fake.speech.say(&voice(1.0));
        r.fake.presses(DOWN);
        r.until(|r| r.calls_with("insert").len() == n + 1);
        r.ends();
    }
    assert_eq!(r.calls_with("start listening program").len(), 2);
}

// ---- Text while one still speaks

/// Two seconds of speech and a pause after it.
fn phrase() -> Vec<f32> {
    let mut all = voice(2.0);
    all.extend(vec![0.0; 16_000]);
    all
}
#[test]
fn a_pause_inserts_what_was_said_and_the_end_adds_the_rest() {
    let r = rig(&[(Key::DictationLiveInsertion, json!(true)), (Key::DictationDestination, json!("both"))]);
    *r.fake.speech.words.lock().unwrap() = vec!["Spoken words".into(), "And more.".into()];
    r.fake.presses(DOWN);
    r.listens();
    r.fake.speech.say(&phrase());
    r.until(|r| r.calls_with("insert").len() == 1);
    assert!(r.fake.speech.is_recording());
    r.fake.speech.say(&voice(1.0));
    r.fake.presses(DOWN);
    r.until(|r| r.calls_with("insert").len() == 2);
    r.until(|r| r.fake.clipboard_text().as_deref() == Some("Spoken words and more."));
    assert!(r.calls_with("insert")[1].contains(" and more."), "{:?}", r.calls_with("insert"));
}
#[test]
fn a_failed_live_paste_is_told_once_at_the_end() {
    let r = rig(&[(Key::DictationLiveInsertion, json!(true))]);
    *r.fake.speech.words.lock().unwrap() = says("Spoken words");
    *r.fake.paste_fails.lock().unwrap() = Some("no".into());
    r.fake.presses(DOWN);
    r.listens();
    r.fake.speech.say(&phrase());
    r.until(|r| r.fake.paste_fails.lock().unwrap().is_none());
    assert_eq!(r.hud(), None);
    // What is left after the cut is silence, and the fake has no words for it.
    r.fake.speech.words.lock().unwrap().push(String::new());
    r.fake.presses(DOWN);
    r.until(|r| r.hud().as_deref() == Some("Couldn't paste some dictation into this app"));
    assert_eq!(r.told("hud").len(), 1);
}

// ---- The chat's own microphone

fn chat(settings: &[(Key, Value)]) -> Rig {
    let r = rig(settings);
    r.app.with(|c| c.set_setting(Key::AiEnabled, true.into()));
    r.app.handle("chat", "chat.ready", Value::Null).unwrap();
    r
}
fn dictate(r: &Rig) {
    r.app.handle("chat", "chat.dictate", Value::Null).unwrap();
}
#[test]
fn the_chats_microphone_inserts_even_where_the_shortcut_copies() {
    for mode in ["toggle", "pushToTalk"] {
        let r = chat(&[(Key::DictationDestination, json!("copy")), (Key::DictationMode, json!(mode))]);
        *r.fake.speech.words.lock().unwrap() = says("Spoken words");
        r.app.handle("chat", "chat.caret", json!({ "before": "First", "after": "" })).unwrap();
        dictate(&r);
        r.listens();
        r.until(|r| r.told("window").last().is_some_and(|v| v["dictation"] == json!({ "hasModel": true, "phase": "listening" })));
        r.fake.speech.say(&voice(1.0));
        dictate(&r);
        r.until(|r| r.told("insert") == [json!(" spoken words")]);
        r.ends();
        assert!(r.fake.clipboard_text().is_none_or(|t| t != "Spoken words") && r.calls_with("insert").is_empty());
    }
}
#[test]
fn another_chat_or_a_closed_window_drops_what_was_being_said() {
    for close in [false, true] {
        let r = chat(&[]);
        r.fake.speech.waits.store(true, SeqCst);
        *r.fake.speech.words.lock().unwrap() = says("Late speech");
        dictate(&r);
        r.listens();
        r.fake.speech.say(&voice(1.0));
        dictate(&r);
        r.until(|r| !r.fake.speech.asked.lock().unwrap().is_empty());
        if close {
            r.app.handle("chat", "chat.closed", Value::Null).unwrap();
        } else {
            r.app.handle("chat", "chat.draft", json!({ "text": "x", "epoch": r.told("window").last().unwrap()["epoch"] })).unwrap();
            assert!(r.told("dictation").last().is_some_and(|v| !v.is_null()), "typing leaves it alone");
            r.app.handle("chat", "chat.closed", Value::Null).unwrap();
            r.app.handle("chat", "chat.ready", Value::Null).unwrap();
        }
        r.ends();
        r.fake.speech.waits.store(false, SeqCst);
        std::thread::sleep(Duration::from_millis(50));
        assert!(r.told("insert").is_empty() && r.hud().is_none());
    }
}
#[test]
fn without_a_model_the_chats_microphone_leads_to_settings() {
    let r = chat(&[(Key::DictationModel, json!("ultra"))]);
    dictate(&r);
    assert!(r.shell.0.lock().unwrap().iter().any(|l| l.starts_with("window settings")));
    r.app.with(|c| c.set_setting(Key::DictationEnabled, false.into()));
    assert!(r.told("window").last().unwrap()["dictation"].is_null());
}

// ---- Sounds, and the volume of the others

#[test]
fn the_first_sound_plays_the_cue_and_turns_the_rest_down() {
    let r = rig(&[(Key::DictationPlaysSounds, json!(true))]);
    *r.fake.speech.words.lock().unwrap() = says("Words.");
    r.fake.presses(DOWN);
    r.listens();
    assert!(r.calls_with("play").is_empty() && r.fake.speech.levels.lock().unwrap().is_empty());
    r.fake.speech.say(&voice(1.0));
    r.until(|r| r.calls_with("play").len() == 1 && !r.fake.speech.levels.lock().unwrap().is_empty());
    r.fake.presses(DOWN);
    r.until(|r| r.calls_with("play").len() == 2);
    let level = || r.fake.speech.outputs.lock().unwrap()[0].1;
    assert!((level() - 0.5).abs() < 0.001, "the closing sound is as loud as it was");
    r.ends();
}
#[test]
fn a_cancelled_recording_ends_without_a_sound() {
    let r = rig(&[(Key::DictationPlaysSounds, json!(true))]);
    r.fake.presses(DOWN);
    r.listens();
    r.fake.speech.say(&voice(0.5));
    r.until(|r| r.calls_with("play").len() == 1);
    r.fake.presses(KeyShortcut::new(vk::ESCAPE, Modifiers::NONE));
    r.ends();
    r.until(|r| (r.fake.speech.outputs.lock().unwrap()[0].1 - 0.5).abs() < 0.001);
    assert_eq!(r.calls_with("play").len(), 1);
}
#[test]
fn a_headset_gets_half_a_second_first() {
    for cancels in [false, true] {
        let r = rig(&[(Key::DictationPlaysSounds, json!(true)), (Key::DictationMicrophone, json!("head"))]);
        r.fake.presses(DOWN);
        r.listens();
        let began = std::time::Instant::now();
        r.fake.speech.say(&voice(0.5));
        if cancels {
            r.fake.presses(KeyShortcut::new(vk::ESCAPE, Modifiers::NONE));
            std::thread::sleep(Duration::from_millis(600));
            assert!(r.calls_with("play").is_empty() && r.fake.speech.levels.lock().unwrap().is_empty());
        } else {
            r.until(|r| r.calls_with("play").len() == 1);
            assert!(began.elapsed() >= Duration::from_millis(500));
        }
    }
}

// ---- The volume by itself

struct Volume {
    dir: tempfile::TempDir,
    speech: Arc<Speech>,
    fake: Arc<Fake>,
}
impl Volume {
    fn new() -> Self {
        let fake = Arc::new(Fake::default());
        fake.speech.outputs.lock().unwrap().push(("speakers".into(), 0.5));
        Self { dir: tempfile::tempdir().unwrap(), speech: fake.speech.clone(), fake }
    }
    fn file(&self) -> PathBuf {
        self.dir.path().join("volume.json")
    }
    fn ducker(&self) -> Ducker {
        self.paced(Duration::ZERO)
    }
    fn paced(&self, pace: Duration) -> Ducker {
        let fake = self.fake.clone();
        Ducker::with(self.file(), pace, Arc::new(move |id| fake.sound_output(id)))
    }
    fn level(&self) -> f32 {
        self.speech.outputs.lock().unwrap()[0].1
    }
    fn set(&self, level: f32) {
        self.speech.outputs.lock().unwrap()[0].1 = level;
    }
    fn is(&self, level: f32) -> bool {
        (self.level() - level).abs() < 0.001
    }
    fn save(&self, kept: &Snapshot) {
        std::fs::write(self.file(), serde_json::to_vec(kept).unwrap()).unwrap();
    }
    fn recovers(&self) {
        let ducker = self.ducker();
        ducker.recover();
        ducker.wait();
    }
}
fn ducked() -> Snapshot {
    Snapshot { device: "speakers".into(), original: 0.5, last_set: 0.05, previous: None }
}
#[test]
fn an_ordinary_start_leaves_the_volume_alone() {
    let v = Volume::new();
    v.recovers();
    assert!(v.speech.levels.lock().unwrap().is_empty());
}
#[test]
fn it_fades_to_a_tenth_and_back_and_clears_its_file() {
    let v = Volume::new();
    let ducker = v.ducker();
    ducker.begin();
    ducker.wait();
    assert!(v.is(0.05) && v.file().exists());
    assert_eq!(v.speech.levels.lock().unwrap().len(), 16);
    ducker.end();
    ducker.wait();
    assert!(v.is(0.5) && !v.file().exists());
}
#[test]
fn a_crash_at_any_step_gives_the_volume_back() {
    // Each step writes the volume before and after; either may be what the crash left.
    let mut last = 0.5;
    for step in 1..=16 {
        let level = 0.5 + (0.05 - 0.5) * step as f32 / 16.0;
        for left in [last, level] {
            let v = Volume::new();
            v.set(left);
            v.save(&Snapshot { last_set: level, previous: Some(last), ..ducked() });
            v.recovers();
            assert!(v.is(0.5) && !v.file().exists(), "step {step}");
        }
        last = level;
    }
}
#[test]
fn a_volume_the_user_changed_stays() {
    let v = Volume::new();
    let ducker = v.ducker();
    ducker.begin();
    ducker.wait();
    v.set(0.8);
    ducker.end();
    ducker.wait();
    assert!(v.is(0.8));
    v.save(&ducked());
    v.recovers();
    assert!(v.is(0.8) && !v.file().exists());
}
#[test]
fn leaving_during_a_fade_restores_at_once() {
    let v = Volume::new();
    let ducker = v.paced(Duration::from_millis(20));
    ducker.begin();
    while v.speech.levels.lock().unwrap().is_empty() {
        std::thread::yield_now();
    }
    ducker.restore_now();
    assert!(v.is(0.5) && !v.file().exists());
    ducker.wait();
    assert!(v.is(0.5) && !v.file().exists());
}
#[test]
fn quick_sessions_keep_the_true_volume() {
    let v = Volume::new();
    let ducker = v.ducker();
    ducker.begin();
    ducker.end();
    ducker.begin();
    ducker.wait();
    assert!(v.is(0.05));
    ducker.end();
    ducker.wait();
    assert!(v.is(0.5));
}
#[test]
fn an_output_that_is_gone_keeps_its_file_for_later() {
    let v = Volume::new();
    v.save(&ducked());
    *v.speech.outputs.lock().unwrap() = vec![("headphones".into(), 0.7)];
    let ducker = v.ducker();
    ducker.recover();
    ducker.begin();
    ducker.wait();
    assert!(v.speech.levels.lock().unwrap().is_empty() && v.file().exists(), "another output is never turned down");
    *v.speech.outputs.lock().unwrap() = vec![("speakers".into(), 0.05), ("headphones".into(), 0.7)];
    ducker.recover();
    ducker.wait();
    assert!(v.is(0.5) && !v.file().exists());
}
#[test]
fn what_can_not_be_read_or_written_turns_nothing_down() {
    let v = Volume::new();
    v.save(&Snapshot { original: 2.0, ..ducked() });
    v.recovers();
    assert!(v.speech.levels.lock().unwrap().is_empty() && !v.file().exists());
    std::fs::write(v.dir.path().join("blocker"), "").unwrap();
    let fake = v.fake.clone();
    let ducker = Ducker::with(v.dir.path().join("blocker/volume.json"), Duration::ZERO, Arc::new(move |id| fake.sound_output(id)));
    ducker.begin();
    ducker.wait();
    assert!(v.speech.levels.lock().unwrap().is_empty());
}
#[test]
fn an_output_that_refuses_keeps_its_volume() {
    let v = Volume::new();
    v.speech.refuses_level.store(true, SeqCst);
    let ducker = v.ducker();
    ducker.begin();
    ducker.wait();
    assert!(v.is(0.5) && !v.file().exists());
    // A failed return keeps its file for the next time.
    v.set(0.05);
    v.save(&ducked());
    v.speech.refuses_level.store(true, SeqCst);
    v.recovers();
    assert!(v.is(0.05) && v.file().exists());
    v.recovers();
    assert!(v.is(0.5));
}

// ---- The page

#[test]
fn switching_it_on_asks_first_and_then_windows() {
    let r = Rig::new();
    r.fake.refused_devices.lock().unwrap().push("microphone".into());
    r.app.handle("settings", "settings.ready", Value::Null).unwrap();
    r.app.handle("settings", "settings.select", json!({ "tab": "dictation" })).unwrap();
    let page = |r: &Rig| r.told("page").last().cloned().unwrap();
    let lines = |r: &Rig| page(r)["groups"].as_array().unwrap().iter().flat_map(|g| g["lines"].as_array().unwrap().clone()).collect::<Vec<_>>();
    assert_eq!(page(&r)["groups"].as_array().unwrap().len(), 1);
    let turn_on = |r: &Rig| {
        let id = lines(r)[0]["controls"][0]["id"].clone();
        r.app.handle("settings", "settings.act", json!({ "id": id, "value": true })).unwrap();
        let dialog = r.told("dialog").last().cloned().unwrap();
        assert_eq!(dialog["title"], "Enable Dictation?");
        r.app.handle("dialog", "dialog.choose", json!({ "id": dialog["id"], "i": 0 })).unwrap();
    };
    turn_on(&r);
    r.until(|r| r.hud().is_some_and(|h| h.contains("use the microphone in Windows Settings")));
    r.until(|r| lines(r).iter().any(|l| l["title"] == "Microphone access required"));
    r.fake.refused_devices.lock().unwrap().clear();
    turn_on(&r);
    r.until(|r| lines(r).iter().any(|l| l["title"] == "Not installed" && l["subtitle"] == "About 132 MB on disk"));
    let names: Vec<Value> = page(&r)["groups"].as_array().unwrap().iter().map(|g| g["name"].clone()).collect();
    assert_eq!(names, ["Dictation", "Commands", "Model", "Memory", "Output"]);
}
/// A minute long, so it runs only when asked for: `cargo test -p ajar-app --test dictation -- --ignored`.
#[test]
#[ignore]
fn an_idle_model_leaves_the_memory_after_its_minutes() {
    let r = rig(&[(Key::DictationIdleRelease, json!(1))]);
    *r.fake.speech.words.lock().unwrap() = vec!["One.".into(), "Two.".into()];
    for (n, programs) in [(1, 1), (2, 2)] {
        r.starts();
        r.listens();
        r.fake.speech.say(&voice(1.0));
        r.fake.presses(DOWN);
        r.until(|r| r.calls_with("insert").len() == n);
        r.ends();
        assert_eq!(r.calls_with("start listening program").len(), programs);
        if n == 1 {
            std::thread::sleep(Duration::from_secs(61));
        }
    }
}
