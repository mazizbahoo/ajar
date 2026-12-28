//! The one way every system action runs, whoever asked: what it asks first, and what it tells after.

use crate::dialog::{Accessory, Button, Dialog, Role, Tone};
use crate::Core;
use ajar_core::launcher::{Confirmation, SystemAction};
use ajar_core::{l10n, tr, volume};
use ajar_platform::{Failure, Feedback, FrontApp, Platform, QuitMode};
use serde_json::json;

impl Core {
    pub fn run_system_action(&mut self, action: SystemAction) {
        // The app in front before anything of ours hides or asks.
        let front = self.paste_target();
        if self.palette.is_visible() {
            self.hide_palette(false);
        }
        match action.confirmation() {
            _ if action == SystemAction::SetVolume => self.ask_volume(),
            Confirmation::None => self.do_action(action, front),
            Confirmation::Computed => self.quit_all_apps(),
            Confirmation::Required { title, message } => {
                let dialog = Dialog::confirm(title, l10n::tr(action.name()), Role::Destructive).message(message).symbol(action.symbol(), Tone::Danger);
                self.confirm(dialog, move |c| c.do_action(action, front));
            }
        }
    }
    /// A link's level takes the place of the question.
    pub fn set_volume(&mut self, level: f64) {
        self.change_sound(SystemAction::SetVolume, move |p| p.set_volume(level));
    }

    fn do_action(&mut self, action: SystemAction, front: Option<FrontApp>) {
        match action {
            _ if action.preset().is_some() => {
                let level = action.preset().unwrap_or_default();
                self.change_sound(action, move |p| p.set_volume(level))
            }
            SystemAction::VolumeUp | SystemAction::VolumeDown => self.change_sound(action, move |p| {
                p.set_volume(volume::stepped(p.volume()?.0, action == SystemAction::VolumeUp))
            }),
            SystemAction::ToggleMute => self.change_sound(action, |p| p.set_muted(!p.volume()?.1)),
            _ => {
                let microphone = action == SystemAction::ToggleMicrophoneMute;
                if microphone && std::mem::replace(&mut self.switching_microphone, true) {
                    return;
                }
                self.background(
                    move |p| p.system_action(action, front.as_ref()),
                    move |c, answer| {
                        if microphone {
                            c.switching_microphone = false;
                        }
                        match answer {
                            Ok(None) => {}
                            Ok(Some(Feedback::Done(what))) => c.hud("success", &what),
                            Ok(Some(Feedback::Nothing(why))) => c.hud("neutral", &why),
                            Ok(Some(Feedback::Microphone { muted })) => c.show_microphone(muted),
                            Err(failure) => c.action_failed(action, failure),
                        }
                    },
                );
            }
        }
    }
    fn change_sound(&mut self, action: SystemAction, change: impl FnOnce(&dyn Platform) -> Result<(), Failure> + Send + 'static) {
        let sound = self.sound.clone();
        self.background(
            // A step starts from the level it finds, so two quick ones must not find the same.
            move |p| {
                let mut turn = sound.lock().unwrap_or_else(|e| e.into_inner());
                *turn += 1;
                (*turn, change(p).and_then(|()| p.volume()))
            },
            move |c, (turn, now)| match now {
                Ok(_) if turn < c.sound_shown => {}
                Ok((level, muted)) => {
                    c.sound_shown = turn;
                    c.show_volume(level, muted)
                }
                Err(failure) => c.action_failed(action, failure),
            },
        );
    }
    fn show_volume(&self, level: f64, muted: bool) {
        // The bar is empty when muted, and a number would contradict it.
        let text = if muted { tr!("Muted") } else { volume::percentage(level, self.calc.region.percent) };
        let symbol = volume::symbol(level, muted);
        self.cx.host.emit("hud", "hud", json!({ "audio": "output", "level": level, "muted": muted, "symbol": symbol, "text": text }));
    }
    fn show_microphone(&self, muted: bool) {
        let text = if muted { tr!("Microphone Muted") } else { tr!("Microphone Unmuted") };
        let symbol = if muted { SystemAction::ToggleMicrophoneMute.symbol() } else { "mic.fill" };
        self.cx.host.emit("hud", "hud", json!({ "audio": "microphone", "muted": muted, "symbol": symbol, "text": text }));
    }

    /// Starts from the level as it is, so a picker opened by mistake changes nothing.
    fn ask_volume(&mut self) {
        self.background(
            |p| p.volume(),
            |c, now| {
                let action = SystemAction::SetVolume;
                let level = match now {
                    Ok((level, _)) => level,
                    Err(failure) => return c.action_failed(action, failure),
                };
                let dialog = Dialog::confirm(tr!("Set Volume"), tr!("Set Volume"), Role::Standard)
                    .message(tr!("Choose the output volume."))
                    .symbol("speaker.wave.2", Tone::Neutral)
                    .accessory(Accessory::Volume { level });
                c.ask(dialog, |c, i, set| {
                    if let (0, Some(Accessory::Volume { level })) = (i, set) {
                        c.set_volume(level);
                    }
                });
            },
        );
    }
    fn action_failed(&mut self, action: SystemAction, failure: Failure) {
        let mut buttons = vec![Button::new(tr!("OK"), Role::Cancel)];
        if failure.settings.is_some() {
            buttons.push(Button::new(tr!("Open Windows Settings…"), Role::Standard));
        }
        let mut dialog = Dialog::new(tr!("“%@” Failed", l10n::tr(action.name())), buttons).message(failure.message).symbol(action.symbol(), Tone::Danger);
        (dialog.cancel_index, dialog.default_index) = (0, dialog.actions.len() - 1);
        self.ask(dialog, move |c, i, _| {
            if let (1, Some(page)) = (i, failure.settings) {
                c.act(move |p| p.open(page));
            }
        });
    }
    /// The apps are listed once: those counted are those closed.
    fn quit_all_apps(&mut self) {
        self.background(
            |p| p.quit_all_targets(),
            |c, apps| {
                let title = match apps.len() {
                    0 => return,
                    1 => tr!("Quit 1 application?"),
                    n => tr!("Quit %@ applications?", n.to_string()),
                };
                let dialog = Dialog::confirm(title, tr!("Quit All"), Role::Destructive)
                    .message(tr!("Applications with unsaved changes will ask you to save."))
                    .symbol(SystemAction::QuitAllApps.symbol(), Tone::Danger);
                c.confirm(dialog, move |c| {
                    c.act(move |p| {
                        // One that refuses must not keep the rest open.
                        let ended = apps.iter().map(|a| p.quit(a, QuitMode::Polite));
                        ended.fold(Ok(()), |all, one| all.and(one))
                    })
                });
            },
        );
    }
}
