//! The Dictation page.

use super::{Line, Page};
use ajar_core::dictation::{idle_title, Destination, Family, Language, Mode, Model, IDLE_RELEASE};
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::entry::Icon;
use ajar_core::settings::Key;
use ajar_core::text::file_size;
use ajar_core::tr;
use serde_json::{json, Value};

fn option(value: impl Into<Value>, title: impl Into<String>) -> Value {
    json!({ "value": value.into(), "title": title.into() })
}

impl Page<'_> {
    pub(super) fn dictation(&mut self) {
        let c = self.c;
        let on = c.defaults.bool(Key::DictationEnabled);
        let tab = self.tab;
        self.untitled(tab.title()).line(
            Line::new("Enable Dictation").lead(tab).sub(tr!("Transcribe speech on your PC with a local model.")).toggle(on, |c, on| c.switch_dictation(on)),
        );
        if c.dictation.may_listen == Some(false) {
            self.line(
                Line::item("access", tr!("Microphone access required"))
                    .icon(Icon::symbol("exclamationmark.triangle.fill"))
                    .sub(tr!("Needed to record your dictation."))
                    .with("tone", "warning")
                    .button(tr!("Open Windows Settings"), |c| c.open_target("ms-settings:privacy-microphone".into())),
            );
        }
        if !on {
            return;
        }
        self.dictation_shortcut();
        self.dictation_model();
        self.group("Memory")
            .line(Line::new("Release model from memory").choice(c, Key::DictationIdleRelease, IDLE_RELEASE.map(|m| (m.into(), idle_title(m))).into()))
            .footer(tr!("Releasing it when idle frees memory. The next dictation takes a moment longer."));
        self.dictation_output();
    }
    fn dictation_shortcut(&mut self) {
        let c = self.c;
        let modes = Mode::ALL.map(|m| (m.raw().into(), m.title())).into();
        self.group("Commands")
            .line(Line::new("Shortcut behavior").choice(c, Key::DictationMode, modes))
            .line(Line::new("Shortcut").recorder(c, HotKeyAction::Dictation));
        if Mode::from_raw(c.defaults.str(Key::DictationMode)) == Mode::PushToTalk {
            let issue = c.hold_issue();
            let is_fine = issue.is_none();
            let says = issue.unwrap_or_else(|| tr!("Hold a key combination or a single modifier; release it to transcribe. Double taps work in toggle mode."));
            let line = Line::item("hold", says).with("says", "quiet");
            self.line(if is_fine { line } else { line.with("tone", "warning") });
        }
        self.line(Line::new("Play sounds").sub(tr!("Play a sound when recording starts and stops.")).switch(c, Key::DictationPlaysSounds));
    }
    fn dictation_model(&mut self) {
        let c = self.c;
        let (model, models) = (c.dictation_model(), &c.dictation.models);
        let families = Family::ALL.map(|f| option(f.name(), f.name())).into();
        let own = Model::ALL.into_iter().filter(|m| m.family() == model.family()).map(|m| (m.raw().into(), m.variant().to_owned()));
        self.group("Model")
            .line(
                Line::new("Engine").sub(format!("{} · {}", model.family().summary(), model.coverage())).pick(model.family().name().into(), families, |c, v| {
                    if let Some(f) = Family::ALL.into_iter().find(|f| v == f.name()) {
                        c.set_setting(Key::DictationModel, f.first().raw().into());
                    }
                }),
            )
            .line(Line::new("Model").sub(model.summary()).choice(c, Key::DictationModel, own.collect()));
        let is_installed = models.installed.contains(&model);
        if let Some(d) = models.downloading.as_ref().filter(|d| d.model == model) {
            let cancel = |c: &mut crate::Core| c.dictation.models.stop_download();
            let line = match d.progress {
                None => Line::item("installed", tr!("Preparing download…")).with("progress", json!({ "label": tr!("Preparing model download") })),
                Some((came, all)) => {
                    let title = if came >= all { tr!("Finishing download…") } else { tr!("Downloading model…") };
                    let share = came as f64 / all.max(1) as f64;
                    Line::item("installed", title).with(
                        "progress",
                        json!({
                            "label": tr!("Model download progress"), "fraction": share, "share": format!("{:.0}%", share * 100.0),
                            "text": tr!("%1$@ of %2$@", file_size(came), file_size(all)),
                        }),
                    )
                }
            };
            self.line(line.button(tr!("Cancel"), cancel));
        } else {
            let sub = match models.sizes.get(&model) {
                Some(size) => tr!("%@ on disk", file_size(*size)),
                None => tr!("About %@ on disk", file_size(model.installed_bytes())),
            };
            self.line(if is_installed {
                let is_busy = models.is_transcribing || models.removing.is_some();
                Line::item("installed", tr!("Installed")).sub(sub).button(tr!("Remove"), move |c| c.remove_model(model)).off(is_busy)
            } else {
                let is_busy = models.downloading.is_some() || models.removing == Some(model);
                Line::item("installed", tr!("Not installed")).sub(sub).button(tr!("Download"), move |c| c.download_model(model)).off(is_busy)
            });
        }
        if model.is_qwen() && is_installed {
            let languages = Language::ALL.iter().map(|l| (l.raw().into(), l.title()));
            self.line(Line::new("Language").choice(c, Key::DictationLanguage, [(Value::Null, tr!("Auto"))].into_iter().chain(languages).collect()));
        }
    }
    fn dictation_output(&mut self) {
        let c = self.c;
        let there = &c.dictation.microphones;
        let mut all = vec![option(Value::Null, if there.is_empty() { tr!("No microphone available") } else { tr!("System default") })];
        all.extend(there.iter().map(|(id, name)| option(id.as_str(), name)));
        let chosen = c.defaults.get(Key::DictationMicrophone).clone();
        // One that is unplugged stays chosen, and says so by its absence.
        let ends = Destination::ALL.map(|d| (d.raw().into(), d.title())).into();
        self.group("Output")
            .line(Line::new("Microphone").pick(chosen, all, |c, v| c.set_setting(Key::DictationMicrophone, v.clone())))
            .line(Line::new("When finished").choice(c, Key::DictationDestination, ends))
            .line(Line::new("Insert while recording").sub(tr!("Paste each chunk as you speak, instead of only when finished.")).switch(c, Key::DictationLiveInsertion))
            .line(Line::new("Adapt capitalization").sub(tr!("Match the first letter to the text before the cursor.")).switch(c, Key::DictationAdaptsCapitalization))
            .footer(tr!("Press Enter to finish dictating or Esc to cancel. Protected fields may refuse insertion."));
    }
}
